/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Hybrid post-quantum primitives shared by chat, account sync and P2P requests.
//!
//! The KEM is X-Wing: X25519 combined with ML-KEM-768 (FIPS 203). An attacker has
//! to break both to recover a key, so a flaw in the newer lattice scheme does not
//! weaken what elliptic curves already protected.

use std::io::{Read as _, Write as _};

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce};
use anyhow::{anyhow, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use x_wing::{Decapsulate as _, Decapsulator as _, Encapsulate as _, KeyExport as _};

pub use fedi3_protocol::chat::{KEM_HYBRID as ALG, KEM_HYBRID_CIPHERTEXT_LEN};

/// Largest plaintext accepted after decompression.
pub const MAX_UNPACKED: usize = 64 * 1024 * 1024;

const FLAG_RAW: u8 = 0;
const FLAG_DEFLATE: u8 = 1;
const HEADER_LEN: usize = 5;
/// Short messages all look alike on the wire.
const MIN_PADDED: usize = 256;

fn hkdf32(ikm: &[u8], salt: &[u8], info: &[&[u8]]) -> [u8; 32] {
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand_multi_info(info, &mut out)
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    out
}

/// Secrets every linked device of an account derives from the shared chat identity.
///
/// The Kyber768 secret key ends with 32 random bytes that never leave the devices
/// and cannot be computed from any public key, not even by breaking RSA or Kyber.
/// Deriving from the whole secret gives all linked devices the same new keys without
/// another pairing.
pub struct AccountKeys {
    kem: x_wing::DecapsulationKey,
    state_key: [u8; 32],
    signing: fedi3_protocol::pqsig::SigningKey,
}

impl AccountKeys {
    pub fn derive(chat_identity_secret: &[u8]) -> Result<Self> {
        ensure!(
            chat_identity_secret.len() == 2400,
            "invalid chat identity secret"
        );
        let salt = b"fedi3-account-pq/v1";
        Ok(Self {
            kem: hkdf32(chat_identity_secret, salt, &[b"x-wing-seed"]).into(),
            state_key: hkdf32(chat_identity_secret, salt, &[b"account-state"]),
            signing: fedi3_protocol::pqsig::SigningKey::from_seed(&hkdf32(
                chat_identity_secret,
                salt,
                &[b"ml-dsa-65-seed"],
            ))?,
        })
    }

    pub fn public_b64(&self) -> String {
        B64.encode(self.kem.encapsulation_key().to_bytes())
    }

    /// Public, stable name of this key set. Devices holding the same keys agree on it.
    pub fn id(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(b"fedi3-pq-id/v1");
        hash.update(self.kem.encapsulation_key().to_bytes());
        hex::encode(&hash.finalize()[..16])
    }

    /// Public half of the ML-DSA-65 key the account signs with, next to its RSA key.
    pub fn signing_public(&self) -> Vec<u8> {
        self.signing.public_key()
    }

    /// Post-quantum signature of the account on `message`.
    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        self.signing.sign(message)
    }

    pub fn state_key(&self) -> &[u8; 32] {
        &self.state_key
    }

    pub fn decapsulate(&self, ciphertext: &[u8]) -> Result<[u8; 32]> {
        decapsulate(&self.kem, ciphertext)
    }

    /// Opens what [`fedi3_protocol::hybrid::seal`] sealed to the key of the account.
    pub fn open(
        &self,
        purpose: &[u8],
        aad: &[u8],
        kem_ciphertext: &[u8],
        nonce: &[u8],
        ciphertext: &[u8],
    ) -> Result<Vec<u8>> {
        fedi3_protocol::hybrid::open(&self.kem, purpose, aad, kem_ciphertext, nonce, ciphertext)
    }
}

pub fn generate() -> (x_wing::DecapsulationKey, Vec<u8>) {
    use rand::Rng as _;
    let mut seed = [0u8; 32];
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut seed);
    let key = x_wing::DecapsulationKey::from(seed);
    let public = key.encapsulation_key().to_bytes().to_vec();
    (key, public)
}

/// Returns the KEM ciphertext and the shared secret for a peer's public key.
pub fn encapsulate(public: &[u8]) -> Result<(Vec<u8>, [u8; 32])> {
    let key = x_wing::EncapsulationKey::try_from(public)
        .map_err(|_| anyhow!("invalid hybrid public key"))?;
    let (ciphertext, shared) = key.encapsulate();
    Ok((ciphertext.to_vec(), shared.0))
}

pub fn decapsulate(key: &x_wing::DecapsulationKey, ciphertext: &[u8]) -> Result<[u8; 32]> {
    let ciphertext = x_wing::Ciphertext::try_from(ciphertext)
        .map_err(|_| anyhow!("invalid hybrid ciphertext"))?;
    Ok(key.decapsulate(&ciphertext).0)
}

pub fn derive_key(shared: &[u8; 32], salt: &[u8], info: &[&[u8]]) -> [u8; 32] {
    hkdf32(shared, salt, info)
}

pub fn aead_seal(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    Aes256Gcm::new_from_slice(key)?
        .encrypt(&Nonce::from(*nonce), Payload { msg: plain, aad })
        .map_err(|_| anyhow!("encryption failed"))
}

pub fn aead_open(key: &[u8; 32], nonce: &[u8], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
    ensure!(nonce.len() == 12, "invalid nonce length");
    Aes256Gcm::new_from_slice(key)?
        .decrypt(&Nonce::try_from(nonce)?, Payload { msg: sealed, aad })
        .map_err(|_| anyhow!("decryption failed"))
}

/// Rounds a length up so that at most about 12% is added and only the magnitude of
/// the original length remains visible (the Padmé scheme).
fn padded_len(len: usize) -> usize {
    if len <= MIN_PADDED {
        return MIN_PADDED;
    }
    let exponent = usize::BITS - 1 - len.leading_zeros();
    let kept = u32::BITS - exponent.leading_zeros();
    let mask = (1usize << (exponent - kept)) - 1;
    (len + mask) & !mask
}

/// Losslessly compresses and pads a plaintext before it is encrypted. Ciphertext
/// does not compress, so this has to happen first. Data that is already compressed,
/// such as photos and video, is stored as it is.
pub fn pack(plain: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(6));
    encoder.write_all(plain)?;
    let deflated = encoder.finish()?;
    let (flag, body) = if deflated.len() < plain.len() {
        (FLAG_DEFLATE, deflated.as_slice())
    } else {
        (FLAG_RAW, plain)
    };
    let len = u32::try_from(body.len()).context("payload too large")?;
    let mut out = Vec::with_capacity(padded_len(HEADER_LEN + body.len()));
    out.push(flag);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(body);
    out.resize(padded_len(out.len()), 0);
    Ok(out)
}

pub fn unpack(packed: &[u8], max: usize) -> Result<Vec<u8>> {
    ensure!(packed.len() >= HEADER_LEN, "packed payload too short");
    let len = u32::from_be_bytes(packed[1..HEADER_LEN].try_into()?) as usize;
    let body = packed[HEADER_LEN..]
        .get(..len)
        .context("packed payload truncated")?;
    match packed[0] {
        FLAG_RAW => {
            ensure!(body.len() <= max, "payload too large");
            Ok(body.to_vec())
        }
        FLAG_DEFLATE => {
            let mut out = Vec::new();
            // One byte over the cap tells an oversized payload from one that just fits.
            flate2::read::DeflateDecoder::new(body)
                .take(max as u64 + 1)
                .read_to_end(&mut out)?;
            ensure!(out.len() <= max, "payload too large");
            Ok(out)
        }
        _ => Err(anyhow!("unknown payload encoding")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(byte: u8) -> Vec<u8> {
        vec![byte; 2400]
    }

    #[test]
    fn linked_devices_derive_the_same_keys_and_other_accounts_do_not() {
        let phone = AccountKeys::derive(&secret(1)).unwrap();
        let desktop = AccountKeys::derive(&secret(1)).unwrap();
        let stranger = AccountKeys::derive(&secret(2)).unwrap();
        assert_eq!(phone.id(), desktop.id());
        assert_eq!(phone.state_key(), desktop.state_key());
        assert_ne!(phone.id(), stranger.id());
        assert_ne!(phone.state_key(), stranger.state_key());

        let public = B64.decode(phone.public_b64()).unwrap();
        let (ciphertext, shared) = encapsulate(&public).unwrap();
        assert_eq!(ciphertext.len(), KEM_HYBRID_CIPHERTEXT_LEN);
        assert_eq!(desktop.decapsulate(&ciphertext).unwrap(), shared);
        assert_ne!(stranger.decapsulate(&ciphertext).unwrap(), shared);
        assert!(AccountKeys::derive(&[0; 32]).is_err());
    }

    /// The derivation is a storage format: changing it would lock out linked devices.
    #[test]
    fn derived_keys_are_stable() {
        let keys = AccountKeys::derive(&secret(7)).unwrap();
        assert_eq!(
            (keys.id(), hex::encode(keys.state_key())),
            (
                "f24fbd7b41ddde1caeb9fe515df6d742".to_string(),
                "5726f3bca6868dfa13155e932a84967a74e1abf10a40eea4151fc20d9e044c9b".to_string()
            )
        );
    }

    #[test]
    fn tampered_kem_ciphertext_does_not_yield_the_shared_secret() {
        let (key, public) = generate();
        let (mut ciphertext, shared) = encapsulate(&public).unwrap();
        // Both halves matter: flip one bit in the ML-KEM part, then in the X25519 part.
        for index in [10, 1100] {
            ciphertext[index] ^= 1;
            assert_ne!(decapsulate(&key, &ciphertext).unwrap(), shared);
            ciphertext[index] ^= 1;
        }
        assert_eq!(decapsulate(&key, &ciphertext).unwrap(), shared);
        assert!(decapsulate(&key, &ciphertext[1..]).is_err());
        assert!(encapsulate(&public[1..]).is_err());
    }

    #[test]
    fn packing_is_lossless_compresses_text_and_hides_short_lengths() {
        let text = "{\"op\":\"message\",\"text\":\"ciao\"}".repeat(200);
        let mut noise = vec![0u8; 5000];
        rand::Rng::fill_bytes(
            &mut rand::rand_core::UnwrapErr(rand::rngs::SysRng),
            &mut noise,
        );
        for plain in [&b""[..], b"si", text.as_bytes(), &noise] {
            assert_eq!(unpack(&pack(plain).unwrap(), 10_000).unwrap(), plain);
        }
        assert!(pack(text.as_bytes()).unwrap().len() * 5 < text.len());
        assert!(pack(&noise).unwrap().len() < noise.len() * 113 / 100);
        assert_eq!(
            pack(b"si").unwrap().len(),
            pack(b"no, domani").unwrap().len()
        );
    }

    #[test]
    fn unpacking_rejects_bombs_and_malformed_input() {
        let bomb = pack(&vec![0u8; 1_000_000]).unwrap();
        assert!(bomb.len() < 10_000);
        assert!(unpack(&bomb, 999_999).is_err());
        assert_eq!(unpack(&bomb, 1_000_000).unwrap().len(), 1_000_000);
        assert!(unpack(&[], 10).is_err());
        assert!(unpack(&[0, 0, 0, 0, 9, 1], 10).is_err());
        assert!(unpack(&[7, 0, 0, 0, 0], 10).is_err());
    }
}

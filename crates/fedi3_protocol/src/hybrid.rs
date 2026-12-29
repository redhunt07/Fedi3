/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Sealing data to the hybrid post-quantum key of an account.
//!
//! The KEM is X-Wing: X25519 combined with ML-KEM-768 (FIPS 203). Reading what was
//! sealed takes breaking both. Each message has its own KEM ciphertext, from which
//! HKDF-SHA256 derives the AES-256-GCM key.
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce};
use anyhow::{anyhow, ensure, Result};
use hkdf::Hkdf;
use sha2::Sha256;
use x_wing::{Decapsulate as _, Encapsulate as _};

pub use crate::chat::{KEM_HYBRID as ALG, KEM_HYBRID_CIPHERTEXT_LEN as KEM_CIPHERTEXT_LEN};
pub use x_wing::DecapsulationKey;

/// Length of a public key.
pub const PUBLIC_KEY_LEN: usize = 1216;

pub struct Sealed {
    pub kem_ciphertext: Vec<u8>,
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}

fn message_key(shared: &[u8; 32], purpose: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(Some(purpose), shared)
        .expand(b"aes-256-gcm", &mut out)
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    out
}

/// Seals `plaintext` to `public`. `purpose` names the use, so that what was sealed for
/// one cannot be presented for another, and `aad` is authenticated with it.
pub fn seal(public: &[u8], purpose: &[u8], aad: &[u8], plaintext: &[u8]) -> Result<Sealed> {
    let key = x_wing::EncapsulationKey::try_from(public)
        .map_err(|_| anyhow!("invalid hybrid public key"))?;
    let (kem_ciphertext, shared) = key.encapsulate();
    let mut nonce = [0u8; 12];
    aws_lc_rs::rand::fill(&mut nonce).map_err(|_| anyhow!("random source failed"))?;
    let ciphertext = Aes256Gcm::new_from_slice(&message_key(&shared.0, purpose))?
        .encrypt(
            &Nonce::from(nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| anyhow!("encryption failed"))?;
    Ok(Sealed {
        kem_ciphertext: kem_ciphertext.to_vec(),
        nonce,
        ciphertext,
    })
}

pub fn open(
    key: &DecapsulationKey,
    purpose: &[u8],
    aad: &[u8],
    kem_ciphertext: &[u8],
    nonce: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>> {
    ensure!(nonce.len() == 12, "invalid nonce length");
    let kem_ciphertext = x_wing::Ciphertext::try_from(kem_ciphertext)
        .map_err(|_| anyhow!("invalid hybrid ciphertext"))?;
    let shared = key.decapsulate(&kem_ciphertext);
    Aes256Gcm::new_from_slice(&message_key(&shared.0, purpose))?
        .decrypt(
            &Nonce::try_from(nonce)?,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| anyhow!("decryption failed"))
}

/// The public half of `key`, as it is published.
pub fn public_key(key: &DecapsulationKey) -> Vec<u8> {
    use x_wing::{Decapsulator as _, KeyExport as _};
    key.encapsulation_key().to_bytes().to_vec()
}

/// The hybrid key an actor document publishes in its chat bundle, as raw bytes.
pub fn actor_public_key(actor: &serde_json::Value) -> Option<Vec<u8>> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    let bundle = actor
        .get("fedi3ChatBundle")
        .filter(|bundle| !bundle.is_null())
        .or_else(|| actor.get("endpoints")?.get("fedi3ChatBundle"))?;
    let key = bundle.get("pq")?;
    if key.get("alg")?.as_str()? != ALG {
        return None;
    }
    B64.decode(key.get("public_b64")?.as_str()?)
        .ok()
        .filter(|public| public.len() == PUBLIC_KEY_LEN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use x_wing::{Decapsulator as _, KeyExport as _};

    fn keys() -> (DecapsulationKey, Vec<u8>) {
        let key = DecapsulationKey::from([7u8; 32]);
        let public = key.encapsulation_key().to_bytes().to_vec();
        (key, public)
    }

    #[test]
    fn opens_what_was_sealed_and_nothing_else() {
        let (key, public) = keys();
        assert_eq!(public.len(), PUBLIC_KEY_LEN);
        let sealed = seal(&public, b"spool", b"alice", b"hello").unwrap();
        assert_eq!(sealed.kem_ciphertext.len(), KEM_CIPHERTEXT_LEN);
        let open_with = |purpose: &[u8], aad: &[u8], kem: &[u8], ciphertext: &[u8]| {
            open(&key, purpose, aad, kem, &sealed.nonce, ciphertext)
        };
        assert_eq!(
            open_with(
                b"spool",
                b"alice",
                &sealed.kem_ciphertext,
                &sealed.ciphertext
            )
            .unwrap(),
            b"hello"
        );
        assert!(open_with(
            b"mailbox",
            b"alice",
            &sealed.kem_ciphertext,
            &sealed.ciphertext
        )
        .is_err());
        assert!(open_with(b"spool", b"bob", &sealed.kem_ciphertext, &sealed.ciphertext).is_err());
        // Both halves of the KEM matter: the ML-KEM part comes first, X25519 last.
        for index in [0, KEM_CIPHERTEXT_LEN - 1] {
            let mut kem = sealed.kem_ciphertext.clone();
            kem[index] ^= 1;
            assert!(open_with(b"spool", b"alice", &kem, &sealed.ciphertext).is_err());
        }
        let other = DecapsulationKey::from([8u8; 32]);
        assert!(open(
            &other,
            b"spool",
            b"alice",
            &sealed.kem_ciphertext,
            &sealed.nonce,
            &sealed.ciphertext
        )
        .is_err());
    }

    #[test]
    fn reads_the_key_of_an_actor_document() {
        let (_, public) = keys();
        use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
        let bundle = serde_json::json!({"pq": {"alg": ALG, "public_b64": B64.encode(&public)}});
        let top = serde_json::json!({"fedi3ChatBundle": bundle});
        let nested = serde_json::json!({"endpoints": {"fedi3ChatBundle": bundle}});
        assert_eq!(actor_public_key(&top), Some(public.clone()));
        assert_eq!(actor_public_key(&nested), Some(public));
        let legacy = serde_json::json!({"fedi3ChatBundle": {"kem_public_b64": "AAAA"}});
        assert_eq!(actor_public_key(&legacy), None);
        let short =
            serde_json::json!({"fedi3ChatBundle": {"pq": {"alg": ALG, "public_b64": "AAAA"}}});
        assert_eq!(actor_public_key(&short), None);
    }
}

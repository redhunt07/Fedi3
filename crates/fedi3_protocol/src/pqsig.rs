/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Post-quantum signatures: ML-DSA-65 (FIPS 204), from AWS-LC.
//!
//! Fedi3 never relies on them alone. What is signed between Fedi3 peers carries the
//! RSA signature of the account and this one, and both have to verify: forging takes
//! breaking RSA and ML-DSA.
use anyhow::{anyhow, ensure, Result};
use aws_lc_rs::signature::{
    KeyPair as _, PqdsaKeyPair, UnparsedPublicKey, ML_DSA_65, ML_DSA_65_SIGNING,
};

pub const ALG: &str = "ml-dsa-65";
pub const PUBLIC_KEY_LEN: usize = 1952;
pub const SIGNATURE_LEN: usize = 3309;
pub const SEED_LEN: usize = 32;

pub struct SigningKey(PqdsaKeyPair);

impl SigningKey {
    /// The same seed always gives the same key, so devices that share the seed sign as
    /// one account.
    pub fn from_seed(seed: &[u8; SEED_LEN]) -> Result<Self> {
        PqdsaKeyPair::from_seed(&ML_DSA_65_SIGNING, seed)
            .map(Self)
            .map_err(|_| anyhow!("invalid ML-DSA seed"))
    }

    /// A key bound to another secret of its owner, such as the Ed25519 seed of a relay:
    /// one secret to keep and to back up, two keys to sign with.
    pub fn derive(secret: &[u8], context: &str) -> Result<Self> {
        let mut seed = [0u8; SEED_LEN];
        hkdf::Hkdf::<sha2::Sha256>::new(Some(context.as_bytes()), secret)
            .expand(b"ml-dsa-65-seed", &mut seed)
            .map_err(|_| anyhow!("ML-DSA seed derivation failed"))?;
        Self::from_seed(&seed)
    }

    pub fn public_key(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }

    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        let mut signature = vec![0; SIGNATURE_LEN];
        let len = self
            .0
            .sign(message, &mut signature)
            .map_err(|_| anyhow!("ML-DSA signing failed"))?;
        ensure!(len == SIGNATURE_LEN, "unexpected ML-DSA signature length");
        Ok(signature)
    }
}

pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<()> {
    ensure!(
        public_key.len() == PUBLIC_KEY_LEN && signature.len() == SIGNATURE_LEN,
        "invalid ML-DSA key or signature length"
    );
    UnparsedPublicKey::new(&ML_DSA_65, public_key)
        .verify(message, signature)
        .map_err(|_| anyhow!("ML-DSA signature verification failed"))
}

/// The signing key an actor document publishes in its chat bundle, as raw bytes.
pub fn actor_public_key(actor: &serde_json::Value) -> Option<Vec<u8>> {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    let bundle = actor
        .get("fedi3ChatBundle")
        .filter(|bundle| !bundle.is_null())
        .or_else(|| actor.get("endpoints")?.get("fedi3ChatBundle"))?;
    let key = bundle.get("pq")?;
    if key.get("sig_alg")?.as_str()? != ALG {
        return None;
    }
    B64.decode(key.get("sig_public_b64")?.as_str()?)
        .ok()
        .filter(|public| public.len() == PUBLIC_KEY_LEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_names_one_key_and_its_signatures_bind_message_and_key() {
        let key = SigningKey::from_seed(&[3; SEED_LEN]).unwrap();
        let public = key.public_key();
        assert_eq!(public.len(), PUBLIC_KEY_LEN);
        assert_eq!(
            SigningKey::from_seed(&[3; SEED_LEN]).unwrap().public_key(),
            public
        );
        let other = SigningKey::from_seed(&[4; SEED_LEN]).unwrap().public_key();
        assert_ne!(other, public);

        let signature = key.sign(b"message").unwrap();
        assert_eq!(signature.len(), SIGNATURE_LEN);
        verify(&public, b"message", &signature).unwrap();
        assert!(verify(&public, b"other message", &signature).is_err());
        assert!(verify(&other, b"message", &signature).is_err());
        let mut altered = signature.clone();
        altered[100] ^= 1;
        assert!(verify(&public, b"message", &altered).is_err());
        assert!(verify(&public, b"message", &signature[1..]).is_err());
        assert!(verify(&public[1..], b"message", &signature).is_err());
    }

    /// The public key is a fixed function of the seed (FIPS 204, ML-DSA.KeyGen_internal):
    /// a change of library must not give an account another key.
    #[test]
    fn key_generation_is_stable() {
        use sha2::{Digest, Sha256};
        let public = SigningKey::from_seed(&[0; SEED_LEN]).unwrap().public_key();
        let digest: String = Sha256::digest(&public)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            digest,
            "085ba380ff386dd52e42349c6eb88489d6058ea541a4e3fb0dce9a3fd1f7a911"
        );
    }
}

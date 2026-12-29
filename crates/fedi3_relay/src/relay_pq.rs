/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The post-quantum signature of a relay: ML-DSA-65 next to its Ed25519 key.
//!
//! The key derives from the Ed25519 seed, so a relay has nothing new to store or to
//! back up. Other relays pin it the first time they see it, and from then on refuse
//! anything from that relay that does not carry its signature.
use super::*;
use fedi3_protocol::pqsig;

const CONTEXT: &str = "fedi3-relay-pq/v1";

pub(super) struct RelayPqKey(pqsig::SigningKey);

impl RelayPqKey {
    pub(super) fn of_secret_b64(secret_b64: &str) -> Result<Self> {
        let secret = B64.decode(secret_b64.trim().as_bytes())?;
        anyhow::ensure!(secret.len() == 32, "bad signing key length");
        Ok(Self(pqsig::SigningKey::derive(&secret, CONTEXT)?))
    }

    pub(super) fn public_b64(&self) -> String {
        B64.encode(self.0.public_key())
    }

    pub(super) fn sign_b64(&self, message: &[u8]) -> Result<String> {
        Ok(B64.encode(self.0.sign(message)?))
    }
}

pub(super) fn verify_b64(public_b64: &str, message: &[u8], signature_b64: &str) -> Result<()> {
    pqsig::verify(
        &B64.decode(public_b64.trim().as_bytes())?,
        message,
        &B64.decode(signature_b64.trim().as_bytes())?,
    )
}

/// Checks what a relay presents against what is pinned for it. A relay that once
/// showed a post-quantum key cannot go back to Ed25519 alone, nor change that key.
pub(super) fn check_pin(pinned: Option<&str>, presented: Option<&str>) -> Result<()> {
    match (pinned.map(str::trim), presented.map(str::trim)) {
        (Some(pinned), Some(presented)) if pinned == presented => Ok(()),
        (Some(_), Some(_)) => anyhow::bail!("the post-quantum signing key changed"),
        (Some(_), None) => anyhow::bail!("the post-quantum signature is missing"),
        (None, _) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_follows_the_relay_secret_and_signs() {
        let key = RelayPqKey::of_secret_b64(&B64.encode([7u8; 32])).unwrap();
        let again = RelayPqKey::of_secret_b64(&B64.encode([7u8; 32])).unwrap();
        let other = RelayPqKey::of_secret_b64(&B64.encode([8u8; 32])).unwrap();
        assert_eq!(key.public_b64(), again.public_b64());
        assert_ne!(key.public_b64(), other.public_b64());
        let signature = key.sign_b64(b"notice").unwrap();
        verify_b64(&key.public_b64(), b"notice", &signature).unwrap();
        assert!(verify_b64(&key.public_b64(), b"another", &signature).is_err());
        assert!(verify_b64(&other.public_b64(), b"notice", &signature).is_err());
    }

    #[test]
    fn a_pinned_key_cannot_be_dropped_or_replaced() {
        assert!(check_pin(None, None).is_ok());
        assert!(check_pin(None, Some("a")).is_ok());
        assert!(check_pin(Some("a"), Some("a")).is_ok());
        assert!(check_pin(Some("a"), Some("b")).is_err());
        assert!(check_pin(Some("a"), None).is_err());
    }
}

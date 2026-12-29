/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A second layer of encryption for requests between Fedi3 cores.
//!
//! A request can wait in the mailbox of other peers, pass a relay circuit or a WebRTC
//! data channel. Its body is therefore sealed to the hybrid post-quantum key the
//! recipient publishes in its actor document, whatever carries the request.
use std::sync::Arc;

use anyhow::{Context as _, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::RelayHttpRequest;
use tracing::warn;

use crate::social_db::SocialDb;

const ENCRYPTED_HEADER: &str = "x-fedi3-encrypted";
/// Bodies whose key is wrapped with RSA-OAEP. Written by versions before 1.0 and only
/// read here, so that what they left in a mailbox still arrives.
const VERSION_RSA: &str = "1";
/// Bodies sealed to the hybrid key of the recipient.
const VERSION_HYBRID: &str = "2";
const ALG_HYBRID: &str = "x-wing-768+aes-256-gcm";
const PURPOSE: &[u8] = b"fedi3-request/v2";

/// Method and path are authenticated with the body: a sealed body cannot be moved to
/// another endpoint.
fn aad(req: &RelayHttpRequest) -> Vec<u8> {
    format!("{}\n{}", req.method.to_ascii_uppercase(), req.path).into_bytes()
}

/// Opens the requests that reach this core.
#[derive(Clone)]
pub struct RequestOpener {
    private_key_pem: String,
    social: Arc<SocialDb>,
}

impl RequestOpener {
    pub fn new(private_key_pem: String, social: Arc<SocialDb>) -> Self {
        Self {
            private_key_pem,
            social,
        }
    }

    /// Returns the request with its body in the clear. A body that cannot be opened is
    /// left as it is, and the handler refuses it.
    pub fn open(&self, mut req: RelayHttpRequest) -> RelayHttpRequest {
        let version = req
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(ENCRYPTED_HEADER))
            .map(|(_, v)| v.clone());
        let opened = match version.as_deref() {
            None => return req,
            Some(VERSION_HYBRID) => self.open_hybrid(&req),
            Some(VERSION_RSA) => open_rsa(&self.private_key_pem, &req),
            Some(_) => Err(anyhow::anyhow!("unknown envelope version")),
        };
        match opened {
            Ok(plaintext) => {
                // Remove the marker before handing the request to the HTTP handler.
                req.headers
                    .retain(|(k, _)| !k.eq_ignore_ascii_case(ENCRYPTED_HEADER));
                req.body_b64 = B64.encode(plaintext);
            }
            Err(error) => warn!(%error, "encrypted request not opened"),
        }
        req
    }

    fn open_hybrid(&self, req: &RelayHttpRequest) -> Result<Vec<u8>> {
        let env = envelope(req)?;
        let field = |name: &str| -> Result<Vec<u8>> {
            Ok(B64.decode(env.get(name).and_then(|v| v.as_str()).context("field")?)?)
        };
        crate::chat::account_keys(&self.social)?.open(
            PURPOSE,
            &aad(req),
            &field("kem_b64")?,
            &field("nonce_b64")?,
            &field("ct_b64")?,
        )
    }
}

fn envelope(req: &RelayHttpRequest) -> Result<serde_json::Value> {
    Ok(serde_json::from_slice(
        &B64.decode(req.body_b64.as_bytes())?,
    )?)
}

fn open_rsa(private_key_pem: &str, req: &RelayHttpRequest) -> Result<Vec<u8>> {
    use aes_gcm::{aead::Aead, aead::KeyInit, Aes256Gcm, Nonce};
    let env = envelope(req)?;
    let field = |name: &str| -> Result<Vec<u8>> {
        Ok(B64.decode(env.get(name).and_then(|v| v.as_str()).context("field")?)?)
    };
    let key = fedi3_protocol::crypto::rsa_oaep_decrypt(private_key_pem, &field("ek_b64")?)?;
    let nonce = field("nonce_b64")?;
    anyhow::ensure!(key.len() == 32 && nonce.len() == 12, "invalid envelope");
    Aes256Gcm::new_from_slice(&key)?
        .decrypt(
            &Nonce::try_from(nonce.as_slice())?,
            field("ct_b64")?.as_ref(),
        )
        .map_err(|_| anyhow::anyhow!("decryption failed"))
}

/// Seals the body to `hybrid_key`, the key of the recipient; method, path and the other
/// headers stay readable for routing.
pub fn encrypt_relay_http_request_body(
    hybrid_key: &[u8],
    mut req: RelayHttpRequest,
) -> Result<RelayHttpRequest> {
    let plaintext = B64.decode(req.body_b64.as_bytes()).unwrap_or_default();
    if plaintext.is_empty() {
        return Ok(req);
    }
    let sealed = fedi3_protocol::hybrid::seal(hybrid_key, PURPOSE, &aad(&req), &plaintext)?;
    let env = serde_json::json!({
      "v": 2,
      "alg": ALG_HYBRID,
      "kem_b64": B64.encode(sealed.kem_ciphertext),
      "nonce_b64": B64.encode(sealed.nonce),
      "ct_b64": B64.encode(sealed.ciphertext),
    });
    req.headers
        .push((ENCRYPTED_HEADER.to_string(), VERSION_HYBRID.to_string()));
    req.headers
        .push(("content-type".to_string(), "application/json".to_string()));
    req.body_b64 = B64.encode(serde_json::to_vec(&env)?);
    Ok(req)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opener(private_key_pem: &str) -> (crate::test_support::TempDir, RequestOpener) {
        let dir = crate::test_support::TempDir::new("envelope");
        let social = Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap());
        let secret = vec![7u8; 2400];
        let public = crate::pq::AccountKeys::derive(&secret)
            .unwrap()
            .public_b64();
        social
            .init_chat_identity_key(&public, &B64.encode(&secret))
            .unwrap();
        (dir, RequestOpener::new(private_key_pem.to_string(), social))
    }

    fn marked(req: &RelayHttpRequest) -> bool {
        req.headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(ENCRYPTED_HEADER))
    }

    #[test]
    fn a_request_sealed_to_the_hybrid_key_opens_only_as_it_was_sent() {
        let (_dir, opener) = opener("");
        let public = B64
            .decode(
                crate::chat::account_keys(&opener.social)
                    .unwrap()
                    .public_b64(),
            )
            .unwrap();
        let body = br#"{"type":"Create"}"#;
        let request = RelayHttpRequest {
            id: "1".into(),
            method: "POST".into(),
            path: "/inbox".into(),
            query: String::new(),
            headers: vec![("signature".into(), "kept".into())],
            body_b64: B64.encode(body),
        };
        let sealed = encrypt_relay_http_request_body(&public, request.clone()).unwrap();
        assert!(marked(&sealed));
        assert!(
            !String::from_utf8_lossy(&B64.decode(&sealed.body_b64).unwrap()).contains("Create")
        );
        let envelope: serde_json::Value =
            serde_json::from_slice(&B64.decode(&sealed.body_b64).unwrap()).unwrap();
        assert_eq!(envelope["alg"], ALG_HYBRID);
        assert!(envelope.get("ek_b64").is_none(), "no RSA key wrapping");

        let opened = opener.open(sealed.clone());
        assert_eq!(B64.decode(&opened.body_b64).unwrap(), body);
        assert!(!marked(&opened));
        assert!(opened
            .headers
            .contains(&("signature".into(), "kept".into())));

        // The body belongs to its endpoint.
        let mut moved = sealed.clone();
        moved.path = "/_fedi3/chat/inbox".into();
        let refused = opener.open(moved.clone());
        assert_eq!(refused.body_b64, moved.body_b64);
        assert!(marked(&refused));

        // Another account cannot read it.
        let (_other_dir, other) = {
            let dir = crate::test_support::TempDir::new("envelope-other");
            let social = Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap());
            let secret = vec![8u8; 2400];
            let public = crate::pq::AccountKeys::derive(&secret)
                .unwrap()
                .public_b64();
            social
                .init_chat_identity_key(&public, &B64.encode(&secret))
                .unwrap();
            (dir, RequestOpener::new(String::new(), social))
        };
        assert!(marked(&other.open(sealed)));
    }

    #[test]
    fn a_request_left_by_an_older_version_still_opens() {
        let private = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
        let (_dir, opener) = opener(private);
        // Complete v1 envelope produced by the old rsa 0.9.10 implementation.
        let encrypted: RelayHttpRequest = serde_json::from_str(include_str!(
            "../../fedi3_protocol/tests/fixtures/legacy_rsa/encrypted_message.json"
        ))
        .unwrap();
        let decrypted = opener.open(encrypted.clone());
        assert_eq!(decrypted.id, encrypted.id);
        assert_eq!(decrypted.path, encrypted.path);
        assert_eq!(decrypted.method, encrypted.method);
        let body = B64.decode(&decrypted.body_b64).unwrap();
        assert_eq!(
            body,
            br#"{"type":"Create","object":{"type":"Note","content":"messaggio precedente"}}"#
        );
        assert!(!marked(&decrypted));
        let mut invalid = encrypted;
        let mut envelope: serde_json::Value =
            serde_json::from_slice(&B64.decode(&invalid.body_b64).unwrap()).unwrap();
        envelope["ct_b64"] = serde_json::json!(B64.encode(b"tampered ciphertext"));
        invalid.body_b64 = B64.encode(serde_json::to_vec(&envelope).unwrap());
        let rejected = opener.open(invalid.clone());
        assert_eq!(rejected.body_b64, invalid.body_b64);
        assert!(marked(&rejected));
    }
}

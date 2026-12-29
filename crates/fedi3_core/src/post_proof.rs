/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Signature of the author on a public activity that travels by gossip.
//!
//! Gossip passes from device to device: whoever forwards a post could also write
//! one and put the name of somebody else on it. The author therefore signs the
//! activity with the key of the account, the one in its actor document, and a
//! device that receives it checks the signature against that key.
//!
//! The signature is the member `fedi3Proof` of the activity itself, so a client
//! that does not know it still reads the post:
//!
//! ```json
//! { "type": "Create", "actor": "https://relay.example/users/alice", ...,
//!   "fedi3Proof": { "type": "fedi3-rsa-sha256-2026",
//!                   "keyId": "https://relay.example/users/alice#main-key",
//!                   "signature": "<base64>" } }
//! ```
//!
//! An account from 1.0 on also signs with its ML-DSA-65 key, the one in its chat
//! bundle: the proof then has the members `pqAlg` (`ml-dsa-65`) and `pqSignature`,
//! on the same bytes. A receiver that knows that key of the author accepts the post
//! only if both signatures verify, so that forging one takes breaking RSA and ML-DSA.
//!
//! What is signed: the bytes `fedi3-public-post-v1\n` followed by the activity
//! without `fedi3Proof`, written as JSON with the members of every object sorted
//! by name and no white space.

use anyhow::{anyhow, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde_json::Value;

pub const MEMBER: &str = "fedi3Proof";
pub const PROOF_TYPE: &str = "fedi3-rsa-sha256-2026";
const DOMAIN: &[u8] = b"fedi3-public-post-v1\n";
/// An RSA-4096 signature is 684 characters.
const MAX_SIGNATURE_CHARS: usize = 2048;
/// An ML-DSA-65 signature is 4412 characters.
const MAX_PQ_SIGNATURE_CHARS: usize = 4500;

/// The signature found on an activity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    pub key_id: String,
    pub signature: Vec<u8>,
    /// ML-DSA-65 signature, when the author added one.
    pub pq_signature: Option<Vec<u8>>,
}

/// The same bytes whatever order the members arrived in.
fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut members: Vec<(&String, &Value)> = map.iter().collect();
            members.sort_by(|a, b| a.0.cmp(b.0));
            Value::Object(
                members
                    .into_iter()
                    .map(|(name, value)| (name.clone(), canonical(value)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// The bytes the author signs for `activity`. A proof it already carries is left out.
pub fn signing_bytes(activity: &Value) -> Result<Vec<u8>> {
    let mut unsigned = activity
        .as_object()
        .ok_or_else(|| anyhow!("activity is not an object"))?
        .clone();
    unsigned.remove(MEMBER);
    let mut bytes = DOMAIN.to_vec();
    serde_json::to_writer(&mut bytes, &canonical(&Value::Object(unsigned)))?;
    Ok(bytes)
}

/// Adds the signatures of the account to `activity`: RSA with the key `key_id` and
/// ML-DSA-65 with `keys`.
pub fn sign(
    activity: &mut Value,
    private_key_pem: &str,
    keys: &crate::pq::AccountKeys,
    key_id: &str,
) -> Result<()> {
    let bytes = signing_bytes(activity)?;
    let signature = crate::http_sig::sign_bytes_rsa_sha256(private_key_pem, &bytes)?;
    activity[MEMBER] = serde_json::json!({
        "type": PROOF_TYPE,
        "keyId": key_id,
        "signature": B64.encode(signature),
        "pqAlg": fedi3_protocol::pqsig::ALG,
        "pqSignature": B64.encode(keys.sign(&bytes)?),
    });
    Ok(())
}

/// The proof on `activity`, or `None` when it has none that this version reads.
pub fn read(activity: &Value) -> Option<Proof> {
    let proof = activity.get(MEMBER)?;
    if proof.get("type")?.as_str()? != PROOF_TYPE {
        return None;
    }
    let key_id = proof.get("keyId")?.as_str()?.trim();
    let signature = proof.get("signature")?.as_str()?;
    if key_id.is_empty() || signature.len() > MAX_SIGNATURE_CHARS {
        return None;
    }
    let pq_signature = match proof.get("pqSignature").and_then(Value::as_str) {
        Some(signature)
            if proof.get("pqAlg").and_then(Value::as_str) == Some(fedi3_protocol::pqsig::ALG)
                && signature.len() <= MAX_PQ_SIGNATURE_CHARS =>
        {
            Some(B64.decode(signature.as_bytes()).ok()?)
        }
        _ => None,
    };
    Some(Proof {
        key_id: key_id.to_string(),
        signature: B64.decode(signature.as_bytes()).ok()?,
        pq_signature,
    })
}

/// Whether `proof` is the signature of the author on `activity`: of `public_key_pem`
/// and, for an author that publishes `pq_signing_key`, of that key as well.
pub fn verify(
    activity: &Value,
    proof: &Proof,
    public_key_pem: &str,
    pq_signing_key: Option<&[u8]>,
) -> bool {
    signing_bytes(activity).is_ok_and(|bytes| {
        let rsa =
            crate::http_sig::verify_bytes_rsa_sha256(public_key_pem, &bytes, &proof.signature);
        let pq = match pq_signing_key {
            Some(key) => proof.pq_signature.as_deref().is_some_and(|signature| {
                fedi3_protocol::pqsig::verify(key, &bytes, signature).is_ok()
            }),
            None => true,
        };
        rsa.is_ok() && pq
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fedi3_protocol::crypto;

    const KEY_ID: &str = "https://relay.test/users/alice#main-key";

    fn keypair() -> (String, String) {
        let private = crypto::rsa_generate_private_pem().unwrap();
        let public = crypto::rsa_public_pem(&private).unwrap();
        (private, public)
    }

    fn account_keys(seed: u8) -> crate::pq::AccountKeys {
        crate::pq::AccountKeys::derive(&[seed; 2400]).unwrap()
    }

    fn post() -> Value {
        serde_json::json!({
            "id": "https://relay.test/users/alice/activities/1",
            "type": "Create",
            "actor": "https://relay.test/users/alice",
            "to": ["https://www.w3.org/ns/activitystreams#Public"],
            "object": {
                "id": "https://relay.test/users/alice/objects/1",
                "type": "Note",
                "attributedTo": "https://relay.test/users/alice",
                "content": "ciao"
            }
        })
    }

    #[test]
    fn a_signed_post_verifies_however_its_members_are_ordered() {
        let (private, public) = keypair();
        let keys = account_keys(1);
        let pq = keys.signing_public();
        let mut activity = post();
        sign(&mut activity, &private, &keys, KEY_ID).unwrap();
        let proof = read(&activity).unwrap();
        assert_eq!(proof.key_id, KEY_ID);
        assert!(verify(&activity, &proof, &public, Some(&pq)));
        // A receiver that does not know the second key yet checks the first.
        assert!(verify(&activity, &proof, &public, None));

        // Another JSON library sends the members in another order, with spaces.
        let text = format!(
            "{{ \"{MEMBER}\": {}, \"type\": \"Create\", \"object\": {{\"type\":\"Note\", \"content\":\"ciao\", \"attributedTo\":\"https://relay.test/users/alice\", \"id\":\"https://relay.test/users/alice/objects/1\"}}, \"to\": [\"https://www.w3.org/ns/activitystreams#Public\"], \"actor\": \"https://relay.test/users/alice\", \"id\": \"https://relay.test/users/alice/activities/1\" }}",
            activity[MEMBER]
        );
        let reordered: Value = serde_json::from_str(&text).unwrap();
        assert!(verify(
            &reordered,
            &read(&reordered).unwrap(),
            &public,
            Some(&pq)
        ));
    }

    #[test]
    fn a_changed_post_or_another_key_does_not_verify() {
        let (private, public) = keypair();
        let keys = account_keys(1);
        let pq = keys.signing_public();
        let mut activity = post();
        sign(&mut activity, &private, &keys, KEY_ID).unwrap();
        let proof = read(&activity).unwrap();

        let mut edited = activity.clone();
        edited["object"]["content"] = "altro".into();
        assert!(!verify(&edited, &proof, &public, Some(&pq)));

        let mut renamed = activity.clone();
        renamed["actor"] = "https://relay.test/users/bob".into();
        assert!(!verify(&renamed, &proof, &public, Some(&pq)));

        let mut extended = activity.clone();
        extended["cc"] = serde_json::json!(["https://relay.test/users/bob"]);
        assert!(!verify(&extended, &proof, &public, Some(&pq)));

        let (_, other_public) = keypair();
        assert!(!verify(&activity, &proof, &other_public, Some(&pq)));
    }

    #[test]
    fn both_signatures_are_needed_once_the_author_has_a_post_quantum_key() {
        let (private, public) = keypair();
        let keys = account_keys(1);
        let pq = keys.signing_public();
        let mut activity = post();
        sign(&mut activity, &private, &keys, KEY_ID).unwrap();
        let proof = read(&activity).unwrap();

        // The RSA signature alone: what somebody who broke RSA could produce.
        let mut stripped = activity.clone();
        let members = stripped[MEMBER].as_object_mut().unwrap();
        members.remove("pqSignature");
        members.remove("pqAlg");
        let rsa_only = read(&stripped).unwrap();
        assert_eq!(rsa_only.pq_signature, None);
        assert!(!verify(&stripped, &rsa_only, &public, Some(&pq)));

        // The ML-DSA signature of another account, or a damaged one.
        let other = account_keys(2);
        let mut swapped = proof.clone();
        swapped.pq_signature = Some(other.sign(&signing_bytes(&activity).unwrap()).unwrap());
        assert!(!verify(&activity, &swapped, &public, Some(&pq)));
        let mut damaged = proof.clone();
        damaged.pq_signature.as_mut().unwrap()[10] ^= 1;
        assert!(!verify(&activity, &damaged, &public, Some(&pq)));

        // A valid ML-DSA signature does not make up for a wrong RSA one.
        let mut wrong_rsa = proof.clone();
        wrong_rsa.signature[10] ^= 1;
        assert!(!verify(&activity, &wrong_rsa, &public, Some(&pq)));
    }

    #[test]
    fn a_proof_of_another_kind_is_not_read() {
        let mut activity = post();
        assert_eq!(read(&activity), None);
        activity[MEMBER] =
            serde_json::json!({"type": "other", "keyId": KEY_ID, "signature": "AAAA"});
        assert_eq!(read(&activity), None);
        activity[MEMBER] =
            serde_json::json!({"type": PROOF_TYPE, "keyId": KEY_ID, "signature": "not base64!"});
        assert_eq!(read(&activity), None);
        activity[MEMBER] = serde_json::json!({
            "type": PROOF_TYPE, "keyId": KEY_ID, "signature": "A".repeat(MAX_SIGNATURE_CHARS + 4)
        });
        assert_eq!(read(&activity), None);
    }
}

//! Durable, opaque account replication records. Signatures bind metadata and ciphertext.
use serde::{Deserialize, Serialize};
/// One signed, encrypted revision shared by devices holding the same identity.
/// The relay can merge metadata but cannot decrypt the account record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountEnvelope {
    /// Ciphertext format. Omitted for the first one, whose signed bytes had no version.
    /// Must stay the first field: the relay compares the beginning of stored envelopes.
    #[serde(
        default = "AccountEnvelope::legacy_version",
        skip_serializing_if = "AccountEnvelope::is_legacy_version"
    )]
    pub v: u32,
    /// Complete canonical actor URL; usernames alone do not identify accounts.
    pub actor: String,
    /// Allowlisted record family, negotiated for older clients at page retrieval.
    pub kind: String,
    /// Stable opaque key for a row or independently merged profile field.
    pub key: String,
    /// Logical revision clock. Equal clocks are ordered by device identifier.
    pub clock: i64,
    /// An irreversible owned-post deletion takes priority over a later edit.
    #[serde(default)]
    pub terminal: bool,
    pub device: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub signature_b64: Option<String>,
}
impl AccountEnvelope {
    /// AES-256-GCM under a key derived from the RSA private key.
    pub const LEGACY: u32 = 1;
    /// Compressed, then AES-256-GCM under a key derived from the shared chat secret.
    pub const HYBRID: u32 = 2;

    fn legacy_version() -> u32 {
        Self::LEGACY
    }

    fn is_legacy_version(v: &u32) -> bool {
        *v == Self::LEGACY
    }

    /// Families every client and relay knows.
    pub const BASE_KINDS: &'static [&'static str] = &[
        "personal_notifications",
        "profile",
        "followers",
        "following",
        "inbox_follows",
        "follow_requests",
        "reactions",
        "note_replies",
        "objects",
        "outbox_items",
        "object_meta",
        "object_tags",
        "object_attachments",
    ];
    /// Families that clients without the hybrid format reject.
    pub const NEGOTIATED_KINDS: &'static [&'static str] =
        &["blocked_actors", "muted_actors", "blocked_domains"];

    /// Families that clients without the hybrid format reject.
    pub fn negotiated_kind(&self) -> bool {
        Self::NEGOTIATED_KINDS.contains(&self.kind.as_str())
    }

    /// A family added after the two lists above. A relay stores it without knowing it
    /// and hands it only to a client that asks for such families; a client skips the
    /// ones it does not know. Older clients and relays reject a whole page or batch
    /// that holds one, so they must never be sent one.
    pub fn extended_kind(&self) -> bool {
        let kind = self.kind.as_str();
        !Self::BASE_KINDS.contains(&kind)
            && !Self::NEGOTIATED_KINDS.contains(&kind)
            && (1..=64).contains(&kind.len())
            && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
    }

    /// Serialize the exact wire fields with a null signature before RSA signing.
    /// Field order and the null field are part of the existing signing contract.
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut value = self.clone();
        value.signature_b64 = None;
        serde_json::to_vec(&value)
    }
    /// Reject malformed record families. A well-formed one may still be unknown to
    /// this build: see [`Self::extended_kind`].
    pub fn valid_kind(&self) -> bool {
        Self::BASE_KINDS.contains(&self.kind.as_str())
            || self.negotiated_kind()
            || self.extended_kind()
    }
}
/// Relay-local sequence numbers are separate from each record's logical clock.
/// Clients persist progress only after verifying and applying received records.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountPage {
    pub items: Vec<(i64, AccountEnvelope)>,
    pub cursor: i64,
}
/// Fresh challenge response proving ownership of the relay's pinned RSA key.
/// A relay bearer token alone must not authorize replacing an existing identity.
#[derive(Clone, Serialize, Deserialize)]
pub struct TunnelProof {
    pub actor: String,
    pub user: String,
    pub nonce: String,
    pub timestamp: i64,
    pub public_key_pem: String,
    pub signature_b64: Option<String>,
}
impl TunnelProof {
    /// Use the same null-signature serialization contract as account envelopes.
    pub fn signing_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut p = self.clone();
        p.signature_b64 = None;
        serde_json::to_vec(&p)
    }
}

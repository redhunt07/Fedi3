//! Signed chat transport envelope shared by core and relay.
use serde::{Deserialize, Serialize};

/// Envelope `v: 1`: Kyber768 (round 3), kept for clients that predate the hybrid KEM.
pub const KEM_LEGACY: &str = "kyber768";
pub const KEM_LEGACY_CIPHERTEXT_LEN: usize = 1088;
/// Envelope `v: 2`: X-Wing, which combines X25519 with ML-KEM-768 (FIPS 203).
pub const KEM_HYBRID: &str = "x-wing-768";
pub const KEM_HYBRID_CIPHERTEXT_LEN: usize = 1120;

/// Answer of a relay to a presence envelope, when the recipient is not connected
/// but its app is open in the background.
pub const RECIPIENT_PRESENCE_HEADER: &str = "x-fedi3-recipient-presence";
pub const RECIPIENT_AWAY: &str = "away";
pub const RECIPIENT_BUSY: &str = "busy";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEnvelope {
    pub v: u32,
    pub thread_id: String,
    pub message_id: String,
    pub sender_actor: String,
    pub sender_device: String,
    pub sender_peer_id: String,
    pub created_at_ms: i64,
    pub kem_alg: String,
    pub kem_ciphertext_b64: String,
    pub kem_key_id: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub signature_b64: Option<String>,
    /// ML-DSA-65 signature of the sender on the same bytes as `signature_b64`. Both
    /// have to verify when the sender publishes a post-quantum signing key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pq_signature_b64: Option<String>,
}

impl ChatEnvelope {
    /// What the sender signs: the envelope without its signatures.
    pub fn signing_bytes(&self) -> serde_json::Result<Vec<u8>> {
        let mut unsigned = self.clone();
        unsigned.signature_b64 = None;
        unsigned.pq_signature_b64 = None;
        serde_json::to_vec(&unsigned)
    }

    /// Decoded length of the KEM ciphertext, or `None` for an unknown format.
    pub fn kem_ciphertext_len(&self) -> Option<usize> {
        match (self.v, self.kem_alg.as_str()) {
            (1, KEM_LEGACY) => Some(KEM_LEGACY_CIPHERTEXT_LEN),
            (2, KEM_HYBRID) => Some(KEM_HYBRID_CIPHERTEXT_LEN),
            _ => None,
        }
    }
}

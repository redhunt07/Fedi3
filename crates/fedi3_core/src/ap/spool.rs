/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Encrypted requests kept by the relay while offline.
use super::*;

#[derive(serde::Deserialize)]
pub(super) struct SpoolEnvelope {
    pub(super) method: String,
    pub(super) path: String,
    #[serde(default)]
    pub(super) query: String,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body_b64: String,
    pub(super) key_b64: String,
    pub(super) nonce_b64: String,
    /// How `key_b64` wraps the key of the body. Relays before 1.0 name nothing and
    /// use RSA-OAEP.
    #[serde(default)]
    pub(super) alg: Option<String>,
    #[serde(default)]
    pub(super) spooled_at_ms: Option<i64>,
}

const SPOOL_ALG_HYBRID: &str = "aes256gcm+x-wing-768";
const SPOOL_ALG_RSA: &str = "aes256gcm+rsa-oaep-sha256";
const SPOOL_PURPOSE: &[u8] = b"fedi3-spool/v2";

fn open_rsa(
    private_pem: &str,
    key: &[u8],
    nonce: &[u8],
    ciphertext: &[u8],
) -> anyhow::Result<Vec<u8>> {
    let aes_key = fedi3_protocol::crypto::rsa_oaep_decrypt(private_pem, key)?;
    anyhow::ensure!(nonce.len() == 12, "bad nonce length");
    aes_gcm::aead::Aead::decrypt(
        &Aes256Gcm::new_from_slice(&aes_key)?,
        &Nonce::try_from(nonce)?,
        ciphertext,
    )
    .map_err(|_| anyhow::anyhow!("AES decrypt failed"))
}

pub(super) async fn spool_envelope_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    // Top level: no wait is inherited yet. Whether the relay's receipt-time attestation is
    // trusted is decided here, from the authenticated-tunnel marker, then carried unchanged
    // into any nested envelope so the innermost inbox still honours it.
    spool_envelope_at_depth(state, req, 0, None).await
}

pub(super) fn spool_envelope_at_depth<'a>(
    state: &'a ApState,
    req: Request<Body>,
    depth: u8,
    inherited_wait: Option<u64>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Response<Body>> + Send + 'a>> {
    Box::pin(async move {
        if depth >= 4 {
            return simple(StatusCode::BAD_REQUEST, "spool envelope nesting limit");
        }
        let (parts, body) = req.into_parts();
        let bytes = match axum::body::to_bytes(body, 4 * 1024 * 1024).await {
            Ok(b) => b,
            Err(_) => return simple(StatusCode::PAYLOAD_TOO_LARGE, "envelope too large"),
        };
        let env: SpoolEnvelope = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => return simple(StatusCode::BAD_REQUEST, &format!("bad envelope: {e}")),
        };
        let key = B64.decode(env.key_b64.as_bytes()).unwrap_or_default();
        let nonce = B64.decode(env.nonce_b64.as_bytes()).unwrap_or_default();
        let ciphertext = B64.decode(env.body_b64.as_bytes()).unwrap_or_default();
        let opened = match env.alg.as_deref() {
            Some(SPOOL_ALG_HYBRID) => crate::chat::account_keys(&state.social)
                .and_then(|keys| keys.open(SPOOL_PURPOSE, &[], &key, &nonce, &ciphertext)),
            // What a relay stored before the account published its hybrid key.
            None | Some(SPOOL_ALG_RSA) => {
                open_rsa(&state.private_key_pem, &key, &nonce, &ciphertext)
            }
            Some(_) => return simple(StatusCode::UNPROCESSABLE_ENTITY, "unknown envelope"),
        };
        let plaintext = match opened {
            Ok(plaintext) => plaintext,
            Err(e) => {
                // Preserve a failed delivery; an unreadable envelope is never an acknowledgment.
                warn!("spool envelope decrypt failed: {e}");
                return simple(StatusCode::UNPROCESSABLE_ENTITY, "undecryptable");
            }
        };

        let method = match env.method.parse::<Method>() {
            Ok(Method::POST) => Method::POST,
            _ => return simple(StatusCode::BAD_REQUEST, "invalid spool method"),
        };
        // Dispatch to the original public inbox only. No internal authorization is granted.
        let destination = env.path.as_str();
        if destination != "/inbox"
            && destination != format!("/users/{}/inbox", state.cfg.username)
            && destination != "/_fedi3/chat/inbox"
            && destination != "/_fedi3/spool/envelope"
        {
            return simple(StatusCode::FORBIDDEN, "unsupported spool destination");
        }
        let uri = if env.query.is_empty() {
            env.path.clone()
        } else {
            format!("{}?{}", env.path, env.query)
        };
        let mut builder = Request::builder().method(method).uri(uri);
        for (k, v) in &env.headers {
            if let (Ok(name), Ok(value)) = (
                http::header::HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                builder = builder.header(name, value);
            }
        }
        // Honour the relay's receipt-time attestation, but never let a remote sender forge it.
        // The relay stamps `spooled_at_ms` on the envelope it flushes over the authenticated
        // tunnel, and a request carries `AuthenticatedRelayForward` only when it arrived that
        // way. A nested envelope is opened with the wait inherited from the outer (relay)
        // envelope and its own `spooled_at_ms` is ignored, so only the outermost, tunnel-vouched
        // value can widen the Date tolerance. Without this the attestation was lost at each
        // layer, and the innermost inbox refused a correctly-signed but days-old activity as
        // "date invalid". The value is clamped (see `trusted_spool_wait`), and the inbox also
        // de-duplicates by activity id, so a stale signature can never be replayed indefinitely.
        let authed = parts
            .extensions
            .get::<AuthenticatedRelayForward>()
            .is_some();
        let waited = trusted_spool_wait(inherited_wait, authed, env.spooled_at_ms, now_ms());
        builder = builder.extension(WaitedSecs(waited));
        let request = match builder.body(Body::from(plaintext)) {
            Ok(r) => r,
            Err(e) => {
                return simple(
                    StatusCode::BAD_REQUEST,
                    &format!("bad envelope request: {e}"),
                )
            }
        };
        match destination {
            "/_fedi3/chat/inbox" => chat_inbox_post(state, request).await,
            "/_fedi3/spool/envelope" => {
                // Carry the relay-vouched wait inward unchanged; the nested envelope's own
                // `spooled_at_ms` must not be trusted.
                spool_envelope_at_depth(state, request, depth + 1, Some(waited)).await
            }
            _ => inbox(state, request).await,
        }
    })
}

/// How many seconds the receiving core may treat a spooled request as "fresh", used to widen
/// the accepted HTTP-signature Date skew.
///
/// Only the relay can vouch for this: it stamps `spooled_at_ms` on the envelope it flushes over
/// the authenticated tunnel, and that envelope reaches the core marked `AuthenticatedRelayForward`
/// (`authed`). A request that did not arrive that way gets no widening at all, so a remote sender
/// cannot replay an old activity by wrapping it in an envelope that claims a long wait. A nested
/// envelope `inherit`s the outer, relay-vouched wait and its own `spooled_at_ms` is ignored. The
/// result is clamped to `MAX_SPOOL_SKEW_SECS` so a stale-but-valid signature is never accepted
/// forever — replay stays bounded even after a reinstall drops the inbox de-duplication state.
fn trusted_spool_wait(
    inherited: Option<u64>,
    authed: bool,
    spooled_at_ms: Option<i64>,
    now_ms: i64,
) -> u64 {
    let raw = match inherited {
        Some(w) => w,
        None if authed => spooled_at_ms
            .map(|ts| (now_ms - ts).max(0) as u64 / 1000)
            .unwrap_or(0),
        None => 0,
    };
    raw.min(MAX_SPOOL_SKEW_SECS)
}

#[cfg(test)]
mod trusted_wait_tests {
    use super::*;

    const DAY_MS: i64 = 24 * 3600 * 1000;
    const DAY_SECS: u64 = 24 * 3600;

    #[test]
    fn untrusted_envelope_gets_no_widening() {
        // A request that did not arrive through the authenticated relay tunnel cannot widen the
        // Date tolerance, however old a wait its envelope claims. This is what stops a remote
        // sender from replaying an old activity by forging `spooled_at_ms`.
        let now = 100 * DAY_MS;
        assert_eq!(
            trusted_spool_wait(None, false, Some(now - 5 * DAY_MS), now),
            0
        );
        assert_eq!(trusted_spool_wait(None, false, None, now), 0);
    }

    #[test]
    fn tunnel_vouched_wait_is_the_age_since_the_relay_received_it() {
        let now = 100 * DAY_MS;
        assert_eq!(
            trusted_spool_wait(None, true, Some(now - 5 * DAY_MS), now),
            5 * DAY_SECS
        );
        // No attestation stamped on the envelope: nothing to widen by.
        assert_eq!(trusted_spool_wait(None, true, None, now), 0);
    }

    #[test]
    fn nested_envelope_inherits_the_outer_wait_and_ignores_its_own() {
        // The inner envelope claims a 90-day wait and is not itself tunnel-marked, yet only the
        // inherited (outer, relay-vouched) wait counts. This is the bug that stranded the queue:
        // before, each layer recomputed the wait from its own envelope, so the relay's
        // attestation was lost before the innermost inbox checked the Date.
        let now = 100 * DAY_MS;
        assert_eq!(
            trusted_spool_wait(Some(3 * DAY_SECS), false, Some(now - 90 * DAY_MS), now),
            3 * DAY_SECS
        );
    }

    #[test]
    fn wait_is_clamped_so_replay_stays_bounded() {
        let now = 1_000 * DAY_MS;
        assert_eq!(
            trusted_spool_wait(None, true, Some(now - 365 * DAY_MS), now),
            MAX_SPOOL_SKEW_SECS
        );
        // An inherited value is clamped too, so nesting can never accumulate past the cap.
        assert_eq!(
            trusted_spool_wait(Some(u64::MAX), false, None, now),
            MAX_SPOOL_SKEW_SECS
        );
    }
}

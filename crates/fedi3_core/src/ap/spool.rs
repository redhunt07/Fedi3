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
    #[serde(default)]
    pub(super) spooled_at_ms: Option<i64>,
}

pub(super) async fn spool_envelope_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    spool_envelope_at_depth(state, req, 0).await
}

pub(super) fn spool_envelope_at_depth<'a>(
    state: &'a ApState,
    req: Request<Body>,
    depth: u8,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Response<Body>> + Send + 'a>> {
    Box::pin(async move {
        if depth >= 4 {
            return simple(StatusCode::BAD_REQUEST, "spool envelope nesting limit");
        }
        let (_parts, body) = req.into_parts();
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
        let _private_key = match fedi3_protocol::crypto::rsa_private_key(&state.private_key_pem) {
            Ok(k) => k,
            Err(e) => {
                return simple(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("private key: {e}"),
                )
            }
        };
        let aes_key = match fedi3_protocol::crypto::rsa_oaep_decrypt(&state.private_key_pem, &key) {
            Ok(k) => k,
            Err(e) => {
                // Preserve a failed delivery; an unreadable envelope is never an acknowledgment.
                warn!("spool envelope key decrypt failed: {e}");
                return simple(StatusCode::UNPROCESSABLE_ENTITY, "undecryptable");
            }
        };
        let cipher = match Aes256Gcm::new_from_slice(&aes_key) {
            Ok(c) => c,
            Err(_) => return simple(StatusCode::INTERNAL_SERVER_ERROR, "bad AES key length"),
        };
        if nonce.len() != 12 {
            return simple(StatusCode::BAD_REQUEST, "bad nonce length");
        }
        let plaintext = match aes_gcm::aead::Aead::decrypt(
            &cipher,
            Nonce::from_slice(&nonce),
            ciphertext.as_ref(),
        ) {
            Ok(p) => p,
            Err(e) => {
                warn!("spool envelope AES decrypt failed: {e}");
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
            if k.eq_ignore_ascii_case(SPOOL_SKEW_HEADER) {
                continue;
            }
            if let (Ok(name), Ok(value)) = (
                http::header::HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                builder = builder.header(name, value);
            }
        }
        let age_secs = env
            .spooled_at_ms
            .map(|ts| (now_ms() - ts).max(0) as u64 / 1000)
            .unwrap_or(0)
            .min(MAX_SPOOL_SKEW_SECS);
        builder = builder.header(SPOOL_SKEW_HEADER, age_secs.to_string());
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
            "/_fedi3/spool/envelope" => spool_envelope_at_depth(state, request, depth + 1).await,
            _ => inbox(state, request).await,
        }
    })
}

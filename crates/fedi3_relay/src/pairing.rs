/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Device pairing, sealed identities and the chat queue.
use super::*;

/// Chat envelopes are kept for ninety days so a client that was offline for a
/// long time can still catch up.
pub(super) const CHAT_SPOOL_RETENTION_MS: i64 = 90 * 24 * 60 * 60 * 1000;

/// Hard cap per account: the oldest envelopes are trimmed first.
pub(super) const CHAT_SPOOL_MAX_PER_USER: i64 = 20_000;

/// Thread id prefix of the envelopes that carry the online status of a contact.
pub(super) const PRESENCE_THREAD_PREFIX: &str = "presence:";

/// After the first successful read a pairing package stays for one minute.
pub(super) const PAIR_SESSION_AFTER_READ_MS: i64 = 60_000;

/// A QR pairing package is valid for ten minutes.
pub(super) const PAIR_SESSION_TTL_MS: i64 = 10 * 60 * 1000;

/// Time between computing the expiry of a package and storing it.
pub(super) const PAIR_SESSION_CLOCK_SLACK_MS: i64 = 5_000;

/// Identity and single chat envelopes stay small; they only carry keys or one
/// encrypted payload.
pub(super) const SEALED_ENVELOPE_MAX_BYTES: usize = 256 * 1024;

/// A QR pairing envelope also carries the chat snapshot, so it can be large.
/// The global request body limit still applies.
pub(super) const PAIR_ENVELOPE_MAX_BYTES: usize = 16 * 1024 * 1024;

pub(super) async fn validate_chat_spool_envelope(state: &AppState, body: &Bytes) -> Result<String> {
    use fedi3_protocol::chat::ChatEnvelope;
    anyhow::ensure!(
        !body.is_empty() && body.len() <= SEALED_ENVELOPE_MAX_BYTES,
        "invalid envelope size"
    );
    let mut env: ChatEnvelope = serde_json::from_slice(body)?;
    anyhow::ensure!(
        !env.thread_id.is_empty()
            && env.thread_id.len() <= 256
            && !env.message_id.is_empty()
            && env.message_id.len() <= 256
            && env.sender_actor.len() <= 2048,
        "invalid chat envelope"
    );
    anyhow::ensure!(
        env.created_at_ms >= now_ms().saturating_sub(CHAT_SPOOL_RETENTION_MS)
            && env.created_at_ms <= now_ms().saturating_add(300_000),
        "expired chat envelope"
    );
    anyhow::ensure!(
        env.kem_ciphertext_len() == Some(B64.decode(&env.kem_ciphertext_b64)?.len())
            && B64.decode(&env.nonce_b64)?.len() == 12
            && B64.decode(&env.ciphertext_b64)?.len() >= 16,
        "invalid ciphertext"
    );
    let signature = B64.decode(
        env.signature_b64
            .take()
            .ok_or_else(|| anyhow::anyhow!("missing signature"))?,
    )?;
    let url = reqwest::Url::parse(&env.sender_actor)?;
    let user = url
        .path_segments()
        .and_then(|mut p| p.next_back())
        .unwrap_or("");
    let cached = state.db.get_actor_cache(user).await?;
    let signed_text = String::from_utf8(env.signing_bytes()?)?;
    let signed = |doc: &str| {
        let actor: serde_json::Value = serde_json::from_str(doc)?;
        anyhow::ensure!(
            actor["id"] == env.sender_actor && actor["publicKey"]["owner"] == env.sender_actor,
            "actor binding mismatch"
        );
        let pem = user_public_key_pem(doc).ok_or_else(|| anyhow::anyhow!("missing actor key"))?;
        Ok(verify_signature_rsa_sha256(&pem, &signed_text, &signature))
    };
    let own = cached.filter(|raw| {
        serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .is_some_and(|v| v["id"] == env.sender_actor)
    });
    let valid = match own {
        Some(raw) => signed(&raw)?,
        None => signer_document(state, &env.sender_actor, signed)
            .await?
            .is_some(),
    };
    anyhow::ensure!(valid, "invalid signature");
    Ok(String::from_utf8(body.to_vec())?)
}

/// Online status travels as a chat envelope, but it means nothing later: a client
/// only applies it when it arrives live. Stored, it woke a sleeping phone every
/// minute and filled the space reserved for messages.
pub(super) fn is_presence_envelope(envelope: &str) -> bool {
    serde_json::from_str::<fedi3_protocol::chat::ChatEnvelope>(envelope)
        .is_ok_and(|env| env.thread_id.starts_with(PRESENCE_THREAD_PREFIX))
}

/// Whether the envelope is a copy for the other devices of the same account.
async fn sent_by(state: &AppState, user: &str, envelope: &str) -> bool {
    let Ok(env) = serde_json::from_str::<fedi3_protocol::chat::ChatEnvelope>(envelope) else {
        return false;
    };
    let actor = state.db.get_actor_cache(user).await.ok().flatten();
    actor
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .is_some_and(|actor| actor["id"] == env.sender_actor)
}

pub(super) async fn spool_chat_envelope(
    state: AppState,
    user: String,
    method: Method,
    path: String,
    query: String,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state.db.is_user_enabled(&user).await.unwrap_or(false) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let envelope = match tokio::time::timeout(
        Duration::from_secs(8),
        validate_chat_spool_envelope(&state, &body),
    )
    .await
    {
        Ok(Ok(envelope)) => envelope,
        _ => return (StatusCode::BAD_REQUEST, "invalid signed chat envelope").into_response(),
    };
    if is_presence_envelope(&envelope) {
        // A phone in the background is not connected and cannot answer: the relay
        // says for it that the app is still open.
        let background = if state.tunnels.read().await.contains_key(&user) {
            None
        } else {
            state.account_events.background_status(&user)
        };
        // Accepted also when nobody is connected, or the sender would fall back
        // to the P2P mailboxes.
        let _ = receipts::forward(
            state, user, method, &path, query, headers, body, false, None,
        )
        .await;
        let mut response = (StatusCode::ACCEPTED, "accepted").into_response();
        if let Some(status) = background {
            response.headers_mut().insert(
                fedi3_protocol::chat::RECIPIENT_PRESENCE_HEADER,
                HeaderValue::from_static(status),
            );
        }
        return response;
    }
    if let Err(e) = state
        .db
        .insert_chat_spool_bounded(
            &user,
            &envelope,
            CHAT_SPOOL_MAX_PER_USER,
            state.cfg.spool_max_bytes_per_user as i64,
        )
        .await
    {
        warn!(user=%user,error=%e,"chat spool rejected envelope");
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "chat spool unavailable or full",
        )
            .into_response();
    }
    state.account_events.wake(&user);
    // The other devices of the sender read their copy the next time they are open.
    if !sent_by(&state, &user, &envelope).await {
        push::notify_user(&state, &user);
    }
    // Live delivery is best effort. The chat spool already owns durability, so a
    // tunnel that is down must neither turn into a sender retry nor leave a second
    // copy in the request spool.
    let _ = receipts::forward(
        state, user, method, &path, query, headers, body, false, None,
    )
    .await;
    (StatusCode::ACCEPTED, "accepted").into_response()
}

pub(super) fn sealed_envelope(body: &Bytes, max_bytes: usize) -> Option<String> {
    if body.is_empty() || body.len() > max_bytes {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    if !value.is_object() {
        return None;
    }
    Some(String::from_utf8_lossy(body).into_owned())
}

pub(super) fn envelope_version(envelope: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(envelope)
        .ok()?
        .get("v")?
        .as_u64()
}

pub(super) fn decode_query_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(value.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                {
                    Some(decoded) => {
                        out.push(decoded);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn query_value(raw: Option<&str>, name: &str) -> Option<String> {
    let raw = raw?;
    for pair in raw.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key == name {
            return Some(decode_query_value(value));
        }
    }
    None
}

pub(super) fn is_valid_pair_code(code: &str) -> bool {
    (16..=64).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(super) async fn user_identity_get(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "identity", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return db_unavailable(&e),
    }
    match state.db.get_user_identity(&user).await {
        Ok(Some(envelope)) => match serde_json::from_str::<serde_json::Value>(&envelope) {
            Ok(value) if matches!(value["v"].as_u64(), Some(2 | 3)) => {
                ([(header::CACHE_CONTROL, "no-store")], axum::Json(value)).into_response()
            }
            Ok(_) => (
                StatusCode::GONE,
                "legacy identity transfer disabled; use an updated existing client",
            )
                .into_response(),
            Err(_) => (
                StatusCode::OK,
                [("Content-Type", "application/json; charset=utf-8")],
                envelope,
            )
                .into_response(),
        },
        Ok(None) => (StatusCode::NOT_FOUND, "no identity").into_response(),
        Err(e) => db_unavailable(&e),
    }
}

pub(super) async fn user_identity_put(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "identity", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return db_unavailable(&e),
    }
    let Some(envelope) = sealed_envelope(&body, SEALED_ENVELOPE_MAX_BYTES) else {
        return (StatusCode::BAD_REQUEST, "invalid identity envelope").into_response();
    };

    let version = envelope_version(&envelope);
    if !matches!(version, Some(2 | 3)) {
        return (
            StatusCode::BAD_REQUEST,
            "upgrade client: independent identity secret required",
        )
            .into_response();
    }
    // Version 3 no longer depends on the RSA key. An older linked client that cannot
    // read it must not put the weaker package back.
    let stored = match state.db.get_user_identity(&user).await {
        Ok(stored) => stored.as_deref().and_then(envelope_version),
        Err(e) => return db_unavailable(&e),
    };
    if stored > version {
        return (
            StatusCode::CONFLICT,
            "a stronger identity package is stored",
        )
            .into_response();
    }
    match state.db.upsert_user_identity(&user, &envelope).await {
        Ok(()) => (StatusCode::NO_CONTENT, "").into_response(),
        Err(e) => db_unavailable(&e),
    }
}

pub(super) async fn pair_session_put(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(code): Path<String>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_valid_pair_code(&code) {
        return (StatusCode::BAD_REQUEST, "invalid code").into_response();
    }
    let Some(user) = query_value(raw_query.as_deref(), "user") else {
        return (StatusCode::BAD_REQUEST, "missing user").into_response();
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "pair", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return db_unavailable(&e),
    }
    let Some(envelope) = sealed_envelope(&body, PAIR_ENVELOPE_MAX_BYTES) else {
        return (StatusCode::BAD_REQUEST, "invalid pairing envelope").into_response();
    };

    if serde_json::from_str::<serde_json::Value>(&envelope)
        .ok()
        .and_then(|v| v["v"].as_u64())
        != Some(2)
    {
        return (
            StatusCode::BAD_REQUEST,
            "upgrade client: independent identity secret required",
        )
            .into_response();
    }
    let expires_at_ms = now_ms().saturating_add(PAIR_SESSION_TTL_MS);
    match state
        .db
        .put_pair_session(&code, &user, &envelope, expires_at_ms)
        .await
    {
        Ok(()) => {
            let _ = state.db.prune_pair_sessions(now_ms()).await;
            (StatusCode::NO_CONTENT, "").into_response()
        }
        Err(e) => db_unavailable(&e),
    }
}

pub(super) async fn pair_session_get(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_pair_code(&code) {
        return (StatusCode::BAD_REQUEST, "invalid code").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "pair", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    match state.db.get_pair_session(&code, now_ms()).await {
        Ok(Some(envelope)) => {
            // The sealed package carries the account's private identity. Once a
            // device has fetched it, keep it only for a short retry window
            // instead of the full ten minutes.
            if let Err(e) = state
                .db
                .shorten_pair_session(&code, now_ms() + PAIR_SESSION_AFTER_READ_MS)
                .await
            {
                warn!("pair session shorten failed: {e}");
            }
            pair_envelope_response(envelope)
        }
        Ok(None) => (StatusCode::NOT_FOUND, "no pairing session").into_response(),
        Err(e) => db_unavailable(&e),
    }
}

/// Tells the device that shows the QR whether another one has scanned it.
/// Reading the status leaves the package as it is.
pub(super) async fn pair_session_status(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_pair_code(&code) {
        return (StatusCode::BAD_REQUEST, "invalid code").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "pair", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let now = now_ms();
    match state
        .db
        .run(move |db| db.pair_session_lifetime(&code, now))
        .await
    {
        // A read shortens the lifetime of the package.
        Ok(Some(lifetime_ms)) => axum::Json(serde_json::json!({
            "scanned": lifetime_ms < PAIR_SESSION_TTL_MS - PAIR_SESSION_CLOCK_SLACK_MS,
        }))
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "no pairing session").into_response(),
        Err(e) => db_unavailable(&e),
    }
}

pub(super) fn pair_envelope_response(envelope: String) -> Response {
    match serde_json::from_str::<serde_json::Value>(&envelope) {
        Ok(value) if value["v"] == 2 => {
            ([(header::CACHE_CONTROL, "no-store")], axum::Json(value)).into_response()
        }
        Ok(_) => (
            StatusCode::GONE,
            "legacy identity transfer disabled; use an updated existing client",
        )
            .into_response(),
        Err(_) => (
            StatusCode::OK,
            [("Content-Type", "application/json; charset=utf-8")],
            envelope,
        )
            .into_response(),
    }
}

pub(super) async fn chat_spool_get(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Some(user) = query_value(raw_query.as_deref(), "user") else {
        return (StatusCode::BAD_REQUEST, "missing user").into_response();
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "chat_spool", 300)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return db_unavailable(&e),
    }
    spool_pull::legacy_request(&state, &user).await;
    let after = query_value(raw_query.as_deref(), "after")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);
    let limit = query_value(raw_query.as_deref(), "limit")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(100)
        .clamp(1, 500);
    let device = device_sync::PollingDevice::from_query(raw_query.as_deref());
    state.account_events.note_client(&user, &device);
    let (rows, account_cursor) =
        match device_sync::wait_for_news(&state, &user, after, limit, &device).await {
            Ok(news) => news,
            Err(e) => return db_unavailable(&e),
        };
    let hybrid_ready = state.account_events.hybrid_ready(&user);
    let mut items = Vec::with_capacity(rows.len());
    let mut latest_id = after;
    for (id, envelope) in rows {
        latest_id = latest_id.max(id);
        match serde_json::from_str::<serde_json::Value>(&envelope) {
            Ok(value) => items.push(serde_json::json!({"id": id, "envelope": value})),
            Err(_) => continue,
        }
    }
    let notifications_cursor = match state.db.run(move |db| db.notification_cursor(&user)).await {
        Ok(cursor) => cursor,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    axum::Json(serde_json::json!({
        "items": items,
        "latest_id": latest_id,
        "notifications_cursor": notifications_cursor,
        "account_cursor": account_cursor,
        "pq": {"ready": hybrid_ready},
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::decode_query_value;

    #[test]
    fn query_values_keep_accents_and_survive_broken_escapes() {
        assert_eq!(decode_query_value("caff%C3%A8+nero"), "caffè nero");
        assert_eq!(decode_query_value("caffè"), "caffè");
        assert_eq!(decode_query_value("100%"), "100%");
        assert_eq!(decode_query_value("%zz%4"), "%zz%4");
        assert_eq!(decode_query_value("%FF"), "\u{fffd}");
    }
}

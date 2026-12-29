/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Notices about users who moved to another relay.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RelayMoveNotice {
    pub(super) username: String,
    pub(super) moved_to_actor: String,
    #[serde(default)]
    pub(super) old_actor: Option<String>,
    pub(super) ts_ms: i64,
    pub(super) nonce: String,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelayMoveReq {
    pub(super) username: String,
    pub(super) moved_to_actor: String,
}

pub(super) async fn relay_move_post(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<RelayMoveReq>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "move",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let user = req.username.trim().to_string();
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let moved_to = req.moved_to_actor.trim().to_string();
    if !(moved_to.starts_with("http://") || moved_to.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid moved_to_actor").into_response();
    }

    let bearer = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else if let Some(tok) = bearer.as_deref() {
        db.verify_token(&user, tok).await.unwrap_or(false)
    } else {
        false
    };

    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }

    // A move to the same actor would make every collection fetch redirect to
    // itself forever; treat it as clearing the move.
    let self_actor = format!("{}/users/{}", relay_self_base(&state.cfg), user);
    if moved_to.trim_end_matches('/') == self_actor.trim_end_matches('/') {
        if let Err(e) = db.clear_user_move(&user).await {
            return db_unavailable(&e);
        }
        return (StatusCode::OK, "ok").into_response();
    }

    if let Err(e) = db.set_user_move(&user, &moved_to).await {
        return db_unavailable(&e);
    }
    (StatusCode::OK, "ok").into_response()
}

pub(super) async fn relay_move_delete(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "move",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }

    let bearer = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else if let Some(tok) = bearer.as_deref() {
        db.verify_token(&user, tok).await.unwrap_or(false)
    } else {
        false
    };
    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }
    let _ = db.clear_user_move(&user).await;
    (StatusCode::OK, "ok").into_response()
}

pub(super) async fn relay_move_notice_post(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "move_notice",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let notice: RelayMoveNotice = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid json").into_response(),
    };
    let user = notice.username.trim().to_string();
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let moved_to = notice.moved_to_actor.trim().to_string();
    if !(moved_to.starts_with("http://") || moved_to.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid moved_to_actor").into_response();
    }

    // Hop protection.
    let hop = headers
        .get("X-Fedi3-Notice-Hop")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    if hop > 5 {
        return (StatusCode::OK, "ok").into_response();
    }

    let bearer = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let db = state.db.clone();
    let local = match db.user_exists(&user).await {
        Ok(v) => v,
        Err(e) => return user_lookup_failed(&user, &e),
    };
    let signer = match verify_move_notice_signature(&state, &headers, &user, local, &body).await {
        Ok(v) => v,
        Err(e) => {
            error!(%user, "move_notice signature error: {e}");
            None
        }
    };
    if local && signer == Some(NoticeSigner::Relay) {
        // The notice is about an account with the same name on another relay. Only the
        // account hosted here, or the administrator, can move it.
        return (StatusCode::OK, "ok").into_response();
    }

    let authorized = if signer.is_some() || is_authorized_admin(&state.cfg, &headers) {
        true
    } else if let Some(tok) = bearer.as_deref() {
        db.verify_token(&user, tok).await.unwrap_or(false)
    } else {
        false
    };
    if !authorized {
        return (
            StatusCode::UNAUTHORIZED,
            "signature or admin/user token required",
        )
            .into_response();
    }

    let self_actor = format!("{}/users/{}", relay_self_base(&state.cfg), user);
    if moved_to.trim_end_matches('/') == self_actor {
        // The account moved here: an older move away from here is over.
        if let Err(e) = db.clear_user_move(&user).await {
            return db_unavailable(&e);
        }
        return (StatusCode::OK, "ok").into_response();
    }

    let notice_id = notice_id_hex(&notice);
    if db.has_move_notice(&notice_id).await.unwrap_or(false) {
        // Already seen: ensure mapping exists and stop.
        let _ = db.set_user_move(&user, &moved_to).await;
        return (StatusCode::OK, "ok").into_response();
    }

    if let Err(e) = db.set_user_move(&user, &moved_to).await {
        return db_unavailable(&e);
    }
    let _ = db
        .upsert_move_notice(
            &notice_id,
            &serde_json::to_string(&notice).unwrap_or_default(),
        )
        .await;
    drop(db);

    // Fan-out the signed notice to other relays (best-effort).
    tokio::spawn(fanout_move_notice(
        state.clone(),
        notice_id,
        body.to_vec(),
        hop + 1,
    ));

    (StatusCode::OK, "ok").into_response()
}

pub(super) fn notice_id_hex(notice: &RelayMoveNotice) -> String {
    let json = serde_json::to_vec(notice).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&json);
    let bytes = hasher.finalize();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) async fn fanout_move_notice(
    state: AppState,
    notice_id: String,
    body: Vec<u8>,
    hop: u32,
) {
    let relays = {
        let db = state.db.clone();
        db.list_relays(200)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _base, _seen, _t, _pk)| url)
            .collect::<Vec<_>>()
    };
    for relay_url in relays {
        let _ = fanout_move_notice_to_relay(&state, &notice_id, &relay_url, &body, hop).await;
    }
}

pub(super) async fn fanout_move_notice_to_relay(
    state: &AppState,
    notice_id: &str,
    relay_url: &str,
    body: &[u8],
    hop: u32,
) -> Result<bool> {
    if let Some(self_url) = state.cfg.public_url.as_ref() {
        if relay_url.trim_end_matches('/') == self_url.trim_end_matches('/') {
            return Ok(false);
        }
    }

    // Retry/backoff per (notice_id, relay_url).
    {
        let db = state.db.clone();
        if let Ok(Some((tries, last_try_ms, sent_ok))) =
            db.get_fanout_status(notice_id, relay_url).await
        {
            if sent_ok != 0 {
                return Ok(true);
            }
            let now = now_ms();
            let backoff_ms = (2_i64.saturating_pow((tries as u32).min(8))) * 1_000;
            if now.saturating_sub(last_try_ms) < backoff_ms {
                return Ok(false);
            }
        }
    }

    let url = format!(
        "{}/_fedi3/relay/move_notice",
        relay_url.trim_end_matches('/')
    );
    if let Err(e) = ensure_fetch_target_allowed(&url, state.cfg.allow_private_remote_fetch).await {
        debug!(relay_url = %relay_url, "move notice fan-out skipped: {e:#}");
        let db = state.db.clone();
        let _ = db.record_fanout_attempt(notice_id, relay_url, false).await;
        return Ok(false);
    }
    let target: http::Uri = url
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid relay URL {url:?}: {e}"))?;
    let host = target
        .authority()
        .map(|a| a.as_str().to_string())
        .unwrap_or_default();
    // Sign the fan-out with the relay Ed25519 key; the receiver verifies it
    // against the key pinned in its registry (H-08 / RN-02).
    let signed_headers =
        signed_relay_headers(state, "POST", "/_fedi3/relay/move_notice", &host, body).await?;
    let mut req = state
        .http
        .post(url)
        .header("Content-Type", "application/json")
        .header("X-Fedi3-Notice-Id", notice_id.to_string())
        .header("X-Fedi3-Notice-Hop", hop.to_string())
        .body(body.to_vec());
    for (name, value) in signed_headers {
        req = req.header(name, value);
    }
    let ok = match req.send().await {
        Ok(resp) if resp.status().is_success() => read_body_capped(resp, MAX_PEER_METADATA_BYTES)
            .await
            .is_ok(),
        Ok(_) => false,
        Err(_) => false,
    };
    let db = state.db.clone();
    let _ = db.record_fanout_attempt(notice_id, relay_url, ok).await;
    Ok(ok)
}

pub(super) async fn fanout_pending_move_notices(state: &AppState) -> Result<()> {
    let cutoff = now_ms().saturating_sub((state.cfg.move_notice_ttl_secs as i64) * 1000);
    let items = {
        let db = state.db.clone();
        db.list_recent_move_notices(cutoff, 200)
            .await
            .unwrap_or_default()
    };
    if items.is_empty() {
        return Ok(());
    }

    let relays = {
        let db = state.db.clone();
        db.list_relays(200)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _base, _seen, _t, _pk)| url)
            .collect::<Vec<_>>()
    };

    for (notice_id, notice_json, _created_at_ms) in items {
        let body = notice_json.as_bytes();
        for relay_url in &relays {
            let _ = fanout_move_notice_to_relay(state, &notice_id, relay_url, body, 1).await;
        }
    }
    Ok(())
}

/// Whose key signed a move notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoticeSigner {
    Account,
    /// Another relay passing a notice on. Any relay can register itself, so its word is
    /// not enough to change an account hosted here.
    Relay,
}

/// `local`: whether the account is hosted here. Only the key already known for it counts
/// then, never one from an address the sender chose.
pub(super) async fn verify_move_notice_signature(
    state: &AppState,
    headers: &HeaderMap,
    user: &str,
    local: bool,
    body: &[u8],
) -> Result<Option<NoticeSigner>> {
    let sig = headers
        .get("Signature")
        .or_else(|| headers.get("signature"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if sig.trim().is_empty() {
        return Ok(None);
    }
    let Ok(params) = parse_signature_header(sig) else {
        return Ok(None);
    };
    if require_signed_headers(&params, true).is_err() {
        return Ok(None);
    }

    // Date skew (5 minutes).
    let date = headers
        .get("Date")
        .or_else(|| headers.get("date"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if date.is_empty() {
        return Ok(None);
    }
    let Ok(ts) = parse_http_date(date) else {
        return Ok(None);
    };
    let now = std::time::SystemTime::now();
    let diff = if now > ts {
        now.duration_since(ts).unwrap_or_default()
    } else {
        ts.duration_since(now).unwrap_or_default()
    };
    if diff > Duration::from_secs(300) {
        return Ok(None);
    }

    if verify_digest_header(headers, Some(body), true).is_err() {
        return Ok(None);
    }

    let uri: http::Uri = "/_fedi3/relay/move_notice".parse()?;
    let Ok(signing_string) = build_signing_string(&Method::POST, &uri, headers, &params.headers)
    else {
        return Ok(None);
    };

    // Fan-out notices are signed by the sending relay with its Ed25519 key; the
    // public key is pinned in relay_registry (H-08 / RN-02).
    let key_path = params.key_id.split('#').next().unwrap_or("").trim();
    if key_path.contains("/_fedi3/relay/") {
        if let Some(origin) = relay_origin_from_key_id(&params.key_id) {
            let pinned = {
                let db = state.db.clone();
                db.get_relay_pubkey_b64(&origin).await.ok().flatten()
            };
            if let Some(pk) = pinned.filter(|v| !v.trim().is_empty()) {
                // A relay known with a post-quantum key must sign with both.
                let pq_pinned = state.db.get_relay_pq_pubkey_b64(&origin).await?;
                let pq_ok = match pq_pinned.filter(|v| !v.trim().is_empty()) {
                    Some(pq_key) => headers
                        .get(PQ_SIGNATURE_HEADER)
                        .and_then(|v| v.to_str().ok())
                        .is_some_and(|signature| {
                            relay_pq::verify_b64(&pq_key, signing_string.as_bytes(), signature)
                                .is_ok()
                        }),
                    None => true,
                };
                return Ok((pq_ok
                    && verify_signature_ed25519(&pk, &signing_string, &params.signature))
                .then_some(NoticeSigner::Relay));
            }
        }
    }

    // Legacy/actor-signed notices: verify against the cached actor key.
    let mut pem = {
        let db = state.db.clone();
        db.get_actor_cache(user)
            .await
            .ok()
            .flatten()
            .and_then(|actor_json| extract_public_key_pem_from_actor_json(&actor_json))
            .unwrap_or_default()
    };
    if pem.trim().is_empty() && !local {
        if let Ok(notice) = serde_json::from_slice::<RelayMoveNotice>(body) {
            if let Some(old_actor) = notice
                .old_actor
                .as_deref()
                .map(str::trim)
                .filter(|v| v.starts_with("http://") || v.starts_with("https://"))
            {
                if let Ok(text) = fetch_actor_document(state, old_actor).await {
                    if let Some(got) = extract_public_key_pem_from_actor_json(&text) {
                        pem = got;
                    }
                }
            }
        }
    }
    if pem.trim().is_empty() {
        return Ok(None);
    }
    Ok(verify_signature_with_algorithm(
        &pem,
        &signing_string,
        &params.signature,
        params.algorithm.as_deref(),
    )
    .then_some(NoticeSigner::Account))
}

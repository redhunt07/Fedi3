/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Shared ActivityPub inbox and the users it concerns.
use super::*;

pub(super) async fn shared_inbox(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    uri: OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    // sharedInbox POST fan-out: route to user tunnels based on recipients.
    if method != Method::POST {
        return (StatusCode::METHOD_NOT_ALLOWED, "method not allowed").into_response();
    }

    // Cheap abuse gate before the (remote) signature check.
    let ip = client_ip(&state.cfg, &peer, &headers);
    if !state
        .limiter
        .check_weighted(ip, "inbox_pre", state.cfg.rate_limit_inbox_per_min, 1)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    // The relay used to accept every POST on trust (P0-06 / SEC-01). Verify the
    // HTTP signature and its mandatory signed headers before doing any work.
    let (verified_actor, _) = match verify_actor_signature_for_request(
        &state,
        &Method::POST,
        &uri.0,
        &headers,
        Some(&body),
    )
    .await
    {
        Ok(verified) => verified,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };
    if sender_from_body(&body).as_deref() != Some(verified_actor.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            "activity actor does not match signer",
        )
            .into_response();
    }

    // Before the recipient checks: most servers address a deletion only to the public
    // collection, which names no local user.
    let is_delete = match note_visibility::apply_signed_delete(&state, &verified_actor, &body).await
    {
        Ok(is_delete) => is_delete,
        Err(e) => {
            error!("relay note deletion failed: {e:#}");
            return (StatusCode::SERVICE_UNAVAILABLE, "deletion not applied").into_response();
        }
    };

    let users = match extract_users_from_activity(&body) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bad json: {e}")).into_response(),
    };
    // Only recipients that exist on this relay are ours (RI-05).
    let mut local = Vec::new();
    for user in users {
        match state.db.user_exists(&user).await {
            Ok(true) => local.push(user),
            Ok(false) => {}
            Err(e) => return user_lookup_failed(&user, &e),
        }
    }
    let users = local;
    if users.is_empty() && is_delete {
        return (StatusCode::ACCEPTED, "accepted").into_response();
    }
    if users.is_empty() {
        return (StatusCode::BAD_REQUEST, "no local recipients").into_response();
    }
    // Per-user and relay-wide moderation: blocked senders are acknowledged but never
    // forwarded, so the block is enforced before any core sees the activity.
    let sender = sender_from_body(&body);
    let users: Vec<String> = {
        let db = state.db.clone();
        let mut allowed = Vec::new();
        for user in users {
            let blocked = match sender.as_deref() {
                Some(actor) => db.is_blocked(&user, actor).await.unwrap_or(true),
                None => false,
            };
            if !blocked {
                allowed.push(user);
            }
        }
        allowed
    };
    if users.is_empty() {
        return (StatusCode::ACCEPTED, "no local recipients").into_response();
    }

    if users.len() > state.cfg.max_inbox_fanout {
        return (StatusCode::PAYLOAD_TOO_LARGE, "too many recipients").into_response();
    }

    // Weighted rate limiting with the real fan-out cost.
    if !state
        .limiter
        .check_weighted(
            client_ip(&state.cfg, &peer, &headers),
            "inbox",
            state.cfg.rate_limit_inbox_per_min,
            users.len().max(1) as u32,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    note_visibility::index_signed_activity(&state, &verified_actor, &body).await;

    // On its own task: the server drops this handler when the sender hangs up, and an
    // activity already marked as seen but not yet stored would be lost for good.
    let deliveries = tokio::spawn(deliver_to_users(state, users, headers, body));
    match deliveries.await {
        Ok(true) => (StatusCode::ACCEPTED, "accepted").into_response(),
        Ok(false) => (StatusCode::SERVICE_UNAVAILABLE, "delivery incomplete").into_response(),
        Err(e) => {
            error!("shared inbox delivery failed: {e}");
            (StatusCode::SERVICE_UNAVAILABLE, "delivery incomplete").into_response()
        }
    }
}

/// Recipients of one activity served at the same time: a device that does not answer must
/// not hold back the others.
const SHARED_INBOX_PARALLEL: usize = 8;

/// Hands the activity to every user. False when one was neither reached nor queued.
async fn deliver_to_users(
    state: AppState,
    users: Vec<String>,
    headers: HeaderMap,
    body: Bytes,
) -> bool {
    let activity_id = extract_activity_id(&body);
    futures_util::stream::iter(users)
        .map(|user| {
            let (state, activity_id) = (&state, activity_id.as_deref());
            let (headers, body) = (&headers, &body);
            async move { deliver_to_user(state, &user, activity_id, headers, body).await }
        })
        .buffer_unordered(SHARED_INBOX_PARALLEL)
        .fold(true, |all, delivered| async move { all && delivered })
        .await
}

async fn deliver_to_user(
    state: &AppState,
    user: &str,
    activity_id: Option<&str>,
    headers: &HeaderMap,
    body: &Bytes,
) -> bool {
    match state.db.is_user_enabled(user).await {
        Ok(true) => {}
        // Dropped, not refused: a suspended account must not make the sender repeat the
        // activity for everybody else, and finally give up on this whole relay.
        Ok(false) => return true,
        Err(e) => {
            error!(%user, "db error: {e}");
            return false;
        }
    }
    // Dedupe per (activity_id, recipient): sender retries must not deliver
    // the same activity twice (H-20 / RI-06 / SEC-12).
    if let Some(aid) = activity_id {
        if !state
            .db
            .insert_inbox_dedupe(aid, user)
            .await
            .unwrap_or(true)
        {
            return true;
        }
    }
    // Queues the activity when the device is offline or answers with a temporary error.
    let response = forward_to_user(
        state.clone(),
        user.to_owned(),
        Method::POST,
        "/inbox",
        String::new(),
        headers.clone(),
        body.clone(),
    )
    .await;
    // A device that refuses the activity may accept it later, after an update for example.
    let accepted = response.status().is_success()
        || (response.status().is_client_error()
            && spool_request(state, user, &Method::POST, "/inbox", "", headers, body).await);
    if !accepted {
        if let Some(aid) = activity_id {
            let _ = state.db.delete_inbox_dedupe(aid, user).await;
        }
    }
    accepted
}

/// Extract the ActivityPub activity id used for relay-side dedupe.
pub(super) fn extract_activity_id(body: &Bytes) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    v.get("id")
        .and_then(|id| id.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(super) fn extract_users_from_activity(body: &Bytes) -> anyhow::Result<Vec<String>> {
    let v: serde_json::Value = serde_json::from_slice(body)?;
    let mut out: Vec<String> = Vec::new();
    collect_users(&v, "to", &mut out);
    collect_users(&v, "cc", &mut out);
    collect_users(&v, "bcc", &mut out);
    collect_users(&v, "audience", &mut out);
    out.sort();
    out.dedup();
    Ok(out)
}

pub(super) fn collect_users(v: &serde_json::Value, field: &str, out: &mut Vec<String>) {
    let Some(val) = v.get(field) else { return };
    match val {
        serde_json::Value::String(s) => out.extend(extract_user_from_string(s)),
        serde_json::Value::Array(arr) => {
            for item in arr {
                if let serde_json::Value::String(s) = item {
                    out.extend(extract_user_from_string(s));
                }
            }
        }
        _ => {}
    }
}

pub(super) fn extract_user_from_string(s: &str) -> Vec<String> {
    // Match ".../users/<user>" or ".../users/<user>/inbox"
    let mut out = Vec::new();
    let needle = "/users/";
    let mut start = 0usize;
    while let Some(idx) = s[start..].find(needle) {
        let ustart = start + idx + needle.len();
        let rest = &s[ustart..];
        let uname: String = rest
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_' || *c == '-')
            .collect();
        if !uname.is_empty() && is_valid_username(&uname) {
            out.push(uname);
        }
        start = ustart;
    }
    out
}

pub(super) fn extract_actor_ids_from_json(actor_json: &str) -> (Option<String>, Option<String>) {
    let v: serde_json::Value = match serde_json::from_str(actor_json) {
        Ok(v) => v,
        Err(_) => return (None, None),
    };
    let actor_id = v
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());
    let actor_url = extract_actor_url_from_value(&v).or_else(|| actor_id.clone());
    (actor_id, actor_url)
}

pub(super) fn extract_actor_url_from_value(v: &serde_json::Value) -> Option<String> {
    let url_val = v.get("url")?;
    if let Some(s) = url_val.as_str() {
        let s = s.trim();
        return if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        };
    }
    if let Some(obj) = url_val.as_object() {
        if let Some(s) = obj.get("href").and_then(|v| v.as_str()) {
            let s = s.trim();
            return if s.is_empty() {
                None
            } else {
                Some(s.to_string())
            };
        }
    }
    if let Some(arr) = url_val.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                let s = s.trim();
                if !s.is_empty() {
                    return Some(s.to_string());
                }
            }
            if let Some(obj) = item.as_object() {
                if let Some(s) = obj.get("href").and_then(|v| v.as_str()) {
                    let s = s.trim();
                    if !s.is_empty() {
                        return Some(s.to_string());
                    }
                }
            }
        }
    }
    None
}

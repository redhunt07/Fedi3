/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Signals for direct connections between devices.
use super::*;

#[derive(Debug, Deserialize)]
pub(super) struct WebRtcSignalPollQuery {
    pub(super) to_peer_id: Option<String>,
    pub(super) limit: Option<u32>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct WebRtcSignalSendReq {
    pub(super) to_peer_id: String,
    /// Account the device belongs to. Apps before 0.12.13 do not name it.
    #[serde(default)]
    pub(super) to_actor: Option<String>,
    pub(super) session_id: String,
    pub(super) kind: String, // offer|answer|candidate
    pub(super) payload: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct WebRtcSignalAckReq {
    pub(super) to_peer_id: String,
    pub(super) ids: Vec<String>,
}

pub(super) async fn webrtc_signal_send(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: OriginalUri,
    body: Bytes,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "webrtc_send",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if body.len() > 256 * 1024 {
        return (StatusCode::PAYLOAD_TOO_LARGE, "payload too large").into_response();
    }

    let req: WebRtcSignalSendReq = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid json").into_response(),
    };
    let to_peer_id = req.to_peer_id.trim().to_string();
    if to_peer_id.is_empty() || to_peer_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid to_peer_id").into_response();
    }
    let session_id = req.session_id.trim().to_string();
    if session_id.is_empty() || session_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid session_id").into_response();
    }
    let to_actor = req
        .to_actor
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty());
    if to_actor.as_ref().is_some_and(|v| v.len() > 2048) {
        return (StatusCode::BAD_REQUEST, "invalid to_actor").into_response();
    }
    let kind = req.kind.trim().to_ascii_lowercase();
    if kind != "offer" && kind != "answer" && kind != "candidate" {
        return (StatusCode::BAD_REQUEST, "invalid kind").into_response();
    }

    let (actor, _actor_json) = match verify_actor_signature_for_request(
        &state,
        &Method::POST,
        &uri.0,
        &headers,
        Some(&body),
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };

    // Backpressure / anti-abuse: cap queued signals per peer, and let nobody use more
    // than half of the queue.
    {
        let db = state.db.clone();
        match db.count_webrtc_signals(&to_peer_id, &actor).await {
            Ok((all, own))
                if all >= state.cfg.webrtc_signal_max_per_peer as u64
                    || own >= state.cfg.webrtc_signal_max_per_peer.div_ceil(2) as u64 =>
            {
                return (StatusCode::TOO_MANY_REQUESTS, "queue full").into_response();
            }
            Ok(_) => {}
            Err(e) => return db_unavailable(&e),
        }
    }

    let signal_id = generate_token();
    let payload_json = serde_json::to_string(&req.payload).unwrap_or_else(|_| "null".to_string());
    {
        let db = state.db.clone();
        if let Err(e) = db
            .insert_webrtc_signal(
                &signal_id,
                &to_peer_id,
                to_actor.as_deref(),
                &actor,
                &session_id,
                &kind,
                &payload_json,
            )
            .await
        {
            return db_unavailable(&e);
        }
    }

    axum::Json(serde_json::json!({ "ok": true, "id": signal_id })).into_response()
}

pub(super) async fn webrtc_signal_poll(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: OriginalUri,
    Query(q): Query<WebRtcSignalPollQuery>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "webrtc_poll",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let to_peer_id = q.to_peer_id.unwrap_or_default().trim().to_string();
    if to_peer_id.is_empty() || to_peer_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid to_peer_id").into_response();
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);

    let (actor, actor_json) = match verify_actor_signature_for_request(
        &state,
        &Method::GET,
        &uri.0,
        &headers,
        None,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };
    let actor_peer = extract_peer_id_from_actor_json(&actor_json).unwrap_or_default();
    if actor_peer != to_peer_id {
        // Another device of the account may have published its document since.
        state.signers.forget(&actor);
        return (StatusCode::FORBIDDEN, "peer mismatch").into_response();
    }

    let rows = {
        let db = state.db.clone();
        match db
            .list_webrtc_signals(&to_peer_id, actor.trim_end_matches('/'), limit)
            .await
        {
            Ok(v) => v,
            Err(e) => return db_unavailable(&e),
        }
    };

    let mut out = Vec::new();
    for (id, from_actor, session_id, kind, payload_json) in rows {
        let payload: serde_json::Value =
            serde_json::from_str(&payload_json).unwrap_or(serde_json::Value::Null);
        out.push(serde_json::json!({
          "id": id,
          "from_actor": from_actor,
          "session_id": session_id,
          "kind": kind,
          "payload": payload,
        }));
    }

    axum::Json(serde_json::json!({ "ok": true, "actor": actor, "messages": out })).into_response()
}

pub(super) async fn webrtc_signal_ack(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: OriginalUri,
    body: Bytes,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "webrtc_ack",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if body.len() > 64 * 1024 {
        return (StatusCode::PAYLOAD_TOO_LARGE, "payload too large").into_response();
    }

    let req: WebRtcSignalAckReq = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid json").into_response(),
    };
    let to_peer_id = req.to_peer_id.trim().to_string();
    if to_peer_id.is_empty() || to_peer_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid to_peer_id").into_response();
    }

    let (actor, actor_json) = match verify_actor_signature_for_request(
        &state,
        &Method::POST,
        &uri.0,
        &headers,
        Some(&body),
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };
    let actor_peer = extract_peer_id_from_actor_json(&actor_json).unwrap_or_default();
    if actor_peer != to_peer_id {
        // Another device of the account may have published its document since.
        state.signers.forget(&actor);
        return (StatusCode::FORBIDDEN, "peer mismatch").into_response();
    }

    let deleted = {
        let db = state.db.clone();
        match db
            .delete_webrtc_signals(&to_peer_id, actor.trim_end_matches('/'), &req.ids)
            .await
        {
            Ok(v) => v,
            Err(e) => return db_unavailable(&e),
        }
    };

    axum::Json(serde_json::json!({ "ok": true, "deleted": deleted })).into_response()
}

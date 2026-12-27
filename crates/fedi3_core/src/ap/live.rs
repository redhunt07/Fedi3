/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Endpoints of live broadcasts and seen stories.
use super::*;

/// Stories and reels watched on any device of the account.
pub(super) async fn stories_seen_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match crate::story_seen::list(&state.social) {
        Ok(items) => axum::Json(serde_json::json!({"items": items})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct StoriesSeenReq {
    pub(super) ids: Vec<String>,
}

pub(super) async fn stories_seen_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: StoriesSeenReq = match live_json_body(state, req, 512 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if input.ids.len() > crate::story_seen::MAX_BATCH {
        return simple(StatusCode::BAD_REQUEST, "too many ids");
    }
    match crate::story_seen::mark(state, &input.ids) {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn live_json_body<T: serde::de::DeserializeOwned>(
    state: &ApState,
    req: Request<Body>,
    limit: usize,
) -> Result<T, Response<Body>> {
    let (parts, body) = req.into_parts();
    require_internal(state, &parts.headers)?;
    let bytes = axum::body::to_bytes(body, limit)
        .await
        .map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid body"))?;
    let bytes = if bytes.is_empty() {
        axum::body::Bytes::from_static(b"{}")
    } else {
        bytes
    };
    serde_json::from_slice(&bytes).map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid json"))
}

#[derive(serde::Deserialize)]
pub(super) struct LiveStartReq {
    #[serde(default)]
    pub(super) title: String,
    /// Anyone who knows the live id may watch; otherwise followers only.
    #[serde(default)]
    pub(super) public: bool,
    /// Stream a screen with the camera as a picture-in-picture bubble.
    #[serde(default)]
    pub(super) screen: bool,
}

pub(super) async fn live_start_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveStartReq = match live_json_body(state, req, 16 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state
        .live
        .start_with_screen(&input.title, input.public, input.screen)
        .await
    {
        Ok((live_id, offer)) => {
            let announcer = state.clone();
            let stale = crate::device_activity::live_started(state, &live_id, &input.title);
            tokio::spawn(async move {
                crate::device_activity::announce_live(&announcer, stale).await;
            });
            axum::Json(serde_json::json!({
                "ok": true,
                "live_id": live_id,
                "host_actor": local_actor(state),
                "offer": offer,
            }))
            .into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct LiveLayoutReq {
    pub(super) layout: serde_json::Value,
}

/// Moves, reshapes or hides the camera bubble of the local broadcast.
pub(super) async fn live_layout_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveLayoutReq = match live_json_body(state, req, 4 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.set_layout(&input.layout).await {
        Ok(layout) => axum::Json(serde_json::json!({"ok": true, "layout": layout})).into_response(),
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

pub(super) async fn live_stop_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    crate::device_activity::end_live(state).await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(serde::Deserialize)]
pub(super) struct LiveWatchReq {
    pub(super) host_actor: String,
    pub(super) live_id: String,
}

pub(super) async fn live_watch_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveWatchReq = match live_json_body(state, req, 16 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let host = input.host_actor.trim();
    let live_id = input.live_id.trim();
    if !(host.starts_with("https://") || host.starts_with("http://")) || live_id.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    // Announcements name the identity anchor; signals use the relay actor.
    let own = canonical_actor_url(&state.cfg);
    let local = local_actor(state);
    let host = if host == own { local.as_str() } else { host };
    match state.live.watch(host, live_id).await {
        Ok(outbound) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

pub(super) async fn live_leave_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let outbound = state.live.leave().await;
    send_live_signals(state, outbound).await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(serde::Deserialize)]
pub(super) struct LiveSdpReq {
    pub(super) sdp: String,
}

pub(super) async fn live_answer_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveSdpReq = match live_json_body(state, req, 1024 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.app_answer(&input.sdp).await {
        Ok(outbound) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct LiveCandidateReq {
    pub(super) candidate: serde_json::Value,
}

pub(super) async fn live_candidate_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveCandidateReq = match live_json_body(state, req, 64 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.app_candidate(input.candidate).await {
        Ok(outbound) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct LiveSendReq {
    pub(super) text: String,
    #[serde(default)]
    pub(super) reaction: bool,
}

pub(super) async fn live_send_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveSendReq = match live_json_body(state, req, 16 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.send(&input.text, input.reaction).await {
        Ok((id, outbound)) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true, "id": id})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

/// The recording of the last live: parts, their length and size, and the
/// chat, reactions and joins of each part.
pub(super) async fn live_replay_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let replay = state.live.replay().await.map(|r| r.to_json());
    axum::Json(serde_json::json!({"ok": true, "replay": replay})).into_response()
}

#[derive(serde::Deserialize)]
pub(super) struct LiveReplayPartReq {
    pub(super) index: usize,
}

/// The WebM file of one part, for the app to publish it.
pub(super) async fn live_replay_part_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveReplayPartReq = match live_json_body(state, req, 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(replay) = state.live.replay().await else {
        return simple(StatusCode::NOT_FOUND, "no replay");
    };
    let Some(part) = replay
        .recording
        .parts
        .iter()
        .find(|p| p.index == input.index)
    else {
        return simple(StatusCode::NOT_FOUND, "no such part");
    };
    let path = part.path.clone();
    let read = tokio::task::spawn_blocking(move || std::fs::read(path))
        .await
        .ok()
        .and_then(|r| r.ok());
    match read.ok_or(()) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "video/webm"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => simple(StatusCode::NOT_FOUND, "part missing"),
    }
}

pub(super) async fn live_replay_discard_post(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    state.live.discard_replay().await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(serde::Deserialize)]
pub(super) struct LivePollReq {
    #[serde(default)]
    pub(super) cursor: u64,
}

/// Advances the live (candidates, batched chat, heartbeat) and returns its
/// state with the events after `cursor`.
pub(super) async fn live_poll_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LivePollReq = match live_json_body(state, req, 4 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    state.devices.touch_local(crate::device_activity::KIND_LIVE);
    let outbound = state.live.tick().await;
    send_live_signals(state, outbound).await;
    axum::Json(state.live.poll_json(input.cursor).await).into_response()
}

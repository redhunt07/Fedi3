/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Blocks, mutes, reports and the audit log.
use super::*;

pub(super) async fn blocks_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(100)
        .min(1000);
    let offset = query
        .split('&')
        .find(|p| p.starts_with("offset="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(0);
    crate::moderation::list_blocks(state, limit, offset)
}

#[derive(serde::Serialize)]
pub(super) struct AuditEventResp {
    pub(super) id: i64,
    pub(super) kind: String,
    pub(super) created_at_ms: i64,
    pub(super) actor_id: Option<String>,
    pub(super) key_id: Option<String>,
    pub(super) activity_id: Option<String>,
    pub(super) ok: bool,
    pub(super) status: Option<String>,
    pub(super) detail: Option<String>,
}

pub(super) async fn audit_recent(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::FORBIDDEN, "forbidden");
    }

    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(200)
        .min(500);

    let rows = match state.social.list_audit_events(limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let out = rows
        .into_iter()
        .map(|e| AuditEventResp {
            id: e.id,
            kind: e.kind,
            created_at_ms: e.created_at_ms,
            actor_id: e.actor_id,
            key_id: e.key_id,
            activity_id: e.activity_id,
            ok: e.ok,
            status: e.status,
            detail: e.detail,
        })
        .collect::<Vec<_>>();

    axum::Json(serde_json::json!({ "events": out })).into_response()
}

pub(super) fn mutes_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    if !is_internal(state, req.headers()) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    crate::moderation::list_mutes(state)
}

/// Block, mute and report: the same guard and body limit, then the module.
pub(super) async fn moderation_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let Ok(body) = axum::body::to_bytes(body, 64 * 1024).await else {
        return simple(StatusCode::BAD_REQUEST, "invalid body");
    };
    match parts.uri.path() {
        "/_fedi3/mutes" => crate::moderation::update_mute(state, &body),
        "/_fedi3/report" => crate::moderation::report(state, &body).await,
        _ => crate::moderation::update_block(state, &body).await,
    }
}

/// Push the user's blocklist to the relay so moderation is enforced before the core.
/// Best-effort: a relay outage must never block local blocking.
pub async fn sync_blocks_to_relay(state: &ApState) {
    let (Some(base), Some(token)) = (
        state.cfg.relay_base_url.as_deref(),
        state.cfg.relay_token.as_deref(),
    ) else {
        return;
    };
    let mut blocked_actors = state
        .social
        .list_blocked_actors(1000, 0)
        .unwrap_or_default();
    for a in &state.cfg.blocked_actors {
        let a = a.trim();
        if !a.is_empty() && !blocked_actors.iter().any(|x| x == a) {
            blocked_actors.push(a.to_string());
        }
    }
    let mut blocked_domains = state.cfg.blocked_domains.clone();
    blocked_domains.extend(state.social.list_blocked_domains().unwrap_or_default());
    let body = serde_json::json!({
        "blocked_actors": blocked_actors,
        "blocked_domains": blocked_domains,
    });
    let url = format!(
        "{}/_fedi3/relay/user_blocks/{}",
        base.trim_end_matches('/'),
        state.cfg.username
    );
    let _ = state
        .http
        .put(url)
        .header("X-Fedi3-Relay-Token", token)
        .json(&body)
        .send()
        .await;
}

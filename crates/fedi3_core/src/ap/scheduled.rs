/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Endpoints of the posts to publish later (see `crate::scheduled`).
use super::*;
use crate::scheduled;

#[derive(serde::Deserialize)]
pub(super) struct ScheduledReq {
    #[serde(default)]
    id: String,
    /// RFC 3339.
    publish_at: Option<String>,
    activity: Option<Value>,
}

impl ScheduledReq {
    fn publish_at_ms(&self) -> Result<Option<i64>, Response<Body>> {
        match &self.publish_at {
            None => Ok(None),
            Some(text) => crate::polls::parse_time(&Value::String(text.clone()))
                .map(Some)
                .ok_or_else(|| simple(StatusCode::BAD_REQUEST, "invalid publish_at")),
        }
    }
}

fn changed(state: &ApState) {
    state.publisher.notify_one();
    let _ = state
        .ui_events
        .send(UiEvent::new(scheduled::EVENT, None, None));
}

fn post_json(post: &scheduled::ScheduledPost) -> Value {
    serde_json::json!({
        "id": post.id,
        "publish_at": ms_to_rfc3339(post.publish_at_ms),
        "created_at": ms_to_rfc3339(post.created_at_ms),
        "activity": post.activity,
        "failed": post.failed,
        "error": post.error,
    })
}

/// The activity must be of this account, as the outbox requires.
fn own_activity(state: &ApState, activity: &Value) -> bool {
    match activity.get("actor").and_then(Value::as_str) {
        None => true,
        Some(actor) => {
            same_actor(actor, &canonical_actor_url(&state.cfg))
                || same_actor(actor, &local_actor(state))
        }
    }
}

pub(super) async fn scheduled_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match scheduled::list(&state.social) {
        Ok(posts) => {
            let items: Vec<_> = posts.iter().map(post_json).collect();
            axum::Json(serde_json::json!({"items": items})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn scheduled_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ScheduledReq =
        match live_json_body(state, req, scheduled::MAX_ACTIVITY_BYTES + 4096).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
    let publish_at = match input.publish_at_ms() {
        Ok(Some(at)) => at,
        Ok(None) => return simple(StatusCode::BAD_REQUEST, "missing publish_at"),
        Err(resp) => return resp,
    };
    let Some(activity) = input.activity.filter(|a| own_activity(state, a)) else {
        return simple(StatusCode::BAD_REQUEST, "missing activity of this account");
    };
    let me = canonical_actor_url(&state.cfg);
    match scheduled::add(&state.social, &me, activity, publish_at) {
        Ok(id) => {
            changed(state);
            axum::Json(serde_json::json!({"id": id})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

pub(super) async fn scheduled_update_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ScheduledReq =
        match live_json_body(state, req, scheduled::MAX_ACTIVITY_BYTES + 4096).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
    let publish_at = match input.publish_at_ms() {
        Ok(at) => at,
        Err(resp) => return resp,
    };
    if input
        .activity
        .as_ref()
        .is_some_and(|a| !own_activity(state, a))
    {
        return simple(StatusCode::BAD_REQUEST, "activity of another account");
    }
    match scheduled::update(&state.social, &input.id, input.activity, publish_at) {
        Ok(true) => {
            changed(state);
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Ok(false) => simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => simple(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

pub(super) async fn scheduled_delete_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ScheduledReq = match live_json_body(state, req, 4096).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match scheduled::remove(&state.social, &input.id) {
        Ok(true) => {
            changed(state);
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Ok(false) => simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

/// Publishes a scheduled post without waiting for its time.
pub(super) async fn scheduled_publish_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ScheduledReq = match live_json_body(state, req, 4096).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match scheduled::get(&state.social, &input.id) {
        Ok(Some(_)) => {}
        Ok(None) => return simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
    match scheduled::publish(state, &input.id).await {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("{e:#}")),
    }
}

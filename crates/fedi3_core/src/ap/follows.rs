/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Following, unfollowing and follow requests.
use super::*;

pub(super) async fn p2p_resolve(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let query = parts.uri.query().unwrap_or("");
    let peer_id = query_text(query, "peer_id").unwrap_or_default();
    if peer_id.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing peer_id");
    }

    match state.delivery.p2p_resolve_peer(&peer_id).await {
        Ok(Some(rec)) => axum::Json(rec).into_response(),
        Ok(None) => simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
    }
}

pub(super) async fn p2p_resolve_did(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let query = parts.uri.query().unwrap_or("");
    let did = query_text(query, "did").unwrap_or_default();
    if did.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing did");
    }

    match state.delivery.p2p_resolve_did(&did).await {
        Ok(Some(rec)) => axum::Json(rec).into_response(),
        Ok(None) => simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
    }
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct P2pFollowReq {
    pub(super) peer_id: Option<String>,
    pub(super) actor: Option<String>,
}

pub(super) async fn p2p_follow(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let bytes = match axum::body::to_bytes(body, 32 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let follow: P2pFollowReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };

    let target_actor = if let Some(peer_id) = follow
        .peer_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match state.delivery.p2p_resolve_peer(peer_id).await {
            Ok(Some(rec)) => rec.actor,
            Ok(None) => return simple(StatusCode::NOT_FOUND, "peer not found"),
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
        }
    } else if let Some(actor) = follow
        .actor
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        actor.to_string()
    } else {
        return simple(StatusCode::BAD_REQUEST, "missing peer_id or actor");
    };
    let target_actor = account_id(state, &target_actor).await;
    match send_follow(state, &target_actor).await {
        Ok(pending) => axum::Json(serde_json::json!({
            "ok": true,
            "pending": pending,
            "target": target_actor.trim_end_matches('/'),
        }))
        .into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("enqueue failed: {e}")),
    }
}

/// The id an account gives itself. What the user typed can be its web page, and the answer
/// to the follow, as every post after it, comes from the id.
async fn account_id(state: &ApState, address: &str) -> String {
    let known = state.social.get_following_status(address);
    let is_fedi3 = state
        .social
        .get_actor_meta(address)
        .ok()
        .flatten()
        .is_some_and(|meta| meta.is_fedi3);
    if matches!(known, Ok(Some(_)))
        || is_fedi3
        || state.post_delivery_mode == PostDeliveryMode::P2pOnly
    {
        return address.to_string();
    }
    let document = tokio::time::timeout(Duration::from_secs(8), fetch_account(state, address));
    match document.await {
        Ok(Ok(account)) => account["id"].as_str().unwrap_or(address).to_string(),
        // The delivery tries again later, also when the server is down now.
        _ => address.to_string(),
    }
}

/// The profile at `address`, which must name an id of the same server.
pub(crate) async fn fetch_account(state: &ApState, address: &str) -> anyhow::Result<Value> {
    let response = request_object(state, address).await??.error_for_status()?;
    let bytes =
        crate::net_policy::read_capped(response, crate::net_policy::MAX_ACTOR_DOC_BYTES).await?;
    let account: Value = serde_json::from_slice(&bytes)?;
    let id = account["id"].as_str().unwrap_or("");
    anyhow::ensure!(
        is_actor_value(&account) && same_origin(address, id),
        "no account at {address}"
    );
    Ok(account)
}

pub(crate) async fn send_follow(state: &ApState, target: &str) -> anyhow::Result<u64> {
    let me = canonical_actor_url(&state.cfg);
    let id = state.social.new_activity_id(&me);
    let bytes = serde_json::to_vec(&serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": id,
      "type": "Follow",
      "actor": me,
      "object": target,
      "to": [target],
    }))?;
    let _ = state.social.store_outbox(&id, bytes.clone());
    let _ = state.social.set_following(target, FollowingStatus::Pending);
    state
        .queue
        .enqueue_activity(bytes, vec![target.to_string()])
        .await
}

pub(crate) async fn send_unfollow(state: &ApState, target: &str) -> anyhow::Result<u64> {
    let me = canonical_actor_url(&state.cfg);
    // The follow as it was sent: Lemmy wants its id, and all of them its same words.
    let follow = state
        .social
        .find_sent_follow(target)?
        .and_then(|id| state.social.get_outbox(&id).ok().flatten())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let follow = match follow {
        Some(mut follow) => {
            if let Some(map) = follow.as_object_mut() {
                map.remove("@context");
            }
            follow
        }
        None => serde_json::json!({
            "id": state.social.new_activity_id(&me),
            "type": "Follow",
            "actor": me,
            "object": target,
        }),
    };
    let id = state.social.new_activity_id(&me);
    let bytes = serde_json::to_vec(&serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": id,
      "type": "Undo",
      "actor": me,
      "object": follow,
      "to": [target],
    }))?;
    let _ = state.social.store_outbox(&id, bytes.clone());
    let _ = state.social.remove_following(target);
    state
        .queue
        .enqueue_activity(bytes, vec![target.to_string()])
        .await
}

/// H-44: extract the percent-encoded actor URL from `/_fedi3/follow_requests/<actor>/{approve|reject}`.
pub(super) fn follow_request_actor_from_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/_fedi3/follow_requests/")?;
    let rest = rest
        .strip_suffix("/approve")
        .or_else(|| rest.strip_suffix("/reject"))?;
    let decoded = urlencoding::decode(rest)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| rest.to_string());
    let actor = decoded.trim().trim_end_matches('/').to_string();
    if actor.is_empty() {
        None
    } else {
        Some(actor)
    }
}

/// H-44: list pending Follow requests for a locked account.
///
/// Response JSON: `[{"actor": "<actor id>", "created_at_ms": <i64>, "state": "pending",
/// "follow_activity": <stored Follow activity or null>}]`
pub(super) async fn follow_requests_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match state.social.list_follow_requests() {
        Ok(requests) => {
            let items = requests
                .into_iter()
                .map(|r| {
                    let follow_activity = r
                        .activity_json
                        .as_deref()
                        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok());
                    serde_json::json!({
                        "actor": r.actor_id,
                        "created_at_ms": r.created_at_ms,
                        "state": r.state,
                        "follow_activity": follow_activity,
                    })
                })
                .collect::<Vec<_>>();
            axum::Json(items).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

/// H-44: approve a pending Follow: add the follower and send the Accept.
pub(crate) async fn approve_follow_request(
    state: &ApState,
    actor: &str,
) -> anyhow::Result<serde_json::Value> {
    let actor = actor.trim().trim_end_matches('/');
    let request = state
        .social
        .get_follow_request(actor)?
        .ok_or_else(|| anyhow::anyhow!("no pending follow request for {actor}"))?;
    let follow = request
        .activity_json
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
        .unwrap_or_else(|| {
            let me = canonical_actor_url(&state.cfg);
            serde_json::json!({"type": "Follow", "actor": actor, "object": me})
        });

    state.social.add_follower(actor)?;
    state.social.remove_follow_request(actor)?;

    let me = canonical_actor_url(&state.cfg);
    let accept_id = state.social.new_activity_id(&me);
    let accept = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": accept_id,
        "type": "Accept",
        "actor": me,
        "object": follow,
        "to": [actor],
    });
    let bytes = serde_json::to_vec(&accept)?;
    if let Some(id) = accept.get("id").and_then(|v| v.as_str()) {
        let _ = state.social.store_outbox(id, bytes.clone());
    }
    if let Err(e) = state
        .queue
        .enqueue_activity(bytes, vec![actor.to_string()])
        .await
    {
        warn!(actor=%actor, "follow accept enqueue failed: {e}");
    }
    let _ = state.ui_events.send(UiEvent::new(
        "timeline",
        Some("Accept".to_string()),
        accept
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    ));
    Ok(accept)
}

/// H-44: reject a pending Follow: drop the request and send a Reject.
pub(crate) async fn reject_follow_request(
    state: &ApState,
    actor: &str,
) -> anyhow::Result<serde_json::Value> {
    let actor = actor.trim().trim_end_matches('/');
    let request = state
        .social
        .get_follow_request(actor)?
        .ok_or_else(|| anyhow::anyhow!("no pending follow request for {actor}"))?;
    let follow = request
        .activity_json
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
        .unwrap_or_else(|| {
            let me = canonical_actor_url(&state.cfg);
            serde_json::json!({"type": "Follow", "actor": actor, "object": me})
        });

    state.social.remove_follow_request(actor)?;

    let me = canonical_actor_url(&state.cfg);
    let reject_id = state.social.new_activity_id(&me);
    let reject = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": reject_id,
        "type": "Reject",
        "actor": me,
        "object": follow,
        "to": [actor],
    });
    let bytes = serde_json::to_vec(&reject)?;
    if let Some(id) = reject.get("id").and_then(|v| v.as_str()) {
        let _ = state.social.store_outbox(id, bytes.clone());
    }
    if let Err(e) = state
        .queue
        .enqueue_activity(bytes, vec![actor.to_string()])
        .await
    {
        warn!(actor=%actor, "follow reject enqueue failed: {e}");
    }
    let _ = state.ui_events.send(UiEvent::new(
        "timeline",
        Some("Reject".to_string()),
        reject
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    ));
    Ok(reject)
}

pub(super) async fn follow_request_approve(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Some(actor) = follow_request_actor_from_path(parts.uri.path()) else {
        return simple(StatusCode::BAD_REQUEST, "missing actor");
    };
    match approve_follow_request(state, &actor).await {
        Ok(accept) => axum::Json(serde_json::json!({
            "ok": true,
            "actor": actor,
            "accepted": true,
            "accept": accept,
        }))
        .into_response(),
        Err(e) => simple(StatusCode::NOT_FOUND, &format!("{e}")),
    }
}

pub(super) async fn follow_request_reject(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Some(actor) = follow_request_actor_from_path(parts.uri.path()) else {
        return simple(StatusCode::BAD_REQUEST, "missing actor");
    };
    match reject_follow_request(state, &actor).await {
        Ok(reject) => axum::Json(serde_json::json!({
            "ok": true,
            "actor": actor,
            "rejected": true,
            "reject": reject,
        }))
        .into_response(),
        Err(e) => simple(StatusCode::NOT_FOUND, &format!("{e}")),
    }
}

pub(super) async fn social_unfollow(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let bytes = match axum::body::to_bytes(body, 32 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let follow: P2pFollowReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };

    let target_actor = if let Some(peer_id) = follow
        .peer_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match state.delivery.p2p_resolve_peer(peer_id).await {
            Ok(Some(rec)) => rec.actor,
            Ok(None) => return simple(StatusCode::NOT_FOUND, "peer not found"),
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
        }
    } else if let Some(actor) = follow
        .actor
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        actor.to_string()
    } else {
        return simple(StatusCode::BAD_REQUEST, "missing peer_id or actor");
    };
    let target_actor = target_actor.trim_end_matches('/').to_string();

    match send_unfollow(state, &target_actor).await {
        Ok(pending) => {
            axum::Json(serde_json::json!({"ok": true, "pending": pending, "target": target_actor}))
                .into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("enqueue failed: {e}")),
    }
}

pub(super) async fn social_follow_status_get(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let actor = query_text(query, "actor")
        .unwrap_or_default()
        .trim()
        .to_string();
    if actor.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing actor");
    }
    let actor = actor.trim_end_matches('/');

    let status = match state.social.get_following_status(actor) {
        Ok(Some(FollowingStatus::Pending)) => "pending",
        Ok(Some(FollowingStatus::Accepted)) => "accepted",
        _ => "none",
    };
    let follows_you = state.social.is_follower(actor).unwrap_or(false);
    (
        StatusCode::OK,
        [("Content-Type", "application/json; charset=utf-8")],
        serde_json::json!({ "status": status, "follows_you": follows_you }).to_string(),
    )
        .into_response()
}

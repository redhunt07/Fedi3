/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Creation, membership and settings of chat threads.
use super::*;

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadCreateReq {
    pub(super) title: Option<String>,
    pub(super) recipients: Vec<String>,
    pub(super) kind: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadUpdateReq {
    pub(super) thread_id: String,
    pub(super) title: String,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadMembersReq {
    pub(super) thread_id: String,
    pub(super) add: Option<Vec<String>>,
    pub(super) remove: Option<Vec<String>>,
    pub(super) roles: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadDeleteReq {
    pub(super) thread_id: String,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadPinReq {
    pub(super) thread_id: String,
    pub(super) message_id: String,
    pub(super) pinned: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadJoinReq {
    pub(super) thread_id: String,
    pub(super) title: Option<String>,
}

pub(super) async fn chat_threads_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");
    match chat::list_threads(state, limit, cursor) {
        Ok(page) => {
            let self_actor = format!(
                "{}/users/{}",
                state.cfg.public_base_url.trim_end_matches('/'),
                state.cfg.username
            );
            let mut items = Vec::new();
            for thread in page.items {
                let members = state
                    .social
                    .list_chat_members(&thread.thread_id)
                    .unwrap_or_default();
                let peers: Vec<String> = members
                    .iter()
                    .filter(|(actor, _)| actor != &self_actor)
                    .map(|(actor, _)| {
                        actor
                            .trim_end_matches('/')
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .trim_start_matches('@')
                            .to_string()
                    })
                    .filter(|v| !v.is_empty())
                    .collect();
                let peer_actors: Vec<String> = members
                    .iter()
                    .filter(|(actor, _)| actor != &self_actor)
                    .map(|(actor, _)| actor.trim_end_matches('/').to_string())
                    .filter(|v| !v.is_empty())
                    .collect();
                let mut value = serde_json::to_value(&thread).unwrap_or_default();
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("peer_usernames".to_string(), serde_json::json!(peers));
                    obj.insert("peer_actors".to_string(), serde_json::json!(peer_actors));
                }
                items.push(value);
            }
            axum::Json(serde_json::json!({
                "total": page.total,
                "items": items,
                "next": page.next,
            }))
            .into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn chat_thread_create_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadCreateReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let recipients: Vec<String> = input
        .recipients
        .into_iter()
        .map(|a| a.trim().trim_end_matches('/').to_string())
        .filter(|a| !a.is_empty())
        .collect();
    if recipients.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing recipients");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let mut members = recipients;
    if !members.contains(&self_actor) {
        members.push(self_actor.clone());
    }
    members.sort();
    members.dedup();
    let requested_group = input
        .kind
        .as_deref()
        .map(|k| k.trim().eq_ignore_ascii_case("group"))
        .unwrap_or(false);
    let kind = if requested_group || members.len() > 2 {
        "group"
    } else {
        "dm"
    };
    let thread_id = if kind == "dm" {
        chat_dm_thread_id(&members)
    } else {
        format!("urn:fedi3:chat:{}", chat::random_id())
    };
    let title = input
        .title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    if let Err(e) = state
        .social
        .create_chat_thread(&thread_id, kind, title.as_deref())
    {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    if let ("dm", Some(peer)) = (kind, members.iter().find(|actor| *actor != &self_actor)) {
        if let Err(e) = state.social.set_direct_chat(&thread_id, &self_actor, peer) {
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
    } else {
        for actor in &members {
            let role = if actor == &self_actor {
                "owner"
            } else {
                "member"
            };
            let _ = state.social.upsert_chat_member(&thread_id, actor, role);
        }
    }
    // A group only exists locally until it is announced: without this system
    // payload the other members reject the first message as an unknown thread.
    if kind == "group" {
        let payload = chat::ChatPayload {
            op: "system".to_string(),
            text: Some("Group created".to_string()),
            reply_to: None,
            message_id: None,
            status: None,
            thread_id: Some(thread_id.clone()),
            attachments: None,
            action: Some("create_group".to_string()),
            targets: None,
            members: Some(members.clone()),
            title: title.clone(),
            reaction: None,
            emojis: None,
        };
        let env_id = chat::random_id();
        // The creator sees the same notice the members receive.
        let msg = crate::social_db::ChatMessage {
            message_id: env_id.clone(),
            thread_id: thread_id.clone(),
            sender_actor: self_actor.clone(),
            sender_device: state
                .social
                .get_local_meta("chat_device_id")
                .unwrap_or(None)
                .unwrap_or_default(),
            created_at_ms: now_ms(),
            edited_at_ms: None,
            deleted: false,
            body_json: serde_json::to_string(&payload).unwrap_or_default(),
        };
        let _ = state.social.insert_chat_message(&msg);
        let _ = state.social.touch_chat_thread(&thread_id);
        let _ = chat_delivery::dispatch_to_thread(state, &thread_id, &payload, &env_id).await;
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(thread_id.clone()),
    ));
    axum::Json(serde_json::json!({
      "thread_id": thread_id,
      "kind": kind,
      "title": title,
    }))
    .into_response()
}

pub(super) async fn chat_thread_members_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let thread_id = query_text(query, "thread_id").unwrap_or_default();
    if thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let members = match state.social.list_chat_members(&thread_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let items = members
        .into_iter()
        .map(|(actor, role)| serde_json::json!({"actor_id": actor, "role": role}))
        .collect::<Vec<_>>();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

pub(super) async fn chat_thread_pin_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let thread_id = chat_query_value(parts.uri.query().unwrap_or(""), "thread_id");
    if thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    match state.social.get_chat_pin(&thread_id) {
        Ok(Some((message_id, pinned_by, pinned_at_ms))) => {
            let preview = state
                .social
                .get_chat_message_body(&message_id)
                .ok()
                .flatten()
                .and_then(|body| {
                    serde_json::from_str::<chat::ChatPayload>(&body)
                        .ok()
                        .and_then(|p| p.text)
                })
                .unwrap_or_default();
            axum::Json(serde_json::json!({
                "pin": {
                    "message_id": message_id,
                    "pinned_by": pinned_by,
                    "pinned_at_ms": pinned_at_ms,
                    "preview": preview,
                }
            }))
            .into_response()
        }
        Ok(None) => axum::Json(serde_json::json!({"pin": null})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn chat_thread_pin_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadPinReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() || input.message_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let self_actor = local_actor(state);
    let members = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let Some((_, role)) = members
        .iter()
        .find(|(a, _)| a.trim_end_matches('/') == self_actor)
    else {
        return simple(StatusCode::FORBIDDEN, "not a member");
    };
    if role != "owner" && role != "admin" {
        return simple(StatusCode::FORBIDDEN, "owner or admin required");
    }
    match state.social.get_chat_message_thread_id(&input.message_id) {
        Ok(Some(tid)) if tid == input.thread_id => {}
        Ok(_) => return simple(StatusCode::BAD_REQUEST, "message not in thread"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
    let pinned = input.pinned.unwrap_or(true);
    if pinned {
        if let Err(e) = state
            .social
            .set_chat_pin(&input.thread_id, &input.message_id, &self_actor)
        {
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
    } else if let Err(e) = state.social.clear_chat_pin(&input.thread_id) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let action = if pinned { "pin" } else { "unpin" };
    let _ = send_chat_pin(state, &input.thread_id, &input.message_id, action).await;
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("pin".to_string()),
        Some(input.thread_id.clone()),
    ));
    axum::Json(serde_json::json!({"ok": true, "pinned": pinned})).into_response()
}

pub(super) async fn chat_thread_join_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadJoinReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    if chat::is_direct_thread(input.thread_id.trim()) {
        return simple(StatusCode::BAD_REQUEST, "a direct chat has two members");
    }
    let self_actor = local_actor(state);
    let thread_id = input.thread_id.trim().to_string();
    let exists = state.social.chat_thread_exists(&thread_id).unwrap_or(false);
    if exists {
        let members = state
            .social
            .list_chat_members(&thread_id)
            .unwrap_or_default();
        let mut ids = members.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
        let already = ids.iter().any(|a| a.trim_end_matches('/') == self_actor);
        if !already {
            ids.push(self_actor.clone());
            let _ = state
                .social
                .upsert_chat_member(&thread_id, &self_actor, "member");
            send_chat_system(
                state,
                &thread_id,
                &ids,
                "add_member",
                Some(vec![self_actor.clone()]),
                None,
                Some("Joined the group".to_string()),
                Some(ids.clone()),
            )
            .await;
        }
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("thread".to_string()),
            Some(thread_id.clone()),
        ));
        axum::Json(serde_json::json!({
            "ok": true,
            "thread_id": thread_id,
            "created": false,
        }))
        .into_response()
    } else {
        let title = input.title.unwrap_or_else(|| "Gruppo".to_string());
        if let Err(e) = state
            .social
            .create_chat_thread(&thread_id, "group", Some(&title))
        {
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
        let _ = state
            .social
            .upsert_chat_member(&thread_id, &self_actor, "owner");
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("thread".to_string()),
            Some(thread_id.clone()),
        ));
        axum::Json(serde_json::json!({
            "ok": true,
            "thread_id": thread_id,
            "created": true,
        }))
        .into_response()
    }
}

pub(super) async fn chat_thread_update_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadUpdateReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() || input.title.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    if chat::is_direct_thread(input.thread_id.trim()) {
        return simple(StatusCode::BAD_REQUEST, "a direct chat has no name");
    }

    let _ = state
        .social
        .update_chat_thread_title(&input.thread_id, Some(input.title.trim()));
    let members = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let member_ids = members.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    let text = format!("Renamed: {}", input.title.trim());
    send_chat_system(
        state,
        &input.thread_id,
        &member_ids,
        "rename",
        None,
        Some(input.title.trim().to_string()),
        Some(text),
        None,
    )
    .await;
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(input.thread_id.clone()),
    ));
    simple(StatusCode::OK, "ok")
}

pub(super) async fn chat_thread_delete_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadDeleteReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let role = match state
        .social
        .get_chat_member_role(&input.thread_id, &self_actor)
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    if role.is_none() {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    let kind = match state.social.get_chat_thread_kind(&input.thread_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    // A group member who is not the owner cannot delete the thread for everyone;
    // deleting it from their chat list means leaving the group.
    if kind.as_deref() == Some("group") && role.as_deref() != Some("owner") {
        return leave_chat_thread_impl(state, &input.thread_id).await;
    }
    let payload = chat::ChatPayload {
        op: "system".to_string(),
        text: Some("Thread deleted".to_string()),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(input.thread_id.clone()),
        attachments: None,
        action: Some("delete_thread".to_string()),
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
    };
    let env_id = chat::random_id();
    let _sent = if chat::is_direct_thread(&input.thread_id) {
        // Only this account's copy goes: the other person keeps theirs.
        chat_delivery::dispatch(state, &input.thread_id, &[], &payload, &env_id).await
    } else {
        chat_delivery::dispatch_to_thread(state, &input.thread_id, &payload, &env_id).await
    };
    if let Err(e) = state.social.delete_chat_thread(&input.thread_id) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(input.thread_id.clone()),
    ));
    simple(StatusCode::OK, "ok")
}

pub(super) async fn chat_thread_leave_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadDeleteReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let role = match state
        .social
        .get_chat_member_role(&input.thread_id, &self_actor)
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    if role.is_none() {
        // Nothing to tell the others: the account is no longer in the group, only this
        // device still lists it.
        if let Err(e) = state.social.delete_chat_thread(&input.thread_id) {
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("thread".to_string()),
            Some(input.thread_id.clone()),
        ));
        return simple(StatusCode::OK, "ok");
    }
    leave_chat_thread_impl(state, &input.thread_id).await
}

/// Remove the local user from a thread and notify the other members. A direct
/// chat goes only from the devices of this account; for a group the remaining members receive `leave` and promote a new owner when needed.
pub(super) async fn leave_chat_thread_impl(state: &ApState, thread_id: &str) -> Response<Body> {
    let kind = match state.social.get_chat_thread_kind(thread_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let is_group = kind.as_deref() == Some("group");
    let payload = chat::ChatPayload {
        op: "system".to_string(),
        text: Some(if is_group {
            "Left the group".to_string()
        } else {
            "Chat deleted".to_string()
        }),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: Some(if is_group {
            "leave".to_string()
        } else {
            "delete_thread".to_string()
        }),
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
    };
    let env_id = chat::random_id();
    let _sent = if chat::is_direct_thread(thread_id) {
        chat_delivery::dispatch(state, thread_id, &[], &payload, &env_id).await
    } else {
        chat_delivery::dispatch_to_thread(state, thread_id, &payload, &env_id).await
    };
    if let Err(e) = state.social.delete_chat_thread(thread_id) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(thread_id.to_string()),
    ));
    simple(StatusCode::OK, "ok")
}

pub(super) async fn chat_thread_members_post(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadMembersReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }

    let add = input.add.unwrap_or_default();
    let remove = input.remove.unwrap_or_default();
    // The other members refuse the same changes: the lists would no longer agree.
    if chat::is_direct_thread(input.thread_id.trim()) {
        return simple(StatusCode::BAD_REQUEST, "a direct chat has two members");
    }
    let self_actor = local_actor(state);
    if remove.iter().any(|actor| actor != &self_actor) {
        match chat::may_remove_members(&state.social, &input.thread_id, &self_actor) {
            Ok(true) => {}
            Ok(false) => return simple(StatusCode::FORBIDDEN, "owner or admin required"),
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        }
    }
    let current = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let mut current_ids = current.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    current_ids.sort();
    current_ids.dedup();

    let mut new_members = current_ids.clone();
    for a in &add {
        if !new_members.contains(a) {
            new_members.push(a.clone());
        }
    }
    new_members.retain(|m| !remove.contains(m));

    let _ = state
        .social
        .set_chat_members(&input.thread_id, &new_members);

    let mut notify_targets = current_ids.clone();
    for a in &remove {
        if !notify_targets.contains(a) {
            notify_targets.push(a.clone());
        }
    }
    // A newly added member may not know the thread yet: the system message is
    // what creates it on their side, so it has to reach them too.
    for a in &add {
        if !notify_targets.contains(a) {
            notify_targets.push(a.clone());
        }
    }
    let thread_title = state
        .social
        .get_chat_thread_title(&input.thread_id)
        .ok()
        .flatten();
    let text = if !add.is_empty() {
        format!("Added: {}", add.join(", "))
    } else if !remove.is_empty() {
        format!("Removed: {}", remove.join(", "))
    } else {
        "Group updated".to_string()
    };
    send_chat_system(
        state,
        &input.thread_id,
        &notify_targets,
        if !add.is_empty() {
            "add_member"
        } else {
            "remove_member"
        },
        Some(if !add.is_empty() { add } else { remove }),
        thread_title,
        Some(text),
        Some(new_members),
    )
    .await;
    if let Some(roles) = input.roles {
        for (actor, role) in roles {
            let actor = actor.trim().trim_end_matches('/');
            let role = role.trim();
            if actor.is_empty() || role.is_empty() {
                continue;
            }
            let _ = state
                .social
                .upsert_chat_member(&input.thread_id, actor, role);
        }
    }
    simple(StatusCode::OK, "ok")
}

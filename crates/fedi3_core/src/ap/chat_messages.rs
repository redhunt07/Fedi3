/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Chat messages, reactions, receipts and presence.
use super::*;

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatSendReq {
    pub(super) client_message_id: Option<String>,
    pub(super) thread_id: Option<String>,
    pub(super) recipients: Vec<String>,
    pub(super) text: String,
    pub(super) reply_to: Option<String>,
    pub(super) title: Option<String>,
    pub(super) attachments: Option<Vec<chat::ChatAttachment>>,
    #[serde(default)]
    pub(super) emojis: Option<Vec<chat::ChatEmoji>>,
    #[serde(default)]
    pub(super) link_preview: Option<chat::ChatLinkPreview>,
    /// `false` answers as soon as the message is stored. The delivery is then
    /// announced by a `receipt` event.
    pub(super) wait: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatEditReq {
    pub(super) message_id: String,
    pub(super) text: String,
    #[serde(default)]
    pub(super) emojis: Option<Vec<chat::ChatEmoji>>,
    #[serde(default)]
    pub(super) link_preview: Option<chat::ChatLinkPreview>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatDeleteReq {
    pub(super) message_id: String,
    /// Only on the devices of this account.
    #[serde(default)]
    pub(super) for_me: bool,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatSeenReq {
    pub(super) thread_id: String,
    pub(super) message_id: String,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatStatusReq {
    pub(super) message_ids: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatTypingReq {
    pub(super) thread_id: String,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct PresenceReq {
    pub(super) status: String,
    /// Answer only after the contacts were told: the app is about to stop the core.
    #[serde(default)]
    pub(super) wait: bool,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatReactReq {
    pub(super) message_id: String,
    pub(super) reaction: String,
    pub(super) remove: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatReactionsReq {
    pub(super) message_ids: Vec<String>,
}

/// Older than this, somebody has stopped writing. Clocks may differ a little.
const TYPING_MAX_AGE_MS: i64 = 60_000;

/// Whether the open chats hear that the sender of `env` is writing in `thread_id`: only
/// about another member of that chat, and only while it is true.
fn typing_is_shown(state: &ApState, env: &chat::ChatEnvelope, thread_id: &str) -> bool {
    let sender = env.sender_actor.trim_end_matches('/');
    now_ms().saturating_sub(env.created_at_ms) <= TYPING_MAX_AGE_MS
        && sender != local_actor(state).trim_end_matches('/')
        && state
            .social
            .list_chat_members(thread_id)
            .unwrap_or_default()
            .iter()
            .any(|(actor, _role)| actor.trim_end_matches('/') == sender)
}

pub(super) async fn chat_inbox_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (_parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let env: chat::ChatEnvelope = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid envelope"),
    };
    let payload = match chat::decrypt_envelope(state, &env).await {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_REQUEST, &format!("decrypt failed: {e}")),
    };
    if is_blocked_actor(state, &env.sender_actor) {
        // Same answer as always: the sender must not learn about the block.
        return simple(StatusCode::OK, "ok");
    }
    if payload.op == "typing" {
        let thread_id = payload.thread_id.as_deref().unwrap_or(&env.thread_id);
        if typing_is_shown(state, &env, thread_id) {
            let ty = format!("typing:{}", env.sender_actor);
            let _ =
                state
                    .ui_events
                    .send(UiEvent::new("chat", Some(ty), Some(thread_id.to_string())));
        }
        return simple(StatusCode::OK, "ok");
    }
    if payload.op == "presence" {
        // A mailbox can deliver it long after it was true. Clocks may differ a little.
        if now_ms().saturating_sub(env.created_at_ms) > 5 * 60 * 1000 {
            return simple(StatusCode::OK, "ok");
        }
        let status = payload
            .status
            .as_deref()
            .unwrap_or("online")
            .trim()
            .to_lowercase();
        let status = if matches!(status.as_str(), "online" | "busy" | "afk" | "offline") {
            status
        } else {
            "online".to_string()
        };
        if let Err(e) =
            state
                .social
                .upsert_actor_presence(&env.sender_actor, &env.sender_device, &status)
        {
            return simple(StatusCode::BAD_GATEWAY, &format!("presence db error: {e}"));
        }
        let _ = state.ui_events.send(UiEvent::new(
            "presence",
            Some(status),
            Some(env.sender_actor.clone()),
        ));
        return simple(StatusCode::OK, "ok");
    }
    match crate::chat_groups::from_unknown_member(state, &env, &payload) {
        Ok(false) => {}
        Ok(true) => {
            return match crate::chat_groups::defer(state, &env) {
                Ok(()) => simple(StatusCode::OK, "ok"),
                Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e}")),
            }
        }
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e}")),
    }
    if let Err(e) = chat::store_incoming_payload(state, &env, &payload).await {
        return simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e}"));
    }

    if chat::is_ephemeral(&payload) {
        // Nothing was stored in a thread: open chats have nothing to reload.
        return simple(StatusCode::OK, "ok");
    }
    if chat::was_refused(&state.social, &env, &payload).unwrap_or(false) {
        // Same answer as always, as for a block.
        return simple(StatusCode::OK, "ok");
    }

    if payload.op == "message" {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some(chat::message_event(state, &env, "message").to_string()),
            Some(env.thread_id.clone()),
        ));
        // Storage succeeded: acknowledge it now. Receipt delivery must not
        // delay the response or depend on the sender finishing its request.
        let state = state.clone();
        let env = env.clone();
        tokio::spawn(async move {
            if let Err(e) = send_chat_receipt(&state, &env, "delivered").await {
                warn!(error=%e, "chat delivery receipt failed");
            }
        });
    } else if payload.op == "react" || payload.op == crate::private_posts::OP {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some(payload.op.clone()),
            Some(env.thread_id.clone()),
        ));
    } else if payload.op == "call" {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("call".to_string()),
            Some(env.thread_id.clone()),
        ));
    } else if payload.op == "system" {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some(chat::message_event(state, &env, "system").to_string()),
            Some(env.thread_id.clone()),
        ));
    } else if payload.op == "receipt" {
        // A receipt only changes message status. Wake the sender's open thread
        // so its ticks refresh immediately instead of waiting for a reload.
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("receipt".to_string()),
            Some(env.thread_id.clone()),
        ));
    }

    simple(StatusCode::OK, "ok")
}

pub(super) async fn chat_thread_messages_get(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let path = parts.uri.path();
    let thread_id_raw = path.strip_prefix("/_fedi3/chat/threads/").unwrap_or("");
    let thread_id = url_decode(thread_id_raw);
    if thread_id.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");
    match chat::list_messages(state, &thread_id, limit, cursor) {
        Ok(page) => axum::Json(serde_json::json!({
            "total": page.total,
            "items": page.items,
            "next": page.next,
        }))
        .into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn chat_send_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatSendReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.client_message_id.as_ref().is_some_and(|id| {
        id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }) {
        return simple(StatusCode::BAD_REQUEST, "invalid client message id");
    }
    let has_attachments = input
        .attachments
        .as_ref()
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    if input.text.trim().is_empty() && !has_attachments {
        return simple(StatusCode::BAD_REQUEST, "empty text");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    if let Some(id) = input.thread_id.as_deref() {
        // The others would drop it without a word.
        if let Ok(Some(group)) = state.social.chat_group(id) {
            if group.role(&self_actor).is_none() {
                return simple(StatusCode::FORBIDDEN, "not a member");
            }
            if !group.allows(&self_actor, |r| r.send) {
                return simple(StatusCode::FORBIDDEN, "only administrators can write");
            }
        }
    }
    let mut members = if let Some(id) = input.thread_id.as_deref() {
        state
            .social
            .list_chat_members(id)
            .unwrap_or_default()
            .into_iter()
            .map(|(actor, _role)| actor)
            .collect::<Vec<_>>()
    } else {
        input.recipients.clone()
    };
    if members.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing recipients");
    }
    if !members.contains(&self_actor) {
        members.push(self_actor.clone());
    }
    members.sort();
    members.dedup();

    let request_id = input
        .client_message_id
        .as_ref()
        .map(|id| fedi3_protocol::receipts::sha256(format!("{self_actor}:{id}").as_bytes()));
    let (thread_id, kind) = if let Some(id) = input.thread_id.as_deref() {
        (id.to_string(), "group".to_string())
    } else if members.len() == 2 {
        (chat_dm_thread_id(&members), "dm".to_string())
    } else {
        (
            format!(
                "urn:fedi3:chat:{}",
                request_id.clone().unwrap_or_else(chat::random_id)
            ),
            "group".to_string(),
        )
    };

    if kind == "dm" {
        let peer = members
            .iter()
            .find(|actor| *actor != &self_actor)
            .unwrap_or(&self_actor);
        let _ = state.social.set_direct_chat(&thread_id, &self_actor, peer);
    } else if input.thread_id.is_none() {
        let _ = state
            .social
            .create_chat_thread(&thread_id, &kind, input.title.as_deref());
        // A retry with the same request id finds the group that it made before.
        if !matches!(state.social.chat_group(&thread_id), Ok(Some(g)) if !g.members.is_empty()) {
            if let Err(e) = announce_new_group(state, &thread_id, &members, "Group created").await {
                return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
            }
        }
    }

    let message_id = format!(
        "urn:fedi3:chat:msg:{}",
        request_id.unwrap_or_else(chat::random_id)
    );
    let payload = chat::ChatPayload {
        op: "message".to_string(),
        text: Some(input.text.clone()),
        reply_to: input.reply_to.clone(),
        message_id: None,
        status: None,
        thread_id: Some(thread_id.clone()),
        attachments: input.attachments.clone(),
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: input.emojis.clone(),
        link_preview: input.link_preview.clone(),
    };

    let msg = crate::social_db::ChatMessage {
        message_id: message_id.clone(),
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
    if let Err(error) = state.social.accept_outgoing_chat(&msg, &members) {
        warn!(%error, "chat acceptance failed");
        return simple(
            StatusCode::CONFLICT,
            "message could not be accepted; retry with the same request id",
        );
    }
    let recipients = members.iter().filter(|actor| **actor != self_actor).count();
    // Preserve immediate delivery counts for fast peers, but never wait for a
    // slow remote server beyond this local acknowledgement budget.
    let budget = if input.wait.unwrap_or(true) { 2 } else { 0 };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(budget);
    let sent = loop {
        let sent = state
            .social
            .list_chat_message_statuses(std::slice::from_ref(&message_id))
            .unwrap_or_default()
            .iter()
            .filter(|(_, actor, status, _)| {
                actor != &self_actor && matches!(status.as_str(), "sent" | "delivered" | "read")
            })
            .count();
        if sent >= recipients || tokio::time::Instant::now() >= deadline {
            break sent;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let queued = recipients.saturating_sub(sent);

    axum::Json(serde_json::json!({
        "ok": true,
        "accepted": true,
        "thread_id": thread_id,
        "message_id": message_id,
        "sent": sent,
        "queued": queued
    }))
    .into_response()
}

pub(super) async fn chat_react_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatReactReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let message_id = input.message_id.trim();
    let reaction = input.reaction.trim();
    if message_id.is_empty() || reaction.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let remove = input.remove.unwrap_or(false);
    if remove {
        let _ = state
            .social
            .remove_chat_reaction(message_id, &self_actor, reaction);
    } else {
        let _ = state
            .social
            .add_chat_reaction(message_id, &self_actor, reaction);
    }
    let Some(thread_id) = state
        .social
        .get_chat_message_thread_id(message_id)
        .unwrap_or(None)
    else {
        return simple(StatusCode::OK, "ok");
    };
    let members = state
        .social
        .list_chat_members(&thread_id)
        .unwrap_or_default();
    let member_ids = members.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    let payload = chat::ChatPayload {
        op: "react".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(message_id.to_string()),
        status: None,
        thread_id: Some(thread_id.clone()),
        attachments: None,
        action: Some(if remove {
            "remove".to_string()
        } else {
            "add".to_string()
        }),
        targets: None,
        members: None,
        title: None,
        reaction: Some(reaction.to_string()),
        emojis: None,
        link_preview: None,
    };
    let sent =
        chat_delivery::dispatch(state, &thread_id, &member_ids, &payload, &chat::random_id())
            .await
            .sent;
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("react".to_string()),
        Some(thread_id),
    ));
    axum::Json(serde_json::json!({ "ok": true, "sent": sent })).into_response()
}

pub(super) async fn chat_reactions_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 128 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatReactionsReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_ids.is_empty() {
        return axum::Json(serde_json::json!({ "items": [] })).into_response();
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let rows = match state
        .social
        .list_chat_reactions(&input.message_ids, &self_actor)
    {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_GATEWAY, "list reactions failed"),
    };
    let mut map: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
    for (message_id, reaction, count, me) in rows {
        map.entry(message_id)
            .or_default()
            .push(serde_json::json!({ "reaction": reaction, "count": count, "me": me }));
    }
    let items = map
        .into_iter()
        .map(|(message_id, reactions)| serde_json::json!({ "message_id": message_id, "reactions": reactions }))
        .collect::<Vec<_>>();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

pub fn chat_dm_thread_id(members: &[String]) -> String {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    for (idx, member) in members.iter().enumerate() {
        if idx > 0 {
            hasher.update(b"|");
        }
        hasher.update(member.as_bytes());
    }
    let hash = hasher.finalize();
    let mut out = String::with_capacity(hash.len() * 2);
    for b in hash {
        out.push_str(&format!("{b:02x}"));
    }
    format!("urn:fedi3:chat:dm:{out}")
}

pub(super) async fn chat_edit_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatEditReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_id.trim().is_empty() || input.text.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let meta = match state.social.get_chat_message_meta(&input.message_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let Some((sender, deleted)) = meta else {
        return simple(StatusCode::NOT_FOUND, "message not found");
    };
    if sender != self_actor {
        return simple(StatusCode::FORBIDDEN, "not owner");
    }
    if deleted {
        return simple(StatusCode::CONFLICT, "message deleted");
    }
    let payload = chat::ChatPayload {
        op: "edit".to_string(),
        text: Some(input.text.clone()),
        reply_to: None,
        message_id: Some(input.message_id.clone()),
        status: None,
        thread_id: None,
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: input.emojis.clone(),
        link_preview: input.link_preview.clone(),
    };
    let _ = state.social.update_chat_message_edit(
        &input.message_id,
        &serde_json::to_string(&payload).unwrap_or_default(),
    );
    if let Ok(Some(thread_id)) = state.social.get_chat_message_thread_id(&input.message_id) {
        let env_id = chat::random_id();
        let _sent = chat_delivery::dispatch_to_thread(state, &thread_id, &payload, &env_id).await;
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("edit".to_string()),
            Some(thread_id),
        ));
    }
    simple(StatusCode::OK, "ok")
}

pub(super) async fn chat_delete_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatDeleteReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing message_id");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let meta = match state.social.get_chat_message_meta(&input.message_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let Some((sender, deleted)) = meta else {
        return simple(StatusCode::NOT_FOUND, "message not found");
    };
    let thread_id = match state.social.get_chat_message_thread_id(&input.message_id) {
        Ok(v) => v.unwrap_or_default(),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    if input.for_me {
        return hide_for_me(state, &thread_id, Some(input.message_id)).await;
    }
    let group = state.social.chat_group(&thread_id).ok().flatten();
    if sender != self_actor && !group.is_some_and(|g| g.manages(&self_actor)) {
        return simple(StatusCode::FORBIDDEN, "not owner");
    }
    if deleted {
        return simple(StatusCode::CONFLICT, "message deleted");
    }
    // Delete-for-everyone stays available after the message was read: the
    // recipients already render it, and the delete payload removes it there.
    let _ = state.social.mark_chat_message_deleted(&input.message_id);
    if let Ok(Some(thread_id)) = state.social.get_chat_message_thread_id(&input.message_id) {
        let payload = chat::ChatPayload {
            op: "delete".to_string(),
            text: None,
            reply_to: None,
            message_id: Some(input.message_id.clone()),
            status: None,
            thread_id: Some(thread_id.clone()),
            attachments: None,
            action: None,
            targets: None,
            members: None,
            title: None,
            reaction: None,
            emojis: None,
            link_preview: None,
        };
        let env_id = chat::random_id();
        let _sent = chat_delivery::dispatch_to_thread(state, &thread_id, &payload, &env_id).await;
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("delete".to_string()),
            Some(thread_id),
        ));
    }
    simple(StatusCode::OK, "ok")
}

pub(super) async fn chat_seen_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatSeenReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() || input.message_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let members = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let payload = chat::ChatPayload {
        op: "receipt".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(input.message_id.clone()),
        status: Some("seen".to_string()),
        thread_id: Some(input.thread_id.clone()),
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    };
    // Remember locally that this account has read the thread up to here, so
    // the state survives a reopen without waiting for the network.
    let _ = state.social.mark_chat_seen_through(
        &input.thread_id,
        &input.message_id,
        &self_actor,
        now_ms(),
    );
    // Delivery resolves peers and bundles for every member and can take
    // seconds: the open chat must not wait for it.
    let state = state.clone();
    tokio::spawn(async move {
        let members: Vec<String> = members.into_iter().map(|(actor, _role)| actor).collect();
        chat_delivery::dispatch_once(
            &state,
            &input.thread_id,
            &members,
            &payload,
            &input.message_id,
        )
        .await;
    });
    simple(StatusCode::OK, "ok")
}

/// Tells the other members that this account is writing. The answer does not wait for them.
pub(super) async fn chat_typing_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 16 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatTypingReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let state = state.clone();
    tokio::spawn(async move {
        chat_delivery::send_typing(&state, &input.thread_id).await;
    });
    simple(StatusCode::OK, "ok")
}

pub(super) async fn chat_status_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatStatusReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_ids.is_empty() {
        return axum::Json(serde_json::json!({"items": []})).into_response();
    }
    let statuses = match state.social.list_chat_message_statuses(&input.message_ids) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let mut items = Vec::new();
    for (message_id, actor_id, status, updated_at_ms) in statuses {
        items.push(serde_json::json!({
            "message_id": message_id,
            "actor_id": actor_id,
            "status": status,
            "updated_at_ms": updated_at_ms,
        }));
    }
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

pub(super) async fn presence_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let rows = match state.social.list_actor_presence() {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let mut items = Vec::new();
    for (actor_id, status, updated_at_ms) in rows {
        items.push(serde_json::json!({
            "actor_id": actor_id,
            "status": status,
            "updated_at_ms": updated_at_ms,
        }));
    }
    axum::Json(serde_json::json!({
        "self_actor": self_actor,
        // A live or a call on another device of the account.
        "self_busy_elsewhere": !state.devices.remote().is_empty(),
        "items": items,
    }))
    .into_response()
}

/// Longest time a closing app waits for its contacts to learn it.
pub(super) const PRESENCE_GOODBYE_LIMIT: Duration = Duration::from_secs(3);

pub(super) async fn presence_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: PresenceReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let status = input.status.trim().to_lowercase();
    if !matches!(status.as_str(), "online" | "busy" | "afk" | "offline") {
        return simple(StatusCode::BAD_REQUEST, "invalid presence status");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    if let Err(e) = state.social.upsert_actor_presence(&self_actor, "", &status) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let st = state.clone();
    let actor = self_actor.clone();
    let status_for_broadcast = status.clone();
    let broadcast = tokio::spawn(async move {
        let _ = chat_delivery::broadcast_presence(&st, &actor, &status_for_broadcast).await;
    });
    if input.wait {
        let _ = tokio::time::timeout(PRESENCE_GOODBYE_LIMIT, broadcast).await;
    }
    axum::Json(serde_json::json!({
        "actor_id": self_actor,
        "status": status,
    }))
    .into_response()
}

pub(super) async fn chat_search_all_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = chat_query_value(query, "q");
    let limit = chat_query_value(query, "limit")
        .parse::<u32>()
        .unwrap_or(50);
    if q.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing q");
    }
    let self_actor = local_actor(state);
    match state
        .social
        .search_all_chat_messages(&self_actor, q.trim(), limit)
    {
        Ok(items) => {
            let items = items
                .into_iter()
                .map(|(m, kind, title)| {
                    let text = serde_json::from_str::<chat::ChatPayload>(&m.body_json)
                        .ok()
                        .and_then(|p| p.text)
                        .unwrap_or_default();
                    serde_json::json!({
                        "message_id": m.message_id,
                        "thread_id": m.thread_id,
                        "thread_kind": kind,
                        "thread_title": title,
                        "sender_actor": m.sender_actor,
                        "created_at_ms": m.created_at_ms,
                        "text": text,
                    })
                })
                .collect::<Vec<_>>();
            axum::Json(serde_json::json!({"items": items})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn chat_thread_search_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let thread_id = chat_query_value(query, "thread_id");
    let q = chat_query_value(query, "q");
    let limit = chat_query_value(query, "limit")
        .parse::<u32>()
        .unwrap_or(50);
    if thread_id.trim().is_empty() || q.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id or q");
    }
    let self_actor = local_actor(state);
    let members = state
        .social
        .list_chat_members(&thread_id)
        .unwrap_or_default();
    if !members
        .iter()
        .any(|(a, _)| a.trim_end_matches('/') == self_actor)
    {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    match state
        .social
        .search_chat_messages(&thread_id, q.trim(), limit)
    {
        Ok(items) => {
            let items = items
                .into_iter()
                .map(|m| {
                    serde_json::json!({
                        "message_id": m.message_id,
                        "thread_id": m.thread_id,
                        "sender_actor": m.sender_actor,
                        "sender_device": m.sender_device,
                        "created_at_ms": m.created_at_ms,
                        "edited_at_ms": m.edited_at_ms,
                        "deleted": m.deleted,
                        "body_json": m.body_json,
                    })
                })
                .collect::<Vec<_>>();
            axum::Json(serde_json::json!({"items": items})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) fn chat_query_value(query: &str, key: &str) -> String {
    query_text(query, key).unwrap_or_default()
}

pub(super) async fn send_chat_pin(
    state: &ApState,
    thread_id: &str,
    message_id: &str,
    action: &str,
) -> u32 {
    let members = state
        .social
        .list_chat_members(thread_id)
        .unwrap_or_default()
        .into_iter()
        .map(|(a, _)| a)
        .collect::<Vec<_>>();
    if members.is_empty() {
        return 0;
    }
    let envelope_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
    let payload = chat::ChatPayload {
        op: "pin".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(message_id.to_string()),
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: Some(action.to_string()),
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    };
    let outcome = chat_delivery::dispatch_to_thread(state, thread_id, &payload, &envelope_id).await;
    outcome.sent.saturating_add(outcome.queued)
}

pub(crate) async fn send_chat_receipt(
    state: &ApState,
    env: &chat::ChatEnvelope,
    status: &str,
) -> anyhow::Result<()> {
    let payload = chat::ChatPayload {
        op: "receipt".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(env.message_id.clone()),
        status: Some(status.to_string()),
        thread_id: Some(env.thread_id.clone()),
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    };
    // Receipts are locally originated payloads: sync them so every linked client sees
    // the same message status. This stays best-effort and never fails the receipt itself.
    chat::self_sync_chat_payload(state, &env.thread_id, &payload, &env.message_id).await;
    let peer_id = env.sender_peer_id.trim();
    if peer_id.is_empty() {
        return Ok(());
    }
    let receipt_env = chat_delivery::seal(
        state,
        peer_id,
        &env.sender_actor,
        &env.thread_id,
        &payload,
        &env.message_id,
    )
    .await?;
    chat::send_envelope_to_peer(state, peer_id, &env.sender_actor, &receipt_env)
        .await
        .map(|_| ())?;
    Ok(())
}

/// Takes one message, or all of them, off the devices of this account.
pub(super) async fn hide_for_me(
    state: &ApState,
    thread_id: &str,
    message_id: Option<String>,
) -> Response<Body> {
    let mut payload = ChatNotice::new("", "").payload(thread_id);
    payload.op = chat::HIDE.to_string();
    (payload.text, payload.action) = (None, None);
    payload.status = message_id.is_none().then(|| now_ms().to_string());
    payload.message_id = message_id;
    if let Err(e) = chat::hide(&state.social, thread_id, &payload) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("delete".to_string()),
        Some(thread_id.to_string()),
    ));
    let (state, thread_id) = (state.clone(), thread_id.to_string());
    tokio::spawn(async move {
        chat_delivery::dispatch(&state, &thread_id, &[], &payload, &chat::random_id()).await;
    });
    simple(StatusCode::OK, "ok")
}

/// Something that happened in a group, shown between its messages.
pub(super) struct ChatNotice {
    /// Made when missing.
    pub id: Option<String>,
    pub action: String,
    /// For the versions that do not know the action.
    pub text: String,
    pub targets: Option<Vec<String>>,
    pub title: Option<String>,
    pub members: Option<Vec<String>>,
    /// When it happened: a member who was away gets the notice later.
    pub at: i64,
}

impl ChatNotice {
    pub(super) fn new(action: &str, text: &str) -> Self {
        Self {
            id: None,
            action: action.to_string(),
            text: text.to_string(),
            targets: None,
            title: None,
            members: None,
            at: now_ms(),
        }
    }

    pub(super) fn payload(self, thread_id: &str) -> chat::ChatPayload {
        chat::ChatPayload {
            op: "system".to_string(),
            text: Some(self.text),
            reply_to: None,
            message_id: None,
            status: Some(self.at.to_string()),
            thread_id: Some(thread_id.to_string()),
            attachments: None,
            action: Some(self.action),
            targets: self.targets,
            members: self.members,
            title: self.title,
            reaction: None,
            emojis: None,
            link_preview: None,
        }
    }
}

/// Longest time the app waits for the members to be told. The rest goes on without it.
const NOTICE_LIMIT: Duration = Duration::from_secs(2);

pub(super) async fn in_time(work: impl std::future::Future<Output = ()> + Send + 'static) {
    let _ = tokio::time::timeout(NOTICE_LIMIT, tokio::spawn(work)).await;
}

/// Records a notice in the thread, sends it to `to` and then the state of the group to its
/// members.
pub(super) async fn send_chat_notice(
    state: &ApState,
    thread_id: &str,
    to: Vec<String>,
    notice: ChatNotice,
) {
    let message_id = notice
        .id
        .clone()
        .unwrap_or_else(|| format!("urn:fedi3:chat:msg:{}", chat::random_id()));
    let payload = notice.payload(thread_id);
    let msg = crate::social_db::ChatMessage {
        message_id: message_id.clone(),
        thread_id: thread_id.to_string(),
        sender_actor: local_actor(state),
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
    let _ = state.social.touch_chat_thread(thread_id);
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(thread_id.to_string()),
    ));
    let (state, thread_id) = (state.clone(), thread_id.to_string());
    in_time(async move {
        chat_delivery::dispatch(&state, &thread_id, &to, &payload, &message_id).await;
        crate::chat_groups::broadcast(&state, &thread_id).await;
    })
    .await;
}

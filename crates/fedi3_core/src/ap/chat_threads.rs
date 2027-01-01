/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Creation, membership and settings of chat threads.
use super::*;
use crate::chat_groups;
use crate::social_db::{GroupRules, GroupState, ADMIN, MEMBER, OWNER};

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadCreateReq {
    pub(super) title: Option<String>,
    pub(super) recipients: Vec<String>,
    pub(super) kind: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadUpdateReq {
    pub(super) thread_id: String,
    pub(super) title: Option<String>,
    pub(super) about: Option<String>,
    /// An attachment as in a message. `null` or `{}` takes the picture away.
    #[serde(default, deserialize_with = "present")]
    pub(super) photo: Option<serde_json::Value>,
    pub(super) rules: Option<GroupRules>,
}

/// Tells a field that is `null` from one that is missing.
fn present<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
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
    /// Secret of the invitation link.
    #[serde(default)]
    pub(super) key: String,
    /// Members named by the link, who can let this account in.
    #[serde(default)]
    pub(super) by: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct ChatThreadInviteReq {
    pub(super) thread_id: String,
    /// Makes a new link: the one before stops working.
    #[serde(default)]
    pub(super) reset: bool,
}

/// Longest name and description of a group, as in Telegram.
const MAX_TITLE_CHARS: usize = 128;
const MAX_ABOUT_CHARS: usize = 255;
/// The app shows more than these as "99+".
const MAX_UNREAD: u32 = 100;

fn db_error(e: anyhow::Error) -> Response<Body> {
    simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"))
}

async fn json_body<T: serde::de::DeserializeOwned>(
    state: &ApState,
    req: Request<Body>,
) -> Result<T, Response<Body>> {
    let (parts, body) = req.into_parts();
    require_internal(state, &parts.headers)?;
    let bytes = axum::body::to_bytes(body, 256 * 1024)
        .await
        .map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid body"))?;
    serde_json::from_slice(&bytes).map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid json"))
}

/// The group `thread_id`, when this account is in it.
fn own_group(state: &ApState, thread_id: &str) -> Result<GroupState, Response<Body>> {
    if thread_id.is_empty() {
        return Err(simple(StatusCode::BAD_REQUEST, "missing thread_id"));
    }
    // The other members refuse the same changes: the lists would no longer agree.
    if chat::is_direct_thread(thread_id) {
        return Err(simple(
            StatusCode::BAD_REQUEST,
            "a direct chat is not a group",
        ));
    }
    let group = state
        .social
        .chat_group(thread_id)
        .map_err(db_error)?
        .ok_or_else(|| simple(StatusCode::NOT_FOUND, "no such group"))?;
    if group.role(&local_actor(state)).is_none() {
        return Err(simple(StatusCode::FORBIDDEN, "not a member"));
    }
    Ok(group)
}

fn member_ids(group: &GroupState) -> Vec<String> {
    group.members.iter().map(|m| m.actor.clone()).collect()
}

/// Sends a new group to its members. The notice is what creates it on their devices:
/// without it they refuse the first message as one of an unknown thread.
pub(super) async fn announce_new_group(
    state: &ApState,
    thread_id: &str,
    members: &[String],
    text: &str,
) -> anyhow::Result<()> {
    let me = local_actor(state);
    let now = now_ms();
    let group = state.social.change_chat_group(thread_id, |g| {
        for actor in members {
            g.set_member(actor, MEMBER, now);
        }
        g.set_owner(&me, true, now);
        g.info_at = now;
    })?;
    if members.iter().all(|actor| *actor == me) {
        // Notes of the user to themselves.
        return Ok(());
    }
    send_chat_notice(
        state,
        thread_id,
        members.to_vec(),
        ChatNotice {
            members: Some(members.to_vec()),
            title: group.and_then(|g| g.title),
            at: now,
            ..ChatNotice::new("create_group", text)
        },
    )
    .await;
    Ok(())
}

/// Adds people to a group and tells everybody. `id` is for a notice that more devices may
/// send. Who is in already gets the notice again: theirs may have been lost.
pub(crate) async fn add_group_members(
    state: &ApState,
    thread_id: &str,
    targets: Vec<String>,
    id: Option<String>,
) {
    let changed = chat_groups::change(state, thread_id, |g| {
        for actor in &targets {
            if g.role(actor).is_none() {
                g.set_member(actor, MEMBER, g.later(actor));
            }
        }
    });
    let Ok(Some(group)) = changed else {
        return;
    };
    let notice = ChatNotice {
        id,
        members: Some(member_ids(&group)),
        title: group.title.clone(),
        at: times(&group, &targets),
        targets: Some(targets.clone()),
        ..ChatNotice::new("add_member", &format!("Added: {}", targets.join(", ")))
    };
    send_chat_notice(state, thread_id, member_ids(&group), notice).await;
}

/// The time that the entries of `actors` got.
fn times(group: &GroupState, actors: &[String]) -> i64 {
    let of = |actor: &String| {
        let actor = actor.trim_end_matches('/');
        let members = group.members.iter().map(|m| (&m.actor, m.at));
        let mut all = members.chain(group.former.iter().map(|m| (&m.actor, m.at)));
        all.find(|(known, _)| *known == actor).map(|(_, at)| at)
    };
    actors.iter().filter_map(of).max().unwrap_or_else(now_ms)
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
                    let unread = state.social.count_unread_chat_messages(
                        &thread.thread_id,
                        &self_actor,
                        MAX_UNREAD,
                    );
                    obj.insert("unread".to_string(), unread.unwrap_or(0).into());
                    if let Ok(Some(group)) = state.social.chat_group(&thread.thread_id) {
                        obj.insert("photo".to_string(), serde_json::json!(group.photo));
                        let member = group.role(&self_actor).is_some();
                        obj.insert("member".to_string(), member.into());
                    }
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
    } else if let Err(e) = announce_new_group(state, &thread_id, &members, "Group created").await {
        return db_error(e);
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
    let group = match state.social.chat_group(&thread_id) {
        Ok(v) => v,
        Err(e) => return db_error(e),
    };
    let me = local_actor(state);
    let group = group.map(|g| {
        if g.role(&me).is_some() {
            // Whoever looks at the list wants the right one.
            chat_groups::refresh(state, &thread_id);
        }
        serde_json::json!({
            "title": g.title,
            "about": g.about,
            "photo": g.photo,
            "rules": g.rules,
            "role": g.role(&me),
            "owner": g.owner(),
            "link": (!g.invite.is_empty()).then(|| invite_link(&g, &me)),
            "can_send": g.allows(&me, |r| r.send),
            "can_add": g.allows(&me, |r| r.add),
            "can_edit": g.allows(&me, |r| r.info),
            "can_pin": g.allows(&me, |r| r.pin),
            "can_manage": g.role(&me).is_some() && (g.manages(&me) || g.owner().is_none()),
        })
    });
    axum::Json(serde_json::json!({ "items": items, "group": group })).into_response()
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
    if !members
        .iter()
        .any(|(a, _)| a.trim_end_matches('/') == self_actor)
    {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    // In a chat between two people both may.
    if let Ok(Some(group)) = state.social.chat_group(&input.thread_id) {
        if !group.allows(&self_actor, |r| r.pin) {
            return simple(StatusCode::FORBIDDEN, "owner or admin required");
        }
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

/// Enters a group through its invitation link. The members named there let this account
/// in, when one of their devices is reached.
pub(super) async fn chat_thread_join_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ChatThreadJoinReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let thread_id = input.thread_id.trim();
    if thread_id.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    if chat::is_direct_thread(thread_id) {
        return simple(StatusCode::BAD_REQUEST, "a direct chat has two members");
    }
    let me = local_actor(state);
    let group = match state.social.chat_group(thread_id) {
        Ok(v) => v,
        Err(e) => return db_error(e),
    };
    let joined = group.is_some_and(|g| g.role(&me).is_some());
    if !joined {
        let mut by: Vec<String> = input
            .by
            .iter()
            .map(|a| a.trim().trim_end_matches('/').to_string())
            .filter(|a| !a.is_empty() && *a != me)
            .take(8)
            .collect();
        by.dedup();
        if input.key.trim().is_empty() || by.is_empty() {
            return simple(StatusCode::BAD_REQUEST, "incomplete link");
        }
        if let Err(e) = chat_groups::request_join(state, thread_id, input.key.trim(), by) {
            return db_error(e);
        }
    }
    axum::Json(serde_json::json!({ "thread_id": thread_id, "joined": joined })).into_response()
}

/// The link names who made it and the owner: one of the two is enough to enter.
fn invite_link(group: &GroupState, me: &str) -> String {
    let mut by = vec![me];
    by.extend(group.owner().filter(|owner| *owner != me));
    let by: String = by
        .iter()
        .map(|actor| format!("by={}&", urlencoding::encode(actor)))
        .collect();
    format!(
        "fedi3://chat/{}?{by}key={}",
        urlencoding::encode(&group.thread_id),
        group.invite
    )
}

pub(super) async fn chat_thread_invite_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ChatThreadInviteReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let thread_id = input.thread_id.trim();
    let mut group = match own_group(state, thread_id) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let me = local_actor(state);
    if !group.allows(&me, |r| r.add) || (input.reset && !group.allows(&me, |_| false)) {
        return simple(StatusCode::FORBIDDEN, "owner or admin required");
    }
    if group.invite.is_empty() || input.reset {
        let changed = chat_groups::change(state, thread_id, |g| {
            g.invite = chat::random_id();
            g.invite_at = now_ms().max(g.invite_at + 1);
        });
        group = match changed {
            Ok(Some(g)) => g,
            Ok(None) => return simple(StatusCode::NOT_FOUND, "no such group"),
            Err(e) => return db_error(e),
        };
        let (state, thread_id) = (state.clone(), thread_id.to_string());
        tokio::spawn(async move { chat_groups::broadcast(&state, &thread_id).await });
    }
    axum::Json(serde_json::json!({ "link": invite_link(&group, &me) })).into_response()
}

/// Changes the name, the description, the picture or the permissions of a group.
pub(super) async fn chat_thread_update_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ChatThreadUpdateReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let thread_id = input.thread_id.trim();
    let group = match own_group(state, thread_id) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let me = local_actor(state);
    let cut = |text: String, max: usize| text.trim().chars().take(max).collect::<String>();
    let title = input.title.map(|t| cut(t, MAX_TITLE_CHARS));
    let about = input.about.map(|t| cut(t, MAX_ABOUT_CHARS));
    if title.as_deref() == Some("") {
        return simple(StatusCode::BAD_REQUEST, "missing title");
    }
    let photo = match input.photo {
        None => None,
        Some(v) if v.is_null() || v.as_object().is_some_and(|o| o.is_empty()) => Some(None),
        Some(v) => match serde_json::from_value::<chat::ChatAttachment>(v) {
            Ok(a) if a.media_type.starts_with("image/") => Some(serde_json::to_value(a).ok()),
            _ => return simple(StatusCode::BAD_REQUEST, "the photo must be an image"),
        },
    };
    let title = title.filter(|t| group.title.as_deref() != Some(t));
    let about = about.filter(|t| *t != group.about);
    let photo = photo.filter(|p| *p != group.photo);
    let rules = input.rules.filter(|r| *r != group.rules);
    let info = title.is_some() || about.is_some() || photo.is_some();
    if info && !group.allows(&me, |r| r.info) || rules.is_some() && !group.allows(&me, |_| false) {
        return simple(StatusCode::FORBIDDEN, "owner or admin required");
    }
    let mut at = now_ms();
    let changed = chat_groups::change(state, thread_id, |g| {
        if info {
            at = at.max(g.info_at + 1);
            g.title = title.clone().or(g.title.take());
            g.about = about.clone().unwrap_or(std::mem::take(&mut g.about));
            g.photo = photo.clone().unwrap_or(g.photo.take());
            g.info_at = at;
        }
        if let Some(rules) = rules {
            g.rules = rules;
            g.rules_at = now_ms().max(g.rules_at + 1);
        }
    });
    let group = match changed {
        Ok(Some(g)) => g,
        Ok(None) => return simple(StatusCode::NOT_FOUND, "no such group"),
        Err(e) => return db_error(e),
    };
    let mut notices = Vec::new();
    if let Some(title) = title {
        let text = format!("Renamed: {title}");
        notices.push(ChatNotice {
            title: Some(title),
            at,
            ..ChatNotice::new("rename", &text)
        });
    }
    if about.is_some() {
        notices.push(ChatNotice::new("about", "Group description changed"));
    }
    if let Some(photo) = photo {
        let text = match photo {
            Some(_) => "Group photo changed",
            None => "Group photo removed",
        };
        notices.push(ChatNotice::new("photo", text));
    }
    if rules.is_some() {
        notices.push(ChatNotice::new("rules", "Group permissions changed"));
    }
    for notice in notices {
        send_chat_notice(state, thread_id, member_ids(&group), notice).await;
    }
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
    take_thread_away(state, &input.thread_id, "delete_thread", "Thread deleted").await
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
/// chat goes only from the devices of this account. An owner first hands the group over.
pub(super) async fn leave_chat_thread_impl(state: &ApState, thread_id: &str) -> Response<Body> {
    let group = match state.social.chat_group(thread_id) {
        Ok(v) => v,
        Err(e) => return db_error(e),
    };
    let Some(group) = group else {
        return take_thread_away(state, thread_id, "delete_thread", "Chat deleted").await;
    };
    let me = local_actor(state);
    if group.owner() == Some(&me) {
        if let Some(next) = group.successor(&me) {
            let handed = state
                .social
                .change_chat_group(thread_id, |g| g.set_owner(&next, true, g.later(&next)));
            if let Err(e) = handed {
                return db_error(e);
            }
        }
    }
    take_thread_away(state, thread_id, "leave", "Left the group").await
}

/// Deletes the local copy and tells whom it concerns.
async fn take_thread_away(
    state: &ApState,
    thread_id: &str,
    action: &str,
    text: &str,
) -> Response<Body> {
    let group = match state.social.chat_group(thread_id) {
        Ok(v) => v,
        Err(e) => return db_error(e),
    };
    // Of a direct chat only this account's copy goes: the other person keeps theirs.
    let members = group.as_ref().map(member_ids).unwrap_or_default();
    let payload = ChatNotice::new(action, text).payload(thread_id);
    let last_state = group.filter(|_| action == "leave");
    if let Err(e) = state.social.delete_chat_thread(thread_id) {
        return db_error(e);
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(thread_id.to_string()),
    ));
    let (state, thread_id) = (state.clone(), thread_id.to_string());
    in_time(async move {
        if let Some(group) = last_state {
            // It says who has the group now.
            chat_groups::send_last_state(&state, &thread_id, group).await;
        }
        chat_delivery::dispatch(&state, &thread_id, &members, &payload, &chat::random_id()).await;
    })
    .await;
    simple(StatusCode::OK, "ok")
}

/// Adds and removes members and changes their roles. The role "owner" hands the group over.
pub(super) async fn chat_thread_members_post(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let input: ChatThreadMembersReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let thread_id = input.thread_id.trim();
    let group = match own_group(state, thread_id) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let me = local_actor(state);
    let clean = |list: Option<Vec<String>>| -> Vec<String> {
        let list = list.unwrap_or_default();
        let list = list.iter().map(|a| a.trim().trim_end_matches('/'));
        list.filter(|a| !a.is_empty()).map(str::to_string).collect()
    };
    let mut add = clean(input.add);
    add.retain(|actor| group.role(actor).is_none());
    let mut remove = clean(input.remove);
    remove.retain(|actor| group.role(actor).is_some());
    let roles: Vec<(String, String)> = input
        .roles
        .unwrap_or_default()
        .into_iter()
        .map(|(actor, role)| (actor.trim_end_matches('/').to_string(), role))
        .filter(|(actor, role)| group.role(actor).is_some_and(|known| known != role))
        .collect();
    if !add.is_empty() && !group.allows(&me, |r| r.add)
        || remove.iter().any(|actor| !group.may_remove(&me, actor))
    {
        return simple(StatusCode::FORBIDDEN, "owner or admin required");
    }
    if remove.contains(&me) {
        return simple(StatusCode::BAD_REQUEST, "leave the group instead");
    }
    if !roles.is_empty() && group.owner() != Some(&me) {
        return simple(StatusCode::FORBIDDEN, "owner required");
    }
    for (actor, role) in &roles {
        if !matches!(role.as_str(), OWNER | ADMIN | MEMBER) {
            return simple(StatusCode::BAD_REQUEST, "unknown role");
        }
        if *actor == me {
            return simple(StatusCode::BAD_REQUEST, "hand the group over instead");
        }
    }

    if !add.is_empty() {
        add_group_members(state, thread_id, add, None).await;
    }
    if !remove.is_empty() {
        let changed = chat_groups::change(state, thread_id, |g| {
            for actor in &remove {
                g.drop_member(actor, g.later(actor), true);
            }
        });
        let now = match changed {
            Ok(Some(g)) => g,
            Ok(None) => return simple(StatusCode::NOT_FOUND, "no such group"),
            Err(e) => return db_error(e),
        };
        // Who was removed hears it too.
        let notice = ChatNotice {
            at: times(&now, &remove),
            targets: Some(remove.clone()),
            title: now.title.clone(),
            members: Some(member_ids(&now)),
            ..ChatNotice::new("remove_member", &format!("Removed: {}", remove.join(", ")))
        };
        let mut to = member_ids(&now);
        to.extend(remove);
        send_chat_notice(state, thread_id, to, notice).await;
    }
    for (actor, role) in roles {
        let changed = chat_groups::change(state, thread_id, |g| {
            let at = g.later(&actor);
            if role == OWNER {
                g.set_owner(&actor, true, at);
            } else {
                g.set_member(&actor, &role, at);
            }
        });
        let now = match changed {
            Ok(Some(g)) => g,
            Ok(None) => return simple(StatusCode::NOT_FOUND, "no such group"),
            Err(e) => return db_error(e),
        };
        let (action, text) = match role.as_str() {
            OWNER => ("transfer", "New owner"),
            ADMIN => ("promote", "New administrator"),
            _ => ("demote", "No longer an administrator"),
        };
        let notice = ChatNotice {
            targets: Some(vec![actor.clone()]),
            ..ChatNotice::new(action, &format!("{text}: {actor}"))
        };
        send_chat_notice(state, thread_id, member_ids(&now), notice).await;
    }
    simple(StatusCode::OK, "ok")
}

/// Deletes the messages of a chat for this account alone.
pub(super) async fn chat_thread_clear_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ChatThreadDeleteReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let thread_id = input.thread_id.trim();
    if !state.social.chat_thread_exists(thread_id).unwrap_or(false) {
        return simple(StatusCode::NOT_FOUND, "no such chat");
    }
    hide_for_me(state, thread_id, None).await
}

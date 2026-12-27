/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Posts for friends and for private communities: the endpoints of the app. The rules
//! for what other people send are in `crate::private_posts`.
use super::*;
use crate::private_posts::{
    friends_thread_id, is_community_thread, is_feed_thread, is_friends_thread, COMMUNITY_PREFIX,
    OP, SET_FRIENDS,
};
use crate::social_db::{ChatMessage, PrivatePost, PrivateScope};
use futures_util::StreamExt as _;

/// Time of the newest private post the user has seen on this device.
const SEEN_META: &str = "private_posts_seen_ms";
/// A private post is text: its files travel on their own, encrypted.
const MAX_BODY: usize = 256 * 1024;
const MAX_TITLE_CHARS: usize = 80;
/// Accounts checked at once when friends are added.
const PARALLEL_CHECKS: usize = 8;

#[derive(Debug, serde::Deserialize)]
struct FriendsReq {
    #[serde(default)]
    add: Vec<String>,
    #[serde(default)]
    remove: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct LeaveReq {
    actor: String,
}

#[derive(Debug, serde::Deserialize)]
struct CommunityReq {
    title: String,
    #[serde(default)]
    members: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct PostReq {
    /// `friends`, or the id of a community. Left out in an answer.
    audience: Option<String>,
    text: String,
    /// Content warning shown in place of the text.
    summary: Option<String>,
    reply_to: Option<String>,
    /// In a friends thread, the friend an answer of the owner is for.
    to: Option<String>,
    attachments: Option<Vec<chat::ChatAttachment>>,
    #[serde(default)]
    emojis: Option<Vec<chat::ChatEmoji>>,
    client_message_id: Option<String>,
}

fn normal(actor: &str) -> String {
    actor.trim().trim_end_matches('/').to_string()
}

fn db_error(error: anyhow::Error) -> Response<Body> {
    simple(StatusCode::BAD_GATEWAY, &format!("db error: {error}"))
}

async fn json_body<T: serde::de::DeserializeOwned>(
    state: &ApState,
    req: Request<Body>,
) -> std::result::Result<T, Response<Body>> {
    let (parts, body) = req.into_parts();
    require_internal(state, &parts.headers)?;
    let bytes = axum::body::to_bytes(body, MAX_BODY)
        .await
        .map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid body"))?;
    serde_json::from_slice(&bytes).map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid json"))
}

fn changed(state: &ApState, kind: &str, thread_id: &str) {
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some(kind.to_string()),
        Some(thread_id.to_string()),
    ));
}

fn system_payload(
    thread_id: &str,
    action: &str,
    members: Option<Vec<String>>,
) -> chat::ChatPayload {
    chat::ChatPayload {
        op: "system".to_string(),
        text: None,
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: Some(action.to_string()),
        targets: None,
        members,
        title: None,
        reaction: None,
        emojis: None,
    }
}

fn friends_json(state: &ApState) -> anyhow::Result<Value> {
    let me = local_actor(state);
    let thread_id = friends_thread_id(&me);
    let friend_of: Vec<Value> = state
        .social
        .list_friend_of(&thread_id)?
        .into_iter()
        .map(|(actor, thread_id)| serde_json::json!({ "actor": actor, "thread_id": thread_id }))
        .collect();
    Ok(serde_json::json!({
        "thread_id": thread_id,
        "friends": state.social.list_friends(&thread_id, &me)?,
        "friend_of": friend_of,
    }))
}

pub(super) async fn private_friends_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match friends_json(state) {
        Ok(value) => axum::Json(value).into_response(),
        Err(e) => db_error(e),
    }
}

/// Adds and removes friends. Only accounts that can read encrypted posts are added; the
/// others come back in `unreachable`. Nobody is told: a friend learns it from the first
/// post, and a removed one simply receives no more.
pub(super) async fn private_friends_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: FriendsReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let me = local_actor(state);
    let thread_id = friends_thread_id(&me);
    let mut friends = match state.social.list_friends(&thread_id, &me) {
        Ok(v) => v,
        Err(e) => return db_error(e),
    };
    let remove: Vec<String> = input.remove.iter().map(|a| normal(a)).collect();
    friends.retain(|actor| !remove.contains(actor));
    let candidates: Vec<String> = input
        .add
        .iter()
        .map(|a| normal(a))
        .filter(|a| !a.is_empty() && *a != me && !friends.contains(a))
        .collect();
    let checks = candidates.into_iter().map(|actor| async move {
        let reads = chat_delivery::reads_encrypted(state, &actor).await;
        (actor, reads)
    });
    let mut checked = futures_util::stream::iter(checks).buffered(PARALLEL_CHECKS);
    let mut unreachable = Vec::new();
    while let Some((actor, reads)) = checked.next().await {
        if !reads {
            unreachable.push(actor);
        } else if !friends.contains(&actor) {
            friends.push(actor);
        }
    }
    if let Err(e) = state.social.set_friends(&thread_id, &me, &friends) {
        return db_error(e);
    }
    // The list goes to the other devices of this account and to nobody else.
    let notice = system_payload(&thread_id, SET_FRIENDS, Some(friends));
    chat_delivery::dispatch(state, &thread_id, &[], &notice, &chat::random_id()).await;
    changed(state, chat::FEED_EVENT, &thread_id);
    match friends_json(state) {
        Ok(mut value) => {
            value["unreachable"] = serde_json::json!(unreachable);
            axum::Json(value).into_response()
        }
        Err(e) => db_error(e),
    }
}

/// Takes this account off the friends of `actor` and forgets their posts.
pub(super) async fn private_friends_leave_post(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let input: LeaveReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let owner = normal(&input.actor);
    let thread_id = friends_thread_id(&owner);
    if owner.is_empty() || owner == local_actor(state) {
        return simple(StatusCode::BAD_REQUEST, "not somebody else's list");
    }
    if !state.social.chat_thread_exists(&thread_id).unwrap_or(false) {
        return simple(StatusCode::NOT_FOUND, "not a friend of this account");
    }
    let notice = system_payload(&thread_id, "leave", None);
    chat_delivery::dispatch(state, &thread_id, &[owner], &notice, &chat::random_id()).await;
    if let Err(e) = state.social.delete_chat_thread(&thread_id) {
        return db_error(e);
    }
    changed(state, chat::FEED_EVENT, &thread_id);
    simple(StatusCode::OK, "ok")
}

pub(super) async fn private_communities_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let me = local_actor(state);
    let page = match state.social.list_community_threads(200, None) {
        Ok(v) => v,
        Err(e) => return db_error(e),
    };
    let items: Vec<Value> = page
        .items
        .into_iter()
        .map(|thread| {
            let members = state
                .social
                .list_chat_members(&thread.thread_id)
                .unwrap_or_default();
            let role = members
                .iter()
                .find(|(actor, _)| normal(actor) == me)
                .map(|(_, role)| role.clone());
            serde_json::json!({
                "thread_id": thread.thread_id,
                "title": thread.title,
                "members": members.len(),
                "role": role,
                "updated_at_ms": thread.last_message_ms.unwrap_or(thread.created_at_ms),
            })
        })
        .collect();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

/// Creates a community: an encrypted group that holds posts. Its members are invited,
/// renamed, removed and leave through the endpoints of the chat groups.
pub(super) async fn private_communities_post(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let input: CommunityReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let title: String = input.title.trim().chars().take(MAX_TITLE_CHARS).collect();
    if title.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing title");
    }
    let me = local_actor(state);
    let mut members: Vec<String> = input
        .members
        .iter()
        .map(|a| normal(a))
        .filter(|a| !a.is_empty())
        .collect();
    members.push(me.clone());
    members.sort();
    members.dedup();
    let thread_id = format!("{COMMUNITY_PREFIX}{}", chat::random_id());
    if let Err(e) = state
        .social
        .create_chat_thread(&thread_id, "group", Some(&title))
    {
        return db_error(e);
    }
    for actor in &members {
        let role = if *actor == me { "owner" } else { "member" };
        if let Err(e) = state.social.upsert_chat_member(&thread_id, actor, role) {
            return db_error(e);
        }
    }
    // The notice is what creates the community on the devices of its members.
    send_chat_system(
        state,
        &thread_id,
        &members,
        "create_group",
        None,
        Some(title.clone()),
        Some("Community created".to_string()),
        Some(members.clone()),
    )
    .await;
    changed(state, chat::FEED_EVENT, &thread_id);
    axum::Json(serde_json::json!({ "thread_id": thread_id, "title": title })).into_response()
}

/// Who an answer in the friends thread of this account goes to. What a friend wrote is
/// between them and the owner, so the owner's answer to a friend goes to that friend
/// alone; an answer for nobody in particular is for the whole list. `None` when the
/// answer is for somebody who is not a friend: it must not reach the others instead.
fn friends_recipients(members: &[String], me: &str, to: Option<&str>) -> Option<Vec<String>> {
    match to
        .map(normal)
        .filter(|actor| !actor.is_empty() && actor != me)
    {
        Some(friend) => members.contains(&friend).then(|| vec![friend]),
        None => Some(members.to_vec()),
    }
}

pub(super) async fn private_post_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: PostReq = match json_body(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let has_files = input.attachments.as_ref().is_some_and(|a| !a.is_empty());
    if input.text.trim().is_empty() && !has_files {
        return simple(StatusCode::BAD_REQUEST, "empty post");
    }
    if input.client_message_id.as_ref().is_some_and(|id| {
        id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }) {
        return simple(StatusCode::BAD_REQUEST, "invalid client message id");
    }
    let me = local_actor(state);
    let reply_to = input
        .reply_to
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let thread_id = match reply_to {
        Some(parent) => match state.social.get_private_post(parent) {
            Ok(Some(post)) if !post.message.deleted => post.message.thread_id,
            Ok(_) => return simple(StatusCode::NOT_FOUND, "post not found"),
            Err(e) => return db_error(e),
        },
        None => match input.audience.as_deref().map(str::trim) {
            Some("friends") => friends_thread_id(&me),
            Some(id) if is_community_thread(id) => id.to_string(),
            _ => return simple(StatusCode::BAD_REQUEST, "unknown audience"),
        },
    };
    let own_friends = thread_id == friends_thread_id(&me);
    if own_friends {
        if let Err(e) = state.social.ensure_friends_thread(&thread_id, &me, None) {
            return db_error(e);
        }
    } else if is_friends_thread(&thread_id) && reply_to.is_none() {
        return simple(
            StatusCode::FORBIDDEN,
            "only its owner posts for these friends",
        );
    }
    let members: Vec<String> = match state.social.list_chat_members(&thread_id) {
        Ok(v) => v.into_iter().map(|(actor, _)| normal(&actor)).collect(),
        Err(e) => return db_error(e),
    };
    if !members.contains(&me) {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    let mut recipients = if own_friends && reply_to.is_some() {
        match friends_recipients(&members, &me, input.to.as_deref()) {
            Some(recipients) => recipients,
            None => return simple(StatusCode::CONFLICT, "no longer a friend"),
        }
    } else {
        members
    };
    if !recipients.iter().any(|actor| *actor != me) {
        return simple(StatusCode::CONFLICT, "nobody would read this post");
    }
    let to = (own_friends && recipients.len() == 1).then(|| recipients.clone());
    if !recipients.contains(&me) {
        // The copy for the other devices of this account.
        recipients.push(me.clone());
    }

    let request_id = input
        .client_message_id
        .as_ref()
        .map(|id| fedi3_protocol::receipts::sha256(format!("{me}:post:{id}").as_bytes()));
    let message_id = format!(
        "urn:fedi3:post:{}",
        request_id.unwrap_or_else(chat::random_id)
    );
    let payload = chat::ChatPayload {
        op: OP.to_string(),
        text: Some(input.text),
        reply_to: reply_to.map(str::to_string),
        message_id: None,
        status: None,
        thread_id: Some(thread_id.clone()),
        attachments: input.attachments.filter(|a| !a.is_empty()),
        action: None,
        targets: to,
        members: None,
        title: input
            .summary
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        reaction: None,
        emojis: input.emojis,
    };
    let message = ChatMessage {
        message_id: message_id.clone(),
        thread_id: thread_id.clone(),
        sender_actor: me,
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
    // Stored together with one delivery for each reader: the post survives a restart
    // and reaches who is offline now.
    if let Err(error) = state.social.accept_outgoing_chat(&message, &recipients) {
        warn!(%error, "private post not accepted");
        return simple(
            StatusCode::CONFLICT,
            "post could not be accepted; retry with the same request id",
        );
    }
    changed(state, OP, &thread_id);
    axum::Json(serde_json::json!({
        "ok": true,
        "id": message_id,
        "thread_id": thread_id,
        "readers": recipients.len() - 1,
    }))
    .into_response()
}

fn posts_json(state: &ApState, posts: Vec<PrivatePost>) -> Vec<Value> {
    let me = local_actor(state);
    let ids: Vec<String> = posts.iter().map(|p| p.message.message_id.clone()).collect();
    let mut reactions: HashMap<String, Vec<Value>> = HashMap::new();
    for (id, reaction, count, mine) in state
        .social
        .list_chat_reactions(&ids, &me)
        .unwrap_or_default()
    {
        reactions
            .entry(id)
            .or_default()
            .push(serde_json::json!({ "reaction": reaction, "count": count, "me": mine }));
    }
    posts
        .into_iter()
        .map(|post| {
            let body: Value = serde_json::from_str(&post.message.body_json).unwrap_or_default();
            let author = normal(&post.message.sender_actor);
            let friends = is_friends_thread(&post.message.thread_id);
            serde_json::json!({
                "id": post.message.message_id,
                "thread_id": post.message.thread_id,
                "audience": if friends { "friends" } else { "community" },
                "thread_title": post.thread_title,
                "mine": author == me,
                "author": author,
                "created_at_ms": post.message.created_at_ms,
                "text": body.get("text"),
                "summary": body.get("title"),
                "attachments": body.get("attachments"),
                "emojis": body.get("emojis"),
                "reply_to": body.get("reply_to"),
                "to": body.get("targets").and_then(|t| t.get(0)),
                "replies": post.replies,
                "reactions": reactions.remove(&post.message.message_id).unwrap_or_default(),
            })
        })
        .collect()
}

/// A page of private posts: `scope=friends` (default), `scope=communities`, or the posts
/// of one `thread_id`.
pub(super) async fn private_feed_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let thread_id = query_text(query, "thread_id").unwrap_or_default();
    let scope = if !thread_id.is_empty() {
        if !is_feed_thread(&thread_id) {
            return simple(StatusCode::BAD_REQUEST, "not a thread of posts");
        }
        PrivateScope::Thread(&thread_id)
    } else if query_param(query, "scope") == Some("communities") {
        PrivateScope::Communities
    } else {
        PrivateScope::Friends
    };
    let limit = query_number::<u32>(query, "limit").unwrap_or(30);
    let cursor = query_number::<i64>(query, "cursor");
    match state.social.list_private_posts(scope, limit, cursor) {
        Ok(posts) => {
            let next = (posts.len() as u32 >= limit.clamp(1, 100))
                .then(|| posts.last().map(|p| p.message.created_at_ms.to_string()))
                .flatten();
            axum::Json(serde_json::json!({ "items": posts_json(state, posts), "next": next }))
                .into_response()
        }
        Err(e) => db_error(e),
    }
}

pub(super) async fn private_replies_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let post_id = query_text(parts.uri.query().unwrap_or(""), "post_id").unwrap_or_default();
    // The post comes along: its reactions and the number of answers change too.
    let post = match state.social.get_private_post(&post_id) {
        Ok(post) => post.filter(|post| !post.message.deleted),
        Err(e) => return db_error(e),
    };
    match state.social.list_private_replies(&post_id, 500) {
        Ok(posts) => axum::Json(serde_json::json!({
            "post": posts_json(state, post.into_iter().collect()).pop(),
            "items": posts_json(state, posts),
        }))
        .into_response(),
        Err(e) => db_error(e),
    }
}

fn seen_ms(state: &ApState) -> i64 {
    state
        .social
        .get_local_meta(SEEN_META)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

pub(super) async fn private_unread_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match state
        .social
        .count_private_posts_since(&local_actor(state), seen_ms(state))
    {
        Ok(count) => axum::Json(serde_json::json!({ "count": count })).into_response(),
        Err(e) => db_error(e),
    }
}

pub(super) async fn private_seen_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match state
        .social
        .set_local_meta(SEEN_META, &now_ms().to_string())
    {
        Ok(()) => simple(StatusCode::OK, "ok"),
        Err(e) => db_error(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_to_a_friend_goes_to_that_friend_alone() {
        let me = "https://r.test/users/me";
        let members: Vec<String> = ["https://r.test/users/a", "https://r.test/users/b", me]
            .map(str::to_string)
            .to_vec();
        assert_eq!(
            friends_recipients(&members, me, Some("https://r.test/users/a/")),
            Some(vec!["https://r.test/users/a".to_string()])
        );
        // Without a friend to answer, all the friends read it.
        assert_eq!(
            friends_recipients(&members, me, None),
            Some(members.clone())
        );
        assert_eq!(
            friends_recipients(&members, me, Some(me)),
            Some(members.clone())
        );
        // An answer for somebody who left the list goes to nobody.
        assert_eq!(
            friends_recipients(&members, me, Some("https://r.test/users/x")),
            None
        );
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Replies of a post that never reached this device.
//!
//! A device holds the replies that were sent to it. The others are listed by the server of
//! the post in its `replies` collection: they are read from there when the reader opens the
//! conversation, and never before. Every reply is then asked to its own server, which is the
//! only one that can say what its author wrote.

use super::*;
use futures_util::{stream, StreamExt};
use std::collections::HashSet;

/// Posts whose replies are looked for, one level after the other.
const MAX_POSTS: usize = 12;
/// Pages of one `replies` collection.
const MAX_PAGES: usize = 3;
/// Replies taken from all the collections of one conversation.
const MAX_REPLIES: usize = 80;
const PARALLEL: usize = 6;
const TOTAL_TIME: Duration = Duration::from_secs(12);
/// A conversation that was just read is not read again.
const FRESH_MS: i64 = 2 * 60 * 1000;
const REMEMBERED: usize = 256;

fn recently_read() -> &'static std::sync::Mutex<HashMap<String, i64>> {
    static READ: std::sync::OnceLock<std::sync::Mutex<HashMap<String, i64>>> =
        std::sync::OnceLock::new();
    READ.get_or_init(Default::default)
}

/// True once for a conversation every [FRESH_MS].
fn claim(note_id: &str) -> bool {
    let now = now_ms();
    let mut read = recently_read().lock().unwrap_or_else(|e| e.into_inner());
    if read.get(note_id).is_some_and(|at| now - at < FRESH_MS) {
        return false;
    }
    if read.len() >= REMEMBERED {
        read.retain(|_, at| now - *at < FRESH_MS);
    }
    read.insert(note_id.to_string(), now);
    true
}

/// Reads from their servers the replies under `note_id` and under those replies. Returns how
/// many were not known here. Best-effort: a server that does not answer leaves what is known.
pub(super) async fn fetch_remote_replies(state: &ApState, note_id: &str) -> usize {
    let note_id = note_id.trim();
    if !is_remote(state, note_id) || !claim(note_id) {
        return 0;
    }
    tokio::time::timeout(TOTAL_TIME, fill(state, note_id))
        .await
        .unwrap_or(0)
}

/// Not a post of this account: its replies all arrive in the inbox.
fn is_remote(state: &ApState, url: &str) -> bool {
    let own = format!(
        "{}/users/{}/",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    (url.starts_with("https://") || url.starts_with("http://")) && !url.starts_with(&own)
}

async fn fill(state: &ApState, root: &str) -> usize {
    let mut added = 0;
    let mut asked = HashSet::from([root.to_string()]);
    let mut posts = vec![root.to_string()];
    let mut next = 0;
    while next < posts.len() && next < MAX_POSTS && added < MAX_REPLIES {
        let parent = posts[next].clone();
        next += 1;
        let known = known_replies(state, &parent);
        let listed: Vec<String> = listed_replies(state, &parent)
            .await
            .into_iter()
            .filter(|id| is_remote(state, id) && !known.contains(id) && asked.insert(id.clone()))
            .take(MAX_REPLIES - added)
            .collect();
        let fetched: Vec<Option<String>> = stream::iter(listed)
            .map(|id| take_reply(state, &parent, id))
            .buffer_unordered(PARALLEL)
            .collect()
            .await;
        for reply in fetched.into_iter().flatten() {
            added += 1;
            posts.push(reply);
        }
    }
    added
}

/// Replies to `parent` already listed on this device, by the id of their post.
fn known_replies(state: &ApState, parent: &str) -> HashSet<String> {
    let Ok(page) = state.social.list_note_replies(parent, 200, None) else {
        return HashSet::new();
    };
    page.items
        .iter()
        .filter_map(|item| serde_json::from_slice::<Value>(&item.activity_json).ok())
        .filter_map(|activity| activity_object_ref_id(&activity))
        .collect()
}

/// Ids in the `replies` collection of `parent`, as its server lists them.
async fn listed_replies(state: &ApState, parent: &str) -> Vec<String> {
    if state
        .social
        .get_object_json(parent)
        .ok()
        .flatten()
        .is_none()
    {
        let _ = fetch_and_store_object(state, parent).await;
    }
    let Some(post) = stored(state, parent) else {
        return vec![];
    };
    let mut ids = Vec::new();
    let mut page = post.get("replies").cloned();
    for _ in 0..=MAX_PAGES {
        // A link is followed only on the server of the post.
        let collection = match page.take() {
            Some(Value::String(url)) if same_origin(parent, &url) => {
                match fetch_json(state, &url).await {
                    Some(collection) => collection,
                    None => break,
                }
            }
            Some(collection @ Value::Object(_)) => collection,
            _ => break,
        };
        let items = collection
            .get("items")
            .or_else(|| collection.get("orderedItems"));
        for item in items.and_then(Value::as_array).into_iter().flatten() {
            let id = item.as_str().or_else(|| item["id"].as_str());
            ids.extend(id.map(|id| id.trim().to_string()));
        }
        if ids.len() >= MAX_REPLIES {
            break;
        }
        page = collection
            .get("first")
            .filter(|_| items.is_none())
            .or_else(|| collection.get("next"))
            .cloned();
    }
    ids
}

async fn fetch_json(state: &ApState, url: &str) -> Option<Value> {
    let response = request_object(state, url).await.ok()?.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let limit = crate::net_policy::MAX_OBJECT_DOC_BYTES;
    let bytes = crate::net_policy::read_capped(response, limit).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn stored(state: &ApState, id: &str) -> Option<Value> {
    if state.social.is_object_deleted(id).unwrap_or(false) {
        return None;
    }
    let bytes = state.social.get_object_json(id).ok().flatten()?;
    serde_json::from_slice(&bytes).ok()
}

/// Asks the reply to its server and lists it under `parent`, if it is a public post that
/// says it answers `parent`. Returns its id.
async fn take_reply(state: &ApState, parent: &str, id: String) -> Option<String> {
    if state.social.get_object_json(&id).ok().flatten().is_none() {
        fetch_and_store_object(state, &id).await.ok()?;
    }
    let reply = stored(state, &id)?;
    let answers = reply["inReplyTo"].as_str().map(str::trim) == Some(parent);
    let post = reply["type"].as_str().is_some_and(is_post_type);
    if !answers || !post || !is_public_activity(&reply) {
        return None;
    }
    let at = ranked::parse_time(reply.get("published")).unwrap_or_else(now_ms);
    state
        .social
        .upsert_note_reply(parent, &note_activity_id(&id), at)
        .ok()?;
    Some(id)
}

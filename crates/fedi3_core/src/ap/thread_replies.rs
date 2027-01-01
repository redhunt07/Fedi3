/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The conversation around a post, as far as this device does not hold it.
//!
//! A device holds the replies that were sent to it. The others are read when the reader opens
//! the conversation, and never before, in two ways. The server of the post shows the whole
//! tree to everybody, when it has an interface for it ([`server_view`]). Each post also lists
//! its direct replies in its `replies` collection, which adds those that its server knows and
//! the first one does not. Every reply is then asked to its own server, the only one that can
//! say what its author wrote. Those that do not answer are named, so that the tree has no
//! silent holes.

use super::*;
use futures_util::{stream, FutureExt, StreamExt};
use std::collections::HashSet;
use std::sync::Mutex;

/// Posts whose collections are read, one level after the other.
const MAX_POSTS: usize = 30;
/// Pages of one `replies` collection.
const MAX_PAGES: usize = 3;
/// Replies taken for one conversation.
const MAX_REPLIES: usize = 300;
const PARALLEL: usize = 8;
const TOTAL_TIME: Duration = Duration::from_secs(25);
/// For one reply: a server that is down must not hold the others back.
const POST_TIME: Duration = Duration::from_secs(8);
/// A conversation that was just read is not read again.
const FRESH_MS: i64 = 2 * 60 * 1000;
const REMEMBERED: usize = 256;

/// What reading a conversation gave.
#[derive(Clone, Default)]
pub(super) struct Outcome {
    /// Replies that were not known here.
    pub fetched: usize,
    /// Replies that exist but could not be read: `{id, parent, page, author}`.
    pub missing: Vec<Value>,
}

type Conversations = HashMap<String, (i64, Vec<Value>)>;

fn recently_read() -> &'static Mutex<Conversations> {
    static READ: std::sync::OnceLock<Mutex<Conversations>> = std::sync::OnceLock::new();
    READ.get_or_init(Default::default)
}

/// What was missing in a conversation read a moment ago. Otherwise marks it as read now.
fn claim(note_id: &str) -> Option<Vec<Value>> {
    let now = now_ms();
    let mut read = recently_read().lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, missing)) = read.get(note_id).filter(|(at, _)| now - at < FRESH_MS) {
        return Some(missing.clone());
    }
    if read.len() >= REMEMBERED {
        read.retain(|_, (at, _)| now - *at < FRESH_MS);
    }
    read.insert(note_id.to_string(), (now, vec![]));
    None
}

/// Reads from their servers the replies under `note_id` and under those replies. Best-effort:
/// what was read before the time was over is kept and counted.
pub(super) async fn fetch_remote_replies(state: &ApState, note_id: &str) -> Outcome {
    let note_id = note_id.trim();
    if !is_web(note_id) || state.post_delivery_mode == PostDeliveryMode::P2pOnly {
        return Outcome::default();
    }
    if let Some(missing) = claim(note_id) {
        return Outcome {
            fetched: 0,
            missing,
        };
    }
    let found = Mutex::new(Outcome::default());
    let _ = tokio::time::timeout(TOTAL_TIME, fill(state, note_id, &found)).await;
    let found = found.into_inner().unwrap_or_else(|e| e.into_inner());
    if let Some((_, missing)) = recently_read()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_mut(note_id)
    {
        missing.clone_from(&found.missing);
    }
    found
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Not a post of this account: its replies all arrive in the inbox.
fn is_remote(state: &ApState, url: &str) -> bool {
    let own = format!(
        "{}/users/{}/",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    is_web(url) && !url.starts_with(&own)
}

async fn fill(state: &ApState, root: &str, found: &Mutex<Outcome>) {
    let add = |fetched: usize| {
        found.lock().unwrap_or_else(|e| e.into_inner()).fetched += fetched;
    };
    let mut asked = HashSet::from([root.to_string()]);

    // First the whole tree, from the server that shows it.
    if is_remote(state, root) {
        let (listed, ()) = tokio::join!(
            server_view::conversation(root),
            server_view::refresh_counts(state, root)
        );
        let mut listed = listed.unwrap_or_default();
        listed.truncate(MAX_REPLIES);
        asked.extend(listed.iter().map(|reply| reply.id.clone()));
        stream::iter(listed)
            .for_each_concurrent(PARALLEL, |reply| async move {
                // The numbers of a post are right on its own server only.
                if same_origin(root, &reply.id) {
                    server_view::store_counts(state, &reply.id, Some(&reply.counts));
                }
                if !is_remote(state, &reply.id) {
                    return;
                }
                match take_reply(state, &reply.parent, &reply.id, true).await {
                    Taken::New => add(1),
                    Taken::Known => {}
                    // Also a deleted reply keeps its place: others may answer it.
                    Taken::Refused | Taken::Silent => found
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .missing
                        .push(serde_json::json!({
                            "id": reply.id, "parent": reply.parent,
                            "page": reply.page, "author": reply.author,
                        })),
                }
            })
            .await;
    }

    // Then what each post lists by itself, the ones already here included.
    let mut level = vec![root.to_string()];
    let mut seen = HashSet::from([root.to_string()]);
    let mut posts = 0;
    while !level.is_empty() && posts < MAX_POSTS && asked.len() < MAX_REPLIES {
        level.truncate(MAX_POSTS - posts);
        posts += level.len();
        let lists: Vec<(String, Vec<String>)> = stream::iter(level.clone())
            .map(|parent| async move {
                let replies = if is_remote(state, &parent) {
                    listed_replies(state, &parent).await
                } else {
                    vec![]
                };
                (parent, replies)
            })
            .buffered(PARALLEL)
            .collect()
            .await;
        let wanted: Vec<(String, String)> = lists
            .into_iter()
            .flat_map(|(parent, ids)| ids.into_iter().map(move |id| (parent.clone(), id)))
            .filter(|(_, id)| is_remote(state, id) && asked.insert(id.clone()))
            .take(MAX_REPLIES)
            .collect();
        stream::iter(wanted)
            .for_each_concurrent(PARALLEL, |(parent, id)| async move {
                if matches!(take_reply(state, &parent, &id, false).await, Taken::New) {
                    add(1);
                }
            })
            .await;
        // The ones just read are among the replies known here.
        level = level
            .iter()
            .flat_map(|parent| known_replies(state, parent))
            .filter(|id| seen.insert(id.clone()))
            .collect();
    }

    // Last the numbers of the replies, each from its own server.
    let now = now_ms();
    seen.remove(root);
    let replies: Vec<String> = seen.into_iter().filter(|id| is_remote(state, id)).collect();
    let fresh = state.social.declared_totals(&replies).unwrap_or_default();
    let uncounted: Vec<String> = replies
        .into_iter()
        .filter(|id| {
            fresh
                .get(id)
                .is_none_or(|(_, at)| now - at > COUNTS_FRESH_MS)
        })
        .take(MAX_COUNTED)
        .collect();
    stream::iter(uncounted)
        .for_each_concurrent(PARALLEL, |id| async move {
            server_view::refresh_counts(state, &id).await;
        })
        .await;
}

/// Replies to `parent` already listed on this device, by the id of their post.
fn known_replies(state: &ApState, parent: &str) -> Vec<String> {
    let Ok(page) = state.social.list_note_replies(parent, 200, None) else {
        return vec![];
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
    // PeerTube calls them comments.
    let mut page = post
        .get("replies")
        .or_else(|| post.get("comments"))
        .cloned();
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

enum Taken {
    New,
    /// It was listed here already.
    Known,
    /// Deleted, not public, or not an answer to this post.
    Refused,
    /// Its server did not answer.
    Silent,
}

/// Asks the reply to its server and lists it under `parent`, if it is a public post that
/// says it answers `parent`. With `placed` the server of the conversation already said so,
/// and the address of the post answered can be another one of the same server.
async fn take_reply(state: &ApState, parent: &str, id: &str, placed: bool) -> Taken {
    if known_replies(state, parent).iter().any(|known| known == id) {
        return Taken::Known;
    }
    if state.social.get_object_json(id).ok().flatten().is_none() {
        // A Fedi3 post can come from the device of its author; the others answer at once.
        let asked = tokio::time::timeout(POST_TIME, objects::look_up_post(state, id));
        match asked.await.unwrap_or(Err(objects::MissingPost::Unanswered)) {
            Ok(_) => {}
            Err(objects::MissingPost::Hidden) => return Taken::Refused,
            // Tried again later, without keeping the reader waiting.
            Err(objects::MissingPost::Unanswered) if placed => {
                let _ = objects::enqueue_object_fetch(state, id, "no answer");
            }
            Err(objects::MissingPost::Unanswered) => {
                let _ = fetch_and_store_object(state, id).await;
            }
        }
    }
    let Some(reply) = stored(state, id) else {
        return if state.social.is_object_deleted(id).unwrap_or(false) {
            Taken::Refused
        } else {
            Taken::Silent
        };
    };
    let answered = reply["inReplyTo"].as_str().unwrap_or_default().trim();
    let answers =
        answered == parent || (placed && !answered.is_empty() && same_origin(answered, parent));
    let post = reply["type"].as_str().is_some_and(is_post_type);
    if !answers || !post || !is_public_activity(&reply) {
        return Taken::Refused;
    }
    let at = ranked::parse_time(reply.get("published")).unwrap_or_else(now_ms);
    match state
        .social
        .upsert_note_reply(parent, &note_activity_id(id), at)
    {
        Ok(()) => Taken::New,
        Err(_) => Taken::Silent,
    }
}

/// Numbers asked a moment ago are not asked again.
const COUNTS_FRESH_MS: i64 = 5 * 60 * 1000;
/// Replies whose numbers are read, for one conversation.
const MAX_COUNTED: usize = 60;
const MAX_REFRESHED: usize = 100;
const REFRESH_TIME: Duration = Duration::from_secs(12);
/// A post that could not be read is not asked again for this long.
const ABSENT_MS: i64 = 30 * 60 * 1000;

/// `POST /_fedi3/posts/refresh {"ids": [...]}`: for the posts of a page of a timeline, reads
/// again how many people reacted and replied, and the posts they answer or quote when they
/// never reached this device. The app sends the whole page, looked at or not, so the requests
/// say nothing of what the reader stops on. Answers `{"items": {id: {...}}}`.
pub(super) async fn posts_refresh(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Ok(bytes) = axum::body::to_bytes(body, 256 * 1024).await else {
        return simple(StatusCode::BAD_REQUEST, "invalid body");
    };
    let ids: Option<Vec<String>> = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|body| serde_json::from_value(body["ids"].clone()).ok());
    let Some(mut ids) = ids.filter(|ids| ids.len() <= MAX_REFRESHED) else {
        return simple(StatusCode::BAD_REQUEST, "invalid ids");
    };
    ids.sort_unstable();
    ids.dedup();
    if state.post_delivery_mode != PostDeliveryMode::P2pOnly {
        let _ = tokio::time::timeout(REFRESH_TIME, refresh(state, &ids)).await;
    }
    let mut items = serde_json::Map::new();
    for id in ids {
        let Some(post) = stored(state, &id) else {
            continue;
        };
        let post = objects::hydrate_post(state, post);
        let field = |name: &str| post.get(name).cloned().unwrap_or(Value::Null);
        items.insert(
            id,
            serde_json::json!({
                "reactions": post.get("fedi3ReactionCounts").cloned().unwrap_or_else(|| serde_json::json!([])),
                "replies": post["fedi3ReplyCount"].as_u64().unwrap_or(0),
                "answered": field("fedi3InReplyToObject"),
                "quoted": field("fedi3QuoteObject"),
            }),
        );
    }
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

async fn refresh(state: &ApState, ids: &[String]) {
    let now = now_ms();
    let known = state.social.declared_totals(ids).unwrap_or_default();
    let mut counted = Vec::new();
    let mut absent = Vec::new();
    for id in ids {
        let Some(post) = stored(state, id) else {
            continue;
        };
        // A post for few people is not asked to anybody: the numbers are not public.
        if is_remote(state, id)
            && is_public_activity(&post)
            && known
                .get(id)
                .is_none_or(|(_, at)| now - at > COUNTS_FRESH_MS)
        {
            counted.push(id.clone());
        }
        for field in ["inReplyTo", "quoteUrl"] {
            if let Some(around) = post[field].as_str().map(str::trim) {
                if is_remote(state, around)
                    && state
                        .social
                        .get_object_json(around)
                        .ok()
                        .flatten()
                        .is_none()
                    && !absent.iter().any(|a| a == around)
                    && is_due(around, now)
                {
                    absent.push(around.to_string());
                }
            }
        }
    }
    // Boxed: the compiler cannot tell by itself that the two together may change thread.
    let counts = stream::iter(counted)
        .for_each_concurrent(PARALLEL, |id| async move {
            server_view::refresh_counts(state, &id).await;
        })
        .boxed();
    let posts = stream::iter(absent)
        .for_each_concurrent(PARALLEL, |url| async move {
            let _ = objects::look_up_post(state, &url).await;
        })
        .boxed();
    tokio::join!(counts, posts);
}

/// True once every [`ABSENT_MS`] for a post that is not here.
fn is_due(url: &str, now: i64) -> bool {
    static ASKED: std::sync::OnceLock<Mutex<HashMap<String, i64>>> = std::sync::OnceLock::new();
    let mut asked = ASKED
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if asked.get(url).is_some_and(|at| now - at < ABSENT_MS) {
        return false;
    }
    if asked.len() > 2000 {
        asked.retain(|_, at| now - *at < ABSENT_MS);
    }
    asked.insert(url.to_string(), now);
    true
}

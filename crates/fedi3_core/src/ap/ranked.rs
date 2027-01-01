/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Timelines in the order of [`crate::ranking`] (`order=ranked`).
//!
//! The order is computed when the first page is asked for and kept, so posts do not move
//! while the reader goes down the feed. After the recent posts the timeline goes on in
//! its usual order.
use super::*;
use crate::ranking::{self, Candidate, Reasons, Tuning};
use crate::social_db::{CollectionPage, GlobalFeedItem};
use anyhow::Result;
use std::collections::{HashSet, VecDeque};

const CURSOR: &str = "ranked:";
const WINDOW_MS: i64 = 72 * 60 * 60 * 1000;
/// Rows read to make an order: a very busy network fills this in less than the window.
const MAX_ROWS: usize = 1000;
const MAX_SNAPSHOTS: usize = 6;
/// Ids of the latest arrivals, for the app to tell what is new later.
const NEWEST: usize = 40;

const TOTALS_PER_ROUND: usize = 40;
const TOTALS_AT_ONCE: usize = 4;
const TOTALS_EVERY_MS: i64 = 30 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Feed {
    Home,
    Unified,
    Federated,
    Global,
    Discover,
    Reels,
}

impl Feed {
    fn tuning(self) -> &'static Tuning {
        match self {
            Self::Reels => &ranking::REELS,
            _ => &ranking::HOME,
        }
    }

    fn page(self, db: &SocialDb, cursor: Option<&str>) -> Result<CollectionPage<GlobalFeedItem>> {
        const LIMIT: u32 = 200;
        let by_time = cursor.and_then(|c| c.parse().ok());
        let by_id = cursor
            .and_then(|c| c.split_once(':'))
            .and_then(|(ms, id)| Some((ms.parse::<i64>().ok()?, id)));
        match self {
            Self::Home => db.list_home_feed(LIMIT, by_time),
            Self::Unified => db.list_unified_feed(LIMIT, by_time),
            Self::Federated => db.list_federated_feed(LIMIT, by_time),
            Self::Global => db.list_global_feed(LIMIT, by_time),
            Self::Discover => db.list_discover_feed(LIMIT, by_id),
            Self::Reels => db.list_visual_feed("reel", LIMIT, by_id),
        }
    }

    fn shows(self, activity: &Value) -> bool {
        match self {
            Self::Reels => {
                activity
                    .pointer("/object/fedi3MediaKind")
                    .and_then(Value::as_str)
                    == Some("reel")
            }
            _ => !is_visual_post(activity),
        }
    }
}

struct Entry {
    object_id: String,
    activity_json: Vec<u8>,
    reasons: Reasons,
    /// Everyone whose boost of the post is in the feed, newest first.
    boosted_by: Vec<String>,
}

struct Snapshot {
    id: u64,
    feed: Feed,
    entries: Vec<Entry>,
    newest: Vec<String>,
    /// Where the timeline goes on, in its usual order, after `entries`.
    tail: Option<String>,
}

/// Orders in use by the open feeds.
#[derive(Default)]
pub struct RankedFeeds {
    snapshots: std::sync::Mutex<VecDeque<Arc<Snapshot>>>,
    refreshing: std::sync::atomic::AtomicBool,
}

impl RankedFeeds {
    fn get(&self, id: u64, feed: Feed) -> Option<Arc<Snapshot>> {
        let snapshots = self.snapshots.lock().unwrap_or_else(|e| e.into_inner());
        snapshots
            .iter()
            .find(|s| s.id == id && s.feed == feed)
            .cloned()
    }

    fn put(&self, snapshot: Arc<Snapshot>) {
        let mut snapshots = self.snapshots.lock().unwrap_or_else(|e| e.into_inner());
        snapshots.push_front(snapshot);
        snapshots.truncate(MAX_SNAPSHOTS);
    }
}

/// The page of `feed` that `query` asks for, or `None` when it wants the usual order.
pub(super) async fn ranked_page(
    state: &ApState,
    query: &str,
    feed: Feed,
) -> Option<Response<Body>> {
    if query_text(query, "order").as_deref() != Some("ranked") {
        return None;
    }
    let cursor = query_text(query, "cursor").filter(|c| !c.is_empty());
    let (known, offset) = match cursor.as_deref().map(|c| c.strip_prefix(CURSOR)) {
        None => (None, 0),
        // Past the ordered posts.
        Some(None) => return None,
        Some(Some(rest)) => {
            let parsed = rest
                .split_once(':')
                .and_then(|(id, at)| Some((id.parse::<u64>().ok()?, at.parse::<usize>().ok()?)));
            let Some((id, at)) = parsed else {
                return Some(simple(StatusCode::BAD_REQUEST, "invalid ranked cursor"));
            };
            (state.ranked.get(id, feed), at)
        }
    };
    let limit = query_number::<usize>(query, "limit")
        .unwrap_or(50)
        .clamp(1, 200);
    let first = offset == 0;
    let st = state.clone();
    let page = tokio::task::spawn_blocking(move || -> Result<(Value, Vec<String>)> {
        let (snapshot, wanted) = match known {
            Some(snapshot) => (snapshot, Vec::new()),
            // Also when the core restarted under an open feed: the app skips what it has.
            None => {
                let (snapshot, wanted) = build(&st, feed)?;
                let snapshot = Arc::new(snapshot);
                st.ranked.put(snapshot.clone());
                (snapshot, wanted)
            }
        };
        Ok((page_json(&st, &snapshot, offset, limit, first), wanted))
    })
    .await;
    Some(match page {
        Ok(Ok((page, wanted))) => {
            refresh_totals(state, wanted);
            axum::Json(page).into_response()
        }
        Ok(Err(e)) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        Err(e) => simple(StatusCode::INTERNAL_SERVER_ERROR, &format!("ranking: {e}")),
    })
}

fn page_json(
    state: &ApState,
    snapshot: &Snapshot,
    offset: usize,
    limit: usize,
    first: bool,
) -> Value {
    let total = snapshot.entries.len();
    let from = offset.min(total);
    let to = from.saturating_add(limit).min(total);
    let entries = &snapshot.entries[from..to];
    // Read again at every page: a post deleted or an account blocked meanwhile is left out.
    let raw = entries.iter().map(|e| e.activity_json.clone()).collect();
    let mut items = timeline_values(state, raw);
    items.retain(|activity| snapshot.feed.shows(activity));
    for item in &mut items {
        let Some(entry) =
            activity_object_ref_id(item).and_then(|id| entries.iter().find(|e| e.object_id == id))
        else {
            continue;
        };
        // The post and its boosts are one entry: the boost shown names the others.
        if item["type"].as_str() == Some("Announce") {
            let shown = activity_actor(item).map(|a| a.trim_end_matches('/'));
            let others: Vec<&String> = entry
                .boosted_by
                .iter()
                .filter(|actor| Some(actor.as_str()) != shown)
                .collect();
            if !others.is_empty() {
                item["fedi3BoostedBy"] = serde_json::json!(others);
            }
        }
        let r = entry.reasons;
        item["fedi3Rank"] = serde_json::json!({
            "followed": r.followed,
            "popularity": r.popularity,
            "reply": r.reply,
            "burst": r.burst,
            "trial": r.trial,
        });
    }
    let next = if to < total {
        Some(format!("{CURSOR}{}:{to}", snapshot.id))
    } else {
        snapshot.tail.clone()
    };
    let mut page = serde_json::json!({"total": total, "items": items, "next": next});
    if first {
        page["newest"] = serde_json::json!(snapshot.newest);
    }
    page
}

pub(super) fn parse_time(value: Option<&Value>) -> Option<i64> {
    let time = time::OffsetDateTime::parse(
        value?.as_str()?,
        &time::format_description::well_known::Rfc3339,
    )
    .ok()?;
    i64::try_from(time.unix_timestamp_nanos() / 1_000_000).ok()
}

/// Orders the recent posts of `feed`. Also returns the posts whose totals are to be asked.
fn build(state: &ApState, feed: Feed) -> Result<(Snapshot, Vec<String>)> {
    let db = &state.social;
    let now = now_ms();
    let mut rows: Vec<GlobalFeedItem> = Vec::new();
    let mut tail: Option<String> = None;
    loop {
        let page = feed.page(db, tail.as_deref())?;
        let old = page
            .items
            .last()
            .is_none_or(|item| item.created_at_ms < now - WINDOW_MS);
        rows.extend(page.items);
        tail = page.next;
        if tail.is_none() || old || rows.len() >= MAX_ROWS {
            break;
        }
    }

    let me = [local_actor(state), canonical_actor_url(&state.cfg)];
    let own = |actor: &str| me.iter().any(|m| m == actor.trim_end_matches('/'));
    let following: HashSet<String> = db
        .list_following_accepted_ids(10_000)?
        .into_iter()
        .map(|a| a.trim_end_matches('/').to_string())
        .collect();
    let hidden = crate::moderation::Hidden::load(state);
    let seen: HashSet<String> = match feed {
        Feed::Reels => crate::story_seen::list(db)?.into_iter().collect(),
        _ => HashSet::new(),
    };

    let mut newest = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut bytes: Vec<Vec<u8>> = Vec::new();
    let mut authors: HashMap<String, String> = HashMap::new();
    let mut boosters: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let Ok(activity) = serde_json::from_slice::<Value>(&row.activity_json) else {
            continue;
        };
        let kind = activity["type"].as_str().unwrap_or("");
        if !matches!(kind, "Create" | "Announce")
            || !feed.shows(&activity)
            || hidden.activity(&activity)
        {
            continue;
        }
        let Some(object_id) = activity_object_ref_id(&activity) else {
            continue;
        };
        if newest.len() < NEWEST {
            newest.extend(activity["id"].as_str().map(str::to_string));
        }
        let object = &activity["object"];
        // The rows of the outbox carry no actor: they are this account's.
        let actor = activity_actor(&activity)
            .or(row.actor_id.as_deref())
            .map_or_else(|| me[1].clone(), |a| a.trim_end_matches('/').to_string());
        let published = parse_time(activity.get("published")).or_else(|| match kind {
            "Create" => parse_time(object.get("published")),
            _ => None,
        });
        if let Some(author) = activity_actor(object).or(object["attributedTo"].as_str()) {
            authors.insert(object_id.clone(), author.trim_end_matches('/').to_string());
        } else if kind == "Create" {
            authors.insert(object_id.clone(), actor.clone());
        }
        if kind == "Announce" {
            let actors = boosters.entry(object_id.clone()).or_default();
            if !actors.contains(&actor) {
                actors.push(actor.clone());
            }
        }
        candidates.push(Candidate {
            followed: own(&actor) || following.contains(&actor),
            reply: kind == "Create" && object["inReplyTo"].as_str().is_some_and(|r| !r.is_empty()),
            // A date in the future must not keep a post on top.
            at_ms: published
                .unwrap_or(row.created_at_ms)
                .min(row.created_at_ms),
            seen: seen.contains(&object_id),
            object_id,
            actor,
            ..Default::default()
        });
        bytes.push(row.activity_json);
    }

    let mut ids: Vec<String> = candidates.iter().map(|c| c.object_id.clone()).collect();
    ids.sort_unstable();
    ids.dedup();
    // Not the reader, whose tastes must not matter, nor the author of the post.
    let verified = db.verified_points(&ids, |object, actor| {
        !own(actor)
            && !hidden.actor(actor)
            && authors.get(object).map(String::as_str) != Some(actor.trim_end_matches('/'))
    })?;
    let declared = db.declared_totals(&ids)?;
    for candidate in &mut candidates {
        candidate.verified = verified.get(&candidate.object_id).copied().unwrap_or(0);
        candidate.declared = declared
            .get(&candidate.object_id)
            .map_or(0, |(totals, _)| totals.points());
    }

    // The ones never asked for, then the ones asked for the longest ago. All the recent
    // posts take turns, read or not, so the requests tell nothing about the reader.
    let mut wanted: Vec<(i64, String)> = ids
        .into_iter()
        .filter(|id| {
            let mine = authors.get(id).is_some_and(|a| own(a));
            !mine && (id.starts_with("https://") || id.starts_with("http://"))
        })
        .map(|id| (declared.get(&id).map_or(0, |(_, at)| *at), id))
        .filter(|(at, _)| *at < now - TOTALS_EVERY_MS)
        .collect();
    wanted.sort_unstable();
    wanted.truncate(TOTALS_PER_ROUND);

    let id = u64::from(rand::random::<u32>());
    let entries = ranking::rank(&candidates, feed.tuning(), now, id)
        .into_iter()
        .map(|placed| Entry {
            boosted_by: boosters
                .remove(&candidates[placed.index].object_id)
                .unwrap_or_default(),
            object_id: std::mem::take(&mut candidates[placed.index].object_id),
            activity_json: std::mem::take(&mut bytes[placed.index]),
            reasons: placed.reasons,
        })
        .collect();
    let snapshot = Snapshot {
        id,
        feed,
        entries,
        newest,
        tail,
    };
    Ok((snapshot, wanted.into_iter().map(|(_, id)| id).collect()))
}

/// Asks the servers of the posts how many people reacted, for the next order.
fn refresh_totals(state: &ApState, ids: Vec<String>) {
    use futures_util::StreamExt;
    if ids.is_empty()
        || state.post_delivery_mode == PostDeliveryMode::P2pOnly
        || state.ranked.refreshing.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        futures_util::stream::iter(ids)
            .for_each_concurrent(TOTALS_AT_ONCE, |id| {
                let state = &state;
                async move {
                    server_view::refresh_counts(state, &id).await;
                }
            })
            .await;
        state.ranked.refreshing.store(false, Ordering::Release);
    });
}

/// Addresses of the public replies to a post of this account, oldest first, without those of
/// people who are blocked or muted.
fn public_replies(state: &ApState, id: &str) -> Vec<String> {
    let hidden = crate::moderation::Hidden::load(state);
    let Ok(page) = state.social.list_note_replies(id, 100, None) else {
        return vec![];
    };
    let mut replies: Vec<String> = page
        .items
        .iter()
        .filter_map(|item| serde_json::from_slice::<Value>(&item.activity_json).ok())
        .filter(|reply| is_public_activity(&reply["object"]) && !hidden.activity(reply))
        .filter_map(|reply| activity_object_ref_id(&reply))
        .filter(|id| !state.social.is_object_deleted(id).unwrap_or(false))
        .collect();
    replies.reverse();
    replies.dedup();
    replies
}

/// Adds to a public post of this account how many people reacted, in the fields that
/// Mastodon uses. Only numbers: who reacted stays on the devices of the account.
pub(super) fn add_totals(state: &ApState, object: &mut Value) -> bool {
    let author = object["attributedTo"].as_str().unwrap_or("");
    let own = [local_actor(state), canonical_actor_url(&state.cfg)];
    let post = object["type"].as_str().is_some_and(is_post_type);
    if !post || !own.iter().any(|a| a == author) || !is_public_activity(object) {
        return false;
    }
    let Some(totals) = object["id"]
        .as_str()
        .and_then(|id| state.social.reaction_totals(id).ok())
    else {
        return false;
    };
    for (key, total) in [
        ("likes", totals.likes),
        ("shares", totals.shares),
        ("replies", totals.replies),
    ] {
        object[key] = serde_json::json!({"type": "Collection", "totalItems": total});
    }
    // Which ones they are, so that who opens the post elsewhere can follow the conversation.
    let id = object["id"].as_str().unwrap_or_default().to_string();
    let replies = public_replies(state, &id);
    if !replies.is_empty() {
        object["replies"]["first"] =
            serde_json::json!({"type": "CollectionPage", "items": replies});
    }
    // The field that PeerTube uses. The views of a story are only for its author.
    if let Some(views) = reel_views(state, object) {
        object["views"] = views.into();
    }
    true
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Public posts of every Fedi3 account, read from the relays that host them.
//!
//! Gossip only reaches the devices connected at the moment a post is published. The
//! relays keep the public posts of their accounts, so reading them fills in what this
//! device missed, also from accounts nobody here follows.
use super::*;
use crate::social_db::NetworkPost;
use futures_util::stream::{self, StreamExt as _};
use std::sync::atomic::AtomicUsize;
use tokio::sync::watch;

const MAX_RELAYS: usize = 64;
const RELAY_PARALLEL: usize = 4;
const PAGE_LIMIT: u32 = 200;
/// Smallest page worth asking for when the posts are large.
const MIN_PAGE_LIMIT: u32 = 25;
const MAX_PAGES: usize = 5;
const MAX_POST_BYTES: usize = 256 * 1024;
const MAX_AGE_MS: i64 = crate::storage_gc::GLOBAL_FEED_TTL_DAYS as i64 * 24 * 60 * 60 * 1000;
/// Pulling the feed down over and over must not ask every relay again.
const MIN_INTERVAL_MS: i64 = 30_000;
const LAST_RUN_KEY: &str = "network_feed_last_run_ms";

#[derive(serde::Deserialize)]
struct NotesPage {
    #[serde(default)]
    items: Vec<NoteItem>,
    next: Option<String>,
    #[serde(default)]
    deleted: Vec<String>,
}

#[derive(serde::Deserialize)]
struct NoteItem {
    note: Value,
    created_at_ms: i64,
}

pub(crate) fn start_worker(
    state: ApState,
    mut shutdown: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let me = canonical_actor_url(&state.cfg);
        if let Err(e) = state.social.mark_fedi3_actors(&[me]) {
            warn!("network feed: own account not marked: {e:#}");
        }
        // At the first start only the own relay is known.
        if state.cfg.relay_base_url.is_some()
            && state
                .social
                .list_relay_entries(2)
                .is_ok_and(|relays| relays.len() < 2)
        {
            tokio::select! {
                _ = crate::relay_sync::fetch_directory_once(&state) => {}
                _ = shutdown.changed() => {}
            }
        }
        while !*shutdown.borrow() {
            if crate::power::catch_up_due(last_run(&state), now_ms()) {
                tokio::select! {
                    _ = sync_once(&state) => {}
                    _ = shutdown.changed() => break,
                }
            }
            tokio::select! {
                _ = crate::power::sleep(300, 900, 1800) => {}
                _ = shutdown.changed() => break,
            }
        }
    })
}

/// For a refresh asked by the user.
pub(super) async fn sync_if_due(state: &ApState) {
    if !(0..MIN_INTERVAL_MS).contains(&(now_ms() - last_run(state))) {
        sync_once(state).await;
    }
}

fn last_run(state: &ApState) -> i64 {
    state
        .social
        .get_local_meta(LAST_RUN_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

async fn sync_once(state: &ApState) {
    let _ = state
        .social
        .set_local_meta(LAST_RUN_KEY, &now_ms().to_string());
    let mut relays = state.social.list_relay_entries(1000).unwrap_or_default();
    // An account without a relay has itself in this list.
    relays.retain(|relay| relay.source != "self" || state.cfg.relay_base_url.is_some());
    // Anyone can announce a relay: the own one and the shared directory come first.
    relays.sort_by_key(|relay| match relay.source.as_str() {
        "self" => 0,
        "directory" => 1,
        _ => 2,
    });
    relays.truncate(MAX_RELAYS);
    let stored = AtomicUsize::new(0);
    stream::iter(relays)
        .for_each_concurrent(RELAY_PARALLEL, |relay| {
            let stored = &stored;
            async move {
                match sync_relay(state, &relay.relay_base_url).await {
                    Ok(count) => {
                        stored.fetch_add(count, Ordering::Relaxed);
                    }
                    Err(e) => debug!("network feed: {} skipped: {e:#}", relay.relay_base_url),
                }
            }
        })
        .await;
    if stored.into_inner() > 0 {
        let _ = state
            .ui_events
            .send(UiEvent::new("timeline", Some("Create".to_string()), None));
    }
}

/// Copies the posts that `relay` indexed since the last time. Returns how many are new.
async fn sync_relay(state: &ApState, relay: &str) -> anyhow::Result<usize> {
    let key = format!("network_feed_since_ms:{relay}");
    let since = state
        .social
        .get_local_meta(&key)?
        .and_then(|v| v.parse::<i64>().ok());
    let me = canonical_actor_url(&state.cfg);
    let oldest = now_ms() - MAX_AGE_MS;
    let mut newest = since;
    let mut cursor: Option<i64> = None;
    let mut limit = PAGE_LIMIT;
    let mut posts = Vec::new();
    let mut deleted = Vec::new();
    for _ in 0..MAX_PAGES {
        let page = fetch_page(relay, &mut limit, since, cursor).await?;
        deleted.extend(page.deleted.into_iter().filter(|id| hosted_by(relay, id)));
        for item in page.items {
            if since.is_some_and(|since| item.created_at_ms <= since) {
                continue;
            }
            newest = newest.max(Some(item.created_at_ms));
            posts.extend(network_post(relay, &me, item).filter(|p| p.published_ms > oldest));
        }
        // Pages after the first are not bounded by `since`.
        cursor = page
            .next
            .and_then(|next| next.parse::<i64>().ok())
            .filter(|next| since.is_none_or(|since| *next > since));
        if cursor.is_none() {
            break;
        }
    }
    let social = state.social.clone();
    let stored =
        tokio::task::spawn_blocking(move || social.store_network_posts(&posts, &deleted)).await??;
    if let Some(newest) = newest.filter(|_| newest != since) {
        // The clock of the relay may be wrong: a mark in the future would hide new posts.
        let mark = newest.min(now_ms());
        state.social.set_local_meta(&key, &mark.to_string())?;
    }
    Ok(stored)
}

/// Reads one page, asking for fewer posts while the answer is too large.
async fn fetch_page(
    relay: &str,
    limit: &mut u32,
    since: Option<i64>,
    cursor: Option<i64>,
) -> anyhow::Result<NotesPage> {
    loop {
        // Relays older than this parameter also send the posts of the others.
        let mut url = format!("{relay}/_fedi3/relay/sync/notes?home=true&limit={limit}");
        match (cursor, since) {
            (Some(cursor), _) => url.push_str(&format!("&cursor={cursor}")),
            (None, Some(since)) => url.push_str(&format!("&since={since}")),
            (None, None) => {}
        }
        let response = crate::net_policy::get_checked(&url, HeaderMap::new())
            .await?
            .error_for_status()?;
        match crate::net_policy::read_capped(response, crate::net_policy::MAX_OUTBOX_PAGE_BYTES)
            .await
        {
            Ok(body) => return Ok(serde_json::from_slice(&body)?),
            Err(_) if *limit > MIN_PAGE_LIMIT => *limit = (*limit / 2).max(MIN_PAGE_LIMIT),
            Err(e) => return Err(e),
        }
    }
}

/// Whether `url` lives on `relay`, or on the subdomain it gives to one of its accounts.
/// The notes are not signed: a relay speaks only for its own accounts.
fn hosted_by(relay: &str, url: &str) -> bool {
    let parts = |url: &str| {
        let uri: Uri = url.parse().ok()?;
        Some((
            uri.scheme_str()?.to_string(),
            uri.authority()?.as_str().to_ascii_lowercase(),
        ))
    };
    match (parts(relay), parts(url)) {
        (Some((relay_scheme, relay)), Some((scheme, host))) => {
            scheme == relay_scheme && (host == relay || host.ends_with(&format!(".{relay}")))
        }
        _ => false,
    }
}

fn network_post(relay: &str, me: &str, item: NoteItem) -> Option<NetworkPost> {
    let note = &item.note;
    let object_id = note["id"].as_str()?.trim();
    let actor_id = note["attributedTo"].as_str()?.trim();
    // Stories and lives last hours and belong to who follows the account.
    let kind = note["fedi3MediaKind"].as_str();
    if !is_post_type(note["type"].as_str()?)
        || kind.is_some_and(|kind| kind != "reel")
        || !is_public_activity(note)
        || same_actor(actor_id, me)
        || !hosted_by(relay, actor_id)
        || !object_origin_matches(actor_id, object_id)
    {
        return None;
    }
    let mut activity = activity_from_note(note)?;
    for key in ["to", "cc", "published"] {
        if let Some(value) = note.get(key) {
            activity[key] = value.clone();
        }
    }
    let published_ms = note["published"]
        .as_str()
        .and_then(|v| {
            time::OffsetDateTime::parse(v, &time::format_description::well_known::Rfc3339).ok()
        })
        .map_or(item.created_at_ms, |v| {
            (v.unix_timestamp_nanos() / 1_000_000) as i64
        })
        .min(now_ms());
    let activity_json = serde_json::to_vec(&activity).ok()?;
    (activity_json.len() <= MAX_POST_BYTES).then(|| NetworkPost {
        object_id: object_id.to_string(),
        activity_id: activity["id"].as_str().unwrap_or_default().to_string(),
        actor_id: actor_id.to_string(),
        published_ms,
        activity_json,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELAY: &str = "https://relay.test";

    fn item(author: &str, id: &str, extra: Value) -> NoteItem {
        let mut note = serde_json::json!({
            "id": id, "type": "Note", "attributedTo": author, "content": "hi",
            "to": ["https://www.w3.org/ns/activitystreams#Public"],
            "published": "2026-01-01T00:00:00Z"
        });
        for (key, value) in extra.as_object().unwrap() {
            note[key] = value.clone();
        }
        NoteItem {
            note,
            created_at_ms: 5,
        }
    }

    #[test]
    fn a_relay_speaks_only_for_its_own_accounts() {
        let accepted = |author: &str, id: &str, extra: Value| {
            network_post(
                RELAY,
                "https://relay.test/users/me",
                item(author, id, extra),
            )
            .is_some()
        };
        let none = || serde_json::json!({});
        let bob = "https://relay.test/users/bob";
        assert!(accepted(
            bob,
            "https://relay.test/users/bob/objects/1",
            none()
        ));
        assert!(accepted(
            "https://bob.relay.test/users/bob",
            "https://bob.relay.test/users/bob/objects/1",
            none()
        ));
        for (author, id) in [
            (
                "https://other.test/users/bob",
                "https://other.test/users/bob/objects/1",
            ),
            (
                "https://evilrelay.test/users/bob",
                "https://evilrelay.test/users/bob/objects/1",
            ),
            (bob, "https://other.test/users/bob/objects/1"),
            (bob, "https://relay.test/users/eve/objects/1"),
            (
                "https://relay.test/users/me",
                "https://relay.test/users/me/objects/1",
            ),
        ] {
            assert!(!accepted(author, id, none()), "{author} {id}");
        }
        let id = "https://relay.test/users/bob/objects/1";
        assert!(!accepted(
            bob,
            id,
            serde_json::json!({"to": [format!("{bob}/followers")]})
        ));
        assert!(!accepted(
            bob,
            id,
            serde_json::json!({"fedi3MediaKind": "story"})
        ));
        assert!(accepted(
            bob,
            id,
            serde_json::json!({"fedi3MediaKind": "reel"})
        ));
    }

    #[test]
    fn a_post_is_dated_when_it_was_published() {
        let post = |published: &str| {
            let id = "https://relay.test/users/bob/objects/1";
            let extra = serde_json::json!({ "published": published });
            network_post(RELAY, "", item("https://relay.test/users/bob", id, extra))
                .unwrap()
                .published_ms
        };
        assert_eq!(post("1970-01-01T00:00:01Z"), 1000);
        assert!(post("2999-01-01T00:00:00Z") <= now_ms());
        assert_eq!(post("yesterday"), 5);
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Exchange of public notes with the other relays.
use super::*;

#[derive(Debug, Deserialize)]
pub(super) struct RelaySyncNotesQuery {
    pub(super) limit: Option<u32>,
    pub(super) since: Option<i64>,
    pub(super) cursor: Option<i64>,
    /// Only the posts of this relay's own accounts. A page can then hold fewer posts, or
    /// none, and still have a next one.
    pub(super) home: Option<bool>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct RelaySyncNoteItem {
    pub(super) note: serde_json::Value,
    pub(super) created_at_ms: i64,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct RelaySyncNotesResponse {
    pub(super) items: Vec<RelaySyncNoteItem>,
    pub(super) next: Option<String>,
    /// Notes removed since `since`. Older relays do not send it.
    #[serde(default)]
    pub(super) deleted: Vec<String>,
}

pub(super) async fn relay_sync_notes(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<RelaySyncNotesQuery>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "relay_sync",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let limit = q.limit.unwrap_or(200).min(200);
    let db = state.db.clone();
    let page = match db.list_relay_notes_sync(limit, q.since, q.cursor).await {
        Ok(v) => v,
        Err(e) => return db_unavailable(&e),
    };
    let home = q.home.unwrap_or(false).then(|| relay_self_base(&state.cfg));
    let items = page
        .items
        .into_iter()
        .filter_map(|(note_json, created_at_ms)| {
            serde_json::from_str::<serde_json::Value>(&note_json)
                .ok()
                .filter(note_visibility::is_public)
                .filter(|note| {
                    home.as_deref().is_none_or(|home| {
                        note_visibility::note_id(note)
                            .is_some_and(|id| note_visibility::relay_hosts_note(home, &id))
                    })
                })
                .map(|note| RelaySyncNoteItem {
                    note,
                    created_at_ms,
                })
        })
        .collect::<Vec<_>>();
    // Once per sync: the following pages carry a cursor.
    let deleted = if q.cursor.is_none() {
        match db.run(move |db| db.relay_note_tombstones(q.since)).await {
            Ok(v) => v,
            Err(e) => return db_unavailable(&e),
        }
    } else {
        Vec::new()
    };
    axum::Json(RelaySyncNotesResponse {
        items,
        next: page.next,
        deleted,
    })
    .into_response()
}

pub(super) async fn sync_relays_once(state: &AppState) {
    futures_util::stream::iter(known_relays(state).await)
        .for_each_concurrent(RELAY_PARALLEL, |relay_url| async move {
            if let Err(e) = sync_relay_notes(state, &relay_url).await {
                debug!(%relay_url, "relay sync skipped: {e:#}");
            }
        })
        .await;
}

/// Pages read from a relay met for the first time: only its recent posts matter.
const FIRST_SYNC_PAGES: u32 = 3;
/// Upper bound for a relay already known, after a long interruption.
const MAX_SYNC_PAGES: u32 = 50;
/// Smallest page worth asking for when the posts are large.
const MIN_SYNC_PAGE: u32 = 10;

/// Copies the public posts indexed by `relay_url` since the last sync.
///
/// Pages go from the newest post backwards, so the mark moves only once they reach the
/// previous one: after an interruption the next sync reads the same pages again, and no post
/// in between is lost.
pub(super) async fn sync_relay_notes(state: &AppState, relay_url: &str) -> Result<()> {
    let key = format!("relay_sync_last_ms:{relay_url}");
    let last_seen = state
        .db
        .relay_meta_get(&key)
        .await?
        .and_then(|v| v.parse::<i64>().ok());
    let max_pages = if last_seen.is_some() {
        MAX_SYNC_PAGES
    } else {
        FIRST_SYNC_PAGES
    };
    let mut limit = state.cfg.relay_sync_limit.clamp(1, 200);
    let mut cursor = None;
    let mut newest = last_seen;

    for _ in 0..max_pages {
        let page = fetch_notes_page(state, relay_url, &mut limit, last_seen, cursor).await?;
        // First the deletions: a note in the same answer was published again.
        note_visibility::apply_peer_deletions(state, relay_url, page.deleted).await;
        let mut reached_last_sync = page.items.is_empty();
        for item in page.items {
            // Pages after the first are not bounded by the last sync.
            if last_seen.is_some_and(|seen| item.created_at_ms <= seen) {
                reached_last_sync = true;
                break;
            }
            newest = newest.max(Some(item.created_at_ms));
            if let Some(indexed) = note_to_index(&item.note) {
                let from_home = note_visibility::relay_hosts_note(relay_url, &indexed.note_id);
                state.db.upsert_relay_note(&indexed, from_home).await?;
            }
        }
        cursor = page.next.and_then(|v| v.parse::<i64>().ok());
        if reached_last_sync || cursor.is_none() {
            break;
        }
    }

    match newest {
        Some(newest) if Some(newest) != last_seen => {
            state.db.relay_meta_set(&key, &newest.to_string()).await
        }
        _ => Ok(()),
    }
}

/// Reads one page, asking for fewer posts while the answer is too large. Without this a run
/// of long posts would stop the sync with that relay for good.
async fn fetch_notes_page(
    state: &AppState,
    relay_url: &str,
    limit: &mut u32,
    since: Option<i64>,
    cursor: Option<i64>,
) -> Result<RelaySyncNotesResponse> {
    loop {
        let mut url = format!("{relay_url}/_fedi3/relay/sync/notes?limit={limit}");
        match (cursor, since) {
            (Some(cursor), _) => url.push_str(&format!("&cursor={cursor}")),
            (None, Some(since)) => url.push_str(&format!("&since={since}")),
            (None, None) => {}
        }
        match fetch_peer_json(state, &url, ACCEPT_ACTIVITY, MAX_PEER_PAGE_BYTES).await {
            Err(e) if e.is::<BodyTooLarge>() && *limit > MIN_SYNC_PAGE => {
                *limit = (*limit / 2).max(MIN_SYNC_PAGE);
            }
            page => return page,
        }
    }
}

/// How long the users of a peer stay known after its last answer. A peer that is restarting
/// must not turn its users into unknown ones.
const REMOTE_USER_TTL_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Deserialize)]
struct PeerUsers {
    #[serde(default)]
    users: Vec<String>,
}

/// Learns which users live on the configured peer relays, so that requests addressed to a
/// user hosted elsewhere can be routed to their home relay.
pub(super) async fn sync_peer_users(state: &AppState) {
    let peers = match state.db.list_peers().await {
        Ok(peers) => peers,
        Err(e) => {
            error!("peer list unavailable: {e:#}");
            return;
        }
    };
    futures_util::stream::iter(peers)
        .for_each_concurrent(RELAY_PARALLEL, |(peer_url, _)| async move {
            if let Err(e) = sync_users_of_peer(state, &peer_url).await {
                debug!(%peer_url, "peer user sync skipped: {e:#}");
            }
        })
        .await;
    if let Err(e) = state
        .db
        .prune_remote_users(now_ms() - REMOTE_USER_TTL_MS)
        .await
    {
        error!("peer user cleanup failed: {e:#}");
    }
}

async fn sync_users_of_peer(state: &AppState, peer_url: &str) -> Result<()> {
    let url = format!("{}/_fedi3/relay/users", peer_url.trim_end_matches('/'));
    let directory: PeerUsers =
        fetch_peer_json(state, &url, "application/json", MAX_PEER_PAGE_BYTES).await?;
    state.db.mark_peer_seen(peer_url).await?;
    for user in directory.users {
        state.db.upsert_remote_user(&user, peer_url).await?;
    }
    Ok(())
}

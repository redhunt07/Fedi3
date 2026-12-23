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
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    };
    let items = page
        .items
        .into_iter()
        .filter_map(|(note_json, created_at_ms)| {
            serde_json::from_str::<serde_json::Value>(&note_json)
                .ok()
                .filter(note_visibility::is_public)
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
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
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

pub(super) async fn sync_relays_once(state: &AppState) -> Result<()> {
    let self_url = state.cfg.public_url.clone();
    let relays = {
        let db = state.db.clone();
        let mut out = db
            .list_relays(500)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _, _, _, _)| url)
            .collect::<Vec<_>>();
        for r in &state.cfg.seed_relays {
            out.push(r.clone());
        }
        out.sort();
        out.dedup();
        if let Some(self_url) = &self_url {
            out.retain(|u| u != self_url);
        }
        out
    };

    for relay_url in relays {
        if let Err(e) = sync_relay_notes(state, &relay_url).await {
            error!(relay_url = %relay_url, "relay sync failed: {e:#}");
        }
    }
    Ok(())
}

pub(super) async fn sync_relay_notes(state: &AppState, relay_url: &str) -> Result<()> {
    let key = format!("relay_sync_last_ms:{relay_url}");
    let last_seen = {
        let db = state.db.clone();
        db.relay_meta_get(&key)
            .await
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
    };
    let limit = state.cfg.relay_sync_limit.clamp(1, 200);
    let mut cursor = None;
    let mut since = last_seen;
    let mut max_seen = last_seen.unwrap_or(0);
    let mut pages = 0u32;

    while pages < 3 {
        let mut url = format!(
            "{}/_fedi3/relay/sync/notes?limit={}",
            relay_url.trim_end_matches('/'),
            limit
        );
        if let Some(s) = since {
            url.push_str(&format!("&since={s}"));
        }
        if let Some(c) = cursor {
            url.push_str(&format!("&cursor={c}"));
        }
        let accept = "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\", application/json";
        let data = match fetch_peer_json::<RelaySyncNotesResponse>(
            state,
            &url,
            accept,
            MAX_PEER_PAGE_BYTES,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => {
                debug!(%url, "relay sync page skipped: {e:#}");
                break;
            }
        };
        // First the deletions: a note in the same answer was published again.
        note_visibility::apply_peer_deletions(state, relay_url, data.deleted).await;
        if data.items.is_empty() {
            break;
        }
        let db = state.db.clone();
        for item in data.items {
            if item.created_at_ms > max_seen {
                max_seen = item.created_at_ms;
            }
            if let Some(indexed) = note_to_index(&item.note) {
                let from_home = note_visibility::relay_hosts_note(relay_url, &indexed.note_id);
                let _ = db.upsert_relay_note(&indexed, from_home).await;
            }
        }
        drop(db);
        pages += 1;
        if let Some(next) = data.next.and_then(|v| v.parse::<i64>().ok()) {
            cursor = Some(next);
            since = None;
        } else {
            break;
        }
    }

    if max_seen > last_seen.unwrap_or(0) {
        let db = state.db.clone();
        let _ = db.relay_meta_set(&key, &max_seen.to_string()).await;
    }
    Ok(())
}

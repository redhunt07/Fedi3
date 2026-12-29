/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Periodic reading of the local users' outboxes for the search index.
//!
//! The pages come from the users' devices. Each page is asked for with the
//! `ETag` of the previous read, so a device whose posts did not change answers
//! without sending them again. A device that sends no `ETag` is read in full.
use super::*;

/// A page is read in full again after this long, in case the index lost something.
const FULL_READ_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// What an outbox page contained when it was last indexed.
#[derive(Clone)]
struct KnownPage {
    etag: String,
    next: Option<String>,
    scan: note_visibility::OutboxScan,
    read_at: Instant,
}

type KnownPages = HashMap<String, KnownPage>;

/// The pages that are in the index as their device last sent them, by user and address.
#[derive(Default)]
pub(super) struct OutboxReads {
    users: std::sync::Mutex<HashMap<String, KnownPages>>,
}

impl OutboxReads {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, KnownPages>> {
        self.users.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes the pages out: if storing them back fails half way, they are read again.
    fn take(&self, user: &str) -> KnownPages {
        self.lock().remove(user).unwrap_or_default()
    }

    fn store(&self, user: &str, pages: KnownPages) {
        if !pages.is_empty() {
            self.lock().insert(user.to_string(), pages);
        }
    }

    pub(super) fn forget(&self, user: &str) {
        self.lock().remove(user);
    }

    pub(super) fn clear(&self) {
        self.lock().clear();
    }
}

enum Page {
    Unchanged,
    Read {
        value: serde_json::Value,
        etag: Option<String>,
    },
}

async fn fetch_page(state: &AppState, url: &str, known: Option<&KnownPage>) -> Result<Page> {
    let known_etag = known.map(|page| page.etag.as_str());
    let resp = send_peer_get(state, url, ACCEPT_ACTIVITY, known_etag).await?;
    if known.is_some() && resp.status() == StatusCode::NOT_MODIFIED {
        FETCH_REQUESTS.fetch_add(1, Ordering::Relaxed);
        return Ok(Page::Unchanged);
    }
    let etag = resp
        .headers()
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let value = read_peer_json(url, resp, MAX_PEER_PAGE_BYTES).await?;
    Ok(Page::Read { value, etag })
}

pub(super) async fn run_once(state: &AppState) -> Result<()> {
    let mut offset = 0u32;
    let batch = 200u32;
    loop {
        let users = {
            let db = state.db.clone();
            db.list_users(batch, offset).await.unwrap_or_default()
        };
        if users.is_empty() {
            break;
        }
        for (user, _created_at_ms, disabled) in users {
            if disabled != 0 {
                continue;
            }
            if let Err(e) = index_user(state, &user).await {
                error!(%user, "outbox index error: {e:#}");
                let db = state.db.clone();
                let _ = db.upsert_outbox_index_state(&user, false).await;
            }
        }
        offset = offset.saturating_add(batch);
    }
    let db = state.db.clone();
    let _ = db
        .relay_meta_set("search_index_last_ms", &now_ms().to_string())
        .await;
    Ok(())
}

pub(super) async fn index_user(state: &AppState, user: &str) -> Result<()> {
    // Offline users are answered from the cached page, which says nothing about
    // the notes that are missing from it.
    let was_online = state.tunnels.read().await.contains_key(user);
    let mut known = state.outbox_reads.take(user);
    known.retain(|_, page| page.read_at.elapsed() < FULL_READ_EVERY);
    let mut current = KnownPages::new();
    let mut scan = note_visibility::OutboxScan::default();
    let mut next_url: Option<String> = Some(first_page_url(state, user));
    let mut pages = 0u32;
    let mut failed = false;
    while let Some(url) = next_url.take() {
        if pages >= state.cfg.outbox_index_pages.max(1) {
            next_url = Some(url);
            break;
        }
        pages += 1;
        let known_page = known.remove(&url);
        match fetch_page(state, &url, known_page.as_ref()).await {
            Ok(Page::Unchanged) => {
                let Some(page) = known_page else { break };
                scan.extend(&page.scan);
                next_url = page.next.clone();
                current.insert(url, page);
            }
            Ok(Page::Read { value, etag }) => {
                let mut page_scan = note_visibility::OutboxScan::default();
                let indexed = page_scan.index_page(state, user, &value).await;
                scan.extend(&page_scan);
                next_url = next_url_from_collection(state, user, &value);
                if let Some(etag) = etag.filter(|_| indexed) {
                    current.insert(
                        url,
                        KnownPage {
                            etag,
                            next: next_url.clone(),
                            scan: page_scan,
                            read_at: Instant::now(),
                        },
                    );
                }
            }
            Err(e) => {
                debug!(%url, "outbox page skipped: {e:#}");
                failed = true;
                break;
            }
        }
    }
    if was_online && !failed && state.tunnels.read().await.contains_key(user) {
        scan.remove_missing(state, user, next_url.is_none()).await?;
    } else {
        // The pages this read did not reach are still as they were indexed.
        current.extend(known);
    }
    if !was_online || failed {
        index_cached_outbox(state, user).await;
    }
    state.outbox_reads.store(user, current);
    let db = state.db.clone();
    let _ = db.upsert_outbox_index_state(user, true).await;
    Ok(())
}

/// Indexes the copy of the outbox kept for when the user is offline, without passing through
/// the public address, which a relay cannot always reach from inside its own network. Without
/// this the posts of who is seldom online leave the index when they expire, and never return.
async fn index_cached_outbox(state: &AppState, user: &str) {
    let Ok(Some(json)) = state.db.get_collection_cache(user, "outbox").await else {
        return;
    };
    let visible = visible_cached_outbox(state, user, json).await;
    if let Ok(page) = serde_json::from_str(&visible) {
        note_visibility::OutboxScan::default()
            .index_page(state, user, &page)
            .await;
    }
}

fn first_page_url(state: &AppState, user: &str) -> String {
    let base = user_base_url(&state.cfg, user);
    format!(
        "{base}/users/{user}/outbox?page=true&limit={}",
        state.cfg.outbox_index_page_limit.max(1)
    )
}

fn next_url_from_collection(
    state: &AppState,
    user: &str,
    value: &serde_json::Value,
) -> Option<String> {
    let next = value.get("next")?;
    let raw = if let Some(s) = next.as_str() {
        s.to_string()
    } else if let Some(obj) = next.as_object() {
        obj.get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    if raw.trim().is_empty() {
        return None;
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Some(raw);
    }
    let base = user_base_url(&state.cfg, user);
    if raw.starts_with('/') {
        return Some(format!("{base}{raw}"));
    }
    Some(format!("{base}/users/{user}/outbox?{raw}"))
}

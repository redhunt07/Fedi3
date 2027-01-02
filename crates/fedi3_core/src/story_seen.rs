/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Stories and reels this account has already watched.
//!
//! The list lives in the local database, so it survives a restart, and reaches
//! the account's other devices through the encrypted chat spool. What was
//! watched while the relay was unreachable is sent when it is back. The device that
//! watched them also tells their authors (see `ap::views`).

use std::time::Duration;

use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::ap::ApState;
use crate::chat::{ChatEnvelope, ChatPayload};
use crate::social_db::SocialDb;
use crate::ui_events::UiEvent;

/// Operation of the self-addressed chat payload, and kind of the UI event.
pub const OP: &str = "stories_seen";
/// Stories last a day and the tray keeps reels for a week.
const RETENTION_MS: i64 = 30 * 24 * 60 * 60 * 1000;
pub const MAX_BATCH: usize = 200;
const SNAPSHOT_MAX: i64 = 2000;
const MAX_ID_LEN: usize = 2048;
/// Stories are watched one after the other: wait a little and send them
/// together, because the relay keeps every envelope in a bounded queue.
const BATCH_DELAY: Duration = Duration::from_secs(3);
const RETRY_MIN: Duration = Duration::from_secs(15);
const RETRY_MAX: Duration = Duration::from_secs(600);

/// A watched note, as it is copied to a device that was just linked.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeenStory {
    #[serde(default)]
    pub note_id: String,
    #[serde(default)]
    pub seen_at_ms: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Wire {
    ids: Vec<String>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

/// Records watched notes and returns how many were new. `announced` marks the
/// ones the other devices already know about.
fn insert(db: &SocialDb, ids: &[String], seen_at_ms: i64, announced: bool) -> Result<usize> {
    let stories = ids.iter().map(|id| (id.as_str(), seen_at_ms));
    insert_dated(db, stories, announced)
}

fn insert_dated<'a>(
    db: &SocialDb,
    stories: impl Iterator<Item = (&'a str, i64)>,
    announced: bool,
) -> Result<usize> {
    let oldest = now_ms() - RETENTION_MS;
    let mut conn = db.connect()?;
    let tx = conn.transaction()?;
    let mut added = 0;
    for (id, seen_at_ms) in stories {
        let id = id.trim();
        if id.is_empty() || id.len() > MAX_ID_LEN || seen_at_ms <= oldest {
            continue;
        }
        let new = tx.execute(
            "INSERT OR IGNORE INTO stories_seen(note_id,seen_at_ms,announced) VALUES(?1,?2,?3)",
            params![id, seen_at_ms, announced],
        )?;
        // What another device watched, that device tells the author.
        if new > 0 && !announced {
            tx.execute("INSERT OR IGNORE INTO views_due(note_id) VALUES(?1)", [id])?;
        }
        added += new;
    }
    tx.execute("DELETE FROM stories_seen WHERE seen_at_ms<=?1", [oldest])?;
    tx.commit()?;
    Ok(added)
}

/// Everything watched, with its date, for a device that was just linked.
pub(crate) fn snapshot(db: &SocialDb) -> Result<Vec<SeenStory>> {
    let conn = db.connect()?;
    let mut stmt = conn.prepare(
        "SELECT note_id,seen_at_ms FROM stories_seen WHERE seen_at_ms>?1
         ORDER BY seen_at_ms DESC LIMIT ?2",
    )?;
    let stories = stmt
        .query_map(params![now_ms() - RETENTION_MS, SNAPSHOT_MAX], |r| {
            Ok(SeenStory {
                note_id: r.get(0)?,
                seen_at_ms: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(stories)
}

/// Adds what another device of the account copied here.
pub(crate) fn import(state: &ApState, stories: &[SeenStory]) -> Result<()> {
    let now = now_ms();
    let stories = stories
        .iter()
        .take(SNAPSHOT_MAX as usize)
        .map(|story| (story.note_id.as_str(), story.seen_at_ms.min(now)));
    let added = insert_dated(&state.social, stories, true)?;
    if added > 0 {
        let _ = state.ui_events.send(UiEvent::new(OP, None, None));
    }
    Ok(())
}

/// Notes watched on this device.
pub fn mark(state: &ApState, ids: &[String]) -> Result<()> {
    if insert(&state.social, ids, now_ms(), false)? > 0 {
        state.stories_seen.notify_one();
    }
    Ok(())
}

/// Every note watched on any device, newest first.
pub fn list(db: &SocialDb) -> Result<Vec<String>> {
    let conn = db.connect()?;
    let mut stmt = conn
        .prepare("SELECT note_id FROM stories_seen WHERE seen_at_ms>?1 ORDER BY seen_at_ms DESC")?;
    let ids = stmt
        .query_map([now_ms() - RETENTION_MS], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

fn pending(db: &SocialDb) -> Result<Vec<String>> {
    let conn = db.connect()?;
    let mut stmt = conn.prepare(
        "SELECT note_id FROM stories_seen WHERE announced=0 ORDER BY seen_at_ms LIMIT ?1",
    )?;
    let ids = stmt
        .query_map([MAX_BATCH as i64], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

fn mark_announced(db: &SocialDb, ids: &[String]) -> Result<()> {
    let mut conn = db.connect()?;
    let tx = conn.transaction()?;
    for id in ids {
        tx.execute("UPDATE stories_seen SET announced=1 WHERE note_id=?1", [id])?;
    }
    tx.commit()?;
    Ok(())
}

/// Sends what the other devices do not know yet. False when it must be retried.
async fn announce_pending(state: &ApState) -> Result<bool> {
    loop {
        let ids = pending(&state.social)?;
        if ids.is_empty() {
            return Ok(true);
        }
        let actor = crate::ap::local_actor(state);
        let thread_id = crate::ap::chat_dm_thread_id(std::slice::from_ref(&actor));
        let payload = ChatPayload {
            op: OP.to_string(),
            text: Some(serde_json::to_string(&Wire { ids: ids.clone() })?),
            reply_to: None,
            message_id: None,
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
        let envelope_id = format!("urn:fedi3:chat:device:{}", crate::chat::random_id());
        if !crate::chat::self_sync_chat_payload(state, &thread_id, &payload, &envelope_id).await {
            return Ok(false);
        }
        mark_announced(&state.social, &ids)?;
    }
}

/// Handles the list of another device, received through the spool.
pub fn handle_inbound(state: &ApState, env: &ChatEnvelope, payload: &ChatPayload) -> Result<()> {
    // The envelope signature already proved the sender: only the account itself
    // says what it watched.
    if !crate::chat::is_local_actor(state, &env.sender_actor)
        || env.sender_device == crate::chat::device_id(&state.social)?
    {
        return Ok(());
    }
    let Ok(wire) = serde_json::from_str::<Wire>(payload.text.as_deref().unwrap_or("")) else {
        warn!("invalid list of watched stories from another device");
        return Ok(());
    };
    let seen_at_ms = env.created_at_ms.min(now_ms());
    if insert(&state.social, &wire.ids, seen_at_ms, true)? > 0 {
        let _ = state.ui_events.send(UiEvent::new(OP, None, None));
    }
    Ok(())
}

pub fn start_worker(
    state: ApState,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut retry = RETRY_MIN;
        loop {
            let views = crate::ap::views::send_views(&state).await;
            if let Err(e) = &views {
                warn!("views not sent to the authors: {e:#}");
            }
            let announced = match announce_pending(&state).await {
                Ok(sent) => sent,
                Err(e) => {
                    warn!("watched stories not sent to the other devices: {e}");
                    false
                }
            };
            let sent = announced && views.is_ok();
            let wait = async {
                if sent {
                    state.stories_seen.notified().await;
                    tokio::time::sleep(BATCH_DELAY).await;
                } else {
                    tokio::time::sleep(retry).await;
                }
            };
            tokio::select! {
                _ = wait => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
            }
            retry = if sent {
                RETRY_MIN
            } else {
                (retry * 2).min(RETRY_MAX)
            };
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watched_notes_survive_a_restart_and_expire() {
        let dir = crate::test_support::TempDir::new("stories-seen");
        let path = dir.path().join("fedi3.db");
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let db = SocialDb::open(&path).unwrap();
        assert_eq!(
            insert(&db, &ids(&["a", "", "b"]), now_ms(), false).unwrap(),
            2
        );
        // Already watched here: the copy of another device changes nothing.
        assert_eq!(insert(&db, &ids(&["a"]), now_ms(), true).unwrap(), 0);
        let old = now_ms() - RETENTION_MS - 1;
        assert_eq!(insert(&db, &ids(&["old"]), old, true).unwrap(), 0);
        drop(db);

        let db = SocialDb::open(&path).unwrap();
        let mut seen = list(&db).unwrap();
        seen.sort();
        assert_eq!(seen, ["a", "b"]);
        assert_eq!(pending(&db).unwrap().len(), 2);
        mark_announced(&db, &ids(&["a"])).unwrap();
        assert_eq!(pending(&db).unwrap(), ["b"]);

        // The authors hear of what was watched here, once.
        assert_eq!(
            insert(&db, &ids(&["elsewhere"]), now_ms(), true).unwrap(),
            1
        );
        assert_eq!(db.views_due(10).unwrap(), ["a", "b"]);
        db.views_sent(&ids(&["a"])).unwrap();
        assert_eq!(db.views_due(10).unwrap(), ["b"]);
    }
}

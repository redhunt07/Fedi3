/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Posts to publish later.
//!
//! A scheduled post is the activity the app would have sent to the outbox, kept
//! in the database of this device with its time. It is not copied to the other
//! devices of the account: one device alone publishes it, so it goes out once.
//! Nothing leaves the device before its time. When the device is off at that
//! time, the post goes out as soon as the core runs again.
//!
//! The same worker sends the totals of the polls of the account, which are due
//! at a time as well.

use std::time::Duration;

use anyhow::{ensure, Context as _, Result};
use http::StatusCode;
use rusqlite::{params, OptionalExtension as _};
use serde::Serialize;
use serde_json::Value;
use tracing::warn;

use crate::ap::ApState;
use crate::social_db::SocialDb;
use crate::ui_events::UiEvent;

/// Kind of the UI event sent when the list changes.
pub const EVENT: &str = "scheduled";
pub const MAX_POSTS: i64 = 100;
pub const MAX_ACTIVITY_BYTES: usize = 512 * 1024;
/// A post further away than this is a mistake in the date.
pub const MAX_AHEAD_MS: i64 = 366 * 24 * 60 * 60 * 1000;
/// Tries, each later than the one before, before a post waits for the user.
const MAX_ATTEMPTS: i64 = 6;
const RETRY_MS: i64 = 5 * 60 * 1000;
const MAX_SLEEP: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Serialize)]
pub struct ScheduledPost {
    pub id: String,
    pub publish_at_ms: i64,
    pub created_at_ms: i64,
    pub activity: Value,
    /// It was refused and waits for the user to change or delete it.
    pub failed: bool,
    pub error: Option<String>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScheduledPost> {
    let bytes: Vec<u8> = r.get(3)?;
    Ok(ScheduledPost {
        id: r.get(0)?,
        publish_at_ms: r.get(1)?,
        created_at_ms: r.get(2)?,
        activity: serde_json::from_slice(&bytes).unwrap_or_default(),
        failed: r.get(4)?,
        error: r.get(5)?,
    })
}

const COLUMNS: &str = "id,publish_at_ms,created_at_ms,activity_json,failed,last_error";

/// What is accepted for later: a new post of the account, of a reasonable size,
/// at a time that makes sense. The rest is checked when it is published.
fn check(activity: &Value, publish_at_ms: i64, now: i64) -> Result<Vec<u8>> {
    ensure!(
        activity["type"] == "Create" && activity["object"].is_object(),
        "only a new post can be scheduled"
    );
    ensure!(
        activity["object"].get("fedi3MediaKind").is_none(),
        "stories, reels and lives cannot be scheduled"
    );
    ensure!(
        publish_at_ms > now && publish_at_ms - now <= MAX_AHEAD_MS,
        "the time must be within a year from now"
    );
    if let Some(object) = activity["object"].as_object() {
        // The time of a poll starts when it is published.
        crate::polls::prepare(&mut object.clone(), publish_at_ms).map_err(anyhow::Error::msg)?;
    }
    let bytes = serde_json::to_vec(activity)?;
    ensure!(bytes.len() <= MAX_ACTIVITY_BYTES, "post too large");
    Ok(bytes)
}

pub fn list(db: &SocialDb) -> Result<Vec<ScheduledPost>> {
    let conn = db.connect()?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM scheduled_posts ORDER BY publish_at_ms, id"
    ))?;
    let posts = stmt.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
    Ok(posts)
}

pub fn get(db: &SocialDb, id: &str) -> Result<Option<ScheduledPost>> {
    Ok(db
        .connect()?
        .query_row(
            &format!("SELECT {COLUMNS} FROM scheduled_posts WHERE id=?1"),
            [id],
            row,
        )
        .optional()?)
}

/// Keeps a post for later and returns its id. The activity gets its id now, so
/// that publishing it again after an interruption cannot make a second post.
pub fn add(db: &SocialDb, me: &str, mut activity: Value, publish_at_ms: i64) -> Result<String> {
    let now = now_ms();
    activity["id"] = db.new_activity_id(me).into();
    let bytes = check(&activity, publish_at_ms, now)?;
    let conn = db.connect()?;
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM scheduled_posts", [], |r| r.get(0))?;
    ensure!(count < MAX_POSTS, "too many scheduled posts");
    let id = hex::encode(rand::random::<[u8; 12]>());
    conn.execute(
        "INSERT INTO scheduled_posts(id,publish_at_ms,created_at_ms,activity_json) VALUES(?1,?2,?3,?4)",
        params![id, publish_at_ms, now, bytes],
    )?;
    Ok(id)
}

/// Changes the time, the post, or both. A post that had failed is tried again.
pub fn update(
    db: &SocialDb,
    id: &str,
    activity: Option<Value>,
    publish_at_ms: Option<i64>,
) -> Result<bool> {
    let Some(old) = get(db, id)? else {
        return Ok(false);
    };
    let mut activity = activity.unwrap_or_else(|| old.activity.clone());
    activity["id"] = old.activity["id"].clone();
    let publish_at_ms = publish_at_ms.unwrap_or(old.publish_at_ms);
    let bytes = check(&activity, publish_at_ms, now_ms())?;
    let changed = db.connect()?.execute(
        "UPDATE scheduled_posts SET publish_at_ms=?2, activity_json=?3, attempts=0, failed=0,
           last_error=NULL WHERE id=?1",
        params![id, publish_at_ms, bytes],
    )?;
    Ok(changed > 0)
}

pub fn remove(db: &SocialDb, id: &str) -> Result<bool> {
    let removed = db
        .connect()?
        .execute("DELETE FROM scheduled_posts WHERE id=?1", [id])?;
    Ok(removed > 0)
}

fn due(db: &SocialDb, now: i64) -> Result<Vec<String>> {
    let conn = db.connect()?;
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM scheduled_posts WHERE failed=0 AND publish_at_ms+attempts*?2<=?1
          ORDER BY publish_at_ms LIMIT 20",
    )?;
    let ids = stmt
        .query_map([now, RETRY_MS], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

fn next_due(db: &SocialDb) -> Result<Option<i64>> {
    Ok(db.connect()?.query_row(
        "SELECT MIN(publish_at_ms+attempts*?1) FROM scheduled_posts WHERE failed=0",
        [RETRY_MS],
        |r| r.get(0),
    )?)
}

/// Publishes a scheduled post now and takes it off the list. On a refusal the
/// post stays, with the reason.
pub async fn publish(state: &ApState, id: &str) -> Result<()> {
    let post = get(&state.social, id)?.context("scheduled post not found")?;
    let resp = crate::ap::publish_activity(state, post.activity).await;
    let status = resp.status();
    if status == StatusCode::ACCEPTED {
        remove(&state.social, id)?;
        let _ = state.ui_events.send(UiEvent::new(EVENT, None, None));
        return Ok(());
    }
    let body = axum::body::to_bytes(resp.into_body(), 4096)
        .await
        .unwrap_or_default();
    let error = format!("{status}: {}", String::from_utf8_lossy(&body));
    // A refusal of the post itself will not change with time; a failure of the
    // database or of the queue may.
    let conn = state.social.connect()?;
    conn.execute(
        "UPDATE scheduled_posts SET attempts=attempts+1, last_error=?2,
           failed=(?3 OR attempts+1>=?4) WHERE id=?1",
        params![id, error, status.is_client_error(), MAX_ATTEMPTS],
    )?;
    let _ = state.ui_events.send(UiEvent::new(EVENT, None, None));
    anyhow::bail!("scheduled post not published: {error}")
}

/// Does what is due and returns how long until the next thing is.
async fn run_due(state: &ApState) -> Result<Duration> {
    let now = now_ms();
    for id in due(&state.social, now)? {
        if let Err(e) = publish(state, &id).await {
            warn!("{e:#}");
        }
    }
    for poll in crate::polls::due_announcements(&state.social, now)? {
        let next = match crate::ap::announce_poll(state, &poll).await {
            Ok(next) => next,
            Err(e) => {
                warn!("totals of a poll not sent: {e:#}");
                Some(now + RETRY_MS)
            }
        };
        crate::polls::announced(&state.social, &poll, next)?;
    }
    let next = [
        next_due(&state.social)?,
        crate::polls::next_announcement(&state.social)?,
    ]
    .into_iter()
    .flatten()
    .min();
    Ok(match next {
        Some(at) => Duration::from_millis((at - now_ms()).max(1000) as u64).min(MAX_SLEEP),
        None => MAX_SLEEP,
    })
}

pub fn start_worker(
    state: ApState,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let wait = match run_due(&state).await {
                Ok(wait) => wait,
                Err(e) => {
                    warn!("scheduled posts not checked: {e:#}");
                    Duration::from_secs(60)
                }
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = state.publisher.notified() => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ME: &str = "https://relay.test/users/alice";

    fn note(text: &str) -> Value {
        json!({"type": "Create", "actor": ME, "to": ["https://www.w3.org/ns/activitystreams#Public"],
               "object": {"type": "Note", "content": text}})
    }

    fn db(name: &str) -> (crate::test_support::TempDir, SocialDb) {
        let dir = crate::test_support::TempDir::new(name);
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        (dir, db)
    }

    #[test]
    fn a_post_waits_for_its_time_and_keeps_its_id_when_changed() {
        let (_dir, db) = db("scheduled");
        let later = now_ms() + 3_600_000;
        let id = add(&db, ME, note("first"), later).unwrap();
        let kept = get(&db, &id).unwrap().unwrap();
        let activity_id = kept.activity["id"].as_str().unwrap().to_owned();
        assert!(activity_id.starts_with(ME));
        assert!(due(&db, now_ms()).unwrap().is_empty());
        assert_eq!(due(&db, later).unwrap(), std::slice::from_ref(&id));
        assert_eq!(next_due(&db).unwrap(), Some(later));

        assert!(update(&db, &id, Some(note("second")), Some(later + 1000)).unwrap());
        let kept = get(&db, &id).unwrap().unwrap();
        assert_eq!(kept.activity["object"]["content"], "second");
        assert_eq!(kept.activity["id"], activity_id.as_str());
        assert_eq!(kept.publish_at_ms, later + 1000);

        assert!(remove(&db, &id).unwrap());
        assert!(!update(&db, &id, None, Some(later)).unwrap());
        assert!(list(&db).unwrap().is_empty());
    }

    #[test]
    fn what_cannot_be_published_later_is_refused_at_once() {
        let (_dir, db) = db("scheduled-refused");
        let later = now_ms() + 3_600_000;
        assert!(add(&db, ME, note("past"), now_ms() - 1).is_err());
        assert!(add(&db, ME, note("far"), now_ms() + MAX_AHEAD_MS + 60_000).is_err());
        assert!(add(&db, ME, json!({"type": "Like", "object": "x"}), later).is_err());
        let mut story = note("story");
        story["object"]["fedi3MediaKind"] = "story".into();
        assert!(add(&db, ME, story, later).is_err());
        let mut poll = note("poll");
        poll["object"]["type"] = "Question".into();
        poll["object"]["oneOf"] = json!(["only one"]);
        poll["object"][crate::polls::EXPIRES_IN] = 3600.into();
        assert!(add(&db, ME, poll.clone(), later).is_err());
        poll["object"]["oneOf"] = json!(["yes", "no"]);
        let id = add(&db, ME, poll, later).unwrap();
        // The poll is kept as written: its time starts when it is published.
        let kept = get(&db, &id).unwrap().unwrap();
        assert_eq!(kept.activity["object"][crate::polls::EXPIRES_IN], 3600);
        assert!(kept.activity["object"].get("endTime").is_none());
    }
}

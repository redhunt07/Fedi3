/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::{Context, Result};
use rand::{rngs::SysRng, Rng};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};

mod actors;
mod chat_calls;
mod chat_delivery;
mod chat_groups;
mod chat_keys;
mod chat_messages;
mod chat_sync;
mod chat_threads;
mod feeds;
mod followed;
mod follows;
mod inbox;
mod media;
mod moderation;
mod news;
mod objects;
mod outbox;
mod people;
mod pool;
mod popularity;
mod private_posts;
mod profile_extras;
mod prune;
mod reactions;
mod relays;
mod search;
mod views;

pub use actors::*;
pub use chat_delivery::*;
pub use chat_groups::*;
pub use chat_messages::*;
pub use chat_threads::*;
pub use feeds::*;
pub use followed::*;
pub use follows::*;
pub use media::*;
pub use moderation::*;
pub use news::*;
pub use objects::*;
use outbox::*;
pub(crate) use pool::*;
pub use popularity::*;
pub use private_posts::*;
pub(crate) use profile_extras::*;
pub use prune::*;
pub use relays::*;
pub(crate) use search::*;
pub use views::*;

/// The JSON of an activity and the time it was stored.
type TimedActivity = (Vec<u8>, i64);

#[derive(Clone)]
pub struct SocialDb {
    path: PathBuf,
    pool: std::sync::Arc<ConnPool>,
    pub(crate) account_notify: std::sync::Arc<tokio::sync::Notify>,
    pub(crate) account_capture: std::sync::Arc<crate::account_changes::CaptureState>,
    pub(crate) chat_notify: std::sync::Arc<tokio::sync::Notify>,
}

impl SocialDb {
    pub(crate) fn data_dir(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new("."))
    }

    pub fn open(db_path: impl AsRef<Path>) -> Result<Self> {
        let path = db_path.as_ref().to_path_buf();
        let mut conn = open_with_pragmas(&path)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS inbox_seen (
              activity_id TEXT PRIMARY KEY,
              seen_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS inbox_items (
              activity_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              actor_id TEXT NULL,
              type TEXT NULL,
              activity_json BLOB NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_inbox_created ON inbox_items(created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS objects (
              object_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              updated_at_ms INTEGER NOT NULL,
              deleted INTEGER NOT NULL,
              object_json BLOB NOT NULL
            );

            CREATE TABLE IF NOT EXISTS object_attachments (
              object_id TEXT NOT NULL,
              url TEXT NOT NULL,
              media_type TEXT NULL,
              name TEXT NULL,
              blurhash TEXT NULL,
              width INTEGER NULL,
              height INTEGER NULL,
              PRIMARY KEY(object_id, url)
            );
            CREATE INDEX IF NOT EXISTS idx_attach_object ON object_attachments(object_id);

            CREATE TABLE IF NOT EXISTS object_meta (
              object_id TEXT PRIMARY KEY,
              sensitive INTEGER NULL,
              summary TEXT NULL
            );

            CREATE TABLE IF NOT EXISTS object_tags (
              object_id TEXT NOT NULL,
              tag_type TEXT NOT NULL,
              name TEXT NOT NULL DEFAULT '',
              href TEXT NOT NULL DEFAULT '',
              PRIMARY KEY(object_id, tag_type, name, href)
            );
            CREATE INDEX IF NOT EXISTS idx_tags_object ON object_tags(object_id);

            CREATE TABLE IF NOT EXISTS object_fetch_jobs (
              object_url TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              next_attempt_at_ms INTEGER NOT NULL,
              attempt INTEGER NOT NULL,
              status INTEGER NOT NULL,
              last_error TEXT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_fetch_due ON object_fetch_jobs(status, next_attempt_at_ms);

            CREATE TABLE IF NOT EXISTS reactions (
              reaction_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              type TEXT NOT NULL,
              actor_id TEXT NOT NULL,
              object_id TEXT NOT NULL,
              content TEXT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_reactions_object ON reactions(object_id);

            -- Index of replies: which activities are replies to which Note id (inReplyTo).
            -- activity_id refers to either inbox_items.activity_id (dedup id) or outbox_items.id.
            CREATE TABLE IF NOT EXISTS note_replies (
              note_id TEXT NOT NULL,
              activity_id TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              PRIMARY KEY(note_id, activity_id)
            );
            CREATE INDEX IF NOT EXISTS idx_note_replies_note_created ON note_replies(note_id, created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS followers (
              actor_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS following (
              actor_id TEXT PRIMARY KEY,
              status INTEGER NOT NULL,
              created_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS outbox_items (
              id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              activity_json BLOB NOT NULL,
              visibility TEXT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_outbox_created ON outbox_items(created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS media_items (
              id TEXT PRIMARY KEY,
              url TEXT NOT NULL,
              media_type TEXT NOT NULL,
              size INTEGER NOT NULL,
              created_at_ms INTEGER NOT NULL,
              local_name TEXT NULL,
              actor_id TEXT NULL
            );

            CREATE TABLE IF NOT EXISTS actor_meta (
              actor_id TEXT PRIMARY KEY,
              is_fedi3 INTEGER NOT NULL,
              last_seen_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS chat_actor_cache (
              actor_id TEXT PRIMARY KEY,
              fetched_at_ms INTEGER NOT NULL,
              actor_json BLOB NOT NULL
            );

            CREATE TABLE IF NOT EXISTS global_feed (
              activity_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              actor_id TEXT NULL,
              size_bytes INTEGER NOT NULL,
              last_access_ms INTEGER NOT NULL,
              activity_json BLOB NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_global_feed_created ON global_feed(created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS federated_feed (
              activity_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              actor_id TEXT NULL,
              size_bytes INTEGER NOT NULL,
              last_access_ms INTEGER NOT NULL,
              activity_json BLOB NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_federated_feed_created ON federated_feed(created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS p2p_sync_state (
              actor_id TEXT PRIMARY KEY,
              since_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS chat_threads (
              thread_id TEXT PRIMARY KEY,
              kind TEXT NOT NULL,
              title TEXT NULL,
              created_at_ms INTEGER NOT NULL,
              updated_at_ms INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS chat_members (
              thread_id TEXT NOT NULL,
              actor_id TEXT NOT NULL,
              role TEXT NOT NULL,
              added_at_ms INTEGER NOT NULL,
              PRIMARY KEY(thread_id, actor_id)
            );
            CREATE INDEX IF NOT EXISTS idx_chat_members_actor ON chat_members(actor_id);
            -- Settings of a group, with the time of their last change (see chat_groups.rs).
            CREATE TABLE IF NOT EXISTS chat_groups (
              thread_id TEXT PRIMARY KEY,
              about TEXT NOT NULL DEFAULT '',
              photo_json TEXT NULL,
              info_at_ms INTEGER NOT NULL DEFAULT 0,
              rules_json TEXT NULL,
              rules_at_ms INTEGER NOT NULL DEFAULT 0,
              invite TEXT NOT NULL DEFAULT '',
              invite_at_ms INTEGER NOT NULL DEFAULT 0,
              owner_known INTEGER NOT NULL DEFAULT 0,
              owner_since_ms INTEGER NOT NULL
            );
            -- Who left: an older copy of the group must not bring them back.
            CREATE TABLE IF NOT EXISTS chat_former_members (
              thread_id TEXT NOT NULL,
              actor_id TEXT NOT NULL,
              left_at_ms INTEGER NOT NULL,
              removed INTEGER NOT NULL DEFAULT 0,
              PRIMARY KEY(thread_id, actor_id)
            );
            CREATE TABLE IF NOT EXISTS chat_messages (
              message_id TEXT PRIMARY KEY,
              thread_id TEXT NOT NULL,
              sender_actor TEXT NOT NULL,
              sender_device TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              edited_at_ms INTEGER NULL,
              deleted INTEGER NOT NULL DEFAULT 0,
              body_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_chat_messages_thread_created ON chat_messages(thread_id, created_at_ms DESC);
            -- Order in which this device stored or changed messages. Linked devices
            -- read it from their own position (see chat_history.rs).
            CREATE TABLE IF NOT EXISTS chat_message_log (
              seq INTEGER PRIMARY KEY AUTOINCREMENT,
              message_id TEXT NOT NULL UNIQUE
            );
            CREATE TRIGGER IF NOT EXISTS chat_message_log_insert AFTER INSERT ON chat_messages
            BEGIN
              DELETE FROM chat_message_log WHERE message_id=NEW.message_id;
              INSERT INTO chat_message_log(message_id) VALUES (NEW.message_id);
            END;
            CREATE TRIGGER IF NOT EXISTS chat_message_log_update
            AFTER UPDATE OF body_json, edited_at_ms, deleted ON chat_messages
            BEGIN
              DELETE FROM chat_message_log WHERE message_id=NEW.message_id;
              INSERT INTO chat_message_log(message_id) VALUES (NEW.message_id);
            END;
            CREATE TRIGGER IF NOT EXISTS chat_message_log_delete AFTER DELETE ON chat_messages
            BEGIN
              DELETE FROM chat_message_log WHERE message_id=OLD.message_id;
            END;
            CREATE TABLE IF NOT EXISTS chat_deleted_threads (
              thread_id TEXT PRIMARY KEY,
              deleted_at_ms INTEGER NOT NULL
            );
            -- Envelopes received from the relay whose sender key could not be fetched yet.
            CREATE TABLE IF NOT EXISTS chat_deferred_envelopes (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              envelope_json TEXT NOT NULL,
              attempts INTEGER NOT NULL DEFAULT 0,
              next_at_ms INTEGER NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS chat_pending_deliveries (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              thread_id TEXT NOT NULL,
              actor_id TEXT NOT NULL,
              message_id TEXT NOT NULL,
              payload_json BLOB NOT NULL,
              attempts INTEGER NOT NULL DEFAULT 0,
              next_at_ms INTEGER NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_chat_pending_actor_message ON chat_pending_deliveries(actor_id, message_id);
            CREATE INDEX IF NOT EXISTS idx_chat_pending_next ON chat_pending_deliveries(next_at_ms);
            CREATE INDEX IF NOT EXISTS idx_chat_messages_created ON chat_messages(created_at_ms DESC);
            CREATE INDEX IF NOT EXISTS idx_chat_threads_updated ON chat_threads(updated_at_ms DESC);
            CREATE TABLE IF NOT EXISTS chat_message_status (
              message_id TEXT NOT NULL,
              actor_id TEXT NOT NULL,
              status TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL,
              PRIMARY KEY(message_id, actor_id)
            );
            CREATE TABLE IF NOT EXISTS chat_call_signals (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              thread_id TEXT NOT NULL,
              from_actor TEXT NOT NULL,
              to_actor TEXT NULL,
              call_id TEXT NOT NULL,
              action TEXT NOT NULL,
              data_json TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_chat_call_signals_thread
              ON chat_call_signals(thread_id, created_at_ms ASC);
            CREATE TABLE IF NOT EXISTS chat_pins (
              thread_id TEXT PRIMARY KEY,
              message_id TEXT NOT NULL,
              pinned_by TEXT NOT NULL,
              pinned_at_ms INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS chat_message_reactions (
              message_id TEXT NOT NULL,
              actor_id TEXT NOT NULL,
              reaction TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              PRIMARY KEY(message_id, actor_id, reaction)
            );
            CREATE INDEX IF NOT EXISTS idx_chat_reactions_message ON chat_message_reactions(message_id);
            -- One row per device; it replaces actor_presence, which kept only the last writer.
            CREATE TABLE IF NOT EXISTS actor_device_presence (
              actor_id TEXT NOT NULL,
              device TEXT NOT NULL,
              status TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL,
              PRIMARY KEY(actor_id, device)
            );
            DROP TABLE IF EXISTS actor_presence;
            CREATE TABLE IF NOT EXISTS relay_registry (
              relay_base_url TEXT PRIMARY KEY,
              relay_ws_url TEXT NULL,
              last_seen_ms INTEGER NOT NULL,
              source TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_relay_registry_seen ON relay_registry(last_seen_ms DESC);
            CREATE TABLE IF NOT EXISTS chat_identity_keys (
              key_id TEXT PRIMARY KEY,
              public_b64 TEXT NOT NULL,
              secret_b64 TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS chat_prekeys (
              key_id TEXT PRIMARY KEY,
              public_b64 TEXT NOT NULL,
              secret_b64 TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              used_at_ms INTEGER NULL
            );

            CREATE TABLE IF NOT EXISTS inbox_follows (
              activity_id TEXT PRIMARY KEY,
              actor_id TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL
            );

            -- H-44: inbound Follow requests waiting for manual approval (locked accounts).
            CREATE TABLE IF NOT EXISTS follow_requests (
              actor_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              state TEXT NOT NULL DEFAULT 'pending',
              activity_json BLOB NULL
            );

            CREATE TABLE IF NOT EXISTS local_meta (
              key TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS blocked_actors (
              actor_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS muted_actors (
              actor_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL
            );

            -- Stories and reels already watched on any device of the account.
            CREATE TABLE IF NOT EXISTS stories_seen (
              note_id TEXT PRIMARY KEY,
              seen_at_ms INTEGER NOT NULL,
              announced INTEGER NOT NULL DEFAULT 0
            );

            -- Who watched the stories and reels of this account. Of a reel only a digest
            -- of the viewer is kept, to count each person once.
            CREATE TABLE IF NOT EXISTS object_views (
              object_id TEXT NOT NULL,
              actor_id TEXT NOT NULL,
              viewed_at_ms INTEGER NOT NULL,
              PRIMARY KEY(object_id, actor_id)
            );

            -- Watched on this device, not yet told to the author.
            CREATE TABLE IF NOT EXISTS views_due (
              note_id TEXT PRIMARY KEY
            );

            -- Own polls whose totals the followers have not received yet.
            CREATE TABLE IF NOT EXISTS poll_updates (
              poll_id TEXT PRIMARY KEY,
              due_at_ms INTEGER NOT NULL
            );

            -- Posts written on this device to be published later.
            CREATE TABLE IF NOT EXISTS scheduled_posts (
              id TEXT PRIMARY KEY,
              publish_at_ms INTEGER NOT NULL,
              created_at_ms INTEGER NOT NULL,
              activity_json BLOB NOT NULL,
              attempts INTEGER NOT NULL DEFAULT 0,
              failed INTEGER NOT NULL DEFAULT 0,
              last_error TEXT NULL
            );

            -- Reactions to a post as declared by its server: numbers, never names.
            CREATE TABLE IF NOT EXISTS object_counts (
              object_id TEXT PRIMARY KEY,
              likes INTEGER NOT NULL,
              shares INTEGER NOT NULL,
              replies INTEGER NOT NULL,
              checked_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS blocked_domains (
              domain TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS audit_events (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              kind TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              actor_id TEXT NULL,
              key_id TEXT NULL,
              activity_id TEXT NULL,
              ok INTEGER NOT NULL,
              status TEXT NULL,
              detail TEXT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_events(created_at_ms DESC);

            -- Persistent quota windows for inbound inbox (anti-abuse).
            -- Key format is opaque to DB (e.g. "day:actor:<hash>").
            CREATE TABLE IF NOT EXISTS inbox_quota (
              quota_key TEXT PRIMARY KEY,
              window_start_ms INTEGER NOT NULL,
              reqs INTEGER NOT NULL,
              bytes INTEGER NOT NULL,
              updated_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_inbox_quota_updated ON inbox_quota(updated_at_ms DESC);

            -- Anti-abuse strikes + temporary blocks (best-effort).
            CREATE TABLE IF NOT EXISTS abuse_strikes (
              abuse_key TEXT PRIMARY KEY,
              strikes INTEGER NOT NULL,
              last_strike_ms INTEGER NOT NULL,
              block_until_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_abuse_block_until ON abuse_strikes(block_until_ms);

            -- Signing key of each chat contact (see contact_keys.rs).
            CREATE TABLE IF NOT EXISTS chat_contact_keys (
              actor_id TEXT PRIMARY KEY,
              fingerprint TEXT NOT NULL,
              trusted TEXT NOT NULL,
              verified INTEGER NOT NULL,
              changed_at_ms INTEGER NULL,
              decided_at_ms INTEGER NOT NULL
            );

            "#,
        )?;
        ensure_columns(
            &conn,
            "object_attachments",
            &[
                ("blurhash", "TEXT"),
                ("width", "INTEGER"),
                ("height", "INTEGER"),
            ],
        )?;
        ensure_columns(
            &conn,
            "media_items",
            &[
                ("last_access_ms", "INTEGER NOT NULL DEFAULT 0"),
                ("width", "INTEGER NULL"),
                ("height", "INTEGER NULL"),
                ("blurhash", "TEXT NULL"),
            ],
        )?;
        ensure_columns(
            &conn,
            "objects",
            &[
                ("pinned", "INTEGER NOT NULL DEFAULT 0"),
                ("actor_id", "TEXT NULL"),
                ("size_bytes", "INTEGER NOT NULL DEFAULT 0"),
                ("last_access_ms", "INTEGER NOT NULL DEFAULT 0"),
            ],
        )?;
        ensure_columns(
            &conn,
            "object_counts",
            &[
                ("views", "INTEGER NOT NULL DEFAULT 0"),
                // Emoji reactions that the server of the post shows, as JSON.
                ("emoji", "TEXT NULL"),
            ],
        )?;
        ensure_columns(&conn, "reactions", &[("content", "TEXT NULL")])?;
        ensure_columns(
            &conn,
            "chat_members",
            &[("changed_at_ms", "INTEGER NOT NULL DEFAULT 0")],
        )?;
        // Deleted by this account for itself alone.
        ensure_columns(
            &conn,
            "chat_messages",
            &[("hidden", "INTEGER NOT NULL DEFAULT 0")],
        )?;
        crate::feeds::create_indexes(&conn)?;
        objects::create_indexes(&conn)?;
        create_followed_schema(&conn)?;
        create_news_schema(&conn)?;
        create_profile_extras_schema(&conn)?;
        // H-39 migration: databases created before visibility support have no column. NULL is
        // interpreted as "public" by the queries below, so old rows stay visible.
        ensure_columns(&conn, "outbox_items", &[("visibility", "TEXT NULL")])?;
        migrate(&mut conn)?;
        conn.execute_batch(SEARCH_SCHEMA)?;
        conn.execute_batch(people::PEOPLE_SCHEMA)?;
        start_search_backfill(&path, &mut conn)?;
        backfill_chat_message_log(&mut conn)?;
        forget_boosts_of_activities(&mut conn)?;
        adopt_old_groups(&mut conn)?;
        secure_db_permissions(&path);
        let pool = std::sync::Arc::new(ConnPool::default());
        pool.put(conn);
        Ok(Self {
            path,
            pool,
            chat_notify: std::sync::Arc::new(tokio::sync::Notify::new()),
            account_notify: std::sync::Arc::new(tokio::sync::Notify::new()),
            account_capture: Default::default(),
        })
    }

    /// Borrows a connection from the pool, opening one only when none is idle.
    ///
    /// Opening a SQLite connection re-reads the whole schema on its first statement and resets
    /// file permissions; doing that for every query kept the core busy at roughly a quarter of
    /// a phone core while the client merely polled timelines and notifications.
    pub(crate) fn connect(&self) -> Result<PooledConnection> {
        let conn = match self.pool.take() {
            Some(conn) => conn,
            None => open_pooled(&self.path)?,
        };
        Ok(PooledConnection {
            conn: Some(conn),
            pool: self.pool.clone(),
        })
    }

    pub fn health_check(&self) -> Result<()> {
        let conn = self.connect()?;
        conn.query_row("SELECT 1", [], |_| Ok(()))?;
        Ok(())
    }

    /// Flush the WAL into the main database file. Called on shutdown so an immediate restart
    /// never races the previous writer (H-42).
    pub fn checkpoint(&self) -> Result<()> {
        let conn = self.connect()?;
        let _: (i64, i64, i64) = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(())
    }

    pub fn get_local_meta(&self, key: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT value FROM local_meta WHERE key=?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_local_meta(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO local_meta(key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    // Full-table reads and timestamp-preserving writes used by the chat snapshot export
    // and import endpoints. Existing method signatures are untouched.
}

/// Messages stored before the log existed enter it once, oldest first.
fn backfill_chat_message_log(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let claimed = tx.execute(
        "INSERT OR IGNORE INTO local_meta(key, value) VALUES ('chat_message_log_v1', '1')",
        [],
    )?;
    if claimed == 1 {
        tx.execute(
            "INSERT OR IGNORE INTO chat_message_log(message_id)
             SELECT message_id FROM chat_messages ORDER BY created_at_ms",
            [],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Versions before 0.12.14 stored the boosts of Lemmy communities with the address of the
/// activity instead of the post, which nobody can open, and again at every reading of the
/// outbox. They go away once: the communities still followed send their posts again.
fn forget_boosts_of_activities(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let claimed = tx.execute(
        "INSERT OR IGNORE INTO local_meta(key, value) VALUES ('boosts_of_activities_v1', '1')",
        [],
    )?;
    if claimed == 1 {
        for table in ["inbox_items", "federated_feed"] {
            tx.execute(
                &format!(
                    "DELETE FROM {table} WHERE CASE
                       WHEN json_valid(CAST(activity_json AS TEXT))
                       THEN json_extract(CAST(activity_json AS TEXT), '$.type')='Announce'
                        AND json_type(CAST(activity_json AS TEXT), '$.object')='text'
                        AND json_extract(CAST(activity_json AS TEXT), '$.object')
                            LIKE 'http%/activities/create/%'
                       ELSE 0 END"
                ),
                [],
            )?;
        }
        tx.execute(
            "DELETE FROM reactions WHERE type='Announce'
             AND object_id LIKE 'http%/activities/create/%'",
            [],
        )?;
        tx.execute(
            "DELETE FROM object_fetch_jobs WHERE object_url LIKE 'http%/activities/create/%'",
            [],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Current schema version. Bump when adding a numbered migration below.
///
/// Social storage migration version, independent of delivery queue migrations.
pub const SCHEMA_VERSION: u32 = 2;

fn migrate(conn: &mut Connection) -> Result<()> {
    crate::schema::mark_module_version(conn, "social_schema_version", SCHEMA_VERSION)
}

fn ensure_columns(conn: &Connection, table: &str, cols: &[(&str, &str)]) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let mut existing = std::collections::HashSet::new();
    for r in rows {
        existing.insert(r?);
    }
    for (name, ty) in cols {
        if !existing.contains(*name) {
            conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {name} {ty}"), [])?;
        }
    }
    Ok(())
}

/// Composite pagination cursor: `(created_at_ms, id)`. Plain numeric cursors are accepted for
/// backwards compatibility and mean "everything at or below that timestamp".
pub fn parse_cursor(cursor: &str) -> Option<(i64, String)> {
    let cursor = cursor.trim();
    if cursor.is_empty() {
        return None;
    }
    match cursor.split_once('|') {
        Some((ms, id)) => ms.parse::<i64>().ok().map(|v| (v, id.to_string())),
        None => cursor
            .parse::<i64>()
            .ok()
            .map(|v| (v, "\u{10FFFF}".to_string())),
    }
}

/// Extracts the object id referenced by an activity, including the
/// `Create{object:{object:Note}}` wrapper form used by some relays.
pub(crate) fn activity_object_ref_id(activity: &serde_json::Value) -> Option<String> {
    fn id_from(v: &serde_json::Value) -> Option<String> {
        match v {
            serde_json::Value::String(s) => {
                let s = s.trim();
                if s.is_empty() {
                    None
                } else {
                    Some(s.to_string())
                }
            }
            serde_json::Value::Object(map) => map
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string()),
            _ => None,
        }
    }

    let obj = activity.get("object")?;
    match obj {
        serde_json::Value::Array(arr) => arr.iter().find_map(id_from),
        serde_json::Value::Object(map) => {
            id_from(obj).or_else(|| map.get("object").and_then(id_from))
        }
        _ => id_from(obj),
    }
}

pub fn encode_cursor(ms: i64, id: &str) -> String {
    format!("{ms}|{id}")
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

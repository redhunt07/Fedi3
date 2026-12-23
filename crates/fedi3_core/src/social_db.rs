/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::{Context, Result};
use rand::{rngs::OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct SocialDb {
    path: PathBuf,
    pool: std::sync::Arc<ConnPool>,
    pub(crate) account_notify: std::sync::Arc<tokio::sync::Notify>,
    pub(crate) chat_notify: std::sync::Arc<tokio::sync::Notify>,
}

#[cfg(test)]
mod chat_seen_tests {
    use super::*;

    fn msg(id: &str, sender: &str, at: i64) -> ChatMessage {
        ChatMessage {
            message_id: id.into(),
            thread_id: "t1".into(),
            sender_actor: sender.into(),
            sender_device: "d".into(),
            created_at_ms: at,
            edited_at_ms: None,
            deleted: false,
            body_json: "{}".into(),
        }
    }

    #[test]
    fn a_seen_receipt_covers_earlier_messages() {
        let dir = crate::test_support::TempDir::new("chat-seen-through");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        const ME: &str = "https://a.example/users/me";
        const BOB: &str = "https://b.example/users/bob";
        db.insert_chat_message(&msg("m1", ME, 1)).unwrap();
        db.insert_chat_message(&msg("m2", ME, 2)).unwrap();
        db.insert_chat_message(&msg("b1", BOB, 3)).unwrap();
        db.insert_chat_message(&msg("m3", ME, 4)).unwrap();
        db.insert_chat_message(&msg("m4", ME, 5)).unwrap();
        for id in ["m1", "m2", "m3", "m4"] {
            db.upsert_chat_message_status(id, BOB, "delivered").unwrap();
        }

        db.mark_chat_seen_through("t1", "m3", BOB).unwrap();

        let ids: Vec<String> = ["m1", "m2", "b1", "m3", "m4"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let status = |id: &str| {
            db.list_chat_message_statuses(&ids)
                .unwrap()
                .into_iter()
                .find(|(m, a, _, _)| m == id && a == BOB)
                .map(|(_, _, s, _)| s)
        };
        assert_eq!(status("m1").as_deref(), Some("seen"));
        assert_eq!(status("m2").as_deref(), Some("seen"));
        assert_eq!(status("m3").as_deref(), Some("seen"));
        // Later messages and Bob's own are untouched.
        assert_eq!(status("m4").as_deref(), Some("delivered"));
        assert_eq!(status("b1"), None);
    }
}

#[cfg(test)]
mod pool_tests {
    use super::*;

    #[test]
    fn connections_are_reused_and_bounded() {
        let dir = crate::test_support::TempDir::new("pool-reuse");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        {
            let held: Vec<_> = (0..POOL_MAX_IDLE + 2)
                .map(|_| db.connect().unwrap())
                .collect();
            assert_eq!(held.len(), POOL_MAX_IDLE + 2);
        }
        assert_eq!(db.pool.idle.lock().unwrap().len(), POOL_MAX_IDLE);
        let conn = db.connect().unwrap();
        conn.query_row("SELECT 1", [], |_| Ok(())).unwrap();
        assert_eq!(db.pool.idle.lock().unwrap().len(), POOL_MAX_IDLE - 1);
    }

    #[test]
    fn presence_of_an_account_is_the_strongest_of_its_devices() {
        let dir = crate::test_support::TempDir::new("presence");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let status = |db: &SocialDb| db.list_actor_presence().unwrap()[0].1.clone();
        let bob = "https://peer.example/users/bob";
        db.upsert_actor_presence(bob, "pc", "online").unwrap();
        db.upsert_actor_presence(bob, "phone", "afk").unwrap();
        assert_eq!(status(&db), "online");
        db.upsert_actor_presence(bob, "phone", "busy").unwrap();
        db.upsert_actor_presence(bob, "pc", "online").unwrap();
        assert_eq!(status(&db), "busy");
        db.upsert_actor_presence(bob, "phone", "afk").unwrap();
        db.upsert_actor_presence(bob, "pc", "offline").unwrap();
        assert_eq!(status(&db), "afk");
        // A device that vanished without a word stops counting.
        db.upsert_actor_presence(bob, "phone", "busy").unwrap();
        db.connect()
            .unwrap()
            .execute(
                "UPDATE actor_device_presence SET updated_at_ms=updated_at_ms-?1 WHERE device='phone'",
                [PRESENCE_TTL_MS + 1000],
            )
            .unwrap();
        assert_eq!(status(&db), "offline");
        db.upsert_actor_presence(bob, "pc", "online").unwrap();
        db.set_actor_background(bob, "afk").unwrap();
        assert_eq!(status(&db), "afk");
        assert_eq!(db.list_actor_presence().unwrap().len(), 1);
    }

    #[test]
    fn connection_left_in_a_transaction_is_not_reused() {
        let dir = crate::test_support::TempDir::new("pool-tx");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let idle_before = db.pool.idle.lock().unwrap().len();
        {
            let conn = db.connect().unwrap();
            conn.execute_batch("BEGIN IMMEDIATE;").unwrap();
        }
        assert_eq!(db.pool.idle.lock().unwrap().len(), idle_before - 1);
        // The dropped connection rolled back, so the write lock is free again.
        let mut conn = db.connect().unwrap();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        tx.commit().unwrap();
    }
}

#[cfg(test)]
mod inbox_claim_tests {
    use super::*;
    #[test]
    fn public_profile_outbox_filters_before_pagination() {
        let dir = crate::test_support::TempDir::new("profile-outbox-page");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        db.store_outbox_at(
            "hello",
            1,
            br#"{"id":"hello","type":"Create","object":{"type":"Note","content":"Ciao mondo!"}}"#
                .to_vec(),
        )
        .unwrap();
        for i in 2..40 {
            db.store_outbox_at(&format!("follow-{i}"), i, br#"{"type":"Follow"}"#.to_vec())
                .unwrap();
        }
        let page = db
            .list_profile_outbox_visible(20, None, None, false)
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items.len(), 1);
        assert!(page.next.is_none());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&page.items[0]).unwrap()["id"],
            "hello"
        );
        // Device and other activity consumers retain the full outbox view.
        assert_eq!(
            db.list_outbox_visible(20, None, None, false).unwrap().total,
            39
        );
    }

    #[test]
    fn visual_feed_filters_before_pagination_and_keeps_equal_timestamps() {
        let dir = crate::test_support::TempDir::new("visual-feed");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let now = now_ms();
        let day = 86_400_000;
        let recent = "2999-01-01T00:00:00Z";
        for (id, ts, kind, published) in [
            ("reel-a", now - 10, "reel", recent),
            ("reel-b", now - 10, "reel", recent),
            // Published more than a day ago, but received only now.
            ("late-reel", now - 5, "reel", "2000-01-01T00:00:00Z"),
            ("old-reel", now - day - 1, "reel", recent),
            ("story", now - 7, "story", recent),
            ("expired-story", now - 6, "story", recent),
            ("plain", now, "", recent),
        ] {
            let activity = serde_json::json!({
                "id": id, "type": "Create",
                "object": {"id": format!("object-{id}"), "type":"Note", "fedi3MediaKind":kind,
                    "published": published,
                    "expiresAt": if id == "expired-story" {"2000-01-01T00:00:00Z"} else {"2999-01-01T00:00:00Z"}}
            });
            db.store_outbox_at(id, ts, serde_json::to_vec(&activity).unwrap())
                .unwrap();
        }
        let first = db.list_visual_feed("reel", 1, None).unwrap();
        assert_eq!(first.items[0].activity_id, "reel-b");
        let (ts, id) = first.next.as_deref().unwrap().split_once(':').unwrap();
        let second = db
            .list_visual_feed("reel", 1, Some((ts.parse().unwrap(), id)))
            .unwrap();
        assert_eq!(second.items[0].activity_id, "reel-a");
        assert!(second.next.is_none());
        assert_eq!(
            db.list_visual_feed("story", 10, None).unwrap().items.len(),
            1
        );
    }

    #[test]
    fn profile_history_survives_reopen_and_does_not_depend_on_feed_head() {
        let dir = crate::test_support::TempDir::new("profile-history");
        let path = dir.path().join("social.db");
        let db = SocialDb::open(&path).unwrap();
        let conn = db.connect().unwrap();
        for i in 0..230 {
            conn.execute(
                "INSERT INTO federated_feed(activity_id,created_at_ms,actor_id,size_bytes,last_access_ms,activity_json) VALUES (?1,?2,?3,2,1,?4)",
                params![format!("post-{i}"), i, "https://remote.test/alice", format!("{{\"id\":{i}}}").into_bytes()],
            ).unwrap();
        }
        conn.execute(
            "INSERT INTO outbox_items(id,created_at_ms,activity_json) VALUES ('own',999,?1)",
            params![b"{}".to_vec()],
        )
        .unwrap();
        drop(conn);
        drop(db);
        let db = SocialDb::open(&path).unwrap();
        let first = db
            .list_actor_activities("https://remote.test/alice", false, 0, 200)
            .unwrap();
        let older = db
            .list_actor_activities("https://remote.test/alice", false, 200, 200)
            .unwrap();
        assert_eq!(first.len(), 200);
        assert_eq!(older.len(), 30);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&older[29]).unwrap()["id"],
            0
        );
        assert!(db
            .list_actor_activities("https://remote.test/bob", false, 0, 200)
            .unwrap()
            .is_empty());
        assert_eq!(
            db.list_actor_activities("https://local.test/me", true, 0, 200)
                .unwrap(),
            vec![b"{}".to_vec()]
        );
    }

    #[test]
    fn sync_storage_failure_rolls_back_claim_and_allows_retry() {
        let dir = crate::test_support::TempDir::new("sync-rollback");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let conn = db.connect().unwrap();
        conn.execute_batch("CREATE TRIGGER fail_feed BEFORE INSERT ON federated_feed BEGIN SELECT RAISE(ABORT, 'simulated storage failure'); END;").unwrap();
        assert!(db
            .store_synced_activity("one", "https://remote.test/alice", Some("Create"), b"{}")
            .is_err());
        assert!(!db.has_inbox_seen("one").unwrap());
        assert!(db.get_inbox("one").unwrap().is_none());
        conn.execute_batch("DROP TRIGGER fail_feed;").unwrap();
        assert!(db
            .store_synced_activity("one", "https://remote.test/alice", Some("Create"), b"{}")
            .unwrap());
        assert!(!db
            .store_synced_activity("one", "https://remote.test/alice", Some("Create"), b"{}")
            .unwrap());
        assert!(db.get_inbox("one").unwrap().is_some());
    }
    #[test]
    fn concurrent_duplicate_claim_has_exactly_one_winner() {
        let dir = crate::test_support::TempDir::new("inbox-claim");
        let db = std::sync::Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
        let tasks: Vec<_> = (0..16)
            .map(|_| {
                let db = db.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    db.mark_inbox_seen("https://remote.test/activities/one")
                        .unwrap()
                })
            })
            .collect();
        let winners = tasks
            .into_iter()
            .map(|task| task.join().unwrap())
            .filter(|claimed| *claimed)
            .count();
        assert_eq!(winners, 1);
    }
}

#[derive(Debug, Clone)]
pub struct MediaItem {
    pub id: String,
    pub url: String,
    pub media_type: String,
    pub size: i64,
    pub created_at_ms: i64,
    pub local_name: Option<String>,
    pub actor_id: Option<String>,
    pub last_access_ms: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub blurhash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ActorMeta {
    pub actor_id: String,
    pub is_fedi3: bool,
    pub last_seen_ms: i64,
}

#[derive(Debug, Clone)]
pub struct AuditEvent {
    pub id: i64,
    pub kind: String,
    pub created_at_ms: i64,
    pub actor_id: Option<String>,
    pub key_id: Option<String>,
    pub activity_id: Option<String>,
    pub ok: bool,
    pub status: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GlobalFeedItem {
    pub activity_id: String,
    pub created_at_ms: i64,
    pub actor_id: Option<String>,
    pub activity_json: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ObjectRow {
    pub object_id: String,
    pub created_at_ms: i64,
    pub actor_id: Option<String>,
    pub object_json: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct CollectionPage<T> {
    pub total: u64,
    pub items: Vec<T>,
    pub next: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ChatThread {
    pub thread_id: String,
    pub kind: String,
    pub title: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub last_message_ms: Option<i64>,
    pub last_message_preview: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RelayEntry {
    pub relay_base_url: String,
    pub relay_ws_url: Option<String>,
    pub last_seen_ms: i64,
    pub source: String,
}

/// H-44: an inbound Follow awaiting manual approval on a locked account.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FollowRequest {
    pub actor_id: String,
    pub created_at_ms: i64,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity_json: Option<Vec<u8>>,
}

/// A chat envelope waiting for a recipient that could not be reached yet.
#[derive(Debug, Clone)]
pub struct ChatPendingDelivery {
    pub id: i64,
    pub thread_id: String,
    pub actor_id: String,
    pub message_id: String,
    pub payload_json: Vec<u8>,
    pub attempts: u32,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ChatMessage {
    pub message_id: String,
    pub thread_id: String,
    pub sender_actor: String,
    pub sender_device: String,
    pub created_at_ms: i64,
    pub edited_at_ms: Option<i64>,
    pub deleted: bool,
    pub body_json: String,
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
        ensure_columns(&conn, "reactions", &[("content", "TEXT NULL")])?;
        // H-39 migration: databases created before visibility support have no column. NULL is
        // interpreted as "public" by the queries below, so old rows stay visible.
        ensure_columns(&conn, "outbox_items", &[("visibility", "TEXT NULL")])?;
        migrate(&mut conn)?;
        backfill_chat_message_log(&mut conn)?;
        secure_db_permissions(&path);
        let pool = std::sync::Arc::new(ConnPool::default());
        pool.put(conn);
        Ok(Self {
            path,
            pool,
            chat_notify: std::sync::Arc::new(tokio::sync::Notify::new()),
            account_notify: std::sync::Arc::new(tokio::sync::Notify::new()),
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

    pub fn abuse_check_blocked(&self, abuse_key: &str) -> Result<Option<i64>> {
        let abuse_key = abuse_key.trim();
        if abuse_key.is_empty() {
            return Ok(None);
        }
        let now = now_ms();
        let conn = self.connect()?;
        let until: Option<i64> = conn
            .query_row(
                "SELECT block_until_ms FROM abuse_strikes WHERE abuse_key=?1",
                params![abuse_key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(until.filter(|v| *v > now))
    }

    /// Records a strike and returns the new `block_until_ms` if the key is blocked.
    pub fn abuse_record_strike(&self, abuse_key: &str, weight: u32) -> Result<Option<i64>> {
        let abuse_key = abuse_key.trim();
        if abuse_key.is_empty() || weight == 0 {
            return Ok(None);
        }
        let now = now_ms();
        let weight = weight.min(10) as i64;

        // Policy: decay after 24h; block for 1h at >=10 strikes.
        const DECAY_MS: i64 = 24 * 3600 * 1000;
        const BLOCK_THRESHOLD: i64 = 10;
        const BLOCK_MS: i64 = 3600 * 1000;

        let mut conn = self.connect()?;
        let tx = conn.transaction()?;

        let row: Option<(i64, i64, i64)> = tx
            .query_row(
                "SELECT strikes, last_strike_ms, block_until_ms FROM abuse_strikes WHERE abuse_key=?1",
                params![abuse_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let (mut strikes, last_strike_ms, mut block_until_ms) = row.unwrap_or((0, 0, 0));
        if now.saturating_sub(last_strike_ms) > DECAY_MS {
            strikes = 0;
        }

        strikes = strikes.saturating_add(weight);
        if strikes >= BLOCK_THRESHOLD {
            block_until_ms = now.saturating_add(BLOCK_MS);
        }

        tx.execute(
            r#"
            INSERT INTO abuse_strikes(abuse_key, strikes, last_strike_ms, block_until_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(abuse_key) DO UPDATE SET
              strikes=excluded.strikes,
              last_strike_ms=excluded.last_strike_ms,
              block_until_ms=(CASE WHEN excluded.block_until_ms > abuse_strikes.block_until_ms THEN excluded.block_until_ms ELSE abuse_strikes.block_until_ms END)
            "#,
            params![abuse_key, strikes, now, block_until_ms],
        )?;
        tx.commit()?;

        Ok(if block_until_ms > now {
            Some(block_until_ms)
        } else {
            None
        })
    }

    pub fn mark_inbox_seen(&self, activity_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO inbox_seen(activity_id, seen_at_ms) VALUES (?1, ?2)",
            params![activity_id, now_ms()],
        )?;
        Ok(inserted == 1)
    }

    /// Claim and store one synchronized activity atomically. A failed feed write
    /// must not leave a dedup marker that causes a permanent skip on retry.
    pub(crate) fn store_synced_activity(
        &self,
        id: &str,
        actor: &str,
        ty: Option<&str>,
        bytes: &[u8],
    ) -> Result<bool> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let now = now_ms();
        let claimed = tx.execute(
            "INSERT OR IGNORE INTO inbox_seen(activity_id, seen_at_ms) VALUES(?1, ?2)",
            params![id, now],
        )?;
        if claimed == 0 {
            return Ok(false);
        }
        tx.execute("INSERT OR REPLACE INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json) VALUES(?1, ?2, ?3, ?4, ?5)", params![id, now, actor, ty, bytes])?;
        let parsed = serde_json::from_slice::<serde_json::Value>(bytes).ok();
        let object_id = parsed.as_ref().and_then(activity_object_ref_id);
        let insert_feed = match ty {
            Some("Create") => match object_id.as_deref() {
                Some(obj_id) => !feed_has_create_for_object_conn(&tx, obj_id).unwrap_or(false),
                None => true,
            },
            Some("Announce") => true,
            _ => false,
        };
        if insert_feed {
            tx.execute("INSERT OR IGNORE INTO federated_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json) VALUES(?1, ?2, ?3, ?4, ?2, ?5)", params![id, now, actor, bytes.len() as i64, bytes])?;
        }
        tx.commit()?;
        Ok(true)
    }

    /// Check whether an activity was already processed, without inserting the marker.
    pub fn has_inbox_seen(&self, activity_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let exists: Option<String> = conn
            .query_row(
                "SELECT activity_id FROM inbox_seen WHERE activity_id=?1",
                params![activity_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    /// Remove a dedup marker (used when processing failed so the sender can retry).
    pub fn forget_inbox_seen(&self, activity_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM inbox_seen WHERE activity_id=?1",
            params![activity_id],
        )?;
        Ok(())
    }

    pub fn add_follower(&self, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR IGNORE INTO followers(actor_id, created_at_ms) VALUES (?1, ?2)",
            params![actor_id, now_ms()],
        )?;
        Ok(())
    }

    /// H-44: store (or refresh) a pending Follow request for a locked account.
    pub fn upsert_follow_request(
        &self,
        actor_id: &str,
        activity_json: Option<&[u8]>,
    ) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO follow_requests(actor_id, created_at_ms, state, activity_json) VALUES (?1, ?2, 'pending', ?3)\n             ON CONFLICT(actor_id) DO UPDATE SET\n               state='pending',\n               activity_json=COALESCE(excluded.activity_json, follow_requests.activity_json)",
            params![actor_id, now_ms(), activity_json],
        )?;
        Ok(())
    }

    pub fn list_follow_requests(&self) -> Result<Vec<FollowRequest>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, created_at_ms, state, activity_json FROM follow_requests WHERE state='pending' ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(FollowRequest {
                actor_id: r.get(0)?,
                created_at_ms: r.get(1)?,
                state: r.get(2)?,
                activity_json: r.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn get_follow_request(&self, actor_id: &str) -> Result<Option<FollowRequest>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(None);
        }
        let conn = self.connect()?;
        conn.query_row(
            "SELECT actor_id, created_at_ms, state, activity_json FROM follow_requests WHERE actor_id=?1 AND state='pending'",
            params![actor_id],
            |r| {
                Ok(FollowRequest {
                    actor_id: r.get(0)?,
                    created_at_ms: r.get(1)?,
                    state: r.get(2)?,
                    activity_json: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn remove_follow_request(&self, actor_id: &str) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM follow_requests WHERE actor_id=?1",
            params![actor_id],
        )?;
        Ok(())
    }

    pub fn remember_inbox_follow(&self, activity_id: &str, actor_id: &str) -> Result<()> {
        if activity_id.trim().is_empty() || actor_id.trim().is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO inbox_follows(activity_id, actor_id, created_at_ms) VALUES (?1, ?2, ?3)",
            params![activity_id, actor_id, now_ms()],
        )?;
        Ok(())
    }

    pub fn get_inbox_follow_actor(&self, activity_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT actor_id FROM inbox_follows WHERE activity_id=?1",
            params![activity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn forget_inbox_follow(&self, activity_id: &str) -> Result<()> {
        let conn = self.connect()?;
        let _ = conn.execute(
            "DELETE FROM inbox_follows WHERE activity_id=?1",
            params![activity_id],
        )?;
        Ok(())
    }

    pub fn block_actor(&self, actor_id: &str) -> Result<()> {
        let actor_id = actor_id.trim();
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO blocked_actors(actor_id, created_at_ms) VALUES (?1, ?2)",
            params![actor_id, now_ms()],
        )?;
        Ok(())
    }

    pub fn unblock_actor(&self, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        let _ = conn.execute(
            "DELETE FROM blocked_actors WHERE actor_id=?1",
            params![actor_id],
        )?;
        Ok(())
    }

    pub fn is_actor_blocked(&self, actor_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let v: Option<String> = conn
            .query_row(
                "SELECT actor_id FROM blocked_actors WHERE actor_id=?1",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v.is_some())
    }

    pub fn list_blocked_actors(&self, limit: u32, offset: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(10_000) as i64;
        let offset = offset.min(100_000) as i64;
        let mut stmt = conn.prepare(
            "SELECT actor_id FROM blocked_actors ORDER BY created_at_ms DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt
            .query_map(params![limit, offset], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn upsert_actor_meta(&self, actor_id: &str, is_fedi3: bool) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO actor_meta(actor_id, is_fedi3, last_seen_ms)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(actor_id) DO UPDATE SET
              is_fedi3=excluded.is_fedi3,
              last_seen_ms=excluded.last_seen_ms
            "#,
            params![actor_id, if is_fedi3 { 1 } else { 0 }, now_ms()],
        )?;
        Ok(())
    }

    pub fn get_actor_meta(&self, actor_id: &str) -> Result<Option<ActorMeta>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT actor_id, is_fedi3, last_seen_ms FROM actor_meta WHERE actor_id=?1",
            params![actor_id],
            |r| {
                let is_fedi3: i64 = r.get(1)?;
                Ok(ActorMeta {
                    actor_id: r.get(0)?,
                    is_fedi3: is_fedi3 != 0,
                    last_seen_ms: r.get(2)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub(crate) fn cached_chat_actor(&self, actor_id: &str) -> Result<Option<(Vec<u8>, i64)>> {
        let conn = self.connect()?;
        let result = conn.query_row("SELECT actor_json, fetched_at_ms FROM chat_actor_cache WHERE actor_id=?1 AND fetched_at_ms>=?2",
            params![actor_id, now_ms() - 7 * 24 * 3600 * 1000], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
        Ok(result)
    }

    pub(crate) fn cache_chat_actor(&self, actor_id: &str, actor_json: &[u8]) -> Result<()> {
        anyhow::ensure!(
            actor_json.len() <= crate::net_policy::MAX_ACTOR_DOC_BYTES,
            "actor document too large"
        );
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute("INSERT INTO chat_actor_cache(actor_id, fetched_at_ms, actor_json) VALUES(?1, ?2, ?3) ON CONFLICT(actor_id) DO UPDATE SET fetched_at_ms=excluded.fetched_at_ms, actor_json=excluded.actor_json", params![actor_id, now_ms(), actor_json])?;
        tx.execute("DELETE FROM chat_actor_cache WHERE actor_id IN (SELECT actor_id FROM chat_actor_cache ORDER BY fetched_at_ms DESC, actor_id LIMIT -1 OFFSET 256)", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn store_inbox_activity(
        &self,
        activity_id: &str,
        actor_id: Option<&str>,
        ty: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![activity_id, now_ms(), actor_id, ty, activity_json],
        )?;
        Ok(())
    }

    pub fn list_inbox_notifications(
        &self,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<(Vec<u8>, i64)>> {
        let limit = limit.min(200);
        let conn = self.connect()?;
        let before = cursor.unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            r#"
            SELECT activity_json, created_at_ms
            FROM inbox_items
            WHERE created_at_ms < ?1
              AND type IN ('Follow','Accept','Reject','Announce','Like','EmojiReact','Create')
            ORDER BY created_at_ms DESC
            LIMIT ?2
            "#,
        )?;
        let rows = stmt.query_map(params![before, limit], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?))
        })?;
        let items = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let next = items.last().map(|(_, ts)| ts.to_string());
        Ok(CollectionPage {
            total: 0,
            items,
            next,
        })
    }

    pub fn store_inbox_activity_at(
        &self,
        activity_id: &str,
        created_at_ms: i64,
        actor_id: Option<&str>,
        ty: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json) VALUES (?1, ?2, ?3, ?4, ?5)\n             ON CONFLICT(activity_id) DO UPDATE SET\n               activity_json=excluded.activity_json,\n               actor_id=COALESCE(excluded.actor_id, inbox_items.actor_id),\n               type=COALESCE(excluded.type, inbox_items.type),\n               created_at_ms=(CASE WHEN excluded.created_at_ms < inbox_items.created_at_ms THEN excluded.created_at_ms ELSE inbox_items.created_at_ms END)",
            params![activity_id, created_at_ms, actor_id, ty, activity_json],
        )?;
        Ok(())
    }

    pub fn list_inbox_since_with_ts(
        &self,
        since_ms: i64,
        limit: u32,
    ) -> Result<(Vec<(Vec<u8>, i64)>, i64)> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(500) as i64;
        let mut stmt = conn.prepare(
            "SELECT activity_json, created_at_ms FROM inbox_items WHERE created_at_ms > ?1 ORDER BY created_at_ms ASC LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![since_ms, limit])?;
        let mut items: Vec<(Vec<u8>, i64)> = Vec::new();
        let mut latest: i64 = since_ms;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            if created_at_ms > latest {
                latest = created_at_ms;
            }
            items.push((json, created_at_ms));
        }
        Ok((items, latest))
    }

    pub fn insert_audit_event(
        &self,
        kind: &str,
        actor_id: Option<&str>,
        key_id: Option<&str>,
        activity_id: Option<&str>,
        ok: bool,
        status: Option<&str>,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO audit_events(kind, created_at_ms, actor_id, key_id, activity_id, ok, status, detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                kind,
                now_ms(),
                actor_id,
                key_id,
                activity_id,
                if ok { 1 } else { 0 },
                status,
                detail
            ],
        )?;
        Ok(())
    }

    pub fn list_audit_events(&self, limit: u32) -> Result<Vec<AuditEvent>> {
        let limit = limit.max(1).min(500);
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, kind, created_at_ms, actor_id, key_id, activity_id, ok, status, detail
            FROM audit_events
            ORDER BY created_at_ms DESC
            LIMIT ?1
            "#,
        )?;
        let mut rows = stmt.query(params![limit])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(AuditEvent {
                id: r.get(0)?,
                kind: r.get(1)?,
                created_at_ms: r.get(2)?,
                actor_id: r.get(3)?,
                key_id: r.get(4)?,
                activity_id: r.get(5)?,
                ok: (r.get::<_, i64>(6)? != 0),
                status: r.get(7)?,
                detail: r.get(8)?,
            });
        }
        Ok(out)
    }

    /// Persistent quota window (best-effort anti-abuse).
    /// Returns `Ok(true)` if allowed and the counter was incremented.
    pub fn bump_inbox_quota(
        &self,
        quota_key: &str,
        window_ms: i64,
        max_reqs: u32,
        max_bytes: u64,
        add_bytes: u64,
    ) -> Result<bool> {
        let quota_key = quota_key.trim();
        if quota_key.is_empty() || window_ms <= 0 {
            return Ok(true);
        }
        let max_reqs = max_reqs.max(1);
        let max_bytes = max_bytes.max(1024);
        let now = now_ms();

        let mut conn = self.connect()?;
        let tx = conn.transaction()?;

        let row: Option<(i64, u32, u64)> = tx
            .query_row(
                "SELECT window_start_ms, reqs, bytes FROM inbox_quota WHERE quota_key=?1",
                params![quota_key],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, i64>(1)? as u32,
                        r.get::<_, i64>(2)? as u64,
                    ))
                },
            )
            .optional()?;

        let (mut start_ms, mut reqs, mut bytes) = match row {
            Some((s, r, b)) => (s, r, b),
            None => (now, 0, 0),
        };

        if now.saturating_sub(start_ms) >= window_ms {
            start_ms = now;
            reqs = 0;
            bytes = 0;
        }

        if reqs.saturating_add(1) > max_reqs || bytes.saturating_add(add_bytes) > max_bytes {
            return Ok(false);
        }

        reqs = reqs.saturating_add(1);
        bytes = bytes.saturating_add(add_bytes);

        tx.execute(
            r#"
            INSERT INTO inbox_quota(quota_key, window_start_ms, reqs, bytes, updated_at_ms)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(quota_key) DO UPDATE SET
              window_start_ms=excluded.window_start_ms,
              reqs=excluded.reqs,
              bytes=excluded.bytes,
              updated_at_ms=excluded.updated_at_ms
            "#,
            params![quota_key, start_ms, reqs as i64, bytes as i64, now],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn prune_inbox_quota_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM inbox_quota WHERE updated_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    pub fn prune_audit_events_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM audit_events WHERE created_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    pub fn insert_global_feed_item(
        &self,
        activity_id: &str,
        actor_id: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        let size_bytes: i64 = activity_json.len().try_into().unwrap_or(i64::MAX);
        conn.execute(
            r#"
            INSERT OR IGNORE INTO global_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![activity_id, now, actor_id, size_bytes, now, activity_json],
        )?;
        Ok(())
    }

    pub fn insert_federated_feed_item(
        &self,
        activity_id: &str,
        actor_id: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        let size_bytes: i64 = activity_json.len().try_into().unwrap_or(i64::MAX);
        conn.execute(
            r#"
            INSERT OR IGNORE INTO federated_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![activity_id, now, actor_id, size_bytes, now, activity_json],
        )?;
        Ok(())
    }

    pub fn global_feed_actor_stats_since(
        &self,
        actor_id: &str,
        since_ms: i64,
    ) -> Result<(u64, u64)> {
        let conn = self.connect()?;
        let (count, bytes): (u64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size_bytes), 0) FROM global_feed WHERE actor_id=?1 AND created_at_ms>=?2",
            params![actor_id, since_ms],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)?)),
        )?;
        Ok((count, bytes.max(0) as u64))
    }

    pub fn list_global_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM global_feed", [], |r| r.get(0))?;
        let total = total as u64;
        let limit = limit.min(200).max(1);
        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) = cursor_ms {
            (
                "SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed WHERE created_at_ms < ?1 ORDER BY created_at_ms DESC LIMIT ?2"
                    .to_string(),
                vec![c.into(), (limit as i64).into()],
            )
        } else {
            (
                "SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed ORDER BY created_at_ms DESC LIMIT ?1"
                    .to_string(),
                vec![(limit as i64).into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last_created: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let activity_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let activity_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(GlobalFeedItem {
                activity_id,
                created_at_ms,
                actor_id,
                activity_json,
            });
        }

        if let Some(id0) = items.first().map(|i| i.activity_id.clone()) {
            let _ = conn.execute(
                "UPDATE global_feed SET last_access_ms=?2 WHERE activity_id=?1",
                params![id0, now_ms()],
            );
        }

        let next = if items.len() as u32 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn list_federated_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM federated_feed", [], |r| r.get(0))?;
        let total = total as u64;
        let limit = limit.min(200).max(1);
        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) = cursor_ms {
            (
                "SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed WHERE created_at_ms < ?1 ORDER BY created_at_ms DESC LIMIT ?2"
                    .to_string(),
                vec![c.into(), (limit as i64).into()],
            )
        } else {
            (
                "SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed ORDER BY created_at_ms DESC LIMIT ?1"
                    .to_string(),
                vec![(limit as i64).into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last_created: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let activity_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let activity_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(GlobalFeedItem {
                activity_id,
                created_at_ms,
                actor_id,
                activity_json,
            });
        }

        if let Some(id0) = items.first().map(|i| i.activity_id.clone()) {
            let _ = conn.execute(
                "UPDATE federated_feed SET last_access_ms=?2 WHERE activity_id=?1",
                params![id0, now_ms()],
            );
        }

        let next = if items.len() as u32 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn list_home_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let accepted = FollowingStatus::Accepted as u32;
        let limit = limit.min(200).max(1) as i64;

        let total: u64 = conn.query_row(
            r#"
            SELECT COUNT(*) FROM (
              SELECT activity_id AS id, created_at_ms AS ts FROM inbox_items
              WHERE actor_id IN (SELECT actor_id FROM following WHERE status=?1)
              UNION ALL
              SELECT id AS id, created_at_ms AS ts FROM outbox_items
            )
            "#,
            params![accepted as i64],
            |r| r.get::<_, i64>(0).map(|v| v as u64),
        )?;

        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) = cursor_ms {
            (
                r#"
                SELECT activity_id, created_at_ms, actor_id, activity_json
                FROM (
                  SELECT activity_id, created_at_ms, actor_id, activity_json
                  FROM inbox_items
                  WHERE actor_id IN (SELECT actor_id FROM following WHERE status=?1)
                  UNION ALL
                  SELECT id AS activity_id, created_at_ms, NULL AS actor_id, activity_json
                  FROM outbox_items
                )
                WHERE created_at_ms < ?2
                ORDER BY created_at_ms DESC
                LIMIT ?3
                "#
                .to_string(),
                vec![accepted.into(), c.into(), limit.into()],
            )
        } else {
            (
                r#"
                SELECT activity_id, created_at_ms, actor_id, activity_json
                FROM (
                  SELECT activity_id, created_at_ms, actor_id, activity_json
                  FROM inbox_items
                  WHERE actor_id IN (SELECT actor_id FROM following WHERE status=?1)
                  UNION ALL
                  SELECT id AS activity_id, created_at_ms, NULL AS actor_id, activity_json
                  FROM outbox_items
                )
                ORDER BY created_at_ms DESC
                LIMIT ?2
                "#
                .to_string(),
                vec![accepted.into(), limit.into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last_created: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let activity_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let activity_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(GlobalFeedItem {
                activity_id,
                created_at_ms,
                actor_id,
                activity_json,
            });
        }

        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    /// Discover combines the public P2P and federation caches, excluding private
    /// inbox/outbox history. Deduplicate before applying the pagination window.
    pub fn list_discover_feed(
        &self,
        limit: u32,
        cursor: Option<(i64, &str)>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 200) as i64;
        let total = conn.query_row(
            "SELECT COUNT(*) FROM (SELECT activity_id FROM global_feed UNION SELECT activity_id FROM federated_feed)",
            [],
            |row| row.get::<_, i64>(0),
        )? as u64;
        let mut stmt = conn.prepare(
            r#"
            WITH candidates AS (
              SELECT activity_id, created_at_ms, actor_id, activity_json, 0 AS priority FROM global_feed
              UNION ALL
              SELECT activity_id, created_at_ms, actor_id, activity_json, 1 AS priority FROM federated_feed
            ), ranked AS (
              SELECT *, ROW_NUMBER() OVER (
                PARTITION BY activity_id ORDER BY created_at_ms DESC, priority ASC
              ) AS row_num FROM candidates
            )
            SELECT activity_id, created_at_ms, actor_id, activity_json FROM ranked
            WHERE row_num=1 AND (
              ?1 IS NULL OR created_at_ms < ?1 OR (created_at_ms=?1 AND activity_id < ?2)
            )
            ORDER BY created_at_ms DESC, activity_id DESC LIMIT ?3
            "#,
        )?;
        let (cursor_ms, cursor_id) = cursor.map_or((None, None), |(ms, id)| (Some(ms), Some(id)));
        let items = stmt
            .query_map(params![cursor_ms, cursor_id, limit], |row| {
                Ok(GlobalFeedItem {
                    activity_id: row.get(0)?,
                    created_at_ms: row.get(1)?,
                    actor_id: row.get(2)?,
                    activity_json: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = if items.len() as i64 == limit {
            items
                .last()
                .map(|item| format!("{}:{}", item.created_at_ms, item.activity_id))
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    /// Dedicated visual feed, using the same audience-filtered sources as Home.
    /// Filter before pagination so text-heavy timelines cannot bury visual posts.
    pub fn list_visual_feed(
        &self,
        kind: &str,
        limit: u32,
        cursor: Option<(i64, &str)>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 200) as usize;
        let (cursor_ms, cursor_id) = cursor.unwrap_or((i64::MAX, ""));
        let mut stmt = conn.prepare(
            r#"
            WITH candidates AS (
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed
              UNION ALL
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed
              UNION ALL
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM inbox_items
                WHERE actor_id IN (SELECT actor_id FROM following WHERE status=?1)
              UNION ALL
              SELECT id, created_at_ms, NULL, activity_json FROM outbox_items
            ), visual AS (
              SELECT activity_id, MAX(created_at_ms) AS ts, actor_id, activity_json
              FROM candidates
              WHERE CASE WHEN json_valid(CAST(activity_json AS TEXT))
                THEN json_extract(CAST(activity_json AS TEXT), '$.type') = 'Create'
                 AND json_extract(CAST(activity_json AS TEXT), '$.object.fedi3MediaKind') = ?2
                 AND (?2 != 'story' OR julianday(json_extract(CAST(activity_json AS TEXT), '$.object.expiresAt')) > julianday('now'))
                 -- A reel leaves the feed a day after it was published, or received
                 -- when its date is in the future.
                 AND (?2 != 'reel' OR (created_at_ms > ?6
                   AND julianday(json_extract(CAST(activity_json AS TEXT), '$.object.published')) > julianday('now', '-1 day')))
                ELSE 0 END
              GROUP BY activity_id
            )
            SELECT activity_id, ts, actor_id, activity_json FROM visual
            WHERE ts < ?3 OR (ts = ?3 AND activity_id < ?4)
            ORDER BY ts DESC, activity_id DESC LIMIT ?5
        "#,
        )?;
        let mut rows = stmt.query(params![
            FollowingStatus::Accepted as u32,
            kind,
            cursor_ms,
            cursor_id,
            limit as i64 + 1,
            now_ms() - 86_400_000
        ])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            items.push(GlobalFeedItem {
                activity_id: row.get(0)?,
                created_at_ms: row.get(1)?,
                actor_id: row.get(2)?,
                activity_json: row.get(3)?,
            });
        }
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next = if has_more {
            items
                .last()
                .map(|item| format!("{}:{}", item.created_at_ms, item.activity_id))
        } else {
            None
        };
        Ok(CollectionPage {
            total: items.len() as u64,
            items,
            next,
        })
    }

    pub fn list_unified_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let accepted = FollowingStatus::Accepted as u32;
        let limit = limit.min(200).max(1) as i64;

        let total: u64 = conn.query_row(
            r#"
            SELECT COUNT(*) FROM (
              SELECT activity_id AS id, created_at_ms AS ts FROM global_feed
              UNION ALL
              SELECT activity_id AS id, created_at_ms AS ts FROM federated_feed
              UNION ALL
              SELECT activity_id AS id, created_at_ms AS ts FROM inbox_items
              WHERE actor_id IN (SELECT actor_id FROM following WHERE status=?1)
              UNION ALL
              SELECT id AS id, created_at_ms AS ts FROM outbox_items
            )
            "#,
            params![accepted as i64],
            |r| r.get::<_, i64>(0).map(|v| v as u64),
        )?;

        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) = cursor_ms {
            (
                r#"
                SELECT activity_id, created_at_ms, actor_id, activity_json
                FROM (
                  SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed
                  UNION ALL
                  SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed
                  UNION ALL
                  SELECT activity_id, created_at_ms, actor_id, activity_json
                  FROM inbox_items
                  WHERE actor_id IN (SELECT actor_id FROM following WHERE status=?1)
                  UNION ALL
                  SELECT id AS activity_id, created_at_ms, NULL AS actor_id, activity_json
                  FROM outbox_items
                )
                WHERE created_at_ms < ?2
                ORDER BY created_at_ms DESC
                LIMIT ?3
                "#
                .to_string(),
                vec![accepted.into(), c.into(), limit.into()],
            )
        } else {
            (
                r#"
                SELECT activity_id, created_at_ms, actor_id, activity_json
                FROM (
                  SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed
                  UNION ALL
                  SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed
                  UNION ALL
                  SELECT activity_id, created_at_ms, actor_id, activity_json
                  FROM inbox_items
                  WHERE actor_id IN (SELECT actor_id FROM following WHERE status=?1)
                  UNION ALL
                  SELECT id AS activity_id, created_at_ms, NULL AS actor_id, activity_json
                  FROM outbox_items
                )
                ORDER BY created_at_ms DESC
                LIMIT ?2
                "#
                .to_string(),
                vec![accepted.into(), limit.into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last_created: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let activity_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let activity_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(GlobalFeedItem {
                activity_id,
                created_at_ms,
                actor_id,
                activity_json,
            });
        }

        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    /// Best-effort backfill so the local DHT/global timeline can show our own previously
    /// published public activities (useful after upgrades).
    pub fn backfill_global_feed_from_outbox(&self, limit: u32) -> Result<u64> {
        let conn = self.connect()?;
        let limit = limit.min(2000).max(1) as i64;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, activity_json
            FROM outbox_items
            ORDER BY created_at_ms DESC
            LIMIT ?1
            "#,
        )?;
        let mut rows = stmt.query(params![limit])?;
        let mut inserted = 0u64;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let bytes: Vec<u8> = row.get(1)?;
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                continue;
            };
            if !is_public_activity_value(&v) {
                continue;
            }
            if self.insert_global_feed_item(&id, None, bytes).is_ok() {
                inserted = inserted.saturating_add(1);
            }
        }
        Ok(inserted)
    }

    pub fn prune_global_feed_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let conn = self.connect()?;
        // SQLite compatibility: some builds don't support `DELETE ... LIMIT`.
        let deleted = conn.execute(
            r#"
            DELETE FROM global_feed
            WHERE activity_id IN (
              SELECT activity_id
              FROM global_feed
              WHERE created_at_ms < ?1
              ORDER BY created_at_ms ASC
              LIMIT ?2
            )
            "#,
            params![cutoff_ms, limit as i64],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_global_feed_to_max(&self, max_items: u32) -> Result<u64> {
        let conn = self.connect()?;
        let max_items = max_items.max(1) as i64;
        let deleted = conn.execute(
            r#"
            DELETE FROM global_feed
            WHERE activity_id IN (
              SELECT activity_id FROM global_feed
              ORDER BY created_at_ms DESC
              LIMIT -1 OFFSET ?1
            )
            "#,
            params![max_items],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_federated_feed_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let conn = self.connect()?;
        // SQLite compatibility: some builds don't support `DELETE ... LIMIT`.
        let deleted = conn.execute(
            r#"
            DELETE FROM federated_feed
            WHERE activity_id IN (
              SELECT activity_id
              FROM federated_feed
              WHERE created_at_ms < ?1
              ORDER BY created_at_ms ASC
              LIMIT ?2
            )
            "#,
            params![cutoff_ms, limit as i64],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_federated_feed_to_max(&self, max_items: u32) -> Result<u64> {
        let conn = self.connect()?;
        let max_items = max_items.max(1) as i64;
        let deleted = conn.execute(
            r#"
            DELETE FROM federated_feed
            WHERE activity_id IN (
              SELECT activity_id FROM federated_feed
              ORDER BY created_at_ms DESC
              LIMIT -1 OFFSET ?1
            )
            "#,
            params![max_items],
        )?;
        Ok(deleted as u64)
    }

    pub fn upsert_object(&self, object_id: &str, object_json: Vec<u8>) -> Result<()> {
        self.upsert_object_with_actor(object_id, None, object_json)
    }

    pub fn upsert_object_with_actor(
        &self,
        object_id: &str,
        actor_id: Option<&str>,
        object_json: Vec<u8>,
    ) -> Result<()> {
        let now = now_ms();
        let conn = self.connect()?;
        let size_bytes: i64 = object_json.len().try_into().unwrap_or(i64::MAX);
        conn.execute(
            r#"
            INSERT INTO objects(object_id, created_at_ms, updated_at_ms, deleted, object_json, actor_id, size_bytes, last_access_ms)
            VALUES (?1, ?2, ?2, 0, ?3, ?4, ?5, ?6)
            ON CONFLICT(object_id) DO UPDATE SET
              updated_at_ms=excluded.updated_at_ms,
              object_json=excluded.object_json,
              actor_id=COALESCE(excluded.actor_id, objects.actor_id),
              size_bytes=excluded.size_bytes,
              last_access_ms=excluded.last_access_ms
            "#,
            params![object_id, now, object_json, actor_id, size_bytes, now],
        )?;
        // Best-effort: store attachments metadata if parsable.
        let _ = self.store_attachments_from_object_json(object_id, &conn);
        let _ = self.store_meta_from_object_json(object_id, &conn);
        let _ = self.store_tags_from_object_json(object_id, &conn);
        Ok(())
    }

    /// Delete is terminal: once an object has been tombstoned it must not be
    /// resurrected by a replayed Create, a late Update or a cache refetch.
    pub fn is_object_deleted(&self, object_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let deleted: Option<i64> = conn
            .query_row(
                "SELECT deleted FROM objects WHERE object_id=?1",
                params![object_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(deleted.unwrap_or(0) != 0)
    }

    /// Batch variant used by timeline handlers to avoid one query per item.
    pub fn list_deleted_object_ids(
        &self,
        object_ids: &[String],
    ) -> Result<std::collections::HashSet<String>> {
        if object_ids.is_empty() {
            return Ok(std::collections::HashSet::new());
        }
        let conn = self.connect()?;
        let placeholders = std::iter::repeat_n("?", object_ids.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT object_id FROM objects WHERE deleted=1 AND object_id IN ({placeholders})"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(object_ids.iter()), |r| {
            r.get::<_, String>(0)
        })?;
        let mut out = std::collections::HashSet::new();
        for row in rows {
            out.insert(row?);
        }
        Ok(out)
    }

    /// Rewrites the embedded object of every stored Create/Update activity that
    /// references `object_id`, so an edit is reflected in timelines, profiles and
    /// the AP outbox instead of only in the `objects` table.
    pub fn rewrite_activity_objects_for_object(
        &self,
        object_id: &str,
        new_object_json: &[u8],
    ) -> Result<u64> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(0);
        }
        let new_obj: serde_json::Value = serde_json::from_slice(new_object_json)?;
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let mut updated = 0u64;
        for (table, pk) in [
            ("outbox_items", "id"),
            ("inbox_items", "activity_id"),
            ("global_feed", "activity_id"),
            ("federated_feed", "activity_id"),
        ] {
            let sql = format!(
                "SELECT {pk}, activity_json FROM {table} WHERE instr(CAST(activity_json AS TEXT), ?1) > 0"
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt.query_map(params![object_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            let mut changes: Vec<(String, Vec<u8>)> = Vec::new();
            for row in rows {
                let (pk_val, bytes) = row?;
                let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if ty != "Create" && ty != "Update" {
                    continue;
                }
                if replace_object_in_activity(&mut v, object_id, &new_obj) {
                    if let Ok(new_bytes) = serde_json::to_vec(&v) {
                        changes.push((pk_val, new_bytes));
                    }
                }
            }
            drop(stmt);
            for (pk_val, bytes) in changes {
                let size = bytes.len() as i64;
                if table == "global_feed" || table == "federated_feed" {
                    tx.execute(
                        &format!(
                            "UPDATE {table} SET activity_json=?2, size_bytes=?3 WHERE {pk}=?1"
                        ),
                        params![pk_val, bytes, size],
                    )?;
                } else {
                    tx.execute(
                        &format!("UPDATE {table} SET activity_json=?2 WHERE {pk}=?1"),
                        params![pk_val, bytes],
                    )?;
                }
                updated = updated.saturating_add(1);
            }
        }
        tx.commit()?;
        Ok(updated)
    }

    /// Removes every stored Create/Update activity that references `object_id`.
    /// Delete activities are kept: they are the record of the deletion and are
    /// needed by P2P/device outbox synchronization.
    pub fn remove_create_update_activities_for_object(&self, object_id: &str) -> Result<u64> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(0);
        }
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let mut removed = 0u64;
        for (table, pk) in [
            ("outbox_items", "id"),
            ("inbox_items", "activity_id"),
            ("global_feed", "activity_id"),
            ("federated_feed", "activity_id"),
        ] {
            let sql = format!(
                "SELECT {pk}, activity_json FROM {table} WHERE instr(CAST(activity_json AS TEXT), ?1) > 0"
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt.query_map(params![object_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            let mut doomed: Vec<String> = Vec::new();
            for row in rows {
                let (pk_val, bytes) = row?;
                let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if ty != "Create" && ty != "Update" {
                    continue;
                }
                if activity_object_ref_id(&v).as_deref() == Some(object_id) {
                    doomed.push(pk_val);
                }
            }
            drop(stmt);
            for pk_val in doomed {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE {pk}=?1"),
                    params![pk_val],
                )?;
                removed = removed.saturating_add(1);
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    /// True when a Create activity for this object is already present in the
    /// public feeds. Used to avoid duplicating a post when a peer replays its
    /// outbox or a legacy instance re-serves an edited Create.
    pub fn feed_has_create_for_object(&self, object_id: &str) -> Result<bool> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(false);
        }
        let conn = self.connect()?;
        feed_has_create_for_object_conn(&conn, object_id)
    }

    pub fn mark_object_deleted(&self, object_id: &str) -> Result<()> {
        let now = now_ms();
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO objects(object_id, created_at_ms, updated_at_ms, deleted, object_json)
            VALUES (?1, ?2, ?2, 1, X'')
            ON CONFLICT(object_id) DO UPDATE SET updated_at_ms=excluded.updated_at_ms, deleted=1
            "#,
            params![object_id, now],
        )?;
        Ok(())
    }

    pub fn upsert_reaction(
        &self,
        reaction_id: &str,
        ty: &str,
        actor_id: &str,
        object_id: &str,
    ) -> Result<()> {
        self.upsert_reaction_with_content(reaction_id, ty, actor_id, object_id, None)
    }

    pub fn upsert_reaction_with_content(
        &self,
        reaction_id: &str,
        ty: &str,
        actor_id: &str,
        object_id: &str,
        content: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO reactions(reaction_id, created_at_ms, type, actor_id, object_id, content) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![reaction_id, now_ms(), ty, actor_id, object_id, content],
        )?;
        Ok(())
    }

    pub fn list_reaction_counts(
        &self,
        object_id: &str,
        limit: u32,
    ) -> Result<Vec<(String, Option<String>, u64)>> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT type, content, COUNT(*) AS c
            FROM reactions
            WHERE object_id=?1
            GROUP BY type, content
            ORDER BY c DESC
            LIMIT ?2
            "#,
        )?;
        let rows = stmt.query_map(params![object_id, limit.min(200)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)? as u64,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn search_notes_by_text(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let q_like = format!("%{}%", escape_like(&q));
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\'",
                params![q_like],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total = total as u64;
        let mut stmt = if cursor.is_some() {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' AND created_at_ms < ?2 ORDER BY created_at_ms DESC LIMIT ?3",
            )?
        } else {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' ORDER BY created_at_ms DESC LIMIT ?2",
            )?
        };
        let mut rows = if let Some(cur) = cursor {
            stmt.query(params![q_like, cur, limit])?
        } else {
            stmt.query(params![q_like, limit])?
        };
        let mut items = Vec::<ObjectRow>::new();
        let mut last_created = None;
        while let Some(row) = rows.next()? {
            let object_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let object_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(ObjectRow {
                object_id,
                created_at_ms,
                actor_id,
                object_json,
            });
        }
        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn search_notes_by_tag(
        &self,
        tag: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let tag = tag.trim().trim_start_matches('#').to_lowercase();
        if tag.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let tag_hash = format!("#{tag}");
        let total: i64 = conn
            .query_row(
                r#"
                SELECT COUNT(*)
                FROM object_tags t
                JOIN objects o ON o.object_id = t.object_id
                WHERE o.deleted=0
                  AND (lower(t.name)=?1 OR lower(t.name)=?2)
                  AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
                "#,
                params![tag, tag_hash],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total = total as u64;
        let mut stmt = if cursor.is_some() {
            conn.prepare(
                r#"
                SELECT o.object_id, o.created_at_ms, o.actor_id, o.object_json
                FROM object_tags t
                JOIN objects o ON o.object_id = t.object_id
                WHERE o.deleted=0
                  AND (lower(t.name)=?1 OR lower(t.name)=?2)
                  AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
                  AND o.created_at_ms < ?3
                ORDER BY o.created_at_ms DESC
                LIMIT ?4
                "#,
            )?
        } else {
            conn.prepare(
                r#"
                SELECT o.object_id, o.created_at_ms, o.actor_id, o.object_json
                FROM object_tags t
                JOIN objects o ON o.object_id = t.object_id
                WHERE o.deleted=0
                  AND (lower(t.name)=?1 OR lower(t.name)=?2)
                  AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
                ORDER BY o.created_at_ms DESC
                LIMIT ?3
                "#,
            )?
        };
        let mut rows = if let Some(cur) = cursor {
            stmt.query(params![tag, tag_hash, cur, limit])?
        } else {
            stmt.query(params![tag, tag_hash, limit])?
        };
        let mut items = Vec::<ObjectRow>::new();
        let mut last_created = None;
        while let Some(row) = rows.next()? {
            let object_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let object_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(ObjectRow {
                object_id,
                created_at_ms,
                actor_id,
                object_json,
            });
        }
        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn search_actors_by_text(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let q_like = format!("%{}%", escape_like(&q));
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\'",
                params![q_like],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total = total as u64;
        let mut stmt = if cursor.is_some() {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' AND created_at_ms < ?2 ORDER BY created_at_ms DESC LIMIT ?3",
            )?
        } else {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' ORDER BY created_at_ms DESC LIMIT ?2",
            )?
        };
        let mut rows = if let Some(cur) = cursor {
            stmt.query(params![q_like, cur, limit])?
        } else {
            stmt.query(params![q_like, limit])?
        };
        let mut items = Vec::<ObjectRow>::new();
        let mut last_created = None;
        while let Some(row) = rows.next()? {
            let object_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let object_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(ObjectRow {
                object_id,
                created_at_ms,
                actor_id,
                object_json,
            });
        }
        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    /// Profile history must not depend on the first page of a busy timeline.
    /// This is used only by the authenticated local UI.
    pub fn list_actor_activities(
        &self,
        actor: &str,
        own: bool,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<Vec<u8>>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT activity_json FROM (
                SELECT activity_id, created_at_ms, activity_json FROM inbox_items
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT activity_id, created_at_ms, activity_json FROM federated_feed
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT activity_id, created_at_ms, activity_json FROM global_feed
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT id AS activity_id, created_at_ms, activity_json FROM outbox_items
                WHERE ?2
            ) ORDER BY created_at_ms DESC, activity_id DESC LIMIT ?3 OFFSET ?4",
        )?;
        let rows = stmt.query_map(params![actor, own, limit.clamp(1, 200), offset], |r| {
            r.get(0)
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_suggested_actor_ids(&self, exclude: &[String], limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.min(20).max(1) as i64;
        let mut sql = String::from(
            "SELECT actor_id, COUNT(*) AS c FROM federated_feed \
             WHERE actor_id IS NOT NULL AND actor_id != '' \
             AND NOT EXISTS (SELECT 1 FROM following f \
                 WHERE rtrim(f.actor_id, '/') = rtrim(federated_feed.actor_id, '/'))",
        );
        if !exclude.is_empty() {
            sql.push_str(" AND actor_id NOT IN (");
            for i in 0..exclude.len() {
                if i > 0 {
                    sql.push(',');
                }
                sql.push_str(&format!("?{}", i + 1));
            }
            sql.push(')');
        }
        sql.push_str(&format!(
            " GROUP BY actor_id ORDER BY c DESC, actor_id ASC LIMIT ?{}",
            exclude.len() + 1
        ));
        let mut stmt = conn.prepare(&sql)?;
        let mut params_vec: Vec<&dyn rusqlite::ToSql> = Vec::new();
        for id in exclude {
            params_vec.push(id);
        }
        let limit_ref = &limit;
        params_vec.push(limit_ref);
        let rows = stmt.query_map(params_vec.as_slice(), |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_trending_hashtags(&self, limit: u32) -> Result<Vec<(String, u64)>> {
        let conn = self.connect()?;
        let limit = limit.min(50).max(1) as i64;
        let mut stmt = conn.prepare(
            r#"
            SELECT t.name, COUNT(*)
            FROM object_tags t
            JOIN objects o ON o.object_id = t.object_id
            WHERE o.deleted=0
              AND t.name != ''
              AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
            GROUP BY t.name
            ORDER BY COUNT(*) DESC
            LIMIT ?1
            "#,
        )?;
        let mut rows = stmt.query(params![limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let count = count as u64;
            out.push((name, count));
        }
        Ok(out)
    }

    pub fn search_hashtags(&self, q: &str, limit: u32) -> Result<Vec<(String, u64)>> {
        let q = q.trim().trim_start_matches('#').to_lowercase();
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let q_like = if q.is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", escape_like(&q))
        };
        let mut stmt = conn.prepare(
            r#"
            SELECT t.name, COUNT(*)
            FROM object_tags t
            JOIN objects o ON o.object_id = t.object_id
            WHERE o.deleted=0
              AND t.name != ''
              AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
              AND lower(t.name) LIKE ?1 ESCAPE '\'
            GROUP BY t.name
            ORDER BY COUNT(*) DESC
            LIMIT ?2
            "#,
        )?;
        let mut rows = stmt.query(params![q_like, limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let count = count as u64;
            out.push((name, count));
        }
        Ok(out)
    }

    pub fn list_reactions_for_actor_object(
        &self,
        actor_id: &str,
        object_id: &str,
        limit: u32,
    ) -> Result<Vec<(String, String, Option<String>)>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        let object_id = object_id.trim();
        if actor_id.is_empty() || object_id.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT reaction_id, type, content
            FROM reactions
            WHERE actor_id=?1 AND object_id=?2
            ORDER BY created_at_ms DESC
            LIMIT ?3
            "#,
        )?;
        let rows = stmt.query_map(params![actor_id, object_id, limit.min(200)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_reaction_actors_for_object(
        &self,
        object_id: &str,
        ty: &str,
        content: Option<&str>,
        limit: u32,
    ) -> Result<Vec<String>> {
        fn map_actor_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<String> {
            r.get::<_, String>(0)
        }

        let object_id = object_id.trim();
        let ty = ty.trim();
        if object_id.is_empty() || ty.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.connect()?;
        let mut stmt = if content.unwrap_or_default().trim().is_empty() {
            conn.prepare(
                r#"
                SELECT actor_id
                FROM reactions
                WHERE object_id=?1 AND type=?2 AND (content IS NULL OR content='')
                ORDER BY created_at_ms DESC
                LIMIT ?3
                "#,
            )?
        } else {
            conn.prepare(
                r#"
                SELECT actor_id
                FROM reactions
                WHERE object_id=?1 AND type=?2 AND content=?3
                ORDER BY created_at_ms DESC
                LIMIT ?4
                "#,
            )?
        };

        let rows = if content.unwrap_or_default().trim().is_empty() {
            stmt.query_map(params![object_id, ty, limit.min(200)], map_actor_row)?
        } else {
            stmt.query_map(
                params![object_id, ty, content.unwrap(), limit.min(200)],
                map_actor_row,
            )?
        };
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn find_reaction_id(
        &self,
        actor_id: &str,
        ty: &str,
        object_id: &str,
        content: Option<&str>,
    ) -> Result<Option<String>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        let object_id = object_id.trim();
        if actor_id.is_empty() || object_id.is_empty() {
            return Ok(None);
        }
        let ty = ty.trim();
        if ty.is_empty() {
            return Ok(None);
        }
        let content = content.map(str::trim).filter(|s| !s.is_empty());
        let conn = self.connect()?;
        let row: Option<String> = if let Some(c) = content {
            conn.query_row(
                "SELECT reaction_id FROM reactions WHERE actor_id=?1 AND object_id=?2 AND type=?3 AND content=?4 ORDER BY created_at_ms DESC LIMIT 1",
                params![actor_id, object_id, ty, c],
                |r| r.get(0),
            )
            .optional()?
        } else {
            conn.query_row(
                "SELECT reaction_id FROM reactions WHERE actor_id=?1 AND object_id=?2 AND type=?3 AND (content IS NULL OR content='') ORDER BY created_at_ms DESC LIMIT 1",
                params![actor_id, object_id, ty],
                |r| r.get(0),
            )
            .optional()?
        };
        Ok(row)
    }

    pub fn remove_reaction(&self, reaction_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM reactions WHERE reaction_id=?1",
            params![reaction_id],
        )?;
        Ok(())
    }

    pub fn enqueue_object_fetch(
        &self,
        object_url: &str,
        next_attempt_at_ms: i64,
        err: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        // status: 0=pending, 1=done, 2=dead
        conn.execute(
            r#"
            INSERT INTO object_fetch_jobs(object_url, created_at_ms, next_attempt_at_ms, attempt, status, last_error)
            VALUES (?1, ?2, ?3, 0, 0, ?4)
            ON CONFLICT(object_url) DO UPDATE SET
              next_attempt_at_ms=excluded.next_attempt_at_ms,
              status=0,
              last_error=excluded.last_error
            "#,
            params![object_url, now_ms(), next_attempt_at_ms, err],
        )?;
        Ok(())
    }

    pub fn try_mark_object_fetch_attempt(
        &self,
        object_url: &str,
        attempt: u32,
        next_attempt_at_ms: i64,
        err: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE object_fetch_jobs SET attempt=?2, next_attempt_at_ms=?3, last_error=?4 WHERE object_url=?1",
            params![object_url, attempt, next_attempt_at_ms, err],
        )?;
        Ok(())
    }

    pub fn mark_object_fetch_done(&self, object_url: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE object_fetch_jobs SET status=1, last_error=NULL WHERE object_url=?1",
            params![object_url],
        )?;
        Ok(())
    }

    pub fn mark_object_fetch_dead(&self, object_url: &str, err: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE object_fetch_jobs SET status=2, last_error=?2 WHERE object_url=?1",
            params![object_url, err],
        )?;
        Ok(())
    }

    pub fn fetch_due_object_jobs(&self, limit: u32) -> Result<Vec<ObjectFetchJob>> {
        let conn = self.connect()?;
        let now = now_ms();
        let mut stmt = conn.prepare(
            r#"
            SELECT object_url, attempt
            FROM object_fetch_jobs
            WHERE status=0 AND next_attempt_at_ms <= ?1
            ORDER BY next_attempt_at_ms ASC
            LIMIT ?2
            "#,
        )?;
        let mut rows = stmt.query(params![now, limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(ObjectFetchJob {
                object_url: row.get(0)?,
                attempt: row.get(1)?,
            });
        }
        Ok(out)
    }

    pub fn remove_follower(&self, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute("DELETE FROM followers WHERE actor_id=?1", params![actor_id])?;
        Ok(())
    }

    pub fn set_following(&self, actor_id: &str, status: FollowingStatus) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO following(actor_id, status, created_at_ms) VALUES (?1, ?2, ?3)\n             ON CONFLICT(actor_id) DO UPDATE SET status=excluded.status",
            params![actor_id, status as u32, now_ms()],
        )?;
        Ok(())
    }

    pub fn get_following_status(&self, actor_id: &str) -> Result<Option<FollowingStatus>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(None);
        }
        let conn = self.connect()?;
        let status_opt: Option<u32> = conn
            .query_row(
                "SELECT status FROM following WHERE actor_id=?1",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match status_opt {
            Some(0) => Some(FollowingStatus::Pending),
            Some(1) => Some(FollowingStatus::Accepted),
            Some(_) => None,
            None => None,
        })
    }

    pub fn remove_following(&self, actor_id: &str) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute("DELETE FROM following WHERE actor_id=?1", params![actor_id])?;
        Ok(())
    }

    /// H-39: derive the outbox visibility from the note audience (`to`/`cc`).
    ///
    /// Only `Create` activities wrapping a Note/Article are audience-scoped. Everything else
    /// (Follow/Accept/Undo/Like/...) is a control activity and stays public so federation and
    /// legacy clients keep seeing it.
    fn derive_outbox_visibility(activity_json: &[u8]) -> &'static str {
        let Ok(activity) = serde_json::from_slice::<serde_json::Value>(activity_json) else {
            return "public";
        };
        let activity_type = activity.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if activity_type != "Create" {
            return "public";
        }
        let object = activity.get("object");
        let object_type = object
            .and_then(|o| o.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !matches!(object_type, "Note" | "Article" | "Page") {
            return "public";
        }

        let mut to_public = false;
        let mut cc_public = false;
        let mut followers = false;
        let mut has_audience = false;
        for (field, public_flag) in [("to", &mut to_public), ("cc", &mut cc_public)] {
            let values = object
                .and_then(|o| o.get(field))
                .or_else(|| activity.get(field));
            let Some(values) = values else { continue };
            let Some(list) = values.as_array() else {
                continue;
            };
            for v in list {
                let Some(s) = v.as_str() else { continue };
                if s.contains("activitystreams#Public") {
                    *public_flag = true;
                    has_audience = true;
                } else if s.ends_with("/followers") {
                    followers = true;
                    has_audience = true;
                } else if s.starts_with("http://") || s.starts_with("https://") {
                    has_audience = true;
                }
            }
        }

        if to_public {
            "public"
        } else if cc_public {
            "unlisted"
        } else if followers {
            "followers"
        } else if has_audience {
            "direct"
        } else {
            "public"
        }
    }

    pub fn store_outbox(&self, id: &str, activity_json: Vec<u8>) -> Result<()> {
        let visibility = Self::derive_outbox_visibility(&activity_json);
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO outbox_items(id, created_at_ms, activity_json, visibility) VALUES (?1, ?2, ?3, ?4)",
            params![id, now_ms(), activity_json, visibility],
        )?;
        Ok(())
    }

    pub fn store_outbox_at(
        &self,
        id: &str,
        created_at_ms: i64,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let visibility = Self::derive_outbox_visibility(&activity_json);
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO outbox_items(id, created_at_ms, activity_json, visibility) VALUES (?1, ?2, ?3, ?4)\n             ON CONFLICT(id) DO UPDATE SET\n               activity_json=excluded.activity_json,\n               visibility=excluded.visibility,\n               created_at_ms=(CASE WHEN excluded.created_at_ms < outbox_items.created_at_ms THEN excluded.created_at_ms ELSE outbox_items.created_at_ms END)",
            params![id, created_at_ms, activity_json, visibility],
        )?;
        Ok(())
    }

    pub fn is_follower(&self, actor_id: &str) -> Result<bool> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(false);
        }
        let conn = self.connect()?;
        let exists: Option<String> = conn
            .query_row(
                "SELECT actor_id FROM followers WHERE actor_id=?1",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    pub fn chat_thread_exists(&self, thread_id: &str) -> Result<bool> {
        let thread_id = thread_id.trim();
        if thread_id.is_empty() {
            return Ok(false);
        }
        let conn = self.connect()?;
        let exists: Option<String> = conn
            .query_row(
                "SELECT thread_id FROM chat_threads WHERE thread_id=?1",
                params![thread_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    pub fn get_outbox(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT activity_json FROM outbox_items WHERE id=?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn get_inbox(&self, activity_id: &str) -> Result<Option<Vec<u8>>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT activity_json FROM inbox_items WHERE activity_id=?1",
            params![activity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn upsert_note_reply(
        &self,
        note_id: &str,
        activity_id: &str,
        created_at_ms: i64,
    ) -> Result<()> {
        let note_id = note_id.trim();
        let activity_id = activity_id.trim();
        if note_id.is_empty() || activity_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO note_replies(note_id, activity_id, created_at_ms) VALUES (?1, ?2, ?3)",
            params![note_id, activity_id, created_at_ms],
        )?;
        Ok(())
    }

    pub fn list_note_replies(
        &self,
        note_id: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let note_id = note_id.trim();
        if note_id.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: vec![],
                next: None,
            });
        }
        let limit = limit.min(200);
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM note_replies WHERE note_id=?1",
            params![note_id],
            |r| r.get(0),
        )?;
        let total = total as u64;

        let before = cursor.unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            r#"
            SELECT r.activity_id, r.created_at_ms, COALESCE(o.activity_json, i.activity_json) AS activity_json
            FROM note_replies r
            LEFT JOIN outbox_items o ON o.id = r.activity_id
            LEFT JOIN inbox_items i ON i.activity_id = r.activity_id
            WHERE r.note_id=?1 AND r.created_at_ms < ?2
            ORDER BY r.created_at_ms DESC
            LIMIT ?3
            "#,
        )?;
        let mut items: Vec<GlobalFeedItem> = vec![];
        let mut rows = stmt.query(params![note_id, before, limit])?;
        while let Some(row) = rows.next()? {
            let activity_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let activity_json: Option<Vec<u8>> = row.get(2)?;
            if let Some(activity_json) = activity_json {
                items.push(GlobalFeedItem {
                    activity_id,
                    created_at_ms,
                    actor_id: None,
                    activity_json,
                });
            }
        }

        let next = items.last().map(|it| it.created_at_ms.to_string());
        Ok(CollectionPage { total, items, next })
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

    pub fn list_followers(
        &self,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<String>> {
        self.list_collection("followers", limit, cursor)
    }

    pub fn count_followers(&self) -> Result<u64> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM followers", [], |r| r.get(0))?;
        Ok(total as u64)
    }

    /// Followers from legacy instances (best-effort).
    /// We treat unknown actors (missing `actor_meta`) as legacy for safety.
    pub fn count_legacy_followers(&self) -> Result<u64> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            r#"
            SELECT COUNT(*)
            FROM followers f
            LEFT JOIN actor_meta m ON m.actor_id = f.actor_id
            WHERE m.is_fedi3 IS NULL OR m.is_fedi3 = 0
            "#,
            [],
            |r| r.get(0),
        )?;
        Ok(total as u64)
    }

    pub fn list_following(
        &self,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<String>> {
        self.list_collection("following", limit, cursor)
    }

    /// Every followed actor, including pending requests. Pending follows are
    /// still useful for the federated timeline: their public outbox items can
    /// be polled even though the home timeline waits for acceptance.
    pub fn list_following_ids(&self, limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(10_000) as i64;
        let mut stmt =
            conn.prepare("SELECT actor_id FROM following ORDER BY created_at_ms DESC LIMIT ?1")?;
        let rows = stmt
            .query_map(params![limit], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn list_following_accepted_ids(&self, limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(10_000) as i64;
        let mut stmt = conn.prepare(
            "SELECT actor_id FROM following WHERE status=?1 ORDER BY created_at_ms DESC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![FollowingStatus::Accepted as u32, limit], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    fn list_collection(
        &self,
        table: &str,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<String>> {
        let conn = self.connect()?;
        let total: i64 =
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
        let total = total as u64;

        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) =
            cursor.as_deref().and_then(parse_cursor)
        {
            (
                format!(
                    "SELECT actor_id, created_at_ms FROM {table} WHERE (created_at_ms < ?1 OR (created_at_ms = ?1 AND actor_id < ?2)) ORDER BY created_at_ms DESC, actor_id DESC LIMIT ?3"
                ),
                vec![c.0.into(), c.1.into(), (limit as i64).into()],
            )
        } else {
            (
                format!(
                    "SELECT actor_id, created_at_ms FROM {table} ORDER BY created_at_ms DESC, actor_id DESC LIMIT ?1"
                ),
                vec![(limit as i64).into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last: Option<(i64, String)> = None;
        while let Some(row) = rows.next()? {
            let actor_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            last = Some((created_at_ms, actor_id.clone()));
            items.push(actor_id);
        }

        let next = if items.len() as u32 == limit {
            last.map(|(ms, id)| encode_cursor(ms, &id))
        } else {
            None
        };

        Ok(CollectionPage { total, items, next })
    }

    /// H-39: public outbox view without a requester. Only public and unlisted items are visible;
    /// followers-only items need a follower requester (see `list_outbox_visible`).
    pub fn list_outbox(
        &self,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<Vec<u8>>> {
        self.list_outbox_visible(limit, cursor, None, false)
    }

    /// H-39: visibility-filtered outbox.
    ///
    /// - `public` and `unlisted` are always returned;
    /// - `followers` only when `requester_is_follower` is true and a requester actor is given;
    /// - `direct` is never returned (delivered through inboxes).
    /// - Rows written before the migration have NULL visibility and are treated as public.
    pub fn list_outbox_visible(
        &self,
        limit: u32,
        cursor: Option<String>,
        requester_actor: Option<&str>,
        requester_is_follower: bool,
    ) -> Result<CollectionPage<Vec<u8>>> {
        self.list_outbox_visible_filtered(
            limit,
            cursor,
            requester_actor,
            requester_is_follower,
            false,
        )
    }

    /// The public profile collection paginates posts, not relationship events.
    pub fn list_profile_outbox_visible(
        &self,
        limit: u32,
        cursor: Option<String>,
        requester_actor: Option<&str>,
        requester_is_follower: bool,
    ) -> Result<CollectionPage<Vec<u8>>> {
        self.list_outbox_visible_filtered(
            limit,
            cursor,
            requester_actor,
            requester_is_follower,
            true,
        )
    }

    fn list_outbox_visible_filtered(
        &self,
        limit: u32,
        cursor: Option<String>,
        requester_actor: Option<&str>,
        requester_is_follower: bool,
        posts_only: bool,
    ) -> Result<CollectionPage<Vec<u8>>> {
        let followers_visible = requester_is_follower && requester_actor.is_some();
        let visible_clause = |n: usize| {
            let visibility = format!(
                "COALESCE(visibility,'public') IN ('public','unlisted') OR (COALESCE(visibility,'public')='followers' AND ?{n})"
            );
            if posts_only {
                format!("({visibility}) AND CASE WHEN json_valid(CAST(activity_json AS TEXT)) THEN json_extract(CAST(activity_json AS TEXT), '$.type') END IN ('Create','Announce')")
            } else {
                visibility
            }
        };
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM outbox_items WHERE {}",
                visible_clause(1)
            ),
            params![followers_visible],
            |r| r.get(0),
        )?;
        let total = total as u64;

        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) =
            cursor.as_deref().and_then(parse_cursor)
        {
            (
                format!(
                    "SELECT activity_json, created_at_ms, id FROM outbox_items WHERE (created_at_ms < ?1 OR (created_at_ms = ?1 AND id < ?2)) AND ({}) ORDER BY created_at_ms DESC, id DESC LIMIT ?4",
                    visible_clause(3)
                ),
                vec![
                    c.0.into(),
                    c.1.into(),
                    followers_visible.into(),
                    (limit as i64).into(),
                ],
            )
        } else {
            (
                format!(
                    "SELECT activity_json, created_at_ms, id FROM outbox_items WHERE {} ORDER BY created_at_ms DESC, id DESC LIMIT ?2",
                    visible_clause(1)
                ),
                vec![followers_visible.into(), (limit as i64).into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last: Option<(i64, String)> = None;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let id: String = row.get(2)?;
            last = Some((created_at_ms, id));
            items.push(json);
        }

        let next = if items.len() as u32 == limit {
            last.map(|(ms, id)| encode_cursor(ms, &id))
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn list_outbox_since(&self, since_ms: i64, limit: u32) -> Result<(Vec<Vec<u8>>, i64)> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(500) as i64;
        let mut stmt = conn.prepare(
            "SELECT activity_json, created_at_ms FROM outbox_items WHERE created_at_ms > ?1 AND COALESCE(visibility,'public') != 'direct' ORDER BY created_at_ms ASC LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![since_ms, limit])?;
        let mut items = Vec::new();
        let mut latest: i64 = since_ms;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            if created_at_ms > latest {
                latest = created_at_ms;
            }
            items.push(json);
        }
        Ok((items, latest))
    }

    pub fn list_outbox_since_with_ts(
        &self,
        since_ms: i64,
        limit: u32,
    ) -> Result<(Vec<(Vec<u8>, i64)>, i64)> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(500) as i64;
        let mut stmt = conn.prepare(
            "SELECT activity_json, created_at_ms FROM outbox_items WHERE created_at_ms > ?1 AND COALESCE(visibility,'public') != 'direct' ORDER BY created_at_ms ASC LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![since_ms, limit])?;
        let mut items: Vec<(Vec<u8>, i64)> = Vec::new();
        let mut latest: i64 = since_ms;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            if created_at_ms > latest {
                latest = created_at_ms;
            }
            items.push((json, created_at_ms));
        }
        Ok((items, latest))
    }

    pub fn get_p2p_sync_since(&self, actor_id: &str) -> Result<i64> {
        let conn = self.connect()?;
        let v: Option<i64> = conn
            .query_row(
                "SELECT since_ms FROM p2p_sync_state WHERE actor_id=?1",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v.unwrap_or(0))
    }

    pub fn set_p2p_sync_since(&self, actor_id: &str, since_ms: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO p2p_sync_state(actor_id, since_ms) VALUES (?1, ?2)\n             ON CONFLICT(actor_id) DO UPDATE SET since_ms=excluded.since_ms",
            params![actor_id, since_ms],
        )?;
        Ok(())
    }

    pub fn new_activity_id(&self, base_actor: &str) -> String {
        let mut b = [0u8; 16];
        OsRng.fill_bytes(&mut b);
        let suffix: String = b.iter().map(|v| format!("{v:02x}")).collect();
        format!("{base_actor}/activities/{suffix}")
    }

    fn store_attachments_from_object_json(&self, object_id: &str, conn: &Connection) -> Result<()> {
        let object_json: Vec<u8> = conn.query_row(
            "SELECT object_json FROM objects WHERE object_id=?1",
            params![object_id],
            |r| r.get(0),
        )?;

        let v: serde_json::Value = match serde_json::from_slice(&object_json) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };

        let attachments = v.get("attachment").or_else(|| v.get("attachments"));
        let Some(attachments) = attachments else {
            return Ok(());
        };

        let mut list = Vec::<AttachmentRow>::new();
        match attachments {
            serde_json::Value::Array(arr) => {
                for item in arr {
                    list.extend(parse_attachment(item));
                }
            }
            _ => {
                list.extend(parse_attachment(attachments));
            }
        }

        if list.is_empty() {
            return Ok(());
        }

        let tx = conn.unchecked_transaction()?;
        for row in list {
            tx.execute(
                "INSERT OR REPLACE INTO object_attachments(object_id, url, media_type, name, blurhash, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    object_id,
                    row.url,
                    row.media_type,
                    row.name,
                    row.blurhash,
                    row.width,
                    row.height
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn store_meta_from_object_json(&self, object_id: &str, conn: &Connection) -> Result<()> {
        let object_json: Vec<u8> = conn.query_row(
            "SELECT object_json FROM objects WHERE object_id=?1",
            params![object_id],
            |r| r.get(0),
        )?;

        let v: serde_json::Value = match serde_json::from_slice(&object_json) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };

        let sensitive = v
            .get("sensitive")
            .and_then(|s| s.as_bool())
            .map(|b| if b { 1 } else { 0 });
        let summary = v
            .get("summary")
            .and_then(|s| s.as_str())
            .map(|s| s.to_string());
        if sensitive.is_none() && summary.is_none() {
            return Ok(());
        }
        conn.execute(
            "INSERT INTO object_meta(object_id, sensitive, summary) VALUES (?1, ?2, ?3)\n             ON CONFLICT(object_id) DO UPDATE SET sensitive=excluded.sensitive, summary=excluded.summary",
            params![object_id, sensitive, summary],
        )?;
        Ok(())
    }

    fn store_tags_from_object_json(&self, object_id: &str, conn: &Connection) -> Result<()> {
        let object_json: Vec<u8> = conn.query_row(
            "SELECT object_json FROM objects WHERE object_id=?1",
            params![object_id],
            |r| r.get(0),
        )?;
        let v: serde_json::Value = match serde_json::from_slice(&object_json) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };

        let tags = v.get("tag");
        let Some(tags) = tags else { return Ok(()) };

        let mut list = Vec::<(String, String, String)>::new();
        match tags {
            serde_json::Value::Array(arr) => {
                for item in arr {
                    if let Some(entry) = parse_tag(item) {
                        list.push((
                            entry.0,
                            entry.1.unwrap_or_default(),
                            entry.2.unwrap_or_default(),
                        ));
                    }
                }
            }
            _ => {
                if let Some(entry) = parse_tag(tags) {
                    list.push((
                        entry.0,
                        entry.1.unwrap_or_default(),
                        entry.2.unwrap_or_default(),
                    ));
                }
            }
        }

        if list.is_empty() {
            return Ok(());
        }

        let tx = conn.unchecked_transaction()?;
        for (tag_type, name, href) in list {
            tx.execute(
                "INSERT OR REPLACE INTO object_tags(object_id, tag_type, name, href) VALUES (?1, ?2, ?3, ?4)",
                params![object_id, tag_type, name, href],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_media(
        &self,
        id: &str,
        url: &str,
        media_type: &str,
        size: i64,
        local_name: Option<&str>,
        actor_id: Option<&str>,
        width: Option<i64>,
        height: Option<i64>,
        blurhash: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT OR REPLACE INTO media_items(id, url, media_type, size, created_at_ms, local_name, actor_id, last_access_ms, width, height, blurhash)
            VALUES (?1, ?2, ?3, ?4, COALESCE((SELECT created_at_ms FROM media_items WHERE id=?1), ?5), ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
            params![
                id,
                url,
                media_type,
                size,
                now_ms(),
                local_name,
                actor_id,
                now_ms(),
                width,
                height,
                blurhash,
            ],
        )?;
        Ok(())
    }

    pub fn get_media(&self, id: &str) -> Result<Option<MediaItem>> {
        let conn = self.connect()?;
        let item = conn
            .query_row(
                "SELECT id, url, media_type, size, created_at_ms, local_name, actor_id, last_access_ms, width, height, blurhash FROM media_items WHERE id=?1",
                params![id],
                |r| {
                    Ok(MediaItem {
                        id: r.get(0)?,
                        url: r.get(1)?,
                        media_type: r.get(2)?,
                        size: r.get(3)?,
                        created_at_ms: r.get(4)?,
                        local_name: r.get(5)?,
                        actor_id: r.get(6)?,
                        last_access_ms: r.get(7)?,
                        width: r.get(8)?,
                        height: r.get(9)?,
                        blurhash: r.get(10)?,
                    })
                },
            )
            .optional()?;
        if item.is_some() {
            let _ = conn.execute(
                "UPDATE media_items SET last_access_ms=?2 WHERE id=?1",
                params![id, now_ms()],
            );
        }
        Ok(item)
    }

    pub fn touch_object(&self, object_id: &str) -> Result<()> {
        let conn = self.connect()?;
        let _ = conn.execute(
            "UPDATE objects SET last_access_ms=?2 WHERE object_id=?1",
            params![object_id, now_ms()],
        )?;
        Ok(())
    }

    /// Actor stored as the owner of an object (used to authorize Delete activities).
    pub fn get_object_actor(&self, object_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        let actor: Option<String> = conn
            .query_row(
                "SELECT actor_id FROM objects WHERE object_id=?1",
                params![object_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(actor.filter(|s| !s.trim().is_empty()))
    }

    pub fn get_object_json(&self, object_id: &str) -> Result<Option<Vec<u8>>> {
        let conn = self.connect()?;
        let json: Option<Vec<u8>> = conn
            .query_row(
                "SELECT object_json FROM objects WHERE object_id=?1",
                params![object_id],
                |r| r.get(0),
            )
            .optional()?;
        if json.is_some() {
            let _ = conn.execute(
                "UPDATE objects SET last_access_ms=?2 WHERE object_id=?1",
                params![object_id, now_ms()],
            );
        }
        Ok(json)
    }

    pub fn delete_media(&self, id: &str) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute("DELETE FROM media_items WHERE id=?1", params![id])? as u64)
    }

    pub fn prune_media_per_actor_other(
        &self,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<Vec<String>> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;

        let ids = {
            let mut stmt = conn.prepare(
                r#"
                SELECT id FROM (
                  SELECT m.id,
                         ROW_NUMBER() OVER (PARTITION BY m.actor_id ORDER BY m.created_at_ms DESC) AS rn
                  FROM media_items m
                  LEFT JOIN actor_meta am ON m.actor_id = am.actor_id
                  LEFT JOIN following f ON m.actor_id = f.actor_id
                  WHERE m.actor_id IS NOT NULL
                    AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                )
                WHERE rn > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut local_names: Vec<String> = Vec::new();
        for id in &ids {
            if let Ok(Some(l)) = conn
                .query_row(
                    "SELECT local_name FROM media_items WHERE id=?1",
                    params![id],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
            {
                if let Some(n) = l {
                    local_names.push(n);
                }
            }
        }

        let tx = conn.transaction()?;
        for id in &ids {
            let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(local_names)
    }

    pub fn prune_media_per_actor_followed_fedi3(
        &self,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<Vec<String>> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;

        let ids = {
            let mut stmt = conn.prepare(
                r#"
                SELECT id FROM (
                  SELECT m.id,
                         ROW_NUMBER() OVER (PARTITION BY m.actor_id ORDER BY m.created_at_ms DESC) AS rn
                  FROM media_items m
                  JOIN actor_meta am ON m.actor_id = am.actor_id
                  JOIN following f ON m.actor_id = f.actor_id
                  WHERE m.actor_id IS NOT NULL
                    AND am.is_fedi3=1
                    AND f.status=1
                )
                WHERE rn > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut local_names: Vec<String> = Vec::new();
        for id in &ids {
            if let Ok(Some(l)) = conn
                .query_row(
                    "SELECT local_name FROM media_items WHERE id=?1",
                    params![id],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
            {
                if let Some(n) = l {
                    local_names.push(n);
                }
            }
        }

        let tx = conn.transaction()?;
        for id in &ids {
            let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(local_names)
    }

    pub fn prune_inbox_items(&self, max_items: u32) -> Result<u64> {
        let conn = self.connect()?;
        let max_items = max_items.max(1) as i64;
        let deleted = conn.execute(
            r#"
            DELETE FROM inbox_items
            WHERE activity_id IN (
              SELECT activity_id FROM inbox_items
              ORDER BY created_at_ms DESC
              LIMIT -1 OFFSET ?1
            )
            "#,
            params![max_items],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_inbox_seen_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM inbox_seen WHERE seen_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    pub fn prune_objects_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT object_id FROM objects
                WHERE updated_at_ms < ?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![cutoff_ms, limit], |r| r.get::<_, String>(0))?;
            let ids = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_other_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT o.object_id
                FROM objects o
                LEFT JOIN actor_meta am ON o.actor_id = am.actor_id
                LEFT JOIN following f ON o.actor_id = f.actor_id
                WHERE o.updated_at_ms < ?1
                  AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![cutoff_ms, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_followed_fedi3_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT o.object_id
                FROM objects o
                JOIN actor_meta am ON o.actor_id = am.actor_id
                JOIN following f ON o.actor_id = f.actor_id
                WHERE o.updated_at_ms < ?1
                  AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND am.is_fedi3=1
                  AND f.status=1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![cutoff_ms, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_per_actor_other(&self, max_per_actor: u32, limit: u32) -> Result<u64> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT object_id FROM (
                  SELECT o.object_id,
                         ROW_NUMBER() OVER (PARTITION BY o.actor_id ORDER BY o.updated_at_ms DESC) AS rn
                  FROM objects o
                  LEFT JOIN actor_meta am ON o.actor_id = am.actor_id
                  LEFT JOIN following f ON o.actor_id = f.actor_id
                  WHERE o.actor_id IS NOT NULL
                    AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                    AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                )
                WHERE rn > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_per_actor_followed_fedi3(
        &self,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<u64> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT object_id FROM (
                  SELECT o.object_id,
                         ROW_NUMBER() OVER (PARTITION BY o.actor_id ORDER BY o.updated_at_ms DESC) AS rn
                  FROM objects o
                  JOIN actor_meta am ON o.actor_id = am.actor_id
                  JOIN following f ON o.actor_id = f.actor_id
                  WHERE o.actor_id IS NOT NULL
                    AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                    AND am.is_fedi3=1
                    AND f.status=1
                )
                WHERE rn > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_object_bytes_per_actor_other(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<u64> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        // Pick actors that exceed the budget (best-effort).
        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(
                r#"
                SELECT o.actor_id
                FROM objects o
                LEFT JOIN actor_meta am ON o.actor_id = am.actor_id
                LEFT JOIN following f ON o.actor_id = f.actor_id
                WHERE o.actor_id IS NOT NULL AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                GROUP BY o.actor_id
                HAVING SUM(o.size_bytes) > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        if actor_ids.is_empty() {
            return Ok(0);
        }

        let tx = conn.transaction()?;
        let mut deleted: u64 = 0;
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size_bytes),0) FROM objects WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT object_id, size_bytes
                FROM objects
                WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))
                ORDER BY last_access_ms ASC, updated_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (obj_id, sz) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute(
                    "DELETE FROM object_attachments WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_meta WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_tags WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![obj_id])?;
                deleted += 1;
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn prune_object_bytes_per_actor_followed_fedi3(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<u64> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(
                r#"
                SELECT o.actor_id
                FROM objects o
                JOIN actor_meta am ON o.actor_id = am.actor_id
                JOIN following f ON o.actor_id = f.actor_id
                WHERE o.actor_id IS NOT NULL AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND am.is_fedi3=1 AND f.status=1
                GROUP BY o.actor_id
                HAVING SUM(o.size_bytes) > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        if actor_ids.is_empty() {
            return Ok(0);
        }

        let tx = conn.transaction()?;
        let mut deleted: u64 = 0;
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size_bytes),0) FROM objects WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT object_id, size_bytes
                FROM objects
                WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))
                ORDER BY last_access_ms ASC, updated_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (obj_id, sz) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute(
                    "DELETE FROM object_attachments WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_meta WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_tags WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![obj_id])?;
                deleted += 1;
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn prune_media_bytes_per_actor_other(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<Vec<String>> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(
                r#"
                SELECT m.actor_id
                FROM media_items m
                LEFT JOIN actor_meta am ON m.actor_id = am.actor_id
                LEFT JOIN following f ON m.actor_id = f.actor_id
                WHERE m.actor_id IS NOT NULL AND m.local_name IS NOT NULL
                  AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                GROUP BY m.actor_id
                HAVING SUM(m.size) > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if actor_ids.is_empty() {
            return Ok(Vec::new());
        }

        let tx = conn.transaction()?;
        let mut local_names: Vec<String> = Vec::new();
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size),0) FROM media_items WHERE actor_id=?1 AND local_name IS NOT NULL",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT id, size, local_name
                FROM media_items
                WHERE actor_id=?1 AND local_name IS NOT NULL
                ORDER BY last_access_ms ASC, created_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (id, sz, local) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
                local_names.push(local);
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(local_names)
    }

    pub fn prune_media_bytes_per_actor_followed_fedi3(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<Vec<String>> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(
                r#"
                SELECT m.actor_id
                FROM media_items m
                JOIN actor_meta am ON m.actor_id = am.actor_id
                JOIN following f ON m.actor_id = f.actor_id
                WHERE m.actor_id IS NOT NULL AND m.local_name IS NOT NULL
                  AND am.is_fedi3=1 AND f.status=1
                GROUP BY m.actor_id
                HAVING SUM(m.size) > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if actor_ids.is_empty() {
            return Ok(Vec::new());
        }

        let tx = conn.transaction()?;
        let mut local_names: Vec<String> = Vec::new();
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size),0) FROM media_items WHERE actor_id=?1 AND local_name IS NOT NULL",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT id, size, local_name
                FROM media_items
                WHERE actor_id=?1 AND local_name IS NOT NULL
                ORDER BY last_access_ms ASC, created_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (id, sz, local) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
                local_names.push(local);
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(local_names)
    }

    pub fn get_chat_identity_key(&self) -> Result<Option<(String, String)>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT public_b64, secret_b64 FROM chat_identity_keys ORDER BY created_at_ms DESC LIMIT 1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_chat_identity_key(&self, public_b64: &str, secret_b64: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_identity_keys (key_id, public_b64, secret_b64, created_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params!["identity", public_b64, secret_b64, now_ms()],
        )?;
        Ok(())
    }

    /// Stores a newly generated key unless there already is one.
    pub fn init_chat_identity_key(&self, public_b64: &str, secret_b64: &str) -> Result<()> {
        self.connect()?.execute(
            "INSERT OR IGNORE INTO chat_identity_keys (key_id, public_b64, secret_b64, created_at_ms) VALUES ('identity', ?1, ?2, ?3)",
            params![public_b64, secret_b64, now_ms()],
        )?;
        Ok(())
    }

    pub fn insert_chat_prekey(
        &self,
        key_id: &str,
        public_b64: &str,
        secret_b64: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_prekeys (key_id, public_b64, secret_b64, created_at_ms, used_at_ms) VALUES (?1, ?2, ?3, ?4, NULL)",
            params![key_id, public_b64, secret_b64, now_ms()],
        )?;
        Ok(())
    }

    pub fn count_unused_chat_prekeys(&self) -> Result<u32> {
        let conn = self.connect()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM chat_prekeys WHERE used_at_ms IS NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as u32)
    }

    pub fn list_chat_prekeys(&self, limit: u32) -> Result<Vec<(String, String, String)>> {
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let mut stmt = conn.prepare(
            "SELECT key_id, public_b64, secret_b64 FROM chat_prekeys WHERE used_at_ms IS NULL ORDER BY created_at_ms ASC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn get_chat_prekey_secret(&self, key_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT secret_b64 FROM chat_prekeys WHERE key_id=?1",
            params![key_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn mark_chat_prekey_used(&self, key_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_prekeys SET used_at_ms=?2 WHERE key_id=?1 AND used_at_ms IS NULL",
            params![key_id, now_ms()],
        )?;
        Ok(())
    }

    pub fn create_chat_thread(
        &self,
        thread_id: &str,
        kind: &str,
        title: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        conn.execute(
            "INSERT OR IGNORE INTO chat_threads (thread_id, kind, title, created_at_ms, updated_at_ms) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![thread_id, kind, title, now],
        )?;
        if let Some(t) = title {
            conn.execute(
                "UPDATE chat_threads SET title=?2, updated_at_ms=?3 WHERE thread_id=?1",
                params![thread_id, t, now],
            )?;
        } else {
            conn.execute(
                "UPDATE chat_threads SET updated_at_ms=?2 WHERE thread_id=?1",
                params![thread_id, now],
            )?;
        }
        Ok(())
    }

    pub fn touch_chat_thread(&self, thread_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_threads SET updated_at_ms=?2 WHERE thread_id=?1",
            params![thread_id, now_ms()],
        )?;
        Ok(())
    }

    pub fn upsert_chat_member(&self, thread_id: &str, actor_id: &str, role: &str) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        conn.execute(
            r#"
            INSERT INTO chat_members (thread_id, actor_id, role, added_at_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(thread_id, actor_id)
            DO UPDATE SET role=excluded.role
            "#,
            params![thread_id, actor_id, role, now],
        )?;
        Ok(())
    }

    pub fn remove_chat_member(&self, thread_id: &str, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_members WHERE thread_id=?1 AND actor_id=?2",
            params![thread_id, actor_id],
        )?;
        Ok(())
    }

    pub fn set_chat_members(&self, thread_id: &str, members: &[String]) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM chat_members WHERE thread_id=?1",
            params![thread_id],
        )?;
        let now = now_ms();
        for actor in members {
            if actor.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO chat_members (thread_id, actor_id, role, added_at_ms) VALUES (?1, ?2, ?3, ?4)",
                params![thread_id, actor, "member", now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_chat_members(&self, thread_id: &str) -> Result<Vec<(String, String)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, role FROM chat_members WHERE thread_id=?1 ORDER BY added_at_ms ASC",
        )?;
        let rows = stmt.query_map(params![thread_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn update_chat_thread_title(&self, thread_id: &str, title: Option<&str>) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_threads SET title=?2, updated_at_ms=?3 WHERE thread_id=?1",
            params![thread_id, title, now_ms()],
        )?;
        Ok(())
    }

    pub fn list_chat_threads(
        &self,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ChatThread>> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM chat_threads", [], |r| r.get(0))?;
        let total = total as u64;
        let limit = limit.min(200).max(1);
        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) = cursor {
            (
                r#"
                SELECT t.thread_id, t.kind, t.title, t.created_at_ms, t.updated_at_ms,
                       m.created_at_ms, m.body_json
                FROM chat_threads t
                LEFT JOIN chat_messages m ON m.message_id = (
                    SELECT message_id FROM chat_messages WHERE thread_id=t.thread_id ORDER BY created_at_ms DESC LIMIT 1
                )
                WHERE t.updated_at_ms < ?1
                ORDER BY t.updated_at_ms DESC
                LIMIT ?2
                "#
                .to_string(),
                vec![c.into(), (limit as i64).into()],
            )
        } else {
            (
                r#"
                SELECT t.thread_id, t.kind, t.title, t.created_at_ms, t.updated_at_ms,
                       m.created_at_ms, m.body_json
                FROM chat_threads t
                LEFT JOIN chat_messages m ON m.message_id = (
                    SELECT message_id FROM chat_messages WHERE thread_id=t.thread_id ORDER BY created_at_ms DESC LIMIT 1
                )
                ORDER BY t.updated_at_ms DESC
                LIMIT ?1
                "#
                .to_string(),
                vec![(limit as i64).into()],
            )
        };
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last_updated: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let thread_id: String = row.get(0)?;
            let kind: String = row.get(1)?;
            let title: Option<String> = row.get(2)?;
            let created_at_ms: i64 = row.get(3)?;
            let updated_at_ms: i64 = row.get(4)?;
            let last_message_ms: Option<i64> = row.get(5)?;
            let last_body: Option<String> = row.get(6)?;
            last_updated = Some(updated_at_ms);
            let preview = last_body
                .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
                .and_then(|v| {
                    v.get("text")
                        .and_then(|t| t.as_str())
                        .map(|s| s.to_string())
                });
            items.push(ChatThread {
                thread_id,
                kind,
                title,
                created_at_ms,
                updated_at_ms,
                last_message_ms,
                last_message_preview: preview,
            });
        }
        Ok(CollectionPage {
            total,
            items,
            next: last_updated.map(|v| v.to_string()),
        })
    }

    /// Commit a locally accepted message and all delivery intents together.
    /// Retrying the same request never changes its content or creates another message.
    pub fn accept_outgoing_chat(&self, msg: &ChatMessage, recipients: &[String]) -> Result<bool> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old: Option<(String, String, String)> = tx
            .query_row(
                "SELECT thread_id,sender_actor,body_json FROM chat_messages WHERE message_id=?1",
                [&msg.message_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((thread, sender, body)) = old {
            anyhow::ensure!(
                thread == msg.thread_id && sender == msg.sender_actor && body == msg.body_json,
                "chat request id already used for different content"
            );
            return Ok(false);
        }
        tx.execute("INSERT INTO chat_messages(message_id,thread_id,sender_actor,sender_device,created_at_ms,edited_at_ms,deleted,body_json) VALUES(?1,?2,?3,?4,?5,NULL,0,?6)",params![msg.message_id,msg.thread_id,msg.sender_actor,msg.sender_device,msg.created_at_ms,msg.body_json])?;
        tx.execute(
            "UPDATE chat_threads SET updated_at_ms=?2 WHERE thread_id=?1",
            params![msg.thread_id, msg.created_at_ms],
        )?;
        for actor in recipients {
            tx.execute("INSERT INTO chat_pending_deliveries(thread_id,actor_id,message_id,payload_json,attempts,next_at_ms,created_at_ms) VALUES(?1,?2,?3,?4,0,?5,?5)",params![msg.thread_id,actor,msg.message_id,msg.body_json.as_bytes(),msg.created_at_ms])?;
            if actor != &msg.sender_actor {
                tx.execute("INSERT INTO chat_message_status(message_id,actor_id,status,updated_at_ms) VALUES(?1,?2,'queued',?3) ON CONFLICT(message_id,actor_id) DO NOTHING",params![msg.message_id,actor,msg.created_at_ms])?;
            }
        }
        tx.commit()?;
        self.chat_notify.notify_one();
        Ok(true)
    }

    pub fn insert_chat_message(&self, msg: &ChatMessage) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT OR IGNORE INTO chat_messages
              (message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
            params![
                msg.message_id,
                msg.thread_id,
                msg.sender_actor,
                msg.sender_device,
                msg.created_at_ms,
                msg.edited_at_ms,
                if msg.deleted { 1 } else { 0 },
                msg.body_json
            ],
        )?;
        Ok(())
    }

    pub fn list_chat_messages(
        &self,
        thread_id: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ChatMessage>> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM chat_messages WHERE thread_id=?1",
            params![thread_id],
            |r| r.get(0),
        )?;
        let total = total as u64;
        let limit = limit.min(200).max(1);
        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) = cursor {
            (
                "SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json FROM chat_messages WHERE thread_id=?1 AND created_at_ms < ?2 ORDER BY created_at_ms DESC LIMIT ?3".to_string(),
                vec![thread_id.to_string().into(), c.into(), (limit as i64).into()],
            )
        } else {
            (
                "SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json FROM chat_messages WHERE thread_id=?1 ORDER BY created_at_ms DESC LIMIT ?2".to_string(),
                vec![thread_id.to_string().into(), (limit as i64).into()],
            )
        };
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last_created: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let message_id: String = row.get(0)?;
            let thread_id: String = row.get(1)?;
            let sender_actor: String = row.get(2)?;
            let sender_device: String = row.get(3)?;
            let created_at_ms: i64 = row.get(4)?;
            let edited_at_ms: Option<i64> = row.get(5)?;
            let deleted: i64 = row.get(6)?;
            let body_json: String = row.get(7)?;
            last_created = Some(created_at_ms);
            items.push(ChatMessage {
                message_id,
                thread_id,
                sender_actor,
                sender_device,
                created_at_ms,
                edited_at_ms,
                deleted: deleted != 0,
                body_json,
            });
        }
        Ok(CollectionPage {
            total,
            items,
            next: last_created.map(|v| v.to_string()),
        })
    }

    /// Stores an edited message. An edit carries only the new text: the files of the
    /// message and the message it answers stay as they were.
    pub fn update_chat_message_edit(&self, message_id: &str, body_json: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old: Option<String> = tx
            .query_row(
                "SELECT body_json FROM chat_messages WHERE message_id=?1",
                params![message_id],
                |r| r.get(0),
            )
            .optional()?;
        let mut body: serde_json::Value = serde_json::from_str(body_json)?;
        let old = old.and_then(|old| serde_json::from_str::<serde_json::Value>(&old).ok());
        if let (Some(body), Some(old)) = (body.as_object_mut(), old) {
            for key in ["attachments", "reply_to"] {
                let missing = body.get(key).is_none_or(serde_json::Value::is_null);
                if let Some(kept) = old.get(key).filter(|_| missing) {
                    body.insert(key.to_string(), kept.clone());
                }
            }
        }
        tx.execute(
            "UPDATE chat_messages SET body_json=?2, edited_at_ms=?3 WHERE message_id=?1",
            params![message_id, body.to_string(), now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn mark_chat_message_deleted(&self, message_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_messages SET deleted=1 WHERE message_id=?1",
            params![message_id],
        )?;
        Ok(())
    }

    pub fn upsert_chat_message_status(
        &self,
        message_id: &str,
        actor_id: &str,
        status: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO chat_message_status (message_id, actor_id, status, updated_at_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(message_id, actor_id)
            DO UPDATE SET status=excluded.status, updated_at_ms=excluded.updated_at_ms
            WHERE (CASE excluded.status
                WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
                >= (CASE chat_message_status.status
                WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
            "#,
            params![message_id, actor_id, status, now_ms()],
        )?;
        Ok(())
    }

    /// Receipts are cumulative: `actor_id` having seen `message_id` means it
    /// has seen every earlier message of the thread that it did not write.
    /// Raises those to `seen` too, so every linked device and every later
    /// screen open shows the read state without one receipt per message.
    pub fn mark_chat_seen_through(
        &self,
        thread_id: &str,
        message_id: &str,
        actor_id: &str,
    ) -> Result<usize> {
        let conn = self.connect()?;
        let changed = conn.execute(
            r#"
            INSERT INTO chat_message_status (message_id, actor_id, status, updated_at_ms)
            SELECT m.message_id, ?3, 'seen', ?4
              FROM chat_messages m
              JOIN chat_messages target ON target.message_id = ?2
             WHERE m.thread_id = ?1
               AND target.thread_id = ?1
               AND m.created_at_ms <= target.created_at_ms
               AND m.sender_actor <> ?3
               AND m.deleted = 0
            ON CONFLICT(message_id, actor_id)
            DO UPDATE SET status='seen', updated_at_ms=excluded.updated_at_ms
            WHERE chat_message_status.status NOT IN ('seen', 'read')
            "#,
            params![thread_id, message_id, actor_id, now_ms()],
        )?;
        Ok(changed)
    }

    pub fn list_chat_message_statuses(
        &self,
        message_ids: &[String],
    ) -> Result<Vec<(String, String, String, i64)>> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.connect()?;
        let placeholders = message_ids
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT message_id, actor_id, status, updated_at_ms FROM chat_message_status WHERE message_id IN ({})",
            placeholders
        );
        let params_vec = message_ids
            .iter()
            .cloned()
            .map(|v| rusqlite::types::Value::from(v))
            .collect::<Vec<_>>();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params_vec), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Stores what one device of an account says about itself.
    pub fn upsert_actor_presence(&self, actor_id: &str, device: &str, status: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let now = now_ms();
        // Devices that stopped reporting are gone.
        tx.execute(
            "DELETE FROM actor_device_presence WHERE actor_id=?1 AND updated_at_ms<?2",
            params![actor_id, now - PRESENCE_TTL_MS],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO actor_device_presence (actor_id, device, status, updated_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params![actor_id, device, status, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The relay of the account says that no device is connected and that the app is
    /// open in the background: whatever the devices said before is over.
    pub fn set_actor_background(&self, actor_id: &str, status: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM actor_device_presence WHERE actor_id=?1",
            params![actor_id],
        )?;
        tx.execute(
            "INSERT INTO actor_device_presence (actor_id, device, status, updated_at_ms) VALUES (?1, '', ?2, ?3)",
            params![actor_id, status, now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// One status per account: busy on any device wins, then online, away, offline.
    pub fn list_actor_presence(&self) -> Result<Vec<(String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, status, updated_at_ms FROM actor_device_presence ORDER BY updated_at_ms DESC LIMIT 2000",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let rank = |status: &str| match status {
            "busy" => 3,
            "online" => 2,
            "afk" => 1,
            _ => 0,
        };
        let fresh_after = now_ms() - PRESENCE_TTL_MS;
        let mut accounts: Vec<(String, String, i64)> = Vec::new();
        let mut index = std::collections::HashMap::new();
        for row in rows {
            let (actor, status, updated) = row?;
            match index.get(&actor) {
                None => {
                    index.insert(actor.clone(), accounts.len());
                    accounts.push((actor, status, updated));
                }
                // The newest row comes first; an expired device never outranks it.
                Some(&at) if updated >= fresh_after && rank(&status) > rank(&accounts[at].1) => {
                    accounts[at] = (actor, status, updated);
                }
                Some(_) => {}
            }
        }
        Ok(accounts)
    }

    pub fn upsert_relay_entry(
        &self,
        base_url: &str,
        ws_url: Option<&str>,
        source: &str,
    ) -> Result<()> {
        let base = base_url.trim().trim_end_matches('/').to_string();
        if base.is_empty() {
            return Ok(());
        }
        let ws = ws_url.map(|s| s.trim().trim_end_matches('/').to_string());
        let src = source.trim();
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO relay_registry (relay_base_url, relay_ws_url, last_seen_ms, source)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(relay_base_url) DO UPDATE SET
              relay_ws_url=excluded.relay_ws_url,
              last_seen_ms=excluded.last_seen_ms,
              source=excluded.source
            "#,
            params![base, ws, now_ms(), src],
        )?;
        Ok(())
    }

    pub fn list_relay_entries(&self, limit: u32) -> Result<Vec<RelayEntry>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(1000) as i64;
        let mut stmt = conn.prepare(
            "SELECT relay_base_url, relay_ws_url, last_seen_ms, source FROM relay_registry ORDER BY last_seen_ms DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(RelayEntry {
                relay_base_url: r.get::<_, String>(0)?,
                relay_ws_url: r.get::<_, Option<String>>(1)?,
                last_seen_ms: r.get::<_, i64>(2)?,
                source: r.get::<_, String>(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Drops `self` entries left behind when the configured relay changes.
    pub fn remove_stale_self_relays(&self, current_base: &str) -> Result<()> {
        let base = current_base.trim().trim_end_matches('/');
        if base.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM relay_registry WHERE source='self' AND relay_base_url<>?1",
            params![base],
        )?;
        Ok(())
    }

    pub fn remove_relay_entry(&self, base_url: &str) -> Result<()> {
        let base = base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM relay_registry WHERE relay_base_url=?1",
            params![base],
        )?;
        Ok(())
    }

    pub fn list_actor_meta_fedi3(&self, limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(1000) as i64;
        let mut stmt = conn.prepare(
            "SELECT actor_id FROM actor_meta WHERE is_fedi3=1 ORDER BY last_seen_ms DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_chat_message_body(&self, message_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare("SELECT body_json FROM chat_messages WHERE message_id=?1")?;
        let mut rows = stmt.query(rusqlite::params![message_id])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(row.get(0)?));
        }
        Ok(None)
    }

    pub fn get_chat_message_thread_id(&self, message_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare("SELECT thread_id FROM chat_messages WHERE message_id=?1")?;
        let mut rows = stmt.query(params![message_id])?;
        if let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            Ok(Some(id))
        } else {
            Ok(None)
        }
    }

    pub fn get_chat_message_meta(&self, message_id: &str) -> Result<Option<(String, bool)>> {
        let conn = self.connect()?;
        let mut stmt =
            conn.prepare("SELECT sender_actor, deleted FROM chat_messages WHERE message_id=?1")?;
        let mut rows = stmt.query(params![message_id])?;
        if let Some(row) = rows.next()? {
            let sender: String = row.get(0)?;
            let deleted: bool = row.get::<_, i64>(1)? != 0;
            Ok(Some((sender, deleted)))
        } else {
            Ok(None)
        }
    }

    pub fn chat_message_seen_by_others(&self, message_id: &str, self_actor: &str) -> Result<bool> {
        let conn = self.connect()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM chat_message_status WHERE message_id=?1 AND status='seen' AND actor_id != ?2",
            params![message_id, self_actor],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn get_chat_member_role(&self, thread_id: &str, actor_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT role FROM chat_members WHERE thread_id=?1 AND actor_id=?2",
            params![thread_id, actor_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Persist a chat envelope whose delivery failed so it can be retried once
    /// the recipient is reachable again (offline peers are common on phones).
    pub fn enqueue_chat_delivery(
        &self,
        thread_id: &str,
        actor_id: &str,
        message_id: &str,
        payload_json: &[u8],
        now_ms: i64,
        next_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO chat_pending_deliveries
              (thread_id, actor_id, message_id, payload_json, attempts, next_at_ms, created_at_ms)
            VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)
            ON CONFLICT(actor_id, message_id) DO UPDATE SET
              payload_json=excluded.payload_json,
              next_at_ms=MIN(next_at_ms, excluded.next_at_ms)
            "#,
            params![
                thread_id,
                actor_id,
                message_id,
                payload_json,
                next_at_ms,
                now_ms
            ],
        )?;
        self.chat_notify.notify_one();
        Ok(())
    }

    /// Recipients with something queued, each with the time of its next attempt; the
    /// most urgent first.
    pub fn pending_chat_actors(&self) -> Result<Vec<(String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, MIN(next_at_ms) FROM chat_pending_deliveries
             GROUP BY actor_id ORDER BY MIN(next_at_ms)",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// What is queued for `actor_id`, in the order it was said.
    pub fn pending_chat_deliveries(
        &self,
        actor_id: &str,
        limit: u32,
    ) -> Result<Vec<ChatPendingDelivery>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, thread_id, actor_id, message_id, payload_json, attempts, created_at_ms
            FROM chat_pending_deliveries
            WHERE actor_id = ?1
            ORDER BY id
            LIMIT ?2
            "#,
        )?;
        let rows = stmt.query_map(params![actor_id, limit.max(1)], |r| {
            Ok(ChatPendingDelivery {
                id: r.get(0)?,
                thread_id: r.get(1)?,
                actor_id: r.get(2)?,
                message_id: r.get(3)?,
                payload_json: r.get(4)?,
                attempts: r.get(5)?,
                created_at_ms: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn finish_chat_delivery(&self, id: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_pending_deliveries WHERE id=?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn reschedule_chat_delivery(&self, id: i64, attempts: u32, next_at_ms: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_pending_deliveries SET attempts=?2, next_at_ms=?3 WHERE id=?1",
            params![id, attempts, next_at_ms],
        )?;
        Ok(())
    }

    pub fn count_chat_deliveries(&self) -> Result<u64> {
        let conn = self.connect()?;
        conn.query_row("SELECT COUNT(*) FROM chat_pending_deliveries", [], |r| {
            r.get::<_, i64>(0).map(|v| v as u64)
        })
        .map_err(Into::into)
    }

    pub fn get_chat_thread_title(&self, thread_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT title FROM chat_threads WHERE thread_id=?1",
            params![thread_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()
        .map(|row| row.flatten())
        .map_err(Into::into)
    }

    pub fn get_chat_thread_kind(&self, thread_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT kind FROM chat_threads WHERE thread_id=?1",
            params![thread_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Rewrite local chat actor references after an identity/relay move.
    /// Existing threads keep working instead of losing membership because the
    /// current actor URL no longer matches the rows created under the old one.
    pub fn migrate_chat_actor_identity(&self, old_actor: &str, new_actor: &str) -> Result<()> {
        if old_actor == new_actor {
            return Ok(());
        }
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE OR IGNORE chat_members SET actor_id=?2 WHERE actor_id=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "DELETE FROM chat_members WHERE actor_id=?1",
            params![old_actor],
        )?;
        tx.execute(
            "UPDATE chat_messages SET sender_actor=?2 WHERE sender_actor=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE OR IGNORE chat_message_status SET actor_id=?2 WHERE actor_id=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE OR IGNORE chat_message_reactions SET actor_id=?2 WHERE actor_id=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE chat_pins SET pinned_by=?2 WHERE pinned_by=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE chat_call_signals SET from_actor=?2 WHERE from_actor=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE chat_call_signals SET to_actor=?2 WHERE to_actor=?1",
            params![old_actor, new_actor],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_chat_pin(&self, thread_id: &str, message_id: &str, pinned_by: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_pins (thread_id, message_id, pinned_by, pinned_at_ms) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![thread_id, message_id, pinned_by, now_ms()],
        )?;
        Ok(())
    }

    pub fn clear_chat_pin(&self, thread_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_pins WHERE thread_id=?1",
            rusqlite::params![thread_id],
        )?;
        Ok(())
    }

    pub fn insert_chat_call_signal(
        &self,
        thread_id: &str,
        from_actor: &str,
        to_actor: Option<&str>,
        call_id: &str,
        action: &str,
        data_json: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO chat_call_signals (thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
             WHERE NOT EXISTS (SELECT 1 FROM chat_call_signals WHERE thread_id=?1 AND from_actor=?2
               AND to_actor IS ?3 AND call_id=?4 AND action=?5 AND data_json=?6)",
            rusqlite::params![thread_id, from_actor, to_actor, call_id, action, data_json, now_ms()],
        )?;
        Ok(())
    }

    pub fn list_global_chat_call_signals(
        &self,
        self_actor: &str,
        after_id: i64,
        after_ms: i64,
        limit: u32,
    ) -> Result<Vec<serde_json::Value>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT s.id, s.thread_id, s.from_actor, s.to_actor, s.call_id,
                    s.action, s.data_json, s.created_at_ms, t.title
             FROM chat_call_signals s JOIN chat_threads t ON t.thread_id=s.thread_id
             WHERE s.id>?1 AND s.created_at_ms>=?2
               AND (s.to_actor IS NULL OR s.to_actor=?3)
               AND EXISTS(SELECT 1 FROM chat_members m WHERE m.thread_id=s.thread_id AND m.actor_id=?3)
             ORDER BY s.id ASC LIMIT ?4")?;
        let rows = stmt.query_map(rusqlite::params![after_id, after_ms, self_actor, limit.clamp(1,200)], |r| {
            let data: String = r.get(6)?;
            Ok(serde_json::json!({"id": r.get::<_, i64>(0)?, "thread_id": r.get::<_, String>(1)?,
                "from_actor": r.get::<_, String>(2)?, "to_actor": r.get::<_, Option<String>>(3)?,
                "call_id": r.get::<_, String>(4)?, "action": r.get::<_, String>(5)?,
                "data": serde_json::from_str::<serde_json::Value>(&data).unwrap_or_default(),
                "created_at_ms": r.get::<_, i64>(7)?, "thread_title": r.get::<_, Option<String>>(8)?}))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn list_chat_call_signals(
        &self,
        thread_id: &str,
        self_actor: &str,
        after_ms: i64,
        limit: u32,
    ) -> Result<Vec<(i64, String, Option<String>, String, String, String, i64)>> {
        self.list_chat_call_signals_after(thread_id, self_actor, 0, after_ms, limit)
    }

    pub fn list_chat_call_signals_after(
        &self,
        thread_id: &str,
        self_actor: &str,
        after_id: i64,
        after_ms: i64,
        limit: u32,
    ) -> Result<Vec<(i64, String, Option<String>, String, String, String, i64)>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 200);
        let mut stmt = conn.prepare(
            "SELECT id, from_actor, to_actor, call_id, action, data_json, created_at_ms
             FROM chat_call_signals
             WHERE thread_id=?1 AND ((?5 > 0 AND id > ?5) OR (?5 = 0 AND created_at_ms > ?2))
               AND (to_actor IS NULL OR to_actor=?3)
             ORDER BY id ASC
             LIMIT ?4",
        )?;
        let rows = stmt.query_map(
            rusqlite::params![
                thread_id,
                after_ms,
                self_actor,
                limit as i64,
                after_id.max(0)
            ],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            },
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn search_all_chat_messages(
        &self,
        self_actor: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<(ChatMessage, String, Option<String>)>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 100);
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let mut stmt = conn.prepare(
            r#"SELECT m.message_id, m.thread_id, m.sender_actor, m.sender_device,
                      m.created_at_ms, m.edited_at_ms, m.deleted, m.body_json,
                      t.kind, t.title
               FROM chat_messages m
               JOIN chat_threads t ON t.thread_id = m.thread_id
               JOIN chat_members cm ON cm.thread_id = m.thread_id AND cm.actor_id = ?1
               WHERE m.deleted = 0 AND json_extract(m.body_json, '$.text') LIKE ?2 ESCAPE '\'
               ORDER BY m.created_at_ms DESC
               LIMIT ?3"#,
        )?;
        let rows = stmt.query_map(
            rusqlite::params![self_actor, pattern, limit as i64],
            |row| {
                Ok((
                    ChatMessage {
                        message_id: row.get(0)?,
                        thread_id: row.get(1)?,
                        sender_actor: row.get(2)?,
                        sender_device: row.get(3)?,
                        created_at_ms: row.get(4)?,
                        edited_at_ms: row.get(5)?,
                        deleted: row.get::<_, i64>(6)? != 0,
                        body_json: row.get(7)?,
                    },
                    row.get::<_, String>(8)?,
                    row.get::<_, Option<String>>(9)?,
                ))
            },
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_chat_pin(&self, thread_id: &str) -> Result<Option<(String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, pinned_by, pinned_at_ms FROM chat_pins WHERE thread_id=?1",
        )?;
        let mut rows = stmt.query(rusqlite::params![thread_id])?;
        if let Some(row) = rows.next()? {
            return Ok(Some((row.get(0)?, row.get(1)?, row.get(2)?)));
        }
        Ok(None)
    }

    pub fn search_chat_messages(
        &self,
        thread_id: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<ChatMessage>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 100);
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let mut stmt = conn.prepare(
            r#"SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms,
                      edited_at_ms, deleted, body_json
               FROM chat_messages
               WHERE thread_id=?1 AND deleted=0 AND json_extract(body_json, '$.text') LIKE ?2 ESCAPE '\'
               ORDER BY created_at_ms DESC
               LIMIT ?3"#,
        )?;
        let rows = stmt.query_map(rusqlite::params![thread_id, pattern, limit as i64], |row| {
            Ok(ChatMessage {
                message_id: row.get(0)?,
                thread_id: row.get(1)?,
                sender_actor: row.get(2)?,
                sender_device: row.get(3)?,
                created_at_ms: row.get(4)?,
                edited_at_ms: row.get(5)?,
                deleted: row.get::<_, i64>(6)? != 0,
                body_json: row.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_chat_thread(&self, thread_id: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM chat_message_status WHERE message_id IN (SELECT message_id FROM chat_messages WHERE thread_id=?1)",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_message_reactions WHERE message_id IN (SELECT message_id FROM chat_messages WHERE thread_id=?1)",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_messages WHERE thread_id=?1",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_members WHERE thread_id=?1",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_threads WHERE thread_id=?1",
            params![thread_id],
        )?;
        // Another device may still hold the conversation: do not take it back from there.
        tx.execute(
            "INSERT OR REPLACE INTO chat_deleted_threads(thread_id, deleted_at_ms) VALUES (?1, ?2)",
            params![thread_id, now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_chat_reaction(
        &self,
        message_id: &str,
        actor_id: &str,
        reaction: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_message_reactions (message_id, actor_id, reaction, created_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params![message_id, actor_id, reaction, now_ms()],
        )?;
        Ok(())
    }

    pub fn remove_chat_reaction(
        &self,
        message_id: &str,
        actor_id: &str,
        reaction: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_message_reactions WHERE message_id=?1 AND actor_id=?2 AND reaction=?3",
            params![message_id, actor_id, reaction],
        )?;
        Ok(())
    }

    pub fn list_chat_reactions(
        &self,
        message_ids: &[String],
        self_actor: &str,
    ) -> Result<Vec<(String, String, i64, bool)>> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.connect()?;
        let placeholders = (0..message_ids.len())
            .map(|idx| format!("?{}", idx + 1))
            .collect::<Vec<_>>()
            .join(",");
        let mut params_vec = Vec::with_capacity(message_ids.len() + 1);
        for id in message_ids {
            params_vec.push(rusqlite::types::Value::from(id.clone()));
        }
        params_vec.push(rusqlite::types::Value::from(self_actor.to_string()));
        let sql = format!(
            "SELECT message_id, reaction, COUNT(*) as cnt, SUM(CASE WHEN actor_id=?{} THEN 1 ELSE 0 END) as me
             FROM chat_message_reactions
             WHERE message_id IN ({})
             GROUP BY message_id, reaction",
            message_ids.len() + 1,
            placeholders
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params_vec), |r| {
            let me_count: i64 = r.get(3)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                me_count > 0,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    // ---- Pairing chat snapshot helpers -------------------------------------------------
    // Full-table reads and timestamp-preserving writes used by the chat snapshot export
    // and import endpoints. Existing method signatures are untouched.

    pub fn list_chat_threads_snapshot(&self) -> Result<Vec<ChatThread>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, kind, title, created_at_ms, updated_at_ms
             FROM chat_threads ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ChatThread {
                thread_id: r.get(0)?,
                kind: r.get(1)?,
                title: r.get(2)?,
                created_at_ms: r.get(3)?,
                updated_at_ms: r.get(4)?,
                last_message_ms: None,
                last_message_preview: None,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Insert a thread from a snapshot only when it is absent locally.
    pub fn insert_chat_thread_snapshot(
        &self,
        thread_id: &str,
        kind: &str,
        title: Option<&str>,
        created_at_ms: i64,
        updated_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR IGNORE INTO chat_threads
               (thread_id, kind, title, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![thread_id, kind, title, created_at_ms, updated_at_ms],
        )?;
        Ok(())
    }

    pub fn list_all_chat_members(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, actor_id, role, added_at_ms
             FROM chat_members ORDER BY thread_id ASC, added_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn upsert_chat_member_snapshot(
        &self,
        thread_id: &str,
        actor_id: &str,
        role: &str,
        added_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO chat_members (thread_id, actor_id, role, added_at_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(thread_id, actor_id)
            DO UPDATE SET role=excluded.role
            "#,
            params![thread_id, actor_id, role, added_at_ms],
        )?;
        Ok(())
    }

    /// Newest messages across all threads, used for the bounded snapshot export.
    pub fn list_chat_messages_snapshot(&self, limit: u32) -> Result<Vec<ChatMessage>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms,
                    edited_at_ms, deleted, body_json
             FROM chat_messages ORDER BY created_at_ms DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.max(1) as i64], |r| {
            let deleted: i64 = r.get(6)?;
            Ok(ChatMessage {
                message_id: r.get(0)?,
                thread_id: r.get(1)?,
                sender_actor: r.get(2)?,
                sender_device: r.get(3)?,
                created_at_ms: r.get(4)?,
                edited_at_ms: r.get(5)?,
                deleted: deleted != 0,
                body_json: r.get(7)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn list_all_chat_statuses(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, actor_id, status, updated_at_ms
             FROM chat_message_status ORDER BY updated_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn list_all_chat_reactions(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, actor_id, reaction, created_at_ms
             FROM chat_message_reactions ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn upsert_chat_reaction_snapshot(
        &self,
        message_id: &str,
        actor_id: &str,
        reaction: &str,
        created_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_message_reactions
               (message_id, actor_id, reaction, created_at_ms)
             VALUES (?1, ?2, ?3, ?4)",
            params![message_id, actor_id, reaction, created_at_ms],
        )?;
        Ok(())
    }

    pub fn list_all_chat_pins(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, message_id, pinned_by, pinned_at_ms
             FROM chat_pins ORDER BY pinned_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn upsert_chat_pin_snapshot(
        &self,
        thread_id: &str,
        message_id: &str,
        pinned_by: &str,
        pinned_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_pins
               (thread_id, message_id, pinned_by, pinned_at_ms)
             VALUES (?1, ?2, ?3, ?4)",
            params![thread_id, message_id, pinned_by, pinned_at_ms],
        )?;
        Ok(())
    }

    pub fn list_all_chat_call_signals(
        &self,
    ) -> Result<Vec<(String, String, Option<String>, String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms
             FROM chat_call_signals ORDER BY created_at_ms ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Insert a call signal from a snapshot, skipping an exact duplicate.
    pub fn insert_chat_call_signal_snapshot(
        &self,
        thread_id: &str,
        from_actor: &str,
        to_actor: Option<&str>,
        call_id: &str,
        action: &str,
        data_json: &str,
        created_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO chat_call_signals
               (thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
             WHERE NOT EXISTS (SELECT 1 FROM chat_call_signals WHERE thread_id=?1 AND from_actor=?2
               AND to_actor IS ?3 AND call_id=?4 AND action=?5 AND data_json=?6)",
            params![
                thread_id,
                from_actor,
                to_actor,
                call_id,
                action,
                data_json,
                created_at_ms
            ],
        )?;
        Ok(())
    }

    /// Import a whole chat snapshot inside one SQLite transaction.
    ///
    /// The per-row helpers open a connection (and an implicit transaction) for
    /// every insert, which made a large history import take minutes and time
    /// out the pairing HTTP call. One transaction keeps the import fast and
    /// atomic: a failed import leaves the local history untouched.
    /// Messages this device stored or changed after `after`, with everything needed to
    /// show them. Returns the position to continue from.
    pub fn chat_history_page(
        &self,
        after: i64,
        limit: u32,
        max_bytes: usize,
    ) -> Result<(crate::chat::ChatSnapshot, i64)> {
        use crate::chat::*;
        let conn = self.connect()?;
        let mut snapshot = ChatSnapshot::default();
        let mut next = after;
        let mut bytes = 0;
        {
            let mut stmt = conn.prepare(
                "SELECT l.seq, m.message_id, m.thread_id, m.sender_actor, m.sender_device,
                        m.created_at_ms, m.edited_at_ms, m.deleted, m.body_json
                 FROM chat_message_log l JOIN chat_messages m ON m.message_id=l.message_id
                 WHERE l.seq>?1 ORDER BY l.seq LIMIT ?2",
            )?;
            let mut rows = stmt.query(params![after, limit])?;
            while let Some(r) = rows.next()? {
                let message = SnapshotMessage {
                    message_id: r.get(1)?,
                    thread_id: r.get(2)?,
                    sender_actor: r.get(3)?,
                    sender_device: r.get(4)?,
                    created_at_ms: r.get(5)?,
                    edited_at_ms: r.get(6)?,
                    deleted: r.get::<_, i64>(7)? != 0,
                    body_json: r.get(8)?,
                };
                bytes += message.body_json.len() + 512;
                if bytes > max_bytes && !snapshot.messages.is_empty() {
                    break;
                }
                next = r.get(0)?;
                snapshot.messages.push(message);
            }
        }
        let threads: std::collections::BTreeSet<&str> = snapshot
            .messages
            .iter()
            .map(|m| m.thread_id.as_str())
            .collect();
        for thread in threads {
            snapshot.threads.extend(
                conn.prepare_cached(
                    "SELECT thread_id, kind, title, created_at_ms, updated_at_ms
                     FROM chat_threads WHERE thread_id=?1",
                )?
                .query_map([thread], |r| {
                    Ok(SnapshotThread {
                        thread_id: r.get(0)?,
                        kind: r.get(1)?,
                        title: r.get(2)?,
                        created_at_ms: r.get(3)?,
                        updated_at_ms: r.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
            snapshot.members.extend(
                conn.prepare_cached(
                    "SELECT thread_id, actor_id, role, added_at_ms
                     FROM chat_members WHERE thread_id=?1",
                )?
                .query_map([thread], |r| {
                    Ok(SnapshotMember {
                        thread_id: r.get(0)?,
                        actor_id: r.get(1)?,
                        role: r.get(2)?,
                        added_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
            snapshot.pins.extend(
                conn.prepare_cached(
                    "SELECT thread_id, message_id, pinned_by, pinned_at_ms
                     FROM chat_pins WHERE thread_id=?1",
                )?
                .query_map([thread], |r| {
                    Ok(SnapshotPin {
                        thread_id: r.get(0)?,
                        message_id: r.get(1)?,
                        pinned_by: r.get(2)?,
                        pinned_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
        }
        for message in &snapshot.messages {
            snapshot.statuses.extend(
                conn.prepare_cached(
                    "SELECT message_id, actor_id, status, updated_at_ms
                     FROM chat_message_status WHERE message_id=?1",
                )?
                .query_map([&message.message_id], |r| {
                    Ok(SnapshotStatus {
                        message_id: r.get(0)?,
                        actor_id: r.get(1)?,
                        status: r.get(2)?,
                        updated_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
            snapshot.reactions.extend(
                conn.prepare_cached(
                    "SELECT message_id, actor_id, reaction, created_at_ms
                     FROM chat_message_reactions WHERE message_id=?1",
                )?
                .query_map([&message.message_id], |r| {
                    Ok(SnapshotReaction {
                        message_id: r.get(0)?,
                        actor_id: r.get(1)?,
                        reaction: r.get(2)?,
                        created_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
        }
        Ok((snapshot, next))
    }

    /// Fills the gaps of this device from a linked one. What both already have keeps its
    /// local members, pins and reactions: those changes replicate on their own, and the
    /// other device may be behind. Returns the threads that changed.
    pub fn import_chat_history(
        &self,
        mut snapshot: crate::chat::ChatSnapshot,
    ) -> Result<Vec<String>> {
        use std::collections::{BTreeSet, HashSet};
        let mut changed = BTreeSet::new();
        let mut added = HashSet::new();
        let mut known_threads = HashSet::new();
        {
            let conn = self.connect()?;
            for thread in &snapshot.threads {
                if conn
                    .prepare_cached("SELECT 1 FROM chat_threads WHERE thread_id=?1")?
                    .exists([&thread.thread_id])?
                {
                    known_threads.insert(thread.thread_id.clone());
                }
            }
            let mut kept = Vec::with_capacity(snapshot.messages.len());
            for message in snapshot.messages {
                let deleted_at: Option<i64> = conn
                    .prepare_cached(
                        "SELECT deleted_at_ms FROM chat_deleted_threads WHERE thread_id=?1",
                    )?
                    .query_row([&message.thread_id], |r| r.get(0))
                    .optional()?;
                if deleted_at.is_some_and(|at| message.created_at_ms <= at) {
                    continue;
                }
                let local: Option<(Option<i64>, bool)> = conn
                    .prepare_cached(
                        "SELECT edited_at_ms, deleted<>0 FROM chat_messages WHERE message_id=?1",
                    )?
                    .query_row([&message.message_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                let news = match local {
                    None => {
                        added.insert(message.message_id.clone());
                        true
                    }
                    Some((edited, deleted)) => {
                        !deleted
                            && (message.deleted
                                || message.edited_at_ms.unwrap_or(0) > edited.unwrap_or(0))
                    }
                };
                if news {
                    changed.insert(message.thread_id.clone());
                    kept.push(message);
                }
            }
            snapshot.messages = kept;
        }
        let new_thread = |thread: &str| changed.contains(thread) && !known_threads.contains(thread);
        snapshot.threads.retain(|t| new_thread(&t.thread_id));
        snapshot.members.retain(|m| new_thread(&m.thread_id));
        snapshot.pins.retain(|p| new_thread(&p.thread_id));
        snapshot.reactions.retain(|r| added.contains(&r.message_id));
        snapshot.statuses.retain(|s| added.contains(&s.message_id));
        self.import_chat_snapshot(&snapshot)?;
        Ok(changed.into_iter().collect())
    }

    pub fn defer_chat_envelope(
        &self,
        envelope: &crate::chat::ChatEnvelope,
        now: i64,
    ) -> Result<()> {
        self.connect()?.execute(
            "INSERT INTO chat_deferred_envelopes(envelope_json, attempts, next_at_ms, created_at_ms)
             VALUES (?1, 0, ?2, ?3)",
            params![
                serde_json::to_string(envelope)?,
                now + DEFERRED_ENVELOPE_BASE_MS,
                now
            ],
        )?;
        Ok(())
    }

    /// Deferred envelopes to try again, oldest first. Gives up on them after a week.
    pub fn due_chat_envelopes(
        &self,
        now: i64,
        limit: u32,
    ) -> Result<Vec<(i64, crate::chat::ChatEnvelope)>> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_deferred_envelopes WHERE created_at_ms<?1",
            [now - DEFERRED_ENVELOPE_LIFETIME_MS],
        )?;
        let mut stmt = conn.prepare(
            "SELECT id, envelope_json FROM chat_deferred_envelopes
             WHERE next_at_ms<=?1 ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![now, limit], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(id, raw)| Ok((id, serde_json::from_str(&raw)?)))
            .collect()
    }

    pub fn postpone_chat_envelope(&self, id: i64, now: i64) -> Result<()> {
        self.connect()?.execute(
            "UPDATE chat_deferred_envelopes SET attempts=attempts+1,
               next_at_ms=?2 + MIN(?3 << MIN(attempts+1, 10), 3600000) WHERE id=?1",
            params![id, now, DEFERRED_ENVELOPE_BASE_MS],
        )?;
        Ok(())
    }

    pub fn remove_deferred_chat_envelope(&self, id: i64) -> Result<()> {
        self.connect()?
            .execute("DELETE FROM chat_deferred_envelopes WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn import_chat_snapshot(&self, snapshot: &crate::chat::ChatSnapshot) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        for thread in &snapshot.threads {
            let thread_id = thread.thread_id.trim();
            if thread_id.is_empty() {
                continue;
            }
            let kind = if thread.kind.trim().is_empty() {
                "group"
            } else {
                thread.kind.trim()
            };
            tx.execute(
                "INSERT OR IGNORE INTO chat_threads
                   (thread_id, kind, title, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    thread_id,
                    kind,
                    thread.title.as_deref(),
                    thread.created_at_ms,
                    thread.updated_at_ms
                ],
            )?;
        }
        for member in &snapshot.members {
            let thread_id = member.thread_id.trim();
            let actor_id = member.actor_id.trim();
            if thread_id.is_empty() || actor_id.is_empty() {
                continue;
            }
            let role = if member.role.trim().is_empty() {
                "member"
            } else {
                member.role.trim()
            };
            tx.execute(
                "INSERT INTO chat_members (thread_id, actor_id, role, added_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(thread_id, actor_id)
                 DO UPDATE SET role=excluded.role",
                params![thread_id, actor_id, role, member.added_at_ms],
            )?;
        }
        for message in &snapshot.messages {
            if message.message_id.trim().is_empty() || message.thread_id.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO chat_messages
                   (message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(message_id) DO UPDATE SET
                   body_json=excluded.body_json, edited_at_ms=excluded.edited_at_ms, deleted=excluded.deleted
                 WHERE chat_messages.sender_actor=excluded.sender_actor
                   AND chat_messages.thread_id=excluded.thread_id
                   AND chat_messages.deleted=0
                   AND (excluded.deleted=1
                     OR COALESCE(excluded.edited_at_ms,0)>COALESCE(chat_messages.edited_at_ms,0))",
                params![
                    message.message_id,
                    message.thread_id,
                    message.sender_actor,
                    message.sender_device,
                    message.created_at_ms,
                    message.edited_at_ms,
                    if message.deleted { 1 } else { 0 },
                    message.body_json
                ],
            )?;
        }
        for status in &snapshot.statuses {
            if status.message_id.trim().is_empty()
                || status.actor_id.trim().is_empty()
                || status.status.trim().is_empty()
            {
                continue;
            }
            let updated_at_ms = if status.updated_at_ms > 0 {
                status.updated_at_ms
            } else {
                now_ms()
            };
            tx.execute(
                r#"
                INSERT INTO chat_message_status (message_id, actor_id, status, updated_at_ms)
                VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT(message_id, actor_id)
                DO UPDATE SET status=excluded.status, updated_at_ms=excluded.updated_at_ms
                WHERE (CASE excluded.status
                    WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
                    >= (CASE chat_message_status.status
                    WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
                "#,
                params![status.message_id, status.actor_id, status.status, updated_at_ms],
            )?;
        }
        for reaction in &snapshot.reactions {
            if reaction.message_id.trim().is_empty()
                || reaction.actor_id.trim().is_empty()
                || reaction.reaction.trim().is_empty()
            {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO chat_message_reactions
                   (message_id, actor_id, reaction, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    reaction.message_id,
                    reaction.actor_id,
                    reaction.reaction,
                    reaction.created_at_ms
                ],
            )?;
        }
        for pin in &snapshot.pins {
            if pin.thread_id.trim().is_empty() || pin.message_id.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO chat_pins
                   (thread_id, message_id, pinned_by, pinned_at_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    pin.thread_id,
                    pin.message_id,
                    pin.pinned_by,
                    pin.pinned_at_ms
                ],
            )?;
        }
        for signal in &snapshot.call_signals {
            if signal.thread_id.trim().is_empty() || signal.call_id.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO chat_call_signals
                   (thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
                 WHERE NOT EXISTS (SELECT 1 FROM chat_call_signals WHERE thread_id=?1 AND from_actor=?2
                   AND to_actor IS ?3 AND call_id=?4 AND action=?5 AND data_json=?6)",
                params![
                    signal.thread_id,
                    signal.from_actor,
                    signal.to_actor.as_deref(),
                    signal.call_id,
                    signal.action,
                    signal.data_json,
                    signal.created_at_ms
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

const DEFERRED_ENVELOPE_BASE_MS: i64 = 10_000;
const DEFERRED_ENVELOPE_LIFETIME_MS: i64 = 7 * 24 * 3600 * 1000;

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

#[repr(u32)]
#[derive(Debug, Clone, Copy)]
pub enum FollowingStatus {
    Pending = 0,
    Accepted = 1,
}

#[derive(Debug, Clone)]
pub struct ObjectFetchJob {
    pub object_url: String,
    pub attempt: u32,
}

#[derive(Debug, Clone)]
struct AttachmentRow {
    url: String,
    media_type: Option<String>,
    name: Option<String>,
    blurhash: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
}

fn parse_attachment(v: &serde_json::Value) -> Vec<AttachmentRow> {
    match v {
        serde_json::Value::String(url) => vec![AttachmentRow {
            url: url.clone(),
            media_type: None,
            name: None,
            blurhash: None,
            width: None,
            height: None,
        }],
        serde_json::Value::Object(map) => {
            let attachment_media_type = map
                .get("mediaType")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string());
            let name = map
                .get("name")
                .and_then(|n| n.as_str())
                .map(|s| s.to_string());
            let blurhash = map
                .get("blurhash")
                .and_then(|b| b.as_str())
                .map(|s| s.to_string());
            let width = map.get("width").and_then(|w| w.as_i64());
            let height = map.get("height").and_then(|h| h.as_i64());

            let Some(url_val) = map.get("url").or_else(|| map.get("href")) else {
                return vec![];
            };
            parse_url_field(
                url_val,
                &attachment_media_type,
                &name,
                &blurhash,
                width,
                height,
            )
        }
        _ => vec![],
    }
}

fn is_public_activity_value(activity: &serde_json::Value) -> bool {
    fn has_public(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::String(s) => s == "https://www.w3.org/ns/activitystreams#Public",
            serde_json::Value::Array(arr) => arr.iter().any(has_public),
            _ => false,
        }
    }
    activity.get("to").map(has_public).unwrap_or(false)
        || activity.get("cc").map(has_public).unwrap_or(false)
}

fn parse_url_field(
    v: &serde_json::Value,
    default_media_type: &Option<String>,
    default_name: &Option<String>,
    default_blurhash: &Option<String>,
    default_width: Option<i64>,
    default_height: Option<i64>,
) -> Vec<AttachmentRow> {
    match v {
        serde_json::Value::String(url) => vec![AttachmentRow {
            url: url.clone(),
            media_type: default_media_type.clone(),
            name: default_name.clone(),
            blurhash: default_blurhash.clone(),
            width: default_width,
            height: default_height,
        }],
        serde_json::Value::Object(map) => {
            let url = map
                .get("href")
                .and_then(|u| u.as_str())
                .or_else(|| map.get("url").and_then(|u| u.as_str()))
                .map(|s| s.to_string());
            let Some(url) = url else { return vec![] };

            let media_type = map
                .get("mediaType")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
                .or_else(|| default_media_type.clone());

            vec![AttachmentRow {
                url,
                media_type,
                name: default_name.clone(),
                blurhash: default_blurhash.clone(),
                width: default_width,
                height: default_height,
            }]
        }
        serde_json::Value::Array(arr) => {
            let mut out = Vec::new();
            for item in arr {
                out.extend(parse_url_field(
                    item,
                    default_media_type,
                    default_name,
                    default_blurhash,
                    default_width,
                    default_height,
                ));
            }
            out
        }
        _ => vec![],
    }
}

/// Current schema version. Bump when adding a numbered migration below.
///
/// Social storage migration version, independent of delivery queue migrations.
pub const SCHEMA_VERSION: u32 = 2;

/// Idle connections kept for reuse; enough for the HTTP handlers and sync workers that run at
/// the same time without holding descriptors for a burst that has passed.
const POOL_MAX_IDLE: usize = 4;
/// A device repeats its presence every minute; after this it no longer counts.
const PRESENCE_TTL_MS: i64 = 150_000;

#[derive(Default)]
struct ConnPool {
    idle: std::sync::Mutex<Vec<Connection>>,
}

impl ConnPool {
    fn take(&self) -> Option<Connection> {
        self.idle.lock().ok().and_then(|mut idle| idle.pop())
    }

    fn put(&self, conn: Connection) {
        // A connection left inside a transaction (an early return or a panic) must not leak that
        // state to the next borrower; drop it instead and let SQLite roll back.
        if !conn.is_autocommit() {
            return;
        }
        if let Ok(mut idle) = self.idle.lock() {
            if idle.len() < POOL_MAX_IDLE {
                idle.push(conn);
            }
        }
    }
}

/// A pooled SQLite connection that returns to its pool when dropped.
pub(crate) struct PooledConnection {
    conn: Option<Connection>,
    pool: std::sync::Arc<ConnPool>,
}

impl std::ops::Deref for PooledConnection {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn
            .as_ref()
            .expect("pooled connection present until drop")
    }
}

impl std::ops::DerefMut for PooledConnection {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn
            .as_mut()
            .expect("pooled connection present until drop")
    }
}

impl Drop for PooledConnection {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            self.pool.put(conn);
        }
    }
}

fn open_pooled(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path).with_context(|| format!("open db: {}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
    Ok(conn)
}

fn open_with_pragmas(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path).with_context(|| format!("open db: {}", path.display()))?;
    // SQLITE_BUSY is expected under concurrent writers; wait instead of failing immediately.
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
    // H-19: SQLite creates the database with the process umask (usually 0644). Restrict it to
    // the owner as soon as the file exists; WAL/SHM siblings are handled by
    // `secure_db_permissions` after the journal mode is enabled.
    secure_db_permissions(path);
    Ok(conn)
}

/// H-19: restrict the database and its SQLite journal siblings to owner read/write (0600).
#[cfg(unix)]
fn secure_db_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let base = path.to_string_lossy();
    for candidate in [
        base.to_string(),
        format!("{base}-wal"),
        format!("{base}-shm"),
        format!("{base}-journal"),
    ] {
        let p = Path::new(&candidate);
        if p.exists() {
            let perms = std::fs::Permissions::from_mode(0o600);
            if let Err(e) = std::fs::set_permissions(p, perms) {
                tracing::warn!(path=%candidate, "cannot set db permissions: {e}");
            }
        }
    }
}

#[cfg(not(unix))]
fn secure_db_permissions(_path: &Path) {}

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

fn parse_tag(v: &serde_json::Value) -> Option<(String, Option<String>, Option<String>)> {
    match v {
        serde_json::Value::String(s) => Some(("Tag".to_string(), Some(s.clone()), None)),
        serde_json::Value::Object(map) => {
            let tag_type = map
                .get("type")
                .and_then(|t| t.as_str())
                .unwrap_or("Tag")
                .to_string();
            let name = map
                .get("name")
                .and_then(|n| n.as_str())
                .map(|s| s.to_string());
            let href = map
                .get("href")
                .and_then(|h| h.as_str())
                .map(|s| s.to_string());
            if name.is_none() && href.is_none() {
                return None;
            }
            Some((tag_type, name, href))
        }
        _ => None,
    }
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

/// Replaces the embedded object of a Create/Update activity when it matches
/// `object_id`. Handles both `object: Note` and `object: {object: Note}`.
fn replace_object_in_activity(
    activity: &mut serde_json::Value,
    object_id: &str,
    new_object: &serde_json::Value,
) -> bool {
    let Some(obj) = activity.get_mut("object") else {
        return false;
    };
    match obj {
        serde_json::Value::Object(map) => {
            if map.get("id").and_then(|v| v.as_str()) == Some(object_id) {
                *obj = new_object.clone();
                return true;
            }
            if let Some(inner) = map.get_mut("object") {
                if let serde_json::Value::Object(im) = inner {
                    if im.get("id").and_then(|v| v.as_str()) == Some(object_id) {
                        *inner = new_object.clone();
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

fn feed_has_create_for_object_conn(conn: &Connection, object_id: &str) -> Result<bool> {
    let exists: Option<i64> = conn
        .query_row(
            r#"
            SELECT 1 FROM (
              SELECT activity_json FROM federated_feed WHERE instr(CAST(activity_json AS TEXT), ?1) > 0
              UNION ALL
              SELECT activity_json FROM global_feed WHERE instr(CAST(activity_json AS TEXT), ?1) > 0
            )
            WHERE json_extract(CAST(activity_json AS TEXT), '$.type') = 'Create'
              AND COALESCE(
                json_extract(CAST(activity_json AS TEXT), '$.object.id'),
                json_extract(CAST(activity_json AS TEXT), '$.object.object.id')
              ) = ?1
            LIMIT 1
            "#,
            params![object_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(exists.is_some())
}

pub fn encode_cursor(ms: i64, id: &str) -> String {
    format!("{ms}|{id}")
}

fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod hashtag_tests {
    use super::*;

    #[test]
    fn search_and_trending_hashtags_read_object_tags() {
        let path = std::env::temp_dir().join(format!(
            "fedi3_hashtag_test_{}_{}.db",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).expect("open db");
        {
            let conn = db.connect().expect("connect");
            let note_json: Vec<u8> =
                r##"{"type":"Note","id":"https://fedi3.test/notes/1","content":"#fedi3"}"##
                    .as_bytes()
                    .to_vec();
            for id in ["obj-1", "obj-2"] {
                conn.execute(
                    "INSERT INTO objects(object_id,created_at_ms,updated_at_ms,deleted,object_json) VALUES (?1,?2,?2,0,?3)",
                    params![id, 1i64, note_json.clone()],
                )
                .expect("insert object");
            }
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["obj-1", "fedi3", "https://fedi3.test/tags/fedi3"],
            )
            .expect("insert tag 1");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["obj-2", "fedi3", "https://fedi3.test/tags/fedi3"],
            )
            .expect("insert tag 2");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params![
                    "obj-1",
                    "activitypub",
                    "https://fedi3.test/tags/activitypub"
                ],
            )
            .expect("insert tag 3");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["missing-object", "orphan", "https://fedi3.test/tags/orphan"],
            )
            .expect("insert orphan tag");
        }
        let search = db.search_hashtags("fedi3", 10).expect("search");
        assert_eq!(search, vec![("fedi3".to_string(), 2)]);
        let trending = db.list_trending_hashtags(10).expect("trending");
        assert_eq!(trending.first(), Some(&("fedi3".to_string(), 2)));
        assert!(!trending.iter().any(|(name, _)| name == "orphan"));
        let notes = db.search_notes_by_tag("fedi3", 10, None).expect("notes");
        assert_eq!(notes.total, 2);
        assert_eq!(notes.items.len(), 2);
        {
            let conn = db.connect().expect("connect");
            for (id, actor) in [
                ("fed-1", "https://a.test/users/a"),
                ("fed-2", "https://a.test/users/b"),
                ("fed-3", "https://a.test/users/b"),
            ] {
                conn.execute(
                    "INSERT INTO federated_feed(activity_id,created_at_ms,actor_id,size_bytes,last_access_ms,activity_json) VALUES (?1,1,?2,2,1,?3)",
                    params![id, actor, b"{}".to_vec()],
                )
                .expect("insert federated feed");
            }
        }
        let suggested = db
            .list_suggested_actor_ids(&["https://a.test/users/a".to_string()], 10)
            .expect("suggested");
        assert_eq!(suggested, vec!["https://a.test/users/b".to_string()]);
        // Pending follows must disappear from suggestions too, including URL
        // variants with a trailing slash, without relying on a capped caller list.
        db.connect()
            .unwrap()
            .execute(
                "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,0,1)",
                params!["https://a.test/users/b/"],
            )
            .unwrap();
        assert!(db
            .list_suggested_actor_ids(&["https://a.test/users/a".to_string()], 10)
            .unwrap()
            .is_empty());
        let history = db
            .list_actor_activities("https://a.test/users/b/", false, 0, 200)
            .unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(
            db.list_actor_activities("https://a.test/users/b", false, 1, 200)
                .unwrap()
                .len(),
            1
        );
        assert!(db
            .list_actor_activities("https://unknown.test/u", false, 0, 200)
            .unwrap()
            .is_empty());

        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod relay_registry_tests {
    use super::*;

    #[test]
    fn switching_relay_prunes_stale_self_entries() {
        let path = std::env::temp_dir().join(format!(
            "fedi3_relay_registry_test_{}_{}.db",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).expect("open db");
        db.upsert_relay_entry("https://old.example", Some("wss://old.example"), "self")
            .expect("old self");
        db.upsert_relay_entry("https://peer.example", None, "peer")
            .expect("peer");
        db.upsert_relay_entry("https://new.example", None, "self")
            .expect("new self");
        db.remove_stale_self_relays("https://new.example")
            .expect("prune");
        let entries = db.list_relay_entries(10).expect("entries");
        assert!(entries
            .iter()
            .any(|e| e.relay_base_url == "https://new.example"));
        assert!(entries
            .iter()
            .any(|e| e.relay_base_url == "https://peer.example"));
        assert!(!entries
            .iter()
            .any(|e| e.relay_base_url == "https://old.example"));
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod device_history_tests {
    use super::*;

    fn device(name: &str) -> (SocialDb, crate::test_support::TempDir) {
        let dir = crate::test_support::TempDir::new(name);
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        (db, dir)
    }

    fn message(id: &str) -> ChatMessage {
        ChatMessage {
            message_id: id.to_string(),
            thread_id: "t1".to_string(),
            sender_actor: "https://a.test/users/alice".to_string(),
            sender_device: "dev".to_string(),
            created_at_ms: 1,
            edited_at_ms: None,
            deleted: false,
            body_json: r#"{"op":"message","text":"ciao"}"#.to_string(),
        }
    }

    /// Reads everything `from` logged after `cursor`, two messages at a time.
    fn sync(from: &SocialDb, to: &SocialDb, mut cursor: i64) -> i64 {
        loop {
            let (page, next) = from.chat_history_page(cursor, 2, 1 << 20).unwrap();
            to.import_chat_history(page).unwrap();
            if next == cursor {
                return cursor;
            }
            cursor = next;
        }
    }

    #[test]
    fn a_linked_device_catches_up_with_messages_edits_and_deletions() {
        let (phone, _phone_dir) = device("history-phone");
        let (tablet, _tablet_dir) = device("history-tablet");
        phone.create_chat_thread("t1", "dm", None).unwrap();
        for n in 0..5 {
            phone
                .insert_chat_message(&message(&format!("m{n}")))
                .unwrap();
        }
        let cursor = sync(&phone, &tablet, 0);
        assert_eq!(
            tablet
                .list_chat_messages("t1", 50, None)
                .unwrap()
                .items
                .len(),
            5
        );

        phone
            .update_chat_message_edit("m1", r#"{"op":"message","text":"modificato"}"#)
            .unwrap();
        phone.mark_chat_message_deleted("m2").unwrap();
        let cursor = sync(&phone, &tablet, cursor);
        assert_eq!(sync(&phone, &tablet, cursor), cursor);
        let copies = tablet.list_chat_messages("t1", 50, None).unwrap().items;
        let copy = |id: &str| copies.iter().find(|m| m.message_id == id).unwrap();
        assert!(copy("m1").body_json.contains("modificato"));
        assert!(copy("m2").deleted && !copy("m3").deleted);

        // Another device that still holds the thread must not bring it back.
        tablet.delete_chat_thread("t1").unwrap();
        sync(&phone, &tablet, 0);
        assert!(tablet
            .list_chat_messages("t1", 50, None)
            .unwrap()
            .items
            .is_empty());
    }

    #[test]
    fn a_generated_chat_key_never_replaces_the_one_in_use() {
        let (db, _dir) = device("chat-key");
        db.init_chat_identity_key("first", "secret").unwrap();
        db.init_chat_identity_key("second", "other").unwrap();
        assert_eq!(db.get_chat_identity_key().unwrap().unwrap().0, "first");
        // Linking the device to an account does replace it.
        db.set_chat_identity_key("linked", "account").unwrap();
        assert_eq!(db.get_chat_identity_key().unwrap().unwrap().0, "linked");
    }

    #[test]
    fn an_envelope_that_cannot_be_read_yet_is_retried_less_and_less_often() {
        let (db, _dir) = device("deferred");
        let envelope: crate::chat::ChatEnvelope = serde_json::from_value(serde_json::json!({
            "v": 1, "thread_id": "t1", "message_id": "m1", "sender_actor": "a",
            "sender_device": "d", "sender_peer_id": "p", "created_at_ms": 1,
            "kem_alg": "kyber768", "kem_ciphertext_b64": "", "kem_key_id": "identity",
            "nonce_b64": "", "ciphertext_b64": "", "signature_b64": null,
        }))
        .unwrap();
        db.defer_chat_envelope(&envelope, 0).unwrap();
        assert!(db.due_chat_envelopes(1, 10).unwrap().is_empty());
        let due = db
            .due_chat_envelopes(DEFERRED_ENVELOPE_BASE_MS, 10)
            .unwrap();
        assert_eq!(due[0].1.message_id, "m1");
        db.postpone_chat_envelope(due[0].0, 0).unwrap();
        assert!(db
            .due_chat_envelopes(DEFERRED_ENVELOPE_BASE_MS, 10)
            .unwrap()
            .is_empty());
        assert_eq!(db.due_chat_envelopes(3_600_000, 10).unwrap().len(), 1);
        db.remove_deferred_chat_envelope(due[0].0).unwrap();
        assert!(db.due_chat_envelopes(3_600_000, 10).unwrap().is_empty());
    }
}

#[cfg(test)]
mod chat_pin_search_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DB: AtomicUsize = AtomicUsize::new(0);

    fn setup() -> (SocialDb, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "fedi3_chat_test_{}_{}_{}.db",
            std::process::id(),
            now_ms(),
            NEXT_DB.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).expect("open db");
        db.create_chat_thread("t1", "group", Some("Team"))
            .expect("thread");
        db.upsert_chat_member("t1", "https://a.test/users/alice", "owner")
            .expect("member");
        for (id, text) in [
            ("m1", "ciao 100% mondo"),
            ("m2", "seconda notizia"),
            ("m3", "prima notizia"),
        ] {
            db.insert_chat_message(&ChatMessage {
                message_id: id.to_string(),
                thread_id: "t1".to_string(),
                sender_actor: "https://a.test/users/alice".to_string(),
                sender_device: "dev".to_string(),
                created_at_ms: now_ms(),
                edited_at_ms: None,
                deleted: false,
                body_json: serde_json::json!({"op": "message", "text": text}).to_string(),
            })
            .expect("message");
        }
        (db, path)
    }

    #[test]
    fn chat_search_matches_text_and_escapes_wildcards() {
        let (db, path) = setup();
        let hits = db
            .search_chat_messages("t1", "notizia", 10)
            .expect("search");
        assert_eq!(hits.len(), 2);
        let percent = db.search_chat_messages("t1", "100%", 10).expect("search");
        assert_eq!(percent.len(), 1);
        assert!(db
            .search_chat_messages("t1", "assente", 10)
            .expect("search")
            .is_empty());
        assert!(db
            .search_chat_messages("t1", "op", 10)
            .expect("search")
            .is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn global_signals_use_id_cursor_and_filter_membership_and_recipient() {
        let (db, path) = setup();
        let alice = "https://a.test/users/alice";
        db.create_chat_thread("private", "group", Some("Private"))
            .unwrap();
        for (thread, target, call) in [
            ("t1", None, "a"),
            ("private", None, "b"),
            ("t1", Some("https://a.test/users/carol"), "c"),
            ("t1", Some(alice), "d"),
        ] {
            db.insert_chat_call_signal(
                thread,
                "https://a.test/users/bob",
                target,
                call,
                "invite",
                "{}",
            )
            .unwrap();
        }
        let rows = db.list_global_chat_call_signals(alice, 0, 0, 100).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["call_id"], "a");
        assert_eq!(rows[1]["call_id"], "d");
        let next = db
            .list_global_chat_call_signals(alice, rows[0]["id"].as_i64().unwrap(), 0, 100)
            .unwrap();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0]["call_id"], "d");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn call_signals_deduplicate_routes_and_keep_same_millisecond_candidates() {
        let (db, path) = setup();
        for candidate in ["one", "one", "two"] {
            db.insert_chat_call_signal("t1", "bob", None, "call", "ice", candidate)
                .unwrap();
        }
        let rows = db.list_chat_call_signals("t1", "alice", 0, 100).unwrap();
        assert_eq!(rows.len(), 2);
        let first_id = rows[0].0;
        let conn = db.connect().unwrap();
        conn.execute("UPDATE chat_call_signals SET created_at_ms=1000", [])
            .unwrap();
        let next = db
            .list_chat_call_signals_after("t1", "alice", first_id, 1000, 100)
            .unwrap();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].5, "two");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn chat_call_signals_are_scoped_by_thread_and_target() {
        let (db, path) = setup();
        db.insert_chat_call_signal(
            "t1",
            "https://a.test/users/bob",
            None,
            "call-1",
            "invite",
            r#"{"media":"video"}"#,
        )
        .expect("invite");
        db.insert_chat_call_signal(
            "t1",
            "https://a.test/users/bob",
            Some("https://a.test/users/alice"),
            "call-1",
            "offer",
            r#"{"sdp":"v=0"}"#,
        )
        .expect("offer");
        db.insert_chat_call_signal(
            "t1",
            "https://a.test/users/bob",
            Some("https://a.test/users/carol"),
            "call-1",
            "offer",
            r#"{"sdp":"other"}"#,
        )
        .expect("other");
        let rows = db
            .list_chat_call_signals("t1", "https://a.test/users/alice", 0, 10)
            .expect("list");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|(_, _, _, _, _, _, _)| true));
        assert!(rows
            .iter()
            .any(|(_, _, _, _, action, _, _)| action == "offer"));
        let after = db
            .list_chat_call_signals(
                "t1",
                "https://a.test/users/alice",
                rows.last().unwrap().6,
                10,
            )
            .expect("after");
        assert!(after.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn global_chat_search_is_membership_scoped() {
        let (db, path) = setup();
        db.create_chat_thread("t2", "group", Some("Altro"))
            .expect("thread 2");
        db.upsert_chat_member("t2", "https://a.test/users/bob", "owner")
            .expect("member 2");
        db.insert_chat_message(&ChatMessage {
            message_id: "m4".to_string(),
            thread_id: "t2".to_string(),
            sender_actor: "https://a.test/users/bob".to_string(),
            sender_device: "dev".to_string(),
            created_at_ms: now_ms(),
            edited_at_ms: None,
            deleted: false,
            body_json: serde_json::json!({"op": "message", "text": "notizia altrui"}).to_string(),
        })
        .expect("message 2");

        let hits = db
            .search_all_chat_messages("https://a.test/users/alice", "notizia", 10)
            .expect("search");
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|(m, _, _)| m.thread_id == "t1"));

        let escaped = db
            .search_all_chat_messages("https://a.test/users/alice", "100%", 10)
            .expect("search");
        assert_eq!(escaped.len(), 1);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn chat_pin_is_single_and_clearable() {
        let (db, path) = setup();
        db.set_chat_pin("t1", "m2", "https://a.test/users/alice")
            .expect("pin");
        let pin = db.get_chat_pin("t1").expect("get pin").expect("pin");
        assert_eq!(pin.0, "m2");
        db.set_chat_pin("t1", "m1", "https://a.test/users/alice")
            .expect("repin");
        assert_eq!(db.get_chat_pin("t1").expect("get").unwrap().0, "m1");
        db.clear_chat_pin("t1").expect("clear");
        assert!(db.get_chat_pin("t1").expect("get").is_none());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn chat_actor_identity_migration_keeps_thread_membership() {
        let (db, path) = setup();
        let old = "https://a.test/users/alice";
        let new = "https://b.test/users/alice";
        db.migrate_chat_actor_identity(old, new).expect("migrate");
        assert_eq!(
            db.get_chat_member_role("t1", new).expect("role").as_deref(),
            Some("owner")
        );
        assert!(db
            .get_chat_member_role("t1", old)
            .expect("old role")
            .is_none());
        let messages = db.list_chat_messages("t1", 10, None).expect("messages");
        assert!(messages.items.iter().all(|m| m.sender_actor == new));
        let _ = std::fs::remove_file(path);
    }
}

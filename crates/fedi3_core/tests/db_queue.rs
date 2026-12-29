/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

#![allow(clippy::field_reassign_with_default, clippy::let_unit_value)]

mod common;

use common::*;
use fedi3_core::delivery::Delivery;
use fedi3_core::delivery_queue::{DeliveryQueue, PostDeliveryMode, QueueSettings};
use fedi3_core::social_db::Authors::{FollowedFedi3, Others};
use fedi3_core::social_db::{ByteLimit, SocialDb};
use std::sync::Arc;
use std::time::Duration;

fn temp_db() -> (fedi3_core::test_support::TempDir, std::path::PathBuf) {
    let dir = fedi3_core::test_support::TempDir::new("db");
    let path = dir.path().join("fedi3.db");
    (dir, path)
}

async fn wait_until<F, Fut>(mut f: F, timeout: Duration) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if f().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    f().await
}

#[test]
fn d01_schema_creation_has_tables_and_version() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    let _ = db.health_check().unwrap();
    let _queue = DeliveryQueue::open(&path).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    for table in [
        "inbox_seen",
        "inbox_items",
        "objects",
        "outbox_items",
        "followers",
        "following",
        "media_items",
        "delivery_jobs",
        "schema_version",
    ] {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                rusqlite::params![table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(exists, 1, "missing table {table}");
    }
    let version: i64 = conn
        .query_row("SELECT version FROM schema_version LIMIT 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(version, fedi3_core::social_db::SCHEMA_VERSION as i64);
}

#[test]
fn d02_migration_from_legacy_schema_preserves_data() {
    let (_dir, path) = temp_db();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE objects (
              object_id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              updated_at_ms INTEGER NOT NULL,
              deleted INTEGER NOT NULL,
              object_json BLOB NOT NULL
            );
            "#,
        )
        .unwrap();
        conn.execute(
            "INSERT INTO objects(object_id, created_at_ms, updated_at_ms, deleted, object_json) VALUES ('https://x.test/objects/1', 1, 1, 0, X'7B7D')",
            [],
        )
        .unwrap();
    }
    let db = SocialDb::open(&path).unwrap();
    let json = db.get_object_json("https://x.test/objects/1").unwrap();
    assert!(json.is_some());
    let conn = rusqlite::Connection::open(&path).unwrap();
    let cols: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA table_info(objects)").unwrap();
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    };
    assert!(cols.contains(&"actor_id".to_string()));
    assert!(cols.contains(&"size_bytes".to_string()));
}

#[test]
fn d03_newer_schema_version_is_rejected() {
    let (_dir, path) = temp_db();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_version(version INTEGER NOT NULL); INSERT INTO schema_version(version) VALUES (999);",
        )
        .unwrap();
    }
    let err = match SocialDb::open(&path) {
        Ok(_) => panic!("newer schema version must be rejected"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("newer than this binary"), "{err}");
}

#[test]
fn d04_object_round_trip() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    let json = br#"{"id":"https://x.test/objects/2","type":"Note","content":"hi"}"#.to_vec();
    db.upsert_object_with_actor(
        "https://x.test/objects/2",
        Some("https://x.test/users/a"),
        json.clone(),
    )
    .unwrap();
    assert_eq!(
        db.get_object_json("https://x.test/objects/2")
            .unwrap()
            .unwrap(),
        json
    );
    assert_eq!(
        db.get_object_actor("https://x.test/objects/2")
            .unwrap()
            .as_deref(),
        Some("https://x.test/users/a")
    );
}

#[test]
fn d05_inbox_dedup_helpers() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    assert!(!db.has_inbox_seen("act-1").unwrap());
    assert!(db.mark_inbox_seen("act-1").unwrap());
    assert!(db.has_inbox_seen("act-1").unwrap());
    assert!(!db.mark_inbox_seen("act-1").unwrap());
    db.forget_inbox_seen("act-1").unwrap();
    assert!(!db.has_inbox_seen("act-1").unwrap());
}

#[test]
fn d06_pagination_with_equal_timestamps_loses_nothing() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    for i in 0..5 {
        let body = serde_json::to_vec(&serde_json::json!({"id": format!("act-{i}")})).unwrap();
        db.store_outbox_at(&format!("act-{i}"), 1000, body).unwrap();
    }
    let mut seen = std::collections::HashSet::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = db.list_outbox(2, cursor.clone()).unwrap();
        for raw in page.items {
            let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
            seen.insert(v["id"].as_str().unwrap().to_string());
        }
        match page.next {
            Some(c) => cursor = Some(c),
            None => break,
        }
    }
    assert_eq!(
        seen.len(),
        5,
        "pagination must not skip same-ms rows: {seen:?}"
    );
}

#[test]
fn d06b_followers_pagination_with_equal_timestamps() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    for i in 0..5 {
        conn.execute(
            "INSERT INTO followers(actor_id, created_at_ms) VALUES (?1, 2000)",
            rusqlite::params![format!("https://x.test/users/{i}")],
        )
        .unwrap();
    }
    drop(conn);
    let mut seen = std::collections::HashSet::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = db.list_followers(2, cursor.clone()).unwrap();
        for a in page.items {
            seen.insert(a);
        }
        match page.next {
            Some(c) => cursor = Some(c),
            None => break,
        }
    }
    assert_eq!(seen.len(), 5);
}

#[test]
fn d07_pruning_respects_counts() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    for i in 0..10 {
        conn.execute(
            "INSERT INTO inbox_items(activity_id, created_at_ms, activity_json) VALUES (?1, ?2, X'7B7D')",
            rusqlite::params![format!("a-{i}"), i as i64],
        )
        .unwrap();
    }
    drop(conn);
    let deleted = db.prune_inbox_items(3).unwrap();
    assert_eq!(deleted, 7);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM inbox_items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 3);
}

#[test]
fn d10_search_escapes_like_wildcards() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    db.upsert_object(
        "https://x.test/objects/a",
        br#"{"type":"Note","to":"as:Public","content":"100% done"}"#.to_vec(),
    )
    .unwrap();
    db.upsert_object(
        "https://x.test/objects/b",
        br#"{"type":"Note","to":"as:Public","content":"1000 done"}"#.to_vec(),
    )
    .unwrap();
    db.upsert_object(
        "https://x.test/objects/c",
        br#"{"type":"Note","to":"as:Public","content":"foo_bar"}"#.to_vec(),
    )
    .unwrap();
    db.upsert_object(
        "https://x.test/objects/d",
        br#"{"type":"Note","to":"as:Public","content":"fooXbar"}"#.to_vec(),
    )
    .unwrap();

    let found = |q: &str| {
        let query = fedi3_protocol::search::SearchQuery::parse(q);
        let page = db.search_posts(&query, 10, None).unwrap();
        let notes = page.items.iter().map(|post| {
            let note: serde_json::Value = serde_json::from_slice(&post.object_json).unwrap();
            note["content"].as_str().unwrap().to_string()
        });
        notes.collect::<Vec<_>>()
    };
    assert_eq!(found("100%"), ["100% done"]);
    assert_eq!(found("foo_bar"), ["foo_bar"]);
}

#[test]
fn d11_invalid_cursor_returns_first_page() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    db.store_outbox("act-1", br#"{"id":"act-1"}"#.to_vec())
        .unwrap();
    let page = db
        .list_outbox(10, Some("not-a-cursor".to_string()))
        .unwrap();
    assert_eq!(page.items.len(), 1);
}

#[test]
fn d09_eight_parallel_writers_do_not_hit_sqlite_busy() {
    let (_dir, path) = temp_db();
    let db = Arc::new(SocialDb::open(&path).unwrap());
    let mut handles = Vec::new();
    for t in 0..8 {
        let db = db.clone();
        handles.push(std::thread::spawn(move || {
            for i in 0..40 {
                db.insert_audit_event(
                    "test",
                    Some("https://x.test/users/a"),
                    None,
                    Some(&format!("act-{t}-{i}")),
                    true,
                    Some("202"),
                    None,
                )
                .expect("concurrent insert must not fail with SQLITE_BUSY");
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let conn = rusqlite::Connection::open(&path).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM audit_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 320);
}

fn queue_settings() -> QueueSettings {
    QueueSettings {
        max_attempts: 1,
        base_backoff_secs: 1,
        max_backoff_secs: 2,
        post_delivery_mode: PostDeliveryMode::P2pRelay,
        p2p_relay_fallback_secs: 0,
        p2p_cache_ttl_secs: 60,
    }
}

#[tokio::test]
async fn q01_enqueue_persists_jobs() {
    let (_dir, path) = temp_db();
    let q = DeliveryQueue::open(&path).unwrap();
    let pending = q
        .enqueue_activity(
            br#"{"id":"https://x.test/activities/1","type":"Create"}"#.to_vec(),
            vec![
                "https://x.test/users/a".to_string(),
                "https://x.test/users/b".to_string(),
            ],
        )
        .await
        .unwrap();
    assert_eq!(pending, 2);
    let stats = q.stats().await.unwrap();
    assert_eq!(stats.pending, 2);
}

#[test]
fn q02_backoff_is_monotonic_and_capped() {
    let d1 = fedi3_core::delivery_queue::next_backoff(1, 5, 3600);
    let d3 = fedi3_core::delivery_queue::next_backoff(3, 5, 3600);
    let d20 = fedi3_core::delivery_queue::next_backoff(20, 5, 3600);
    assert!(d1 < d3);
    assert!(d20 <= Duration::from_secs(3600) + Duration::from_millis(1000));
}

#[tokio::test]
async fn q03_max_attempts_dead_letters_job() {
    let (_dir, path) = temp_db();
    let mock = MockActorServer::new("bob").await.unwrap();
    mock.inbox_status
        .store(500, std::sync::atomic::Ordering::Relaxed);
    let q = Arc::new(DeliveryQueue::open(&path).unwrap());
    let (tx, rx) = tokio::sync::watch::channel(false);
    q.start_worker(
        rx,
        Arc::new(Delivery::new()),
        shared_private_pem(),
        "https://x.test/users/alice#main-key".to_string(),
        queue_settings(),
    );
    q.enqueue_activity(
        br#"{"id":"https://x.test/activities/2","type":"Create"}"#.to_vec(),
        vec![mock.actor_url.clone()],
    )
    .await
    .unwrap();
    let dead = wait_until(
        || async { q.stats().await.map(|s| s.dead == 1).unwrap_or(false) },
        Duration::from_secs(20),
    )
    .await;
    let _ = tx.send(true);
    assert!(dead, "job should be dead-lettered after max_attempts");
}

#[tokio::test]
async fn q04_receipt_marks_delivered() {
    let (_dir, path) = temp_db();
    let q = DeliveryQueue::open(&path).unwrap();
    q.enqueue_activity(
        br#"{"id":"https://x.test/activities/3","type":"Create"}"#.to_vec(),
        vec!["https://x.test/users/a".to_string()],
    )
    .await
    .unwrap();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute("UPDATE delivery_jobs SET status=3, attempt=1", [])
            .unwrap();
    }
    let updated = q
        .mark_delivered_by_receipt("https://x.test/activities/3", "https://x.test/users/a")
        .await
        .unwrap();
    assert_eq!(updated, 1);
    let stats = q.stats().await.unwrap();
    assert_eq!(stats.delivered, 1);
}

#[tokio::test]
async fn q05_jobs_awaiting_receipt_reach_max_attempts() {
    let (_dir, path) = temp_db();
    let q = Arc::new(DeliveryQueue::open(&path).unwrap());
    q.enqueue_activity(
        br#"{"id":"https://x.test/activities/4","type":"Create"}"#.to_vec(),
        vec!["https://x.test/users/a".to_string()],
    )
    .await
    .unwrap();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute(
            "UPDATE delivery_jobs SET status=3, attempt=10, next_attempt_at_ms=0",
            [],
        )
        .unwrap();
    }
    let (tx, rx) = tokio::sync::watch::channel(false);
    q.start_worker(
        rx,
        Arc::new(Delivery::new()),
        shared_private_pem(),
        "https://x.test/users/alice#main-key".to_string(),
        QueueSettings {
            max_attempts: 10,
            ..queue_settings()
        },
    );
    let dead = wait_until(
        || async { q.stats().await.map(|s| s.dead == 1).unwrap_or(false) },
        Duration::from_secs(10),
    )
    .await;
    let _ = tx.send(true);
    assert!(dead, "status=3 job must be dead-lettered at max_attempts");
}

#[tokio::test]
async fn q07_prune_removes_old_jobs() {
    let (_dir, path) = temp_db();
    let q = DeliveryQueue::open(&path).unwrap();
    for i in 0..3 {
        q.enqueue_activity(
            serde_json::to_vec(&serde_json::json!({"id": format!("act-{i}")})).unwrap(),
            vec![format!("https://x.test/users/{i}")],
        )
        .await
        .unwrap();
    }
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute("UPDATE delivery_jobs SET status=1, created_at_ms=1", [])
            .unwrap();
    }
    let deleted = q.prune_delivery_jobs(0, 0).await.unwrap();
    assert_eq!(deleted, 3);
}

#[tokio::test]
async fn q11_pending_jobs_resume_after_reopen() {
    let (_dir, path) = temp_db();
    {
        let q = DeliveryQueue::open(&path).unwrap();
        q.enqueue_activity(
            br#"{"id":"https://x.test/activities/5","type":"Create"}"#.to_vec(),
            vec!["https://x.test/users/a".to_string()],
        )
        .await
        .unwrap();
    }
    let q = DeliveryQueue::open(&path).unwrap();
    let stats = q.stats().await.unwrap();
    assert_eq!(stats.pending, 1);
}

#[tokio::test]
async fn q06_worker_survives_transient_db_error() {
    let (_dir, path) = temp_db();
    let mock = MockActorServer::new("bob").await.unwrap();
    let q = Arc::new(DeliveryQueue::open(&path).unwrap());
    let (tx, rx) = tokio::sync::watch::channel(false);
    q.start_worker(
        rx,
        Arc::new(Delivery::new()),
        shared_private_pem(),
        "https://x.test/users/alice#main-key".to_string(),
        QueueSettings {
            max_attempts: 3,
            ..queue_settings()
        },
    );
    q.enqueue_activity(
        br#"{"id":"https://x.test/activities/6","type":"Create"}"#.to_vec(),
        vec![mock.actor_url.clone()],
    )
    .await
    .unwrap();

    // Simulate a transient DB error while the worker is running.
    let lock_conn = rusqlite::Connection::open(&path).unwrap();
    lock_conn.execute_batch("BEGIN IMMEDIATE;").unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    lock_conn.execute_batch("ROLLBACK;").unwrap();
    drop(lock_conn);

    let delivered = wait_until(
        || async { q.stats().await.map(|s| s.delivered == 1).unwrap_or(false) },
        Duration::from_secs(20),
    )
    .await;
    let _ = tx.send(true);
    assert!(
        delivered,
        "worker must recover and deliver after a transient DB error"
    );
}

#[test]
fn d90_chat_pending_delivery_queue_round_trip() {
    let (_dir, path) = temp_db();
    let db = SocialDb::open(&path).unwrap();
    let payload = br#"{"op":"message","text":"ciao","thread_id":"urn:fedi3:chat:dm:x"}"#;
    db.enqueue_chat_delivery(
        "urn:fedi3:chat:dm:x",
        "https://relay/users/alice",
        "urn:fedi3:chat:msg:1",
        payload,
        1_000,
        1_000,
    )
    .unwrap();
    // Duplicate enqueue must not create a second row.
    db.enqueue_chat_delivery(
        "urn:fedi3:chat:dm:x",
        "https://relay/users/alice",
        "urn:fedi3:chat:msg:1",
        payload,
        1_000,
        1_000,
    )
    .unwrap();
    assert_eq!(db.count_chat_deliveries().unwrap(), 1);

    let alice = "https://relay/users/alice";
    assert_eq!(
        db.pending_chat_actors().unwrap(),
        [(alice.to_string(), 1_000)]
    );
    let pending = db.pending_chat_deliveries(alice, 10).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].actor_id, alice);
    assert_eq!(pending[0].message_id, "urn:fedi3:chat:msg:1");
    assert_eq!(pending[0].attempts, 0);
    assert!(db
        .pending_chat_deliveries("https://relay/users/bob", 10)
        .unwrap()
        .is_empty());

    db.reschedule_chat_delivery(pending[0].id, 1, 5_000)
        .unwrap();
    assert_eq!(
        db.pending_chat_actors().unwrap(),
        [(alice.to_string(), 5_000)]
    );
    let pending = db.pending_chat_deliveries(alice, 10).unwrap();
    assert_eq!(pending[0].attempts, 1);

    db.finish_chat_delivery(pending[0].id).unwrap();
    assert_eq!(db.count_chat_deliveries().unwrap(), 0);
}

#[test]
fn own_publications_survive_cache_ttl_count_and_byte_pruning() {
    for followed in [false, true] {
        for mode in 0..14 {
            let (_dir, path) = temp_db();
            let db = SocialDb::open(&path).unwrap();
            let own = "https://self.example/users/alice";
            db.set_local_meta(&format!("owned_actor:{own}"), "1")
                .unwrap();
            let conn = rusqlite::Connection::open(&path).unwrap();
            for n in 0..3 {
                let id = format!("https://self.example/objects/{n}");
                db.upsert_object(&id,serde_json::to_vec(&serde_json::json!({"id":id,"type":"Note","attributedTo":own,"content":"durable"})).unwrap()).unwrap();
            }
            conn.execute("UPDATE objects SET updated_at_ms=0,last_access_ms=0", [])
                .unwrap();
            if followed {
                conn.execute(
                    "INSERT INTO actor_meta(actor_id,is_fedi3,last_seen_ms) VALUES (?1,1,0)",
                    [own],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,1,0)",
                    [own],
                )
                .unwrap();
            }
            if mode >= 7 {
                conn.execute("UPDATE objects SET actor_id=?1", [own])
                    .unwrap();
            }
            let limit = ByteLimit {
                max_bytes: 1,
                max_actors: 100,
                max_deletes: 100,
            };
            match mode % 7 {
                0 => db.prune_objects_before(None, i64::MAX, 100),
                1 => db.prune_objects_before(Some(Others), i64::MAX, 100),
                2 => db.prune_objects_before(Some(FollowedFedi3), i64::MAX, 100),
                3 => db.prune_objects_per_actor(Others, 1, 100),
                4 => db.prune_objects_per_actor(FollowedFedi3, 1, 100),
                5 => db.prune_object_bytes_per_actor(Others, limit),
                _ => db.prune_object_bytes_per_actor(FollowedFedi3, limit),
            }
            .unwrap();
            let left: i64 = conn
                .query_row("SELECT COUNT(*) FROM objects", [], |r| r.get(0))
                .unwrap();
            assert_eq!(left, 3, "mode={mode},followed={followed}");
        }
    }
}

/// The recipient may read another relay's mailbox: a stored copy must not keep
/// the activity from going through the relay as well.
#[tokio::test]
async fn q_mailboxed_activity_still_reaches_an_unreachable_peer_through_its_relay() {
    use axum::routing::post;
    use base64::Engine as _;
    use fedi3_core::p2p;

    ensure_test_env();
    let (stop, shutdown) = tokio::sync::watch::channel(false);
    let start_node = |name: &str, listen: String, router: axum::Router| {
        let dir = fedi3_core::test_support::TempDir::new(name);
        let handle = p2p::start_p2p(
            p2p::P2pConfig {
                enable: true,
                listen: Some(listen),
                public_discovery_enable: Some(false),
                mdns_enable: Some(false),
                ..Default::default()
            },
            p2p::load_or_generate_keypair(dir.path(), None).unwrap(),
            "did:fedi3:test".into(),
            "https://test.invalid/users/test".into(),
            "internal-test-token".into(),
            String::new(),
            Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap()),
            Arc::new(fedi3_core::net_metrics::NetMetrics::new()),
            router,
            shutdown.clone(),
        )
        .unwrap()
        .unwrap();
        (handle, dir)
    };

    let (stored_tx, mut stored) = tokio::sync::mpsc::unbounded_channel();
    let mailbox_addr = format!("/ip4/127.0.0.1/tcp/{}", free_port());
    let (mailbox, _mailbox_dir) = start_node(
        "queue-mailbox",
        mailbox_addr.clone(),
        axum::Router::new().route(
            "/.fedi3/mailbox/put",
            post(move || async move {
                stored_tx.send(()).unwrap();
                "{}"
            }),
        ),
    );
    let (sender, _sender_dir) = start_node(
        "queue-sender",
        "/ip4/127.0.0.1/tcp/0".into(),
        axum::Router::new(),
    );

    // The recipient's device is offline; its relay accepts the activity.
    let offline_dir = fedi3_core::test_support::TempDir::new("queue-offline");
    let offline =
        p2p::peer_id_string(&p2p::load_or_generate_keypair(offline_dir.path(), None).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let actor_url = format!("http://{}/users/bob", listener.local_addr().unwrap());
    let actor = serde_json::json!({
        "id": actor_url,
        "inbox": format!("{actor_url}/inbox"),
        "endpoints": { "fedi3PeerId": offline },
        // A mailbox only keeps what is sealed to the hybrid key of the recipient.
        "fedi3ChatBundle": { "pq": {
            "alg": "x-wing-768",
            "public_b64": base64::engine::general_purpose::STANDARD.encode(fedi3_core::pq::generate().1),
        } },
    });
    let (relayed_tx, mut relayed) = tokio::sync::mpsc::unbounded_channel();
    let relay = axum::Router::new()
        .route(
            "/users/bob",
            axum::routing::get(move || async move { axum::Json(actor) }),
        )
        .route(
            "/users/bob/inbox",
            post(move || async move {
                relayed_tx.send(()).unwrap();
                axum::http::StatusCode::ACCEPTED
            }),
        );
    tokio::spawn(async move { axum::serve(listener, relay).await });

    let delivery = Arc::new(Delivery::new());
    delivery.set_p2p(Some(sender)).await;
    delivery
        .set_mailbox_targets_from_relay_reserve(vec![format!(
            "{mailbox_addr}/p2p/{}",
            mailbox.peer_id
        )])
        .await;
    let (_dir, path) = temp_db();
    let queue = DeliveryQueue::open(&path).unwrap();
    let _worker = queue.start_worker(
        shutdown.clone(),
        delivery,
        shared_private_pem(),
        "https://sender.test/users/me#main-key".into(),
        QueueSettings {
            max_attempts: 5,
            p2p_relay_fallback_secs: 1,
            ..queue_settings()
        },
    );
    queue
        .enqueue_activity(
            br#"{"id":"https://x.test/activities/mailboxed","type":"Create"}"#.to_vec(),
            vec![actor_url],
        )
        .await
        .unwrap();

    tokio::time::timeout(Duration::from_secs(20), async {
        stored.recv().await.unwrap();
        relayed.recv().await.unwrap();
    })
    .await
    .expect("the activity must be mailboxed first and relayed right after");
    let delivered = wait_until(
        || async {
            queue
                .stats()
                .await
                .map(|s| s.delivered == 1)
                .unwrap_or(false)
        },
        Duration::from_secs(5),
    )
    .await;
    stop.send(true).unwrap();
    assert!(delivered);
}

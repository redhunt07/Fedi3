/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Runs the statements shared by SQLite and PostgreSQL and compares the answers.
use super::tests::{test_cfg, test_db};
use super::*;
use fedi3_protocol::search::SearchQuery;

/// Replaces the current time in milliseconds, the only 13-digit numbers here.
fn hide_times(text: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in text.chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        out += if digits.len() == 13 { "NOW" } else { &digits };
        digits.clear();
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

/// Collects what each call returned. Current times are hidden, results are not.
#[derive(Default)]
struct Transcript(Vec<String>);

impl Transcript {
    fn add<T: std::fmt::Debug>(&mut self, call: &str, result: Result<T>) {
        let result = match result {
            Ok(value) => format!("{value:?}"),
            Err(_) => "error".to_string(),
        };
        self.0.push(format!("{call}: {}", hide_times(&result)));
    }
}

macro_rules! calls {
    ($db:ident, $log:ident; $($name:ident($($arg:expr),*);)*) => {
        $($log.add(concat!(stringify!($name), stringify!(($($arg),*))), $db.$name($($arg),*));)*
    };
}

fn note(id: &str, actor: &str, text: &str, tags: &[&str], at: i64) -> RelayNoteIndex {
    let tags: Vec<_> = tags
        .iter()
        .map(|tag| serde_json::json!({"type": "Hashtag", "name": format!("#{tag}")}))
        .collect();
    let json = serde_json::json!({
        "id": id, "type": "Note", "attributedTo": actor, "content": format!("<p>{text}</p>"),
        "to": ["https://www.w3.org/ns/activitystreams#Public"], "tag": tags,
        "published": format!("1970-01-01T00:00:{:02}.{:03}Z", at / 1000, at % 1000),
    });
    RelayNoteIndex {
        published_ms: Some(at),
        created_at_ms: at,
        ..note_to_index(&json).unwrap()
    }
}

fn exercise(db: &Db) -> Vec<String> {
    let mut log = Transcript::default();
    let mut open = test_cfg();
    open.allow_self_register = admin_settings::Switch::new(true);
    let mut closed = open.clone();
    closed.allow_self_register = admin_settings::Switch::new(false);
    let none = || None::<String>;
    let some = |v: &str| Some(v.to_string());
    let meta = AuditMeta {
        request_id: some("request"),
        correlation_id: None,
        user_agent: some("agent"),
    };
    let later = || now_ms() + 100_000;

    calls! { db, log;
        health_check();
        // Accounts and tokens.
        create_user("alice", "token-a");
        create_user("alice", "token-b");
        user_exists("alice");
        user_exists("nobody");
        verify_token("alice", "token-a");
        verify_token("alice", "token-b");
        verify_token("nobody", "token-a");
        verify_or_register(&open, "bob", "token-b");
        verify_or_register(&open, "bob", "wrong");
        verify_or_register(&closed, "carol", "token-c");
        set_disabled("bob", true);
        verify_or_register(&open, "bob", "token-b");
        verify_token("bob", "token-b");
        is_user_enabled("alice");
        is_user_enabled("bob");
        is_user_enabled("nobody");
        get_user("bob");
        get_user("nobody");
        list_users(10, 0);
        list_users(10, 1);
        count_users();
        count_users_total();
        list_local_usernames();
        rotate_token("alice", "token-2");
        verify_token("alice", "token-2");
        update_user_token("alice", "token-a");
        verify_token("alice", "token-a");
        // Moves and their notices.
        set_user_move("alice", "https://new.example/alice");
        get_user_move("alice");
        clear_user_move("alice");
        get_user_move("alice");
        upsert_move_notice("n1", "{}");
        has_move_notice("n1");
        has_move_notice("n2");
        list_recent_move_notices(60_000, 10);
        get_fanout_status("n1", "https://peer.example");
        record_fanout_attempt("n1", "https://peer.example", false);
        record_fanout_attempt("n1", "https://peer.example", true);
        get_fanout_status("n1", "https://peer.example");
        cleanup_move_notices(3600);
        // Relays and devices.
        upsert_relay("https://peer.example/", some("peer.example"), none(), some("key"));
        upsert_relay("https://peer.example", none(), some("{}"), some("other"));
        list_relays(10);
        get_relay_pubkey_b64("https://peer.example/");
        get_relay_pubkey_b64("https://none.example");
        relay_meta_set("relay_sync_last_ms:https://peer.example", "5");
        relay_meta_set("relay_sync_last_ms:https://peer.example", "7");
        relay_meta_get("relay_sync_last_ms:https://peer.example");
        relay_meta_get("missing");
        list_relay_sync_state();
        upsert_peer_seen("device");
        upsert_peer_seen("device");
        count_peers_seen_since(0);
        count_peers_seen_since(later());
        upsert_peer("https://peer.example");
        list_peers();
        mark_peer_seen("https://peer.example");
        list_peers();
        upsert_remote_user("dave", "https://peer.example");
        get_remote_user_relay("dave");
        delete_peer("https://peer.example");
        list_peers();
        get_remote_user_relay("dave");
        upsert_remote_user("dave", "https://peer.example");
        prune_remote_users(later());
        get_remote_user_relay("dave");
        // Moderation.
        upsert_relay_block("domain", "bad.example", Some("spam"), Some("admin"), None);
        upsert_relay_block("actor", "https://x.example/eve", None, None, Some(9));
        delete_relay_block("domain", "bad.example");
        list_relay_blocks();
        replace_user_blocks("alice", &["https://x.example/eve".to_string()], &["bad.example".to_string()]);
        list_user_blocks("alice");
        list_user_blocks("bob");
        insert_admin_audit("ban", Some("bob"), None, Some("127.0.0.1"), true, None, &meta);
        list_admin_audit(10, 0);
        // Copies shown while offline.
        upsert_actor_cache("alice", r#"{"id":"https://relay.example/users/alice","url":"https://relay.example/@alice"}"#);
        get_actor_cache("alice");
        get_actor_cache("bob");
        upsert_collection_cache("alice", "outbox", "[1]");
        upsert_collection_cache("alice", "outbox", "[2]");
        get_collection_cache("alice", "outbox");
        get_collection_cache("alice", "followers");
        upsert_outbox_index_state("alice", true);
        upsert_outbox_index_state("bob", false);
        get_outbox_index_state("alice");
        get_outbox_index_state("bob");
        get_outbox_index_state("nobody");
        count_outbox_indexed_since(0);
        // Media.
        user_media_bytes("alice");
        get_media_item("alice", "photo");
        delete_media_item("alice", "photo");
        list_user_media("alice");
        // Pairing and chat.
        upsert_user_identity("alice", "sealed");
        get_user_identity("alice");
        get_user_identity("bob");
        put_pair_session("code", "alice", "sealed", 5000);
        get_pair_session("code", 4000);
        get_pair_session("code", 6000);
        shorten_pair_session("code", 4500);
        get_pair_session("code", 4600);
        prune_pair_sessions(9000);
        insert_chat_spool("alice", "one");
        insert_chat_spool("alice", "two");
        prune_chat_spool(0);
        // Signals and duplicates.
        insert_webrtc_signal("s1", "device", None, "alice", "call", "offer", "{}");
        insert_webrtc_signal("s1", "device", Some("bob"), "alice", "call", "answer", "{}");
        count_webrtc_signals("device", "alice");
        list_webrtc_signals("device", "bob", 10);
        list_webrtc_signals("device", "eve", 10);
        delete_webrtc_signals("device", "eve", &["s1".to_string()]);
        delete_webrtc_signals("device", "bob", &["s1".to_string()]);
        count_webrtc_signals("device", "alice");
        insert_inbox_dedupe("activity", "alice");
        insert_inbox_dedupe("activity", "alice");
        delete_inbox_dedupe("activity", "alice");
        insert_inbox_dedupe("activity", "alice");
        // Queue for offline users.
        enqueue_spool(&open, "alice", "POST", "/_fedi3/chat/inbox", "", &[], "e30=", 2);
        spool_stats("alice");
        spool_stats("bob");
        account_key("alice");
        bind_account_key("alice", "https://relay.example/users/alice", "pem");
        account_key("alice");
        account_cursor("alice");
        notification_cursor("alice");
        forward_receipt_rows(None, 0, 10);
    }

    let messages = db.chat_spool_after("alice", 0, 10).unwrap();
    log.add(
        "chat_spool_after",
        Ok(messages.iter().map(|m| m.1.clone()).collect::<Vec<_>>()),
    );
    log.add(
        "chat_spool_after last",
        db.chat_spool_after("alice", messages[1].0, 10),
    );
    let item = db.list_spool("alice", 10).unwrap().remove(0);
    log.add(
        "list_spool",
        Ok((
            &item.path,
            &item.headers_json,
            &item.body_b64,
            item.attempts,
        )),
    );
    let stats = |db: &Db| {
        db.spool_delivery_stats("alice")
            .map(|s| (s.retained, s.pending, s.delivered, s.due))
    };
    log.add("spool_delivery_stats", stats(db));
    log.add(
        "record failure",
        db.record_spool_attempt(item.id, Some(401), Some("no"), later(), false),
    );
    log.add("after failure", stats(db));
    log.add("rearm", db.rearm_spool_dispatch("alice"));
    log.add("after rearm", stats(db));
    log.add("defer", db.defer_spool_dispatch(item.id));
    log.add("after defer", stats(db));
    log.add(
        "record delivery",
        db.record_spool_attempt(item.id, Some(200), None, 0, true),
    );
    log.add("after delivery", stats(db));

    // Search. The names keep the order by date the same on both databases.
    for (i, (id, text, tags)) in [
        ("n1", "a cat sleeps", vec!["cats"]),
        ("n2", "a dog barks", vec!["dogs", "pets"]),
        ("n3", "another cat runs", vec!["cats", "pets"]),
    ]
    .into_iter()
    .enumerate()
    {
        let added = note(id, "https://x.example/bob", text, &tags, 1000 + i as i64);
        log.add("upsert_relay_note", db.upsert_relay_note(&added, false));
    }
    for q in [
        "",
        "cat",
        "#cats",
        "#pets",
        "#pet",
        "zebra",
        "a cat",
        "CAT run",
        "\"cat runs\"",
        "\"cat sleeps\" -another",
        "cat -sleeps",
        "from:bob",
        "from:@bob@x.example cat",
        "from:bob@y.example",
        "from:bo",
        "after:1970-01-01 before:1970-01-02 #cats",
        "after:1970-01-02",
        "has:link",
        "100%",
        "& !",
    ] {
        for (limit, cursor, since) in [
            (10, None, None),
            (1, None, None),
            (10, Some(1002), None),
            (10, None, Some(1000)),
        ] {
            for total in [
                SearchTotalMode::Exact,
                SearchTotalMode::Approx,
                SearchTotalMode::None,
            ] {
                log.add(
                    &format!("search_relay_notes {q:?} {limit} {cursor:?} {since:?} {total:?}"),
                    db.search_relay_notes(&SearchQuery::parse(q), limit, cursor, since, total),
                );
            }
        }
    }
    calls! { db, log;
        list_relay_notes_sync(10, None, None);
        list_relay_notes_sync(2, None, Some(1002));
        list_relay_notes_sync(2, Some(1000), None);
        search_relay_tags("ca", 10);
        search_relay_tags("", 10);
        create_user("alina", "token");
        create_user("bot%", "token");
        upsert_peer_directory("p1", "alfred", "https://y.example/users/alfred");
        list_peer_directory("alf", 10);
        list_recent_peer_directory("alf", 10, 0);
        touch_peer_directory(&["p1".to_string(), "nobody".to_string()]);
        upsert_relay_user_directory("alan", "https://z.example/users/alan", "https://z.example");
        list_relay_user_directory("al", 10);
    }
    let _ = db.upsert_actor_cache(
        "mrossi",
        "{\"id\":\"https://relay.example/users/mrossi\",\"name\":\"Mario Rossi\",\"summary\":\"climber\"}",
    );
    let _ = db.upsert_actor_cache("noid", "{\"name\":\"al without id\"}");
    for (q, limit, cursor) in [
        ("al", 10, None),
        ("al", 1, None),
        ("ALI", 10, None),
        ("al", 10, Some(5)),
        ("noid", 10, None),
        ("mario ros", 10, None),
        ("climber", 10, None),
        ("t%", 10, None),
        ("bob", 10, None),
        ("", 50, None),
    ] {
        for total in [
            SearchTotalMode::Exact,
            SearchTotalMode::Approx,
            SearchTotalMode::None,
        ] {
            // Accounts created in the same millisecond have no fixed order.
            let page = db
                .search_relay_users(q, limit, cursor, "https://relay.example", total)
                .map(|mut page| {
                    page.items.sort();
                    page
                });
            log.add(
                &format!("search_relay_users {q:?} {limit} {cursor:?} {total:?}"),
                page,
            );
        }
    }
    calls! { db, log;
        cleanup_relay_notes(3600);
        list_relay_notes_sync(10, None, None);
        cleanup_peer_directory(1);
        cleanup_webrtc_signals(3600);
        cleanup_admin_audit(3600);
        cleanup_peer_registry(3600);
        cleanup_relay_registry(3600);
        cleanup_relay_user_directory(3600);
        cleanup_inbox_dedupe(3600);
    }
    log.0
}

#[test]
fn shared_statements_answer_as_expected_on_sqlite() {
    let (db, _dir) = test_db();
    let log = exercise(&db);
    let answer = |call: &str| {
        let line = log.iter().find(|line| line.starts_with(call)).unwrap();
        line[call.len()..].trim_start_matches(": ").to_string()
    };
    assert!(
        log.iter()
            .all(|line| !line.ends_with(": error") || line.starts_with("verify_or_register")),
        "{log:#?}"
    );
    assert_eq!(answer("set_disabled"), "(\"bob\", true): ()");
    assert_eq!(
        answer("get_fanout_status(\"n1\""),
        ", \"https://peer.example\"): None"
    );
    let found = |q: &str| {
        let page = answer(&format!("search_relay_notes {q:?} 10 None None Exact"));
        ["n1", "n2", "n3"].map(|id| page.contains(&format!("\\\"id\\\":\\\"{id}\\\"")))
    };
    assert!(answer("search_relay_notes \"cat\" 10 None None Exact").contains("total: 2"));
    assert_eq!(found(""), [true, true, true]);
    assert_eq!(found("cat"), [true, false, true]);
    assert_eq!(found("#pets"), [false, true, true]);
    assert_eq!(found("#pet"), [false, false, false]);
    assert_eq!(found("CAT run"), [false, false, true]);
    assert_eq!(found("\"cat sleeps\" -another"), [true, false, false]);
    assert_eq!(found("cat -sleeps"), [false, false, true]);
    assert_eq!(found("from:@bob@x.example cat"), [true, false, true]);
    assert_eq!(found("from:bob@y.example"), [false, false, false]);
    assert_eq!(found("from:bo"), [false, false, false]);
    assert_eq!(
        found("after:1970-01-01 before:1970-01-02 #cats"),
        [true, false, true]
    );
    assert_eq!(found("has:link"), [false, false, false]);
    // One note for each page, and no page after the last note.
    let first = answer("search_relay_notes \"cat\" 1 None None None");
    assert!(
        first.contains("n3") && first.contains("next: Some(\"1002\")"),
        "{first}"
    );
    let last = answer("search_relay_notes \"cat\" 10 Some(1002) None None");
    assert!(
        last.contains("n1") && !last.contains("n3") && last.contains("next: None"),
        "{last}"
    );
    assert!(answer("search_relay_users \"ALI\" 10 None Exact").contains("alina"));
    // The name a person shows is searched, the rest of the profile is not.
    assert!(answer("search_relay_users \"mario ros\" 10 None Exact").contains("mrossi"));
    assert!(!answer("search_relay_users \"climber\" 10 None Exact").contains("mrossi"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
async fn postgres_shared_statements_match_sqlite() {
    let (postgres, sqlite) = tokio::task::spawn_blocking(|| {
        let (sqlite, _dir) = test_db();
        let (mut postgres, _pg_dir) = test_db();
        postgres.driver = DbDriver::Postgres;
        postgres.db_url = Some(std::env::var("FEDI3_TEST_POSTGRES_URL").unwrap());
        postgres.pg_pool = OnceLock::new();
        postgres.init().unwrap();
        (exercise(&postgres), exercise(&sqlite))
    })
    .await
    .unwrap();
    for (postgres, sqlite) in postgres.iter().zip(&sqlite) {
        assert_eq!(postgres, sqlite);
    }
}

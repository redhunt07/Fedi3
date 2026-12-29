// Regression fixtures use only disposable databases and simulated tunnels.
async fn spool_test_tunnel(state: &AppState) -> mpsc::Receiver<TunnelRequest> {
    let (tx, rx) = mpsc::channel(10);
    install_tunnel(
        state,
        "alice".into(),
        TunnelHandle {
            tx,
            conn_id: 1,
            inflight: Arc::new(RwLock::new(HashMap::new())),
        },
    )
    .await;
    let mut headers = HeaderMap::new();
    headers.insert("sec-websocket-key", "fixture-nonce".parse().unwrap());
    headers.insert("x-fedi3-spool-envelope", "2".parse().unwrap());
    spool_pull::register(state, "alice", 1, &headers).await;
    rx
}
fn spool_test_reply(request: TunnelRequest, status: u16) {
    request
        .resp_tx
        .send(RelayHttpResponse {
            id: request.id,
            status,
            headers: vec![],
            body_b64: B64.encode(b"fixture"),
        })
        .ok()
        .unwrap();
}

#[tokio::test]
async fn spool_old_original_delivered_and_retained_instead_of_expired() {
    let (state, dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    let conn = Connection::open(dir.join("state.db")).unwrap();
    conn.execute("INSERT INTO inbox_spool(username,created_at_ms,method,path,query,headers_json,body_b64,body_len) VALUES('alice',0,'POST','/inbox','','[]','e30=',2)",[]).unwrap();
    assert_eq!(state.db.cleanup_spool(1).await.unwrap(), 0);
    let mut rx = spool_test_tunnel(&state).await;
    let replay = tokio::spawn(flush_spool_for_user(state.clone(), "alice".into()));
    let request = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(request.req.body_b64, "e30=");
    spool_test_reply(request, 202);
    replay.await.unwrap();
    let stats = state.db.spool_delivery_stats("alice").await.unwrap();
    assert_eq!((stats.retained, stats.pending, stats.delivered), (1, 0, 1));
    assert!(state.db.list_spool("alice", 10).await.unwrap().is_empty());
    assert_eq!(
        conn.query_row("SELECT body_b64 FROM inbox_spool", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "e30="
    );
    state.shutdown.cancel();
}

#[tokio::test]
async fn spool_rejection_does_not_block_next_message_or_create_nested_copies() {
    let (state, dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    for (path, body) in [
        ("/first", b"first".as_slice()),
        ("/second", b"second".as_slice()),
    ] {
        state
            .db
            .enqueue_spool(
                &state.cfg,
                "alice",
                "POST",
                path,
                "signed=query",
                &[("signature".into(), "unaltered".into())],
                &B64.encode(body),
                body.len() as i64,
            )
            .await
            .unwrap();
    }
    let mut rx = spool_test_tunnel(&state).await;
    let replay = tokio::spawn(flush_spool_for_user(state.clone(), "alice".into()));
    let first = rx.recv().await.unwrap();
    assert_eq!(first.req.path, "/first");
    spool_test_reply(first, 400);
    let second = rx.recv().await.unwrap();
    assert_eq!(second.req.path, "/second");
    assert_eq!(second.req.query, "signed=query");
    assert!(second
        .req
        .headers
        .contains(&("signature".into(), "unaltered".into())));
    spool_test_reply(second, 202);
    replay.await.unwrap();
    let stats = state.db.spool_delivery_stats("alice").await.unwrap();
    assert_eq!(
        (stats.retained, stats.pending, stats.delivered, stats.due),
        (2, 1, 1, 0)
    );
    // Force the rejected original due again, then exercise a retryable failure.
    let conn = Connection::open(dir.join("state.db")).unwrap();
    conn.execute(
        "UPDATE inbox_spool_delivery SET next_attempt_ms=0 WHERE delivered_at_ms IS NULL",
        [],
    )
    .unwrap();
    let replay = tokio::spawn(flush_spool_for_user(state.clone(), "alice".into()));
    spool_test_reply(rx.recv().await.unwrap(), 503);
    replay.await.unwrap();
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM inbox_spool", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        conn.query_row(
            "SELECT attempts FROM inbox_spool_delivery WHERE delivered_at_ms IS NULL",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        2
    );
    state.shutdown.cancel();
}

#[tokio::test]
async fn spool_encrypted_replay_failure_retains_exact_original_and_single_worker() {
    let (state, dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    let headers = vec![
        (SPOOL_ENC_HEADER.into(), SPOOL_ENC_ALG.into()),
        (SPOOL_ENC_KEY.into(), "opaque-key".into()),
        (SPOOL_ENC_NONCE.into(), "opaque-nonce".into()),
    ];
    state
        .db
        .enqueue_spool(
            &state.cfg,
            "alice",
            "POST",
            "/_fedi3/chat/inbox",
            "",
            &headers,
            "b3BhcXVl",
            6,
        )
        .await
        .unwrap();
    let mut rx = spool_test_tunnel(&state).await;
    let replay = tokio::spawn(flush_spool_for_user(state.clone(), "alice".into()));
    let request = rx.recv().await.unwrap();
    assert_eq!(request.req.path, "/_fedi3/spool/envelope");
    let envelope: serde_json::Value =
        serde_json::from_slice(&B64.decode(&request.req.body_b64).unwrap()).unwrap();
    assert_eq!(envelope["body_b64"], "b3BhcXVl");
    assert_eq!(envelope["key_b64"], "opaque-key");
    flush_spool_for_user(state.clone(), "alice".into()).await;
    assert!(rx.try_recv().is_err());
    spool_test_reply(request, 500);
    replay.await.unwrap();
    let conn = Connection::open(dir.join("state.db")).unwrap();
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM inbox_spool", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM (SELECT * FROM inbox_spool EXCEPT SELECT * FROM inbox_spool_ledger)",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    state.shutdown.cancel();
}

#[test]
fn spool_durable_ledger_reopens_restores_legacy_delete_and_honors_owner_erasure() {
    let (db, _dir) = test_db();
    db.create_user("alice", "spool-test-token").unwrap();
    db.enqueue_spool(&test_cfg(), "alice", "POST", "/inbox", "", &[], "e30=", 2)
        .unwrap();
    let id = db.list_spool("alice", 10).unwrap()[0].id;
    db.record_spool_attempt(id, Some(503), Some("offline"), now_ms() + 60_000, false)
        .unwrap();
    db.open_sqlite_conn()
        .unwrap()
        .execute("DELETE FROM inbox_spool", [])
        .unwrap();
    db.init_spool_delivery().unwrap();
    db.init_spool_delivery().unwrap();
    assert_eq!(db.spool_stats("alice").unwrap(), (1, 2));
    assert!(db.list_spool("alice", 10).unwrap().is_empty());
    db.record_spool_attempt(id, Some(202), None, 0, true)
        .unwrap();
    db.record_spool_attempt(id, Some(500), Some("late failure"), 0, false)
        .unwrap();
    assert_eq!(db.spool_stats("alice").unwrap(), (0, 0));
    assert_eq!(db.spool_delivery_stats("alice").unwrap().retained, 1);
    db.delete_user("alice").unwrap();
    db.init_spool_delivery().unwrap();
    for table in ["inbox_spool", "inbox_spool_ledger", "inbox_spool_delivery"] {
        assert_eq!(
            db.open_sqlite_conn()
                .unwrap()
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn spool_retry_backoff_is_bounded_and_defers_recipient_rejections() {
    assert_eq!(spool_delivery::retry_delay_ms(0, 503), 15_000);
    assert_eq!(spool_delivery::retry_delay_ms(0, 400), 300_000);
    assert_eq!(spool_delivery::retry_delay_ms(i64::MAX, 503), 3_600_000);
}

#[tokio::test]
async fn spool_waits_for_client_pull_and_skips_corrupt_original() {
    let (state, dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    for body in ["invalid base64!", "e30="] {
        state
            .db
            .enqueue_spool(&state.cfg, "alice", "POST", "/inbox", "", &[], body, 2)
            .await
            .unwrap();
    }
    let conn = Connection::open(dir.join("state.db")).unwrap();
    conn.execute("UPDATE inbox_spool SET created_at_ms=0", [])
        .unwrap();
    assert_eq!(
        state
            .db
            .pending_push_users("".into(), now_ms())
            .await
            .unwrap(),
        vec!["alice".to_string()]
    );
    let mut rx = spool_test_tunnel(&state).await;
    assert!(
        rx.try_recv().is_err(),
        "no unsolicited replay before client demand"
    );
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "Bearer spool-test-token".parse().unwrap());
    let response = spool_pull::handle(
        State(state.clone()),
        ConnectInfo("127.0.0.1:1234".parse().unwrap()),
        headers,
        axum::Json(
            serde_json::from_value(
                serde_json::json!({"user":"alice","tunnel_nonce":"fixture-nonce"}),
            )
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let request = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(request.req.body_b64, "e30=");
    spool_test_reply(request, 202);
    for _ in 0..100 {
        if state
            .db
            .spool_delivery_stats("alice")
            .await
            .unwrap()
            .delivered
            == 1
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let stats = state.db.spool_delivery_stats("alice").await.unwrap();
    assert_eq!(
        (stats.retained, stats.pending, stats.delivered, stats.due),
        (2, 1, 1, 0)
    );
    state.shutdown.cancel();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
async fn postgres_spool_delivery_persists_and_preserves_originals() {
    tokio::task::spawn_blocking(|| {
        let (mut db, _dir) = test_db();
        db.driver = DbDriver::Postgres;
        db.db_url = Some(std::env::var("FEDI3_TEST_POSTGRES_URL").unwrap());
        db.pg_pool = OnceLock::new();
        db.init().unwrap();
        db.create_user("durable-spool-test", "spool-test-token")
            .unwrap();
        db.enqueue_spool(
            &test_cfg(),
            "durable-spool-test",
            "POST",
            "/_fedi3/chat/inbox",
            "signed=query",
            &[("signature".into(), "unaltered".into())],
            "e30=",
            2,
        )
        .unwrap();
        let id = db.list_spool("durable-spool-test", 10).unwrap()[0].id;
        db.defer_spool_dispatch(id).unwrap();
        assert!(db.list_spool("durable-spool-test", 10).unwrap().is_empty());
        db.rearm_spool_dispatch("durable-spool-test").unwrap();
        assert_eq!(db.list_spool("durable-spool-test", 10).unwrap().len(), 1);
        db.record_spool_attempt(id, Some(503), Some("offline"), now_ms() + 60_000, false)
            .unwrap();
        assert!(db.list_spool("durable-spool-test", 10).unwrap().is_empty());
        let stats = db.spool_delivery_stats("durable-spool-test").unwrap();
        assert_eq!((stats.retained, stats.pending, stats.due), (1, 1, 0));
        db.open_pg_conn()
            .unwrap()
            .execute("DELETE FROM inbox_spool WHERE id=$1", &[&id])
            .unwrap();
        db.init_spool_delivery().unwrap();
        assert_eq!(db.spool_stats("durable-spool-test").unwrap(), (1, 2));
        db.record_spool_attempt(id, Some(202), None, 0, true)
            .unwrap();
        db.record_spool_attempt(id, Some(500), Some("late rejection"), 0, false)
            .unwrap();
        db.init_spool_delivery().unwrap();
        assert_eq!(db.spool_stats("durable-spool-test").unwrap(), (0, 0));
        assert_eq!(
            db.spool_delivery_stats("durable-spool-test")
                .unwrap()
                .delivered,
            1
        );
        db.delete_user("durable-spool-test").unwrap();
        assert_eq!(
            db.open_pg_conn()
                .unwrap()
                .query_one(
                    "SELECT COUNT(*) FROM inbox_spool_ledger WHERE username='durable-spool-test'",
                    &[]
                )
                .unwrap()
                .get::<_, i64>(0),
            0
        );
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn spool_legacy_undecryptable_200_does_not_mark_delivery_completed() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    state
        .db
        .enqueue_spool(&state.cfg, "alice", "POST", "/inbox", "", &[], "e30=", 2)
        .await
        .unwrap();
    let mut rx = spool_test_tunnel(&state).await;
    let replay = tokio::spawn(flush_spool_for_user(state.clone(), "alice".into()));
    let request = rx.recv().await.unwrap();
    request
        .resp_tx
        .send(RelayHttpResponse {
            id: request.id,
            status: 200,
            headers: vec![],
            body_b64: B64.encode(b"undecryptable"),
        })
        .ok()
        .unwrap();
    replay.await.unwrap();
    let stats = state.db.spool_delivery_stats("alice").await.unwrap();
    assert_eq!(
        (stats.retained, stats.pending, stats.delivered, stats.due),
        (1, 1, 0, 0)
    );
    state.shutdown.cancel();
}

#[tokio::test]
async fn spool_pull_rejects_missing_auth_wrong_nonce_and_other_accounts() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    state
        .db
        .create_user("bob", "other-spool-test-token")
        .await
        .unwrap();
    state
        .db
        .enqueue_spool(&state.cfg, "alice", "POST", "/inbox", "", &[], "e30=", 2)
        .await
        .unwrap();
    let mut rx = spool_test_tunnel(&state).await;
    for (user, token, nonce, status) in [
        ("alice", None, "fixture-nonce", 401),
        ("alice", Some("spool-test-token"), "wrong", 409),
        ("bob", Some("other-spool-test-token"), "fixture-nonce", 409),
    ] {
        let mut headers = HeaderMap::new();
        if let Some(token) = token {
            headers.insert("authorization", format!("Bearer {token}").parse().unwrap());
        }
        let response = spool_pull::handle(
            State(state.clone()),
            ConnectInfo("127.0.0.1:1234".parse().unwrap()),
            headers,
            axum::Json(
                serde_json::from_value(serde_json::json!({"user":user,"tunnel_nonce":nonce}))
                    .unwrap(),
            ),
        )
        .await;
        assert_eq!(response.status().as_u16(), status);
    }
    assert!(rx.try_recv().is_err());
    assert_eq!(state.db.spool_stats("alice").await.unwrap(), (1, 2));
    state.shutdown.cancel();
}

#[tokio::test]
async fn spool_pull_pins_requesting_device_instead_of_latest_paired_tunnel() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    state
        .db
        .enqueue_spool(&state.cfg, "alice", "POST", "/inbox", "", &[], "e30=", 2)
        .await
        .unwrap();
    let mut first = spool_test_tunnel(&state).await;
    let (tx, mut second) = mpsc::channel(10);
    install_tunnel(
        &state,
        "alice".into(),
        TunnelHandle {
            tx,
            conn_id: 2,
            inflight: Arc::new(RwLock::new(HashMap::new())),
        },
    )
    .await;
    spool_pull::register(&state, "alice", 2, &HeaderMap::new()).await;
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "Bearer spool-test-token".parse().unwrap());
    let response = spool_pull::handle(
        State(state.clone()),
        ConnectInfo("127.0.0.1:1234".parse().unwrap()),
        headers,
        axum::Json(
            serde_json::from_value(
                serde_json::json!({"user":"alice","tunnel_nonce":"fixture-nonce"}),
            )
            .unwrap(),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let request = tokio::time::timeout(Duration::from_secs(5), first.recv())
        .await
        .unwrap()
        .unwrap();
    spool_test_reply(request, 202);
    assert!(second.try_recv().is_err());
    state.shutdown.cancel();
}

#[tokio::test]
async fn legacy_chat_dispatch_401_is_parked_without_attempt_and_rearmed_by_new_core() {
    let (state, dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    let headers = vec![
        (SPOOL_ENC_HEADER.into(), SPOOL_ENC_ALG.into()),
        (SPOOL_ENC_KEY.into(), "opaque-key".into()),
        (SPOOL_ENC_NONCE.into(), "opaque-nonce".into()),
    ];
    state
        .db
        .enqueue_spool(
            &state.cfg,
            "alice",
            "POST",
            "/_fedi3/chat/inbox",
            "",
            &headers,
            "b3BhcXVl",
            6,
        )
        .await
        .unwrap();
    let mut rx = spool_test_tunnel(&state).await;
    let target = state.tunnels.read().await["alice"].clone();
    spool_delivery::flush_selected(state.clone(), "alice".into(), target, 1).await;
    assert!(rx.try_recv().is_err());
    let conn = Connection::open(dir.join("state.db")).unwrap();
    let (attempts, error): (i64, String) = conn
        .query_row(
            "SELECT attempts,last_error FROM inbox_spool_delivery",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(attempts, 0);
    assert_eq!(error, "recipient_requires_spool_dispatch_v2");
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "Bearer spool-test-token".parse().unwrap());
    spool_pull::handle(
        State(state.clone()),
        ConnectInfo("127.0.0.1:1234".parse().unwrap()),
        headers,
        axum::Json(
            serde_json::from_value(
                serde_json::json!({"user":"alice","tunnel_nonce":"fixture-nonce"}),
            )
            .unwrap(),
        ),
    )
    .await;
    let request = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(request.req.path, "/_fedi3/spool/envelope");
    spool_test_reply(request, 202);
    state.shutdown.cancel();
}

#[tokio::test]
async fn one_spool_pull_empties_the_queue_in_order_and_repeated_ones_change_nothing() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    for n in 0..25 {
        let query = format!("?n={n}");
        state
            .db
            .enqueue_spool(&state.cfg, "alice", "POST", "/inbox", &query, &[], "e30=", 2)
            .await
            .unwrap();
    }
    let mut rx = spool_test_tunnel(&state).await;
    let request = || {
        axum::Json(
            serde_json::from_value(
                serde_json::json!({"user":"alice","tunnel_nonce":"fixture-nonce"}),
            )
            .unwrap(),
        )
    };
    let headers = || {
        let mut h = HeaderMap::new();
        h.insert("authorization", "Bearer spool-test-token".parse().unwrap());
        h
    };
    let peer = || ConnectInfo("127.0.0.1:1234".parse().unwrap());
    assert_eq!(
        spool_pull::handle(State(state.clone()), peer(), headers(), request())
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    let first = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        spool_pull::handle(State(state.clone()), peer(), headers(), request())
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    assert_eq!(first.req.query, "?n=0");
    spool_test_reply(first, 202);
    for n in 1..25 {
        let next = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(next.req.query, format!("?n={n}"));
        spool_test_reply(next, 202);
    }
    for _ in 0..100 {
        if state
            .db
            .spool_delivery_stats("alice")
            .await
            .unwrap()
            .delivered
            == 25
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let stats = state.db.spool_delivery_stats("alice").await.unwrap();
    assert_eq!(
        (stats.retained, stats.pending, stats.delivered),
        (25, 0, 25)
    );
    assert!(rx.try_recv().is_err());
    state.shutdown.cancel();
}

/// Three requests: one delivered 40 days ago, one delivered now, one waiting since 1970.
fn check_delivered_spool_expiry(db: &Db) {
    const USER: &str = "expiry-test";
    db.create_user(USER, "expiry-test-token").unwrap();
    for query in ["old", "recent", "waiting"] {
        db.enqueue_spool(&test_cfg(), USER, "POST", "/inbox", query, &[], "e30=", 2)
            .unwrap();
    }
    let ids: Vec<i64> = db
        .list_spool(USER, 10)
        .unwrap()
        .iter()
        .map(|item| item.id)
        .collect();
    for id in &ids[..2] {
        db.record_spool_attempt(*id, Some(202), None, 0, true)
            .unwrap();
    }
    let forty_days_ago = now_ms() - 40 * 86_400_000;
    db.execute(
        "UPDATE inbox_spool_delivery SET delivered_at_ms=?1 WHERE id=?2",
        &[&forty_days_ago, &ids[0]],
    )
    .unwrap();
    db.execute(
        "UPDATE inbox_spool SET created_at_ms=0 WHERE id=?1",
        &[&ids[2]],
    )
    .unwrap();
    let counts = || {
        // A restart must not bring an expired request back.
        db.init_spool_delivery().unwrap();
        let stats = db.spool_delivery_stats(USER).unwrap();
        let copies = ["inbox_spool", "inbox_spool_ledger", "inbox_spool_delivery"].map(|table| {
            db.count(
                &format!("SELECT COUNT(*) FROM {table} WHERE id BETWEEN ?1 AND ?2"),
                &[&ids[0], &ids[2]],
            )
            .unwrap()
        });
        (stats.pending, stats.delivered, copies)
    };

    assert_eq!(db.cleanup_spool(0).unwrap(), 0);
    assert_eq!(db.cleanup_spool(41).unwrap(), 0);
    assert_eq!(counts(), (1, 2, [3, 3, 3]));
    assert_eq!(db.cleanup_spool(30).unwrap(), 1);
    assert_eq!(counts(), (1, 1, [2, 2, 2]));
    assert_eq!(db.cleanup_spool(u64::MAX).unwrap(), 0);
    assert_eq!(db.list_spool(USER, 10).unwrap()[0].query, "waiting");
}

#[test]
fn only_old_delivered_requests_expire() {
    let (db, _dir) = test_db();
    check_delivered_spool_expiry(&db);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
async fn postgres_only_old_delivered_requests_expire() {
    tokio::task::spawn_blocking(|| {
        let (mut db, _dir) = test_db();
        db.driver = DbDriver::Postgres;
        db.db_url = Some(std::env::var("FEDI3_TEST_POSTGRES_URL").unwrap());
        db.pg_pool = OnceLock::new();
        db.init().unwrap();
        check_delivered_spool_expiry(&db);
    })
    .await
    .unwrap();
}

/// A queue written before the delivery table knew owner and size, also after a rollback.
fn check_queue_of_an_earlier_version(db: &Db, drop_new_columns: impl Fn(&Db)) {
    const USER: &str = "earlier-version-test";
    db.create_user(USER, "earlier-version-token").unwrap();
    for query in ["delivered", "waiting"] {
        db.enqueue_spool(&test_cfg(), USER, "POST", "/inbox", query, &[], "e30=", 2)
            .unwrap();
    }
    let delivered = db.list_spool(USER, 10).unwrap()[0].id;
    db.record_spool_attempt(delivered, Some(202), None, 0, true)
        .unwrap();
    drop_new_columns(db);
    db.init_spool_delivery().unwrap();
    assert_eq!(db.spool_stats(USER).unwrap(), (1, 2));
    let waiting = db.list_spool(USER, 10).unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].query, "waiting");
    // The rows written from now on are complete too.
    db.enqueue_spool(&test_cfg(), USER, "POST", "/inbox", "new", &[], "e30=", 5)
        .unwrap();
    assert_eq!(db.spool_stats(USER).unwrap(), (2, 7));
}

#[test]
fn spool_queue_of_an_earlier_version_is_kept() {
    let (db, _dir) = test_db();
    check_queue_of_an_earlier_version(&db, |db| {
        db.open_sqlite_conn()
            .unwrap()
            .execute_batch(
                "DROP INDEX spool_delivery_pending; DROP TRIGGER spool_preserve_insert;
                 ALTER TABLE inbox_spool_delivery DROP COLUMN username;
                 ALTER TABLE inbox_spool_delivery DROP COLUMN body_len;",
            )
            .unwrap();
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
async fn postgres_spool_delivery_of_an_earlier_version_is_kept() {
    tokio::task::spawn_blocking(|| {
        let (mut db, _dir) = test_db();
        db.driver = DbDriver::Postgres;
        db.db_url = Some(std::env::var("FEDI3_TEST_POSTGRES_URL").unwrap());
        db.pg_pool = OnceLock::new();
        db.init().unwrap();
        check_queue_of_an_earlier_version(&db, |db| {
            db.open_pg_conn()
                .unwrap()
                .batch_execute(
                    "ALTER TABLE inbox_spool_delivery DROP COLUMN username, DROP COLUMN body_len",
                )
                .unwrap();
        });
        let timeout: String = db
            .query_one("SELECT current_setting('statement_timeout')", &[], |r| r.get(0))
            .unwrap();
        assert_eq!(timeout, "1min");
    })
    .await
    .unwrap();
}

// A message queued in the clear (its recipient's key was unknown when it arrived) must be
// re-wrapped into the wait-time-carrying envelope on replay, so a signature made hours ago
// is accepted by the receiving core instead of looping on "date invalid" (401). Before the
// fix the relay forwarded it raw to /inbox with its stale Date and no wait time.
#[tokio::test]
async fn spool_cleartext_item_rewrapped_with_wait_time_on_replay() {
    let (state, dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    let conn = Connection::open(dir.join("state.db")).unwrap();
    // Bind alice's account key: the relay encrypts the cleartext item to it on replay.
    let private_pem = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    let public_pem = fedi3_protocol::crypto::rsa_public_pem(&private_pem).unwrap();
    conn.execute(
        "INSERT INTO account_keys(username,actor,pem) VALUES('alice','https://self.example/users/alice',?1)",
        rusqlite::params![public_pem],
    )
    .unwrap();
    // A cleartext inbox item queued two hours ago (well past the 300s base skew), no spool
    // headers, carrying an original Date header.
    let created = now_ms() - 2 * 3600 * 1000;
    conn.execute(
        "INSERT INTO inbox_spool(username,created_at_ms,method,path,query,headers_json,body_b64,body_len) \
         VALUES('alice',?1,'POST','/inbox','','[[\"Date\",\"Wed, 24 Dec 2026 00:00:00 GMT\"]]','aGVsbG8=',5)",
        rusqlite::params![created],
    )
    .unwrap();

    let mut rx = spool_test_tunnel(&state).await;
    let replay = tokio::spawn(flush_spool_for_user(state.clone(), "alice".into()));
    let request = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();

    // Delivered as an envelope that carries the wait time, not raw to /inbox.
    assert_eq!(request.req.path, "/_fedi3/spool/envelope");
    let envelope: serde_json::Value =
        serde_json::from_slice(&B64.decode(&request.req.body_b64).unwrap()).unwrap();
    assert_eq!(envelope["spooled_at_ms"].as_i64().unwrap(), created);
    assert_eq!(envelope["path"], "/inbox");
    assert!(!envelope["key_b64"].as_str().unwrap().is_empty());
    // The body is now ciphertext, no longer the stored plaintext.
    assert_ne!(envelope["body_b64"].as_str().unwrap(), "aGVsbG8=");
    // The original Date header is preserved for the recipient to verify.
    assert!(envelope["headers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|h| h[0] == "Date"));
    spool_test_reply(request, 202);
    replay.await.unwrap();
    state.shutdown.cancel();
}

// Without a recipient key the relay cannot encrypt, so it still forwards the stored request
// verbatim rather than dropping it.
#[tokio::test]
async fn spool_cleartext_item_without_key_forwarded_verbatim() {
    let (state, dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "spool-test-token")
        .await
        .unwrap();
    let conn = Connection::open(dir.join("state.db")).unwrap();
    conn.execute(
        "INSERT INTO inbox_spool(username,created_at_ms,method,path,query,headers_json,body_b64,body_len) \
         VALUES('alice',0,'POST','/inbox','','[]','aGVsbG8=',5)",
        [],
    )
    .unwrap();

    let mut rx = spool_test_tunnel(&state).await;
    let replay = tokio::spawn(flush_spool_for_user(state.clone(), "alice".into()));
    let request = tokio::time::timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(request.req.path, "/inbox");
    assert_eq!(request.req.body_b64, "aGVsbG8=");
    spool_test_reply(request, 202);
    replay.await.unwrap();
    state.shutdown.cancel();
}

#[test]
fn a_body_is_sealed_to_the_hybrid_key_when_the_account_publishes_one() {
    use fedi3_protocol::hybrid;
    const PEM: &str = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/public.pem");
    let key = hybrid::DecapsulationKey::from([9u8; 32]);
    let public = hybrid::public_key(&key);
    let actor = |bundle: serde_json::Value| {
        serde_json::json!({
            "publicKey": {"publicKeyPem": PEM},
            "endpoints": {"fedi3ChatBundle": bundle},
        })
        .to_string()
    };

    // A core from 1.0 on: the RSA key of the account is not used at all.
    let with_key = actor(serde_json::json!({
        "pq": {"alg": hybrid::ALG, "public_b64": B64.encode(&public)},
    }));
    let key_of = SpoolKey::of_actor(&with_key).unwrap();
    assert!(matches!(key_of, SpoolKey::Hybrid(_)));
    let sealed = encrypt_spool_body(&key_of, b"followers only").unwrap();
    assert_eq!(sealed.alg, SPOOL_ENC_ALG);
    assert_eq!(sealed.alg, "aes256gcm+x-wing-768");
    assert!(!sealed
        .ciphertext
        .windows(9)
        .any(|window| window == b"followers"));
    let opened = hybrid::open(
        &key,
        SPOOL_PURPOSE,
        &[],
        &B64.decode(&sealed.key_b64).unwrap(),
        &B64.decode(&sealed.nonce_b64).unwrap(),
        &sealed.ciphertext,
    )
    .unwrap();
    assert_eq!(opened, b"followers only");

    // An older core publishes no hybrid key and can only open RSA-OAEP.
    let without = actor(serde_json::json!({"kem_public_b64": "AAAA"}));
    let key_of = SpoolKey::of_actor(&without).unwrap();
    assert!(matches!(key_of, SpoolKey::Rsa(_)));
    assert_eq!(
        encrypt_spool_body(&key_of, b"followers only").unwrap().alg,
        SPOOL_ENC_ALG_RSA
    );
}

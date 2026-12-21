// Regression fixtures use only disposable databases and simulated tunnels.
async fn spool_test_tunnel(state: &AppState) -> mpsc::Receiver<TunnelRequest> {
    let (tx, rx) = mpsc::channel(10);
    state.tunnels.write().await.insert(
        "alice".into(),
        TunnelHandle {
            tx,
            conn_id: 1,
            inflight: Arc::new(RwLock::new(HashMap::new())),
        },
    );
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
async fn spool_worker_retries_online_without_reconnect_and_skips_corrupt_original() {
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
    let worker = tokio::spawn(spool_delivery::retry_worker(state.clone()));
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
    worker.await.unwrap();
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
            "/inbox",
            "signed=query",
            &[("signature".into(), "unaltered".into())],
            "e30=",
            2,
        )
        .unwrap();
        let id = db.list_spool("durable-spool-test", 10).unwrap()[0].id;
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

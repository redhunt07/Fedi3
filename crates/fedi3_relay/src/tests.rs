/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Unit tests of the relay.
include!("spool_tests.rs");
use super::*;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Mutex as StdMutex;

static TEST_DIR_ID: AtomicU64 = AtomicU64::new(1);
static ENV_LOCK: StdMutex<()> = StdMutex::new(());

#[test]
fn wss_infrastructure_is_advertised_only_when_tls_proxy_is_enabled() {
    let mut cfg = test_cfg();
    cfg.p2p_infra_host = Some("relay.example".into());
    cfg.p2p_infra_peer_id = Some("peer".into());
    assert_eq!(relay_p2p_infra_multiaddrs(&cfg).len(), 2);
    cfg.p2p_infra_wss_enable = true;
    let addrs = relay_p2p_infra_multiaddrs(&cfg);
    assert_eq!(addrs.len(), 3);
    assert!(addrs[0].contains("/tcp/443/tls/sni/relay.example/x-parity-ws/%2F_fedi3%2Fp2p/"));
}

pub(super) fn test_cfg() -> RelayConfig {
    RelayConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        base_domain: None,
        trust_proxy_headers: false,
        allow_self_register: admin_settings::Switch::new(true),
        admin_token: Some("a".repeat(48)),
        public_url: Some("http://127.0.0.1:8787".to_string()),
        telemetry_token: None,
        seed_relays: Vec::new(),
        p2p_infra_peer_id: None,
        p2p_infra_multiaddrs: Vec::new(),
        p2p_infra_host: None,
        p2p_infra_port: 4001,
        p2p_infra_wss_enable: false,
        telemetry_interval_secs: 30,
        max_body_bytes: 1024 * 1024,
        http_timeout_secs: 5,
        http_connect_timeout_secs: 2,
        http_pool_idle_timeout_secs: 90,
        http_pool_max_idle_per_host: 8,
        hsts_max_age_secs: 31_536_000,
        csp: None,
        tunnel_timeout_secs: 1,
        rate_limit_register_per_min: 10_000,
        rate_limit_tunnel_per_min: 10_000,
        rate_limit_inbox_per_min: 10_000,
        rate_limit_forward_per_min: 10_000,
        rate_limit_admin_per_min: 10_000,
        search_backend: "db".to_string(),
        search_total_mode: SearchTotalMode::Exact,
        search_cache_ttl_secs: 0,
        search_cache_max_entries: 0,
        meili_url: None,
        meili_api_key: None,
        meili_timeout_secs: 10,
        meili_notes_index: "relay_notes".to_string(),
        meili_users_index: "relay_users".to_string(),
        meili_batch_max: 64,
        meili_flush_ms: 250,
        meili_queue_max: 2000,
        db_driver: DbDriver::Sqlite,
        db_url: None,
        db_synchronous: "NORMAL".to_string(),
        db_cache_kb: -65536,
        db_busy_timeout_ms: 2000,
        pg_pool_max_size: 16,
        pg_pool_wait_ms: None,
        pg_pool_create_timeout_ms: None,
        pg_pool_recycle_timeout_ms: None,
        pg_pool_queue_mode: QueueMode::Fifo,
        pg_init_retries: 1,
        pg_init_backoff_ms: 50,
        redis_url: None,
        redis_prefix: "fedi3".to_string(),
        redis_pool_size: 4,
        ip_allowlist: Vec::new(),
        ip_denylist: Vec::new(),
        noisy_backoff_base_secs: 0,
        noisy_backoff_max_secs: 600,
        max_inbox_fanout: 25,
        max_inflight_per_user: 32,
        spool_ttl_secs: 3600,
        spool_delivered_keep_days: 0,
        move_notice_ttl_secs: 3600,
        move_notice_fanout_interval_secs: 60,
        webrtc_signal_ttl_secs: 600,
        webrtc_signal_cleanup_interval_secs: 30,
        webrtc_signal_max_per_peer: 200,
        spool_max_rows_per_user: 100,
        spool_flush_batch: 50,
        upload_memory_mb: 256,
        peer_directory_ttl_days: 30,
        media_backend: "local".to_string(),
        media_dir: PathBuf::from("test-media"),
        media_prefix: String::new(),
        media_webdav_base_url: None,
        media_webdav_username: None,
        media_webdav_password: None,
        media_webdav_bearer_token: None,
        media_s3_region: None,
        media_s3_bucket: None,
        media_s3_endpoint: None,
        media_s3_access_key: None,
        media_s3_secret_key: None,
        media_s3_path_style: false,
        outbox_index_interval_secs: 300,
        outbox_index_pages: 5,
        outbox_index_page_limit: 40,
        telemetry_users_limit: 200,
        telemetry_peers_limit: 200,
        relay_sync_interval_secs: 120,
        relay_sync_limit: 200,
        allow_private_actor_fetch: true,
        allow_private_remote_fetch: true,
        forward_send_timeout_ms: 50,
        inbox_dedupe_ttl_secs: 3600,
        admin_audit_ttl_secs: 3600,
        relay_notes_ttl_secs: 3600,
        peer_registry_ttl_secs: 3600,
        relay_registry_ttl_secs: 3600,
        relay_user_directory_ttl_secs: 3600,
        media_max_bytes_per_user: 1024 * 1024,
        spool_max_bytes_per_user: 1024 * 1024,
        peer_sync_secs: 60,
        peer_max_hops: 3,
    }
}

fn temp_dir() -> PathBuf {
    let id = TEST_DIR_ID.fetch_add(1, AtomicOrdering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fedi3-relay-unit-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn telemetry_cannot_pin_another_origins_key() {
    let (mut state, _dir) = test_state(test_cfg()).await;
    state.cfg.allow_private_remote_fetch = true;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let claimed = format!("http://{}", listener.local_addr().unwrap());
    let (mut origin, _dir2) = test_state(test_cfg()).await;
    origin.cfg.public_url = Some(claimed.clone());
    let proof = build_self_telemetry(&origin).await.unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().route(
                "/_fedi3/relay/stats",
                get(move || {
                    let proof = proof.clone();
                    async move { axum::Json(proof) }
                }),
            ),
        )
        .await
        .unwrap();
    });
    let mut forged = build_self_telemetry(&state).await.unwrap();
    forged.relay_url = claimed.clone();
    let (_, secret) = state.db.load_or_create_signing_keypair_b64().await.unwrap();
    sign_telemetry(&mut forged, &secret).unwrap();
    assert!(verify_telemetry_signature(&forged).is_ok());
    let response = relay_telemetry_post(
        State(state.clone()),
        ConnectInfo("127.0.0.1:12345".parse().unwrap()),
        HeaderMap::new(),
        axum::Json(forged),
    )
    .await
    .into_response();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(state
        .db
        .get_relay_pubkey_b64(&claimed)
        .await
        .unwrap()
        .is_none());
    server.abort();
}

#[tokio::test]
async fn telemetry_carries_both_signatures_and_a_known_relay_cannot_drop_one() {
    let (mut state, _dir) = test_state(test_cfg()).await;
    state.cfg.public_url = Some("https://relay.example".into());
    let telemetry = build_self_telemetry(&state).await.unwrap();
    assert!(telemetry.pq_signature_b64.is_some());
    verify_telemetry_signature(&telemetry).unwrap();

    // What a relay before 1.0 keeps of the message still verifies with Ed25519.
    let older: RelayTelemetry = {
        let mut value = serde_json::to_value(&telemetry).unwrap();
        value.as_object_mut().unwrap().remove("pq_sign_pubkey_b64");
        value.as_object_mut().unwrap().remove("pq_signature_b64");
        serde_json::from_value(value).unwrap()
    };
    verify_telemetry_signature(&older).unwrap();

    // The post-quantum signature covers the content and the key that made it.
    let mut altered = telemetry.clone();
    altered.pq_signature_b64 = Some(B64.encode([0u8; 3309]));
    assert!(verify_telemetry_signature(&altered).is_err());
    let mut unsigned = telemetry.clone();
    unsigned.pq_signature_b64 = None;
    assert!(verify_telemetry_signature(&unsigned).is_err());

    // Once the key is pinned, the Ed25519 signature alone is no longer enough.
    let url = telemetry.relay_url.clone();
    state
        .db
        .upsert_relay(&url, None, None, telemetry.sign_pubkey_b64.clone())
        .await
        .unwrap();
    let key = telemetry.pq_sign_pubkey_b64.clone().unwrap();
    state.db.pin_relay_pq_pubkey_b64(&url, &key).await.unwrap();
    state
        .db
        .pin_relay_pq_pubkey_b64(&url, "another")
        .await
        .unwrap();
    let pinned = state.db.get_relay_pq_pubkey_b64(&url).await.unwrap();
    assert_eq!(pinned.as_deref(), Some(key.as_str()));
    assert!(relay_pq::check_pin(pinned.as_deref(), older.pq_sign_pubkey_b64.as_deref()).is_err());
    assert!(relay_pq::check_pin(pinned.as_deref(), Some(&key)).is_ok());
}

#[tokio::test]
async fn mesh_forward_does_not_disclose_credentials_to_peer() {
    let (state, _dir) = test_state(test_cfg()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (sent, received) = tokio::sync::oneshot::channel();
    let sent = Arc::new(std::sync::Mutex::new(Some(sent)));
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().route(
                "/users/alice",
                get(move |headers: HeaderMap| {
                    let sent = sent.clone();
                    async move {
                        if let Some(sender) = sent.lock().unwrap().take() {
                            let _ = sender.send(headers);
                        }
                        (
                            [
                                ("Set-Cookie", "peer-secret=1"),
                                ("Content-Security-Policy", "script-src *"),
                                ("Content-Type", "text/html"),
                            ],
                            "ok",
                        )
                    }
                }),
            ),
        )
        .await
        .unwrap();
    });
    state.db.upsert_remote_user("alice", &url).await.unwrap();
    let headers = hmap(&[
        ("Authorization", "Bearer user-secret"),
        ("Cookie", "sid=user-secret"),
        ("Connection", "x-private"),
        ("x-private", "private"),
        ("Host", "signed-origin.example"),
    ]);
    let response = forward_to_peer(
        &state,
        "alice",
        &Method::GET,
        "/users/alice",
        "",
        &headers,
        &Bytes::new(),
    )
    .await
    .unwrap();
    let forwarded = received.await.unwrap();
    assert!(!forwarded.contains_key("authorization"));
    assert!(!forwarded.contains_key("cookie"));
    assert!(!forwarded.contains_key("x-private"));
    assert_eq!(
        forwarded.get("host").unwrap(),
        url.trim_start_matches("http://")
    );
    assert!(!response.headers().contains_key("set-cookie"));
    let policies: Vec<_> = response
        .headers()
        .get_all("content-security-policy")
        .iter()
        .map(|v| v.to_str().unwrap())
        .collect();
    assert_eq!(policies.len(), 1);
    assert!(policies[0].contains("default-src 'none'") && policies[0].contains("sandbox"));
    server.abort();
}

#[tokio::test]
async fn peer_forward_keeps_the_query_intact() {
    let (mut state, _dir) = test_state(test_cfg()).await;
    state.cfg.allow_private_remote_fetch = true;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let app = Router::new().route(
            "/users/alice/outbox",
            get(|RawQuery(query): RawQuery| async move { query.unwrap_or_default() }),
        );
        axum::serve(listener, app).await.unwrap();
    });
    state.db.upsert_remote_user("alice", &url).await.unwrap();
    for (sent, expected) in [("?page=true&limit=5", "page=true&limit=5"), ("", "")] {
        let response = forward_to_peer(
            &state,
            "alice",
            &Method::GET,
            "/users/alice/outbox",
            sent,
            &HeaderMap::new(),
            &Bytes::new(),
        )
        .await
        .unwrap();
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        assert_eq!(body, expected);
    }
    server.abort();
}

#[test]
fn uploaded_media_must_match_mime_and_svg_is_disabled() {
    assert!(!media_type_allowed("image/svg+xml"));
    assert!(!media_signature_matches(
        "image/png",
        b"<html>active</html>"
    ));
    assert!(media_signature_matches(
        "image/png",
        b"\x89PNG\r\n\x1a\nbytes"
    ));
}

#[test]
fn peer_headers_strip_credentials_and_connection_nominated_fields() {
    let headers = hmap(&[
        ("Authorization", "Bearer secret"),
        ("Cookie", "sid=secret"),
        ("Connection", "x-secret"),
        ("x-secret", "secret"),
        ("Accept", "application/json"),
    ]);
    for name in [
        "authorization",
        "cookie",
        "x-secret",
        "connection",
        "x-fedi3-internal",
    ] {
        assert!(!peer_forward_header_allowed(name, &headers));
    }
    assert!(peer_forward_header_allowed("accept", &headers));
    assert!(!peer_forward_header_allowed("host", &headers));
}

#[test]
fn sqlite_media_quota_reservation_is_atomic_under_parallel_writes() {
    let (db, _dir) = test_db();
    db.create_user("alice", "test-user-token-123456").unwrap();
    let db = Arc::new(db);
    let barrier = Arc::new(std::sync::Barrier::new(16));
    let jobs: Vec<_> = (0..16)
        .map(|n| {
            let db = db.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                db.reserve_media_item(
                    &MediaItem {
                        id: format!("{n}.bin"),
                        username: "alice".into(),
                        backend: "local".into(),
                        storage_key: format!("alice/{n}.bin"),
                        media_type: "application/octet-stream".into(),
                        size: 7,
                        created_at_ms: now_ms(),
                    },
                    70,
                )
                .unwrap()
            })
        })
        .collect();
    let admitted = jobs
        .into_iter()
        .filter_map(|job| (job.join().unwrap() == MediaReservation::Reserved).then_some(()))
        .count();
    assert_eq!(admitted, 10);
    assert_eq!(db.user_media_bytes("alice").unwrap(), 70);
    db.set_disabled("alice", true).unwrap();
    let item = db.list_user_media("alice").unwrap().remove(0);
    assert!(!db.finish_media_upload(&item).unwrap());
    assert!(
        db.delete_user("alice").is_err(),
        "must preserve blob retry metadata"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
async fn postgres_media_quota_reservation_is_atomic() {
    let url = std::env::var("FEDI3_TEST_POSTGRES_URL").expect("isolated PostgreSQL URL");
    let (mut db, _dir) = test_db();
    db.driver = DbDriver::Postgres;
    db.db_url = Some(url);
    db.pg_pool = OnceLock::new();
    let db = tokio::task::spawn_blocking(move || {
        db.init().unwrap();
        db
    })
    .await
    .unwrap();
    let db = DbDispatch::new(db);
    db.create_user("quota-test", "postgres-test-token")
        .await
        .unwrap();
    let jobs = (0..20).map(|n| {
        let db = db.clone();
        async move {
            db.reserve_media_item(
                &MediaItem {
                    id: format!("quota-{n}.bin"),
                    username: "quota-test".into(),
                    backend: "local".into(),
                    storage_key: format!("quota-test/{n}.bin"),
                    media_type: "application/octet-stream".into(),
                    size: 7,
                    created_at_ms: now_ms(),
                },
                70,
            )
            .await
            .unwrap()
        }
    });
    let results = futures_util::future::join_all(jobs).await;
    assert_eq!(
        results
            .iter()
            .filter(|r| **r == MediaReservation::Reserved)
            .count(),
        10
    );
    assert_eq!(db.user_media_bytes("quota-test").await.unwrap(), 70);
    // The same real PostgreSQL fixture covers the offline spool row lock.
    let mut cfg = test_cfg();
    cfg.spool_max_bytes_per_user = 10;
    cfg.spool_max_rows_per_user = 2;
    let jobs = (0..8).map(|_| {
        let db = db.clone();
        let cfg = cfg.clone();
        async move {
            db.enqueue_spool(&cfg, "quota-test", "POST", "/inbox", "", &[], "e30=", 8)
                .await
                .is_ok()
        }
    });
    assert_eq!(
        futures_util::future::join_all(jobs)
            .await
            .into_iter()
            .filter(|ok| *ok)
            .count(),
        1
    );
    assert_eq!(db.spool_stats("quota-test").await.unwrap(), (1, 8));
    // Real PostgreSQL serialization and key creation for the receipt journal.
    let keys = futures_util::future::join_all((0..8).map(|_| {
        let db = db.clone();
        async move { db.load_or_create_signing_keypair_b64().await.unwrap() }
    }))
    .await;
    assert!(keys.iter().all(|pair| pair == &keys[0]));
    let public = keys[0].0.clone();
    let secret: [u8; 32] = B64.decode(&keys[0].1).unwrap().try_into().unwrap();
    let signer = || receipts::ReceiptSigner {
        relay: "https://fixture.invalid".into(),
        public: public.clone(),
        secret,
    };
    let jobs = (0..4).map(|_| {
        let db = db.clone();
        let events = [receipt_event("quota-test"), receipt_event("quota-test")];
        let signer = signer();
        async move {
            db.run(move |db| db.append_forward_receipts(&events, &signer, 86400, 1000))
                .await
                .unwrap()
        }
    });
    futures_util::future::join_all(jobs).await;
    let public_rows = db.forward_receipt_rows(None, 0, 100).await.unwrap();
    assert_eq!(public_rows.len(), 8);
    for window in public_rows.windows(2) {
        assert_eq!(window[1]["previous_hash"], window[0]["hash"]);
    }

    // Regression: global chat IDs are not per-account counters.
    db.create_user("chat-trim", "fixture-token-0123456")
        .await
        .unwrap();
    db.create_user("chat-other", "fixture-token-0123456")
        .await
        .unwrap();
    db.insert_chat_spool("chat-trim", "first").await.unwrap();
    for _ in 0..5 {
        db.insert_chat_spool("chat-other", "other").await.unwrap();
    }
    db.insert_chat_spool("chat-trim", "second").await.unwrap();
    db.insert_chat_spool("chat-other", r#"{"v":1,"thread_id":"presence:x"}"#)
        .await
        .unwrap();
    assert_eq!(db.purge_spooled_presence().await.unwrap(), 1);
    db.trim_chat_spool("chat-trim", 2).await.unwrap();
    assert_eq!(
        db.chat_spool_after("chat-trim", 0, 100)
            .await
            .unwrap()
            .len(),
        2
    );
    let results = futures_util::future::join_all((0..8).map(|_| {
        let db = db.clone();
        async move {
            db.insert_chat_spool_bounded("quota-test", "accepted", 2, 100)
                .await
                .is_ok()
        }
    }))
    .await;
    assert_eq!(results.into_iter().filter(|ok| *ok).count(), 2);
    let registrations=futures_util::future::join_all((0..8).map(|i| {let db=db.clone();async move {
        db.update_push_registration("quota-test",&format!("installation-{i:016}"),Some(serde_json::json!({"provider":"apns","token":format!("phone-{i}"),"expires_at_ms":now_ms()+60000}).to_string())).await
    }})).await;
    assert!(registrations.iter().all(Result::is_ok));
    assert_eq!(db.push_registrations("quota-test").await.unwrap().len(), 8);
    db.update_push_registration("quota-test", "installation-0000000000000000", None)
        .await
        .unwrap();
    assert_eq!(db.push_registrations("quota-test").await.unwrap().len(), 7);
    db.upsert_user_identity("quota-test", "{}").await.unwrap();
    db.put_pair_session("pair-code-123456789", "quota-test", "{}", now_ms() + 60000)
        .await
        .unwrap();

    let user = "quota-test".to_string();
    db.run(move |inner| {
        let public = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/public.pem");
        inner.bind_account_key(&user, "https://self.example/users/quota-test", public)?;
        let mut row = fedi3_protocol::account_sync::AccountEnvelope {
            v: fedi3_protocol::account_sync::AccountEnvelope::LEGACY,
            actor: "https://self.example/users/quota-test".into(),
            kind: "objects".into(),
            key: "a".repeat(64),
            clock: 10,
            device: "device-1".into(),
            terminal: false,
            nonce_b64: B64.encode([0u8; 12]),
            ciphertext_b64: B64.encode(b"opaque"),
            signature_b64: None,
        };
        inner.store_account_state(&user, &[row.clone()])?;
        row.clock = 20;
        row.terminal = true;
        inner.store_account_state(&user, &[row.clone()])?;
        row.clock = 100;
        row.terminal = false;
        inner.store_account_state(&user, &[row])?;
        let page = inner.account_state_page(&user, 0)?;
        assert_eq!(page.items.len(), 1);
        assert!(page.items[0].1.terminal);
        inner.claim_account_nonce(&user, "proof-nonce")?;
        assert!(inner.claim_account_nonce(&user, "proof-nonce").is_err());
        Ok(())
    })
    .await
    .unwrap();
    db.set_disabled("quota-test", true).await.unwrap();
    for item in db.list_user_media("quota-test").await.unwrap() {
        assert!(!db.finish_media_upload(&item).await.unwrap());
        db.delete_media_item("quota-test", &item.id).await.unwrap();
    }
    assert!(db.delete_user("quota-test").await.unwrap());
    assert!(db.get_user_identity("quota-test").await.unwrap().is_none());
    assert!(db
        .get_pair_session("pair-code-123456789", now_ms())
        .await
        .unwrap()
        .is_none());
    assert!(db
        .chat_spool_after("quota-test", 0, 10)
        .await
        .unwrap()
        .is_empty());
    assert!(db
        .push_registrations("quota-test")
        .await
        .unwrap()
        .is_empty());
    assert!(db.upsert_user_identity("quota-test", "{}").await.is_err());
    assert!(db
        .put_pair_session("late-pair-123456789", "quota-test", "{}", now_ms() + 60000)
        .await
        .is_err());
    assert!(db
        .insert_chat_spool_bounded("quota-test", "late", 2, 100)
        .await
        .is_err());

    let signer = signer();
    db.run(move |db| {
        db.append_forward_receipts(&[receipt_event("quota-test")], &signer, 86400, 1000)
    })
    .await
    .unwrap();
    assert!(db
        .forward_receipt_rows(Some("quota-test".into()), 0, 100)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn media_thumbnail_route_serves_the_derived_preview() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "test-user-token-123456")
        .await
        .unwrap();
    let storage_key = "alice/pic.webp".to_string();
    state
        .media_backend
        .save_upload(
            &storage_key,
            "image/webp",
            &Bytes::from_static(b"original-image"),
        )
        .await
        .unwrap();
    let thumb = Bytes::from_static(b"RIFF\x00\x00\x00\x00WEBPpreview");
    state
        .media_backend
        .save_upload(
            &fedi3_media::thumbnail_key(&storage_key),
            "image/webp",
            &thumb,
        )
        .await
        .unwrap();
    let item = MediaItem {
        id: "pic.webp".into(),
        username: "alice".into(),
        backend: "local".into(),
        storage_key: storage_key.clone(),
        media_type: "image/webp".into(),
        size: 14,
        created_at_ms: now_ms(),
    };
    assert_eq!(
        state.db.reserve_media_item(&item, 100).await.unwrap(),
        MediaReservation::Reserved
    );
    assert!(state.db.finish_media_upload(&item).await.unwrap());
    let uri: axum::http::Uri = "/users/alice/media/pic.webp?thumb=1".parse().unwrap();
    let response = media_get(
        State(state.clone()),
        Path(("alice".to_string(), "pic.webp".to_string())),
        OriginalUri(uri),
        hmap(&[]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    assert_eq!(&body[..], &thumb[..]);
}

#[tokio::test]
async fn account_deletion_retries_blobs_before_removing_metadata() {
    struct RetryBackend {
        inner: media_store::LocalMediaBackend,
        fail: std::sync::atomic::AtomicBool,
    }
    #[async_trait::async_trait]
    impl media_store::MediaBackend for RetryBackend {
        async fn save_upload(
            &self,
            key: &str,
            mime: &str,
            bytes: &Bytes,
        ) -> Result<media_store::MediaSaved> {
            media_store::MediaBackend::save_upload(&self.inner, key, mime, bytes).await
        }
        async fn load(&self, key: &str, range: Option<(u64, u64)>) -> Result<axum::body::Body> {
            media_store::MediaBackend::load(&self.inner, key, range).await
        }
        async fn delete(&self, key: &str) -> Result<()> {
            if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
                anyhow::bail!("simulated storage outage");
            }
            media_store::MediaBackend::delete(&self.inner, key).await
        }
        async fn health_check(&self) -> Result<()> {
            Ok(())
        }
    }
    let (mut state, dir) = test_state(test_cfg()).await;
    let storage = dir.join("retry-media");
    let backend = Arc::new(RetryBackend {
        inner: media_store::LocalMediaBackend::new(storage.clone()),
        fail: std::sync::atomic::AtomicBool::new(true),
    });
    state.media_backend = backend.clone();
    state
        .db
        .create_user("alice", "test-user-token-123456")
        .await
        .unwrap();
    let item = MediaItem {
        id: "retry.bin".into(),
        username: "alice".into(),
        backend: "local".into(),
        storage_key: "alice/retry.bin".into(),
        media_type: "application/octet-stream".into(),
        size: 3,
        created_at_ms: now_ms(),
    };
    assert_eq!(
        state.db.reserve_media_item(&item, 100).await.unwrap(),
        MediaReservation::Reserved
    );
    media_store::MediaBackend::save_upload(
        &*backend,
        &item.storage_key,
        &item.media_type,
        &Bytes::from_static(b"abc"),
    )
    .await
    .unwrap();
    let headers = hmap(&[(
        "Authorization",
        &format!("Bearer {}", state.cfg.admin_token.as_deref().unwrap()),
    )]);
    let peer = ConnectInfo("127.0.0.1:12345".parse().unwrap());
    let first = admin_delete_user(
        State(state.clone()),
        peer,
        headers.clone(),
        Path("alice".into()),
    )
    .await
    .into_response();
    assert_eq!(first.status(), StatusCode::BAD_GATEWAY);
    assert!(state.db.user_exists("alice").await.unwrap());
    assert!(!state.db.is_user_enabled("alice").await.unwrap());
    assert_eq!(state.db.list_user_media("alice").await.unwrap().len(), 1);
    backend
        .fail
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let retry = admin_delete_user(State(state.clone()), peer, headers, Path("alice".into()))
        .await
        .into_response();
    assert_eq!(retry.status(), StatusCode::OK);
    assert!(!state.db.user_exists("alice").await.unwrap());
    assert!(!storage.join(&item.storage_key).exists());
}

#[test]
fn postgres_url_escapes_compose_credentials() {
    let raw = postgres_url_from_parts("test@user", "pass:@/?#$ value", "db/name").unwrap();
    let parsed: tokio_postgres::Config = raw.parse().unwrap();
    assert_eq!(parsed.get_user(), Some("test@user"));
    assert_eq!(parsed.get_password(), Some(b"pass:@/?#$ value".as_slice()));
    assert_eq!(parsed.get_dbname(), Some("db/name"));
}

#[tokio::test]
async fn expired_upload_reservation_releases_quota_without_deleting_finished_media() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .create_user("alice", "test-user-token-123456")
        .await
        .unwrap();
    for id in ["stale.bin", "finished.bin"] {
        let item = MediaItem {
            id: id.into(),
            username: "alice".into(),
            backend: "local".into(),
            storage_key: format!("alice/{id}"),
            media_type: "application/octet-stream".into(),
            size: 3,
            created_at_ms: 0,
        };
        assert_eq!(
            state.db.reserve_media_item(&item, 100).await.unwrap(),
            MediaReservation::Reserved
        );
        state
            .media_backend
            .save_upload(
                &item.storage_key,
                &item.media_type,
                &Bytes::from_static(b"abc"),
            )
            .await
            .unwrap();
        if id == "finished.bin" {
            assert!(state.db.finish_media_upload(&item).await.unwrap());
        }
    }
    cleanup_pending_media_uploads(&state, now_ms() - 900_000)
        .await
        .unwrap();
    let rows = state.db.list_user_media("alice").await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "finished.bin");
    assert_eq!(rows[0].backend, "local");
    assert_eq!(state.db.user_media_bytes("alice").await.unwrap(), 3);
    assert!(state
        .media_backend
        .load("alice/stale.bin", None)
        .await
        .is_err());
    assert!(state
        .media_backend
        .load("alice/finished.bin", None)
        .await
        .is_ok());
}

#[test]
fn pair_session_lifetime_shows_a_scan() {
    let (db, _dir) = test_db();
    db.create_user("alice", "test-user-token-123456").unwrap();
    let now = now_ms();
    let code = "pair-status-123456";
    assert_eq!(db.pair_session_lifetime(code, now).unwrap(), None);
    db.put_pair_session(code, "alice", "{}", now + PAIR_SESSION_TTL_MS)
        .unwrap();
    let limit = PAIR_SESSION_TTL_MS - PAIR_SESSION_CLOCK_SLACK_MS;
    assert!(db.pair_session_lifetime(code, now).unwrap().unwrap() >= limit);
    db.shorten_pair_session(code, now + PAIR_SESSION_AFTER_READ_MS)
        .unwrap();
    assert!(db.pair_session_lifetime(code, now).unwrap().unwrap() < limit);
}

#[test]
fn pair_session_read_window_only_shrinks() {
    let (db, _dir) = test_db();
    db.create_user("alice", "test-user-token-123456").unwrap();
    let now = now_ms();
    db.put_pair_session("pair-window-123456", "alice", "{}", now + 600_000)
        .unwrap();
    db.shorten_pair_session("pair-window-123456", now + 60_000)
        .unwrap();
    assert!(db
        .get_pair_session("pair-window-123456", now + 59_000)
        .unwrap()
        .is_some());
    assert!(db
        .get_pair_session("pair-window-123456", now + 61_000)
        .unwrap()
        .is_none());
    // A later read never extends the window again.
    db.shorten_pair_session("pair-window-123456", now + 600_000)
        .unwrap();
    assert!(db
        .get_pair_session("pair-window-123456", now + 61_000)
        .unwrap()
        .is_none());
}

#[test]
fn the_list_of_known_devices_leaves_out_those_gone_for_long() {
    let (db, _dir) = test_db();
    let actor = "https://example.test/users/alice";
    let conn = db.open_sqlite_conn().unwrap();
    let day = 24 * 60 * 60 * 1000;
    for (peer, age_days) in [("phone", 0), ("old-laptop", 10), ("always-on", 10)] {
        conn.execute(
            "INSERT INTO peer_directory(peer_id,username,actor_url,updated_at_ms) VALUES (?1,'alice',?2,?3)",
            rusqlite::params![peer, actor, now_ms() - age_days * day],
        )
        .unwrap();
    }
    // A device that never dropped its connection counts as seen now.
    db.touch_peer_directory(&["always-on".to_string()]).unwrap();
    let mut listed: Vec<String> = db
        .list_recent_peer_directory("", 50, now_ms() - 7 * day)
        .unwrap()
        .into_iter()
        .map(|(peer, _, _)| peer)
        .collect();
    listed.sort();
    assert_eq!(listed, ["always-on", "phone"]);
    // The directory still knows the old one, for the day it comes back.
    assert_eq!(db.list_peer_directory("", 50).unwrap().len(), 3);
}

#[test]
fn the_device_of_a_deleted_account_is_not_listed_among_the_known_ones() {
    let local = std::collections::HashSet::from(["alice".to_string()]);
    let base = "https://relay.test/";
    let listed = |user: &str, actor: &str| telemetry::account_exists(base, &local, user, actor);
    assert!(listed("alice", "https://relay.test/users/alice"));
    // Deleted here, but another relay still tells of its device.
    assert!(!listed("bob", "https://relay.test/users/bob"));
    // Accounts of other relays are not ours to check.
    assert!(listed("bob", "https://other.test/users/bob"));
    assert!(listed("bob", "https://relay.test.evil.test/users/bob"));
}

#[test]
fn deleting_user_removes_owned_metadata_and_preserves_other_signals() {
    let (db, _dir) = test_db();
    db.create_user("alice", "test-user-token-123456").unwrap();
    let actor = "https://example.test/users/alice";
    let conn = db.open_sqlite_conn().unwrap();
    conn.execute("INSERT INTO user_cache(username,actor_json,updated_at_ms,actor_id,actor_url) VALUES ('alice','{}',0,?1,?1)",[actor]).unwrap();
    conn.execute("INSERT INTO peer_directory(peer_id,username,actor_url,updated_at_ms) VALUES ('alice-peer','alice',?1,0)",[actor]).unwrap();
    conn.execute_batch("INSERT INTO user_blocks VALUES ('alice','actor','blocked',0); INSERT INTO user_moves VALUES ('alice','https://new.example/users/alice',0); INSERT INTO relay_outbox_index VALUES ('alice',0,1);").unwrap();
    conn.execute(
        "INSERT INTO webrtc_signals(signal_id,to_peer_id,from_actor,session_id,kind,payload_json,created_at_ms) VALUES ('owned','alice-peer',?1,'call','offer','{}',0)",
        [actor],
    )
    .unwrap();
    conn.execute_batch("INSERT INTO webrtc_signals(signal_id,to_peer_id,from_actor,session_id,kind,payload_json,created_at_ms) VALUES ('foreign','other-peer','https://else.example/users/bob','call','offer','{}',0)").unwrap();
    conn.execute("INSERT INTO relay_notes(note_id,actor_id,content_text,content_html,note_json,created_at_ms) VALUES ('alice-note',?1,'text','text','{}',0)",[actor]).unwrap();
    conn.execute_batch("INSERT INTO relay_note_tags VALUES ('alice-note','tag')")
        .unwrap();
    db.upsert_user_identity("alice", "{}").unwrap();
    db.put_pair_session("pair-session-123456", "alice", "{}", now_ms() + 60000)
        .unwrap();
    db.insert_chat_spool("alice", "{}").unwrap();
    db.update_push_registration(
        "alice",
        "installation-0123456",
        Some(&serde_json::json!({"expires_at_ms":now_ms()+60000}).to_string()),
    )
    .unwrap();
    assert!(db.delete_user("alice").unwrap());
    for table in [
        "user_identity",
        "pair_sessions",
        "chat_spool",
        "user_cache",
        "peer_directory",
        "user_blocks",
        "user_moves",
        "relay_outbox_index",
        "relay_notes",
        "relay_note_tags",
    ] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table}");
    }
    let signals: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM webrtc_signals WHERE signal_id='foreign'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(signals, 1);
}

fn receipt_event(user: &str) -> (String, receipts::ReceiptEvent) {
    let event = receipts::ReceiptEvent {
        id: receipts::random_nonce(),
        timestamp_ms: now_ms(),
        outcome: "spooled".into(),
        request_digest: "d".repeat(64),
        status: 202,
        core_ack: None,
        core_public_key_pem: None,
    };
    (user.to_owned(), event)
}

pub(super) fn test_db() -> (Db, PathBuf) {
    let dir = temp_dir();
    let path = dir.join("relay.db");
    let db = Db {
        driver: DbDriver::Sqlite,
        path: path.clone(),
        db_url: None,
        db_synchronous: "NORMAL".to_string(),
        db_cache_kb: -65536,
        db_busy_timeout_ms: 2000,
        pg_pool_max_size: 16,
        pg_pool_wait_ms: None,
        pg_pool_create_timeout_ms: None,
        pg_pool_recycle_timeout_ms: None,
        pg_pool_queue_mode: QueueMode::Fifo,
        pg_init_retries: 1,
        pg_init_backoff_ms: 50,
        pg_pool: OnceLock::new(),
        sqlite_pool: SqlitePool::default(),
    };
    db.init().unwrap();
    (db, dir)
}

pub(super) async fn test_state(cfg: RelayConfig) -> (AppState, PathBuf) {
    let dir = temp_dir();
    let mut db = test_db().0;
    db.path = dir.join("state.db");
    db.init().unwrap();
    let media_cfg = media_store::MediaConfig {
        backend: "local".to_string(),
        local_dir: dir.join("media"),
        webdav_base_url: None,
        webdav_username: None,
        webdav_password: None,
        webdav_bearer_token: None,
        s3_region: None,
        s3_bucket: None,
        s3_endpoint: None,
        s3_access_key: None,
        s3_secret_key: None,
        s3_path_style: false,
    };
    let http = reqwest::Client::new();
    let media_backend = media_store::build_media_backend(&media_cfg, http.clone())
        .await
        .unwrap();
    let limiter = Arc::new(RateLimiter::new(0, 600, None, "fedi3".to_string(), 1));
    let state = AppState {
        shutdown: CancellationToken::new(),
        tunnels: Arc::new(RwLock::new(HashMap::new())),
        tunnel_connections: Arc::new(RwLock::new(HashMap::new())),
        inflight_per_user: Arc::new(RwLock::new(HashMap::new())),
        peer_hello: Arc::new(RwLock::new(HashMap::new())),
        peer_sessions: Arc::new(RwLock::new(HashMap::new())),
        upload_memory: Arc::new(Semaphore::new(cfg.upload_memory_mb)),
        cfg,
        db: Arc::new(DbDispatch::new(db)),
        limiter,
        push_tasks: Arc::new(Semaphore::new(8)),
        account_events: Default::default(),
        receipts: Default::default(),
        signers: Default::default(),
        outbox_reads: Default::default(),
        spool_flush_locks: Arc::new(Mutex::new(HashMap::new())),
        spool_worker_limit: Arc::new(Semaphore::new(spool_delivery::MAX_WORKERS)),
        spool_sessions: Arc::new(Mutex::new(HashMap::new())),
        http,
        search: None,
        meili_indexer: None,
        search_cache: None,
        media_cfg,
        media_backend: Arc::from(media_backend),
    };
    (state, dir)
}

fn hmap(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (k, v) in pairs {
        headers.insert(
            HeaderName::from_bytes(k.as_bytes()).unwrap(),
            HeaderValue::from_str(v).unwrap(),
        );
    }
    headers
}

#[test]
fn ct_eq_is_exact() {
    assert!(ct_eq_str("abcdef", "abcdef"));
    assert!(!ct_eq_str("abcdef", "abcdeg"));
    assert!(!ct_eq_str("abc", "abcd"));
    assert!(ct_eq_bytes(b"", b""));
}

#[test]
fn token_matches_rejects_empty_and_prefixes() {
    assert!(token_matches(
        "secret-token-value",
        Some("secret-token-value")
    ));
    assert!(!token_matches(
        "secret-token-value",
        Some("secret-token-valu")
    ));
    assert!(!token_matches(
        "secret-token-value",
        Some("secret-token-valueX")
    ));
    assert!(!token_matches("secret-token-value", Some("")));
    assert!(!token_matches("secret-token-value", None));
}

#[test]
fn bearer_token_parses_and_rejects_empty() {
    assert_eq!(
        bearer_token(&hmap(&[("Authorization", "Bearer abc123")])),
        Some("abc123".to_string())
    );
    assert_eq!(
        bearer_token(&hmap(&[("Authorization", "bearer abc123")])),
        Some("abc123".to_string())
    );
    assert_eq!(bearer_token(&hmap(&[("Authorization", "Bearer ")])), None);
    assert_eq!(bearer_token(&HeaderMap::new()), None);
}

#[test]
fn admin_authorization_cases() {
    let cfg = test_cfg();
    let token = cfg.admin_token.clone().unwrap();
    assert!(is_authorized_admin(
        &cfg,
        &hmap(&[("Authorization", &format!("Bearer {token}"))])
    ));
    assert!(!is_authorized_admin(
        &cfg,
        &hmap(&[("Authorization", "Bearer wrong")])
    ));
    // Correct prefix, wrong suffix must fail.
    let wrong = format!("{}x", &token[..token.len() - 1]);
    assert!(!is_authorized_admin(
        &cfg,
        &hmap(&[("Authorization", &format!("Bearer {wrong}"))])
    ));
    assert!(!is_authorized_admin(&cfg, &HeaderMap::new()));
    let mut empty_cfg = test_cfg();
    empty_cfg.admin_token = None;
    assert!(!is_authorized_admin(&empty_cfg, &HeaderMap::new()));
}

#[test]
fn token_hash_is_sha256_hex() {
    // SHA-256("abc")
    assert_eq!(
        token_hash_hex("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn env_validation_rejects_invalid_values() {
    let _guard = ENV_LOCK.lock().unwrap();
    let names = [
        "FEDI3_RELAY_MAX_BODY_BYTES",
        "FEDI3_RELAY_DB_DRIVER",
        "FEDI3_RELAY_SEARCH_BACKEND",
    ];
    for name in names {
        std::env::remove_var(name);
    }
    std::env::set_var("FEDI3_RELAY_MAX_BODY_BYTES", "64M");
    let err = validate_env_parsing().unwrap_err();
    assert!(format!("{err}").contains("MAX_BODY_BYTES"));

    std::env::set_var("FEDI3_RELAY_MAX_BODY_BYTES", "67108864");
    std::env::set_var("FEDI3_RELAY_RL_INBOX_PER_MIN", "not-a-number");
    assert!(validate_env_parsing().is_err());

    std::env::remove_var("FEDI3_RELAY_RL_INBOX_PER_MIN");
    assert!(validate_env_parsing().is_ok());
    for name in names {
        std::env::remove_var(name);
    }
}

#[test]
fn client_ip_prefers_last_forwarded_element() {
    let mut cfg = test_cfg();
    cfg.trust_proxy_headers = true;
    let peer: SocketAddr = "127.0.0.1:5000".parse().unwrap();
    let headers = hmap(&[("X-Forwarded-For", "6.6.6.6, 203.0.113.9")]);
    assert_eq!(client_ip(&cfg, &peer, &headers), "203.0.113.9");
    let headers = hmap(&[("X-Forwarded-For", "6.6.6.6")]);
    assert_eq!(client_ip(&cfg, &peer, &headers), "6.6.6.6");
    let headers = hmap(&[("X-Real-IP", "198.51.100.4")]);
    assert_eq!(client_ip(&cfg, &peer, &headers), "198.51.100.4");
}

#[test]
fn client_ip_ignores_forwarding_headers_when_untrusted() {
    let cfg = test_cfg();
    let peer: SocketAddr = "192.0.2.10:5000".parse().unwrap();
    let headers = hmap(&[("X-Forwarded-For", "6.6.6.6")]);
    assert_eq!(client_ip(&cfg, &peer, &headers), "192.0.2.10");
}

#[test]
fn parse_ip_handles_ports_and_ipv6() {
    assert_eq!(parse_ip_str("203.0.113.7"), Some("203.0.113.7".to_string()));
    assert_eq!(
        parse_ip_str("203.0.113.7:443"),
        Some("203.0.113.7".to_string())
    );
    assert_eq!(parse_ip_str("[::1]:443"), Some("::1".to_string()));
    assert_eq!(parse_ip_str("::1"), Some("::1".to_string()));
    assert_eq!(parse_ip_str("not-an-ip"), None);
}

#[test]
fn cidr_rules_and_allowlist() {
    assert!(ip_in_cidr(
        "10.1.2.3".parse().unwrap(),
        "10.0.0.0".parse().unwrap(),
        8
    ));
    assert!(!ip_in_cidr(
        "11.0.0.1".parse().unwrap(),
        "10.0.0.0".parse().unwrap(),
        8
    ));
    assert!(ip_in_cidr(
        "1.2.3.4".parse().unwrap(),
        "0.0.0.0".parse().unwrap(),
        0
    ));
    let rule = parse_ip_rule("192.0.2.1/32").unwrap();
    assert!(ip_in_rules(&[rule], "192.0.2.1".parse().unwrap()));
    let mut cfg = test_cfg();
    cfg.ip_denylist = vec![parse_ip_rule("10.0.0.0/8").unwrap()];
    assert!(!is_ip_allowed(&cfg, "10.9.9.9".parse().unwrap()));
    assert!(is_ip_allowed(&cfg, "8.8.8.8".parse().unwrap()));
    cfg.ip_allowlist = vec![parse_ip_rule("8.8.8.8").unwrap()];
    assert!(!is_ip_allowed(&cfg, "1.1.1.1".parse().unwrap()));
}

#[tokio::test]
async fn rate_limiter_memory_fallback() {
    let limiter = RateLimiter::new(0, 600, None, "fedi3".to_string(), 1);
    assert!(limiter.check("1.1.1.1".to_string(), "b", 2).await);
    assert!(limiter.check("1.1.1.1".to_string(), "b", 2).await);
    assert!(!limiter.check("1.1.1.1".to_string(), "b", 2).await);
    // Separate bucket is independent.
    assert!(limiter.check("1.1.1.1".to_string(), "other", 2).await);
    // Weighted requests count against the limit.
    assert!(
        !limiter
            .check_weighted("2.2.2.2".to_string(), "w", 3, 5)
            .await
    );
}

#[tokio::test]
async fn rate_limiter_noisy_backoff() {
    let limiter = RateLimiter::new(1, 10, None, "fedi3".to_string(), 1);
    assert!(limiter.noisy_block_remaining("9.9.9.9").await.is_none());
    limiter.register_noisy("9.9.9.9", now_ms()).await;
    assert!(limiter.noisy_block_remaining("9.9.9.9").await.is_some());
    assert!(!limiter.check("9.9.9.9".to_string(), "b", 100).await);
}

#[test]
fn normalized_origin_handles_default_ports() {
    assert_eq!(
        normalized_origin("http", "localhost:80"),
        normalized_origin("http", "localhost")
    );
    assert_eq!(
        normalized_origin("https", "relay.example:443"),
        normalized_origin("https", "relay.example")
    );
    assert_ne!(
        normalized_origin("http", "localhost:8787"),
        normalized_origin("http", "localhost")
    );
}

#[test]
fn host_allowed_for_base_domain() {
    let mut cfg = test_cfg();
    cfg.base_domain = Some("relay.example".to_string());
    assert!(host_allowed_for_cfg(&cfg, "alice.relay.example"));
    assert!(host_allowed_for_cfg(&cfg, "relay.example"));
    assert!(!host_allowed_for_cfg(&cfg, "evil.example"));
    assert!(!host_allowed_for_cfg(&cfg, "alice.relay.example.evil.com"));
    let mut no_base = test_cfg();
    no_base.base_domain = None;
    assert!(host_allowed_for_cfg(&no_base, "anything.example"));
}

#[test]
fn canonical_redirect_with_explicit_port() {
    let cfg = test_cfg();
    let headers = hmap(&[("Host", "127.0.0.1:8787")]);
    assert!(maybe_redirect_canonical(&cfg, &headers, &Method::GET, "/users/u", None).is_none());

    let headers = hmap(&[("Host", "127.0.0.1")]);
    let resp = maybe_redirect_canonical(&cfg, &headers, &Method::GET, "/users/u", Some("a=1"))
        .expect("redirect expected");
    assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        resp.headers().get("Location").unwrap().to_str().unwrap(),
        "http://127.0.0.1:8787/users/u?a=1"
    );
    // POST must never redirect (signature would break).
    assert!(maybe_redirect_canonical(&cfg, &headers, &Method::POST, "/inbox", None).is_none());
}

#[test]
fn signature_header_quoted_parsing() {
    let raw = r#"keyId="https://relay.example/users/a#k",algorithm="ed25519",headers="(request-target) host date digest",signature="c2ln""#;
    let params = parse_signature_header(raw).unwrap();
    assert_eq!(params.key_id, "https://relay.example/users/a#k");
    assert_eq!(params.algorithm.as_deref(), Some("ed25519"));
    assert_eq!(
        params.headers,
        vec!["(request-target)", "host", "date", "digest"]
    );
    assert_eq!(params.signature, b"sig");
}

#[test]
fn signature_header_case_insensitive_and_quoted_commas() {
    let raw = r#"KEYID="https://x.example/users/a#k",Headers="(request-target) host date",Signature="c2ln",Algorithm="HS2019""#;
    let params = parse_signature_header(raw).unwrap();
    assert_eq!(params.algorithm.as_deref(), Some("hs2019"));
    assert_eq!(params.signature, b"sig");
    assert!(parse_signature_header(r#"keyId="x""#).is_err());
    assert!(parse_signature_header(r#"headers="date",signature="c2ln""#).is_err());
}

#[test]
fn signed_header_minimum_set_is_enforced() {
    let params = parse_signature_header(
        r#"keyId="https://x/users/a#k",headers="(request-target) host date",signature="c2ln""#,
    )
    .unwrap();
    assert!(require_signed_headers(&params, false).is_ok());
    assert!(require_signed_headers(&params, true).is_err());
}

#[test]
fn signing_string_includes_request_target() {
    let headers = hmap(&[
        ("Host", "relay.example"),
        ("Date", "Tue, 01 Jan 2030 00:00:00 GMT"),
    ]);
    let uri: http::Uri = "/inbox?x=1".parse().unwrap();
    let signed = build_signing_string(
        &Method::POST,
        &uri,
        &headers,
        &[
            "(request-target)".to_string(),
            "host".to_string(),
            "date".to_string(),
        ],
    )
    .unwrap();
    assert_eq!(
        signed,
        "(request-target): post /inbox?x=1\nhost: relay.example\ndate: Tue, 01 Jan 2030 00:00:00 GMT"
    );
    assert!(build_signing_string(
        &Method::POST,
        &uri,
        &headers,
        &["host".to_string(), "missing".to_string()]
    )
    .is_err());
}

#[test]
fn digest_verification() {
    let body = b"hello world";
    let digest = format!("SHA-256={}", B64.encode(Sha256::digest(body)));
    let headers = hmap(&[("Digest", &digest)]);
    assert!(verify_digest_header(&headers, Some(body), true).is_ok());
    // Multi-algorithm header: SHA-256 entry is accepted.
    let multi = format!("SHA-512=abc,{}", digest);
    let headers = hmap(&[("Digest", &multi)]);
    assert!(verify_digest_header(&headers, Some(body), true).is_ok());
    // Wrong digest.
    let headers = hmap(&[("Digest", "SHA-256=AAAA")]);
    assert!(verify_digest_header(&headers, Some(body), true).is_err());
    // Missing digest on POST.
    assert!(verify_digest_header(&HeaderMap::new(), Some(body), true).is_err());
    // Unsupported algorithm only.
    let headers = hmap(&[("Digest", "SHA-512=abc")]);
    assert!(verify_digest_header(&headers, Some(body), true).is_err());
}

#[test]
fn ed25519_signature_roundtrip() {
    use rand::{rngs::SysRng, Rng as _};
    let mut seed = [0u8; 32];
    rand::rand_core::UnwrapErr(SysRng).fill_bytes(&mut seed);
    let signing = ed25519_dalek::SigningKey::from_bytes(&seed);
    let verifying = signing.verifying_key();
    let message = b"relay-signed-request";
    let sig = signing.sign(message);
    let raw_pk = B64.encode(verifying.to_bytes());
    assert!(verify_signature_ed25519(
        &raw_pk,
        "relay-signed-request",
        &sig.to_bytes()
    ));
    assert!(!verify_signature_ed25519(
        &raw_pk,
        "relay-signed-requesT",
        &sig.to_bytes()
    ));
    assert!(verify_signature_with_algorithm(
        &raw_pk,
        "relay-signed-request",
        &sig.to_bytes(),
        Some("ed25519")
    ));
}

#[test]
fn rsa_signature_roundtrip() {
    let private = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    let pem = fedi3_protocol::crypto::rsa_public_pem(&private).unwrap();
    let message = "signed-string";
    let sig = fedi3_protocol::crypto::rsa_sign_sha256(&private, message.as_bytes()).unwrap();
    assert!(verify_signature_rsa_sha256(&pem, message, &sig));
    assert!(!verify_signature_rsa_sha256(&pem, "tampered", &sig));
    assert!(verify_signature_with_algorithm(
        &pem,
        message,
        &sig,
        Some("rsa-sha256")
    ));
}

#[test]
fn escape_like_keeps_wildcards_as_text() {
    assert_eq!(escape_like("100%_x\\y"), "100\\%\\_x\\\\y");
}

#[test]
fn activity_id_and_username_validation() {
    let body = Bytes::from(r#"{"id":"https://x.example/activities/1","type":"Create"}"#);
    assert_eq!(
        extract_activity_id(&body),
        Some("https://x.example/activities/1".to_string())
    );
    assert_eq!(extract_activity_id(&Bytes::from("{}")), None);
    assert!(is_valid_username("alice_01-x"));
    assert!(!is_valid_username("Alice"));
    assert!(!is_valid_username(""));
    assert!(!is_valid_username("a.b"));
}

#[test]
fn media_type_and_extension_policy() {
    assert!(media_type_allowed("image/png"));
    assert!(media_type_allowed("video/mp4; codecs=avc1"));
    assert!(media_type_allowed("application/pdf"));
    assert!(media_type_allowed("application/octet-stream"));
    assert!(!media_type_allowed("text/html"));
    assert_eq!(safe_extension("PNG"), "png");
    assert_eq!(safe_extension("tar.gz"), "bin");
    assert_eq!(safe_extension("#weird?"), "bin");
}

#[test]
fn sanitize_key_rejects_traversal() {
    assert_eq!(media_store::sanitize_key("../etc/passwd"), "etc/passwd");
    assert_eq!(media_store::sanitize_key("a//b/./c"), "a/b/c");
    assert_eq!(
        media_store::sanitize_key("/prefix/alice/x.png"),
        "prefix/alice/x.png"
    );
}

#[test]
fn sqlite_schema_migration_is_idempotent() {
    let (db, _dir) = test_db();
    db.init().unwrap();
    let conn = db.open_sqlite_conn().unwrap();
    let version: i64 = conn
        .query_row("SELECT version FROM schema_version WHERE id = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
    // A newer database must be rejected explicitly (RD-03).
    conn.execute(
        "UPDATE schema_version SET version = ?1 WHERE id = 1",
        params![SCHEMA_VERSION + 1],
    )
    .unwrap();
    let err = db.init().unwrap_err();
    assert!(format!("{err}").contains("newer"));
}

#[test]
fn inbox_dedupe_prevents_double_delivery() {
    let (db, _dir) = test_db();
    assert!(db.insert_inbox_dedupe("act-1", "alice").unwrap());
    assert!(!db.insert_inbox_dedupe("act-1", "alice").unwrap());
    assert!(db.insert_inbox_dedupe("act-1", "bob").unwrap());
    db.delete_inbox_dedupe("act-1", "alice").unwrap();
    assert!(db.insert_inbox_dedupe("act-1", "alice").unwrap());
}

#[tokio::test]
async fn late_authentication_cannot_replace_a_newer_tunnel() {
    let (state, _dir) = test_state(test_cfg()).await;
    let handle = |conn_id| {
        let (tx, _rx) = mpsc::channel(1);
        TunnelHandle {
            tx,
            conn_id,
            inflight: Arc::new(RwLock::new(HashMap::new())),
        }
    };
    assert!(install_tunnel(&state, "alice".into(), handle(2)).await);
    assert!(!install_tunnel(&state, "alice".into(), handle(1)).await);
    assert_eq!(state.tunnels.read().await["alice"].conn_id, 2);
}

#[tokio::test]
async fn paired_tunnel_disconnect_routes_to_survivor_and_revocation_closes_all() {
    let (state, _dir) = test_state(test_cfg()).await;
    let (a, _a_rx) = mpsc::channel(1);
    let (b, _b_rx) = mpsc::channel(1);
    let (c, _c_rx) = mpsc::channel(1);
    let handle = |tx, conn_id| TunnelHandle {
        tx,
        conn_id,
        inflight: Arc::new(RwLock::new(HashMap::new())),
    };
    assert!(install_tunnel(&state, "alice".into(), handle(a, 1)).await);
    assert!(install_tunnel(&state, "alice".into(), handle(b, 2)).await);
    assert!(install_tunnel(&state, "bob".into(), handle(c, 3)).await);
    let alice_closed = state.tunnel_connections.read().await[&1].closed.clone();
    let bob_closed = state.tunnel_connections.read().await[&3].closed.clone();
    remove_tunnel(&state, "alice", 2).await;
    assert_eq!(state.tunnels.read().await["alice"].conn_id, 1);
    disconnect_user_tunnels(&state, "alice").await;
    assert!(alice_closed.is_cancelled());
    assert!(!bob_closed.is_cancelled());
    assert!(!state.tunnels.read().await.contains_key("alice"));
    assert_eq!(state.tunnels.read().await["bob"].conn_id, 3);
    remove_tunnel(&state, "alice", 1).await;
    assert!(!state.tunnels.read().await.contains_key("alice"));
}

#[test]
fn concurrent_spool_writers_respect_atomic_quota() {
    let (db, _dir) = test_db();
    db.create_user("alice", "test-token-for-spool").unwrap();
    let db = Arc::new(db);
    let mut cfg = test_cfg();
    cfg.spool_max_bytes_per_user = 10;
    cfg.spool_max_rows_per_user = 2;
    let gate = Arc::new(std::sync::Barrier::new(8));
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let db = db.clone();
            let cfg = cfg.clone();
            let gate = gate.clone();
            std::thread::spawn(move || {
                gate.wait();
                db.enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 8)
                    .is_ok()
            })
        })
        .collect();
    assert_eq!(
        tasks
            .into_iter()
            .filter_map(|task| task.join().unwrap().then_some(()))
            .count(),
        1
    );
    let (rows, bytes) = db.spool_stats("alice").unwrap();
    assert_eq!(rows, 1);
    assert_eq!(bytes, 8);
}

#[test]
fn spool_byte_cap_rejects_new_without_evicting_oldest() {
    let (db, _dir) = test_db();
    db.create_user("alice", "test-token-for-spool").unwrap();
    let mut cfg = test_cfg();
    cfg.spool_max_bytes_per_user = 10;
    cfg.spool_max_rows_per_user = 100;
    db.enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 8)
        .unwrap();
    assert!(db
        .enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 8)
        .is_err());
    let items = db.list_spool("alice", 10).unwrap();
    assert_eq!(items.len(), 1);
    // A body larger than the whole cap is rejected instead of evicting all.
    assert!(db
        .enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 11)
        .is_err());
}

#[test]
fn retention_cleanup_removes_old_rows() {
    let (db, _dir) = test_db();
    let old = now_ms() - 10_000;
    {
        let conn = db.open_sqlite_conn().unwrap();
        conn.execute(
            "INSERT INTO admin_audit(action, ok, created_at_ms) VALUES ('old', 1, ?1)",
            params![old],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO peer_registry(peer_id, last_seen_ms) VALUES ('old-peer', ?1)",
            params![old],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO relay_registry(relay_url, last_seen_ms) VALUES ('https://old.example', ?1)",
            params![old],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO relay_user_directory(actor_url, username, relay_url, updated_at_ms) VALUES ('https://old.example/users/a','a','https://old.example', ?1)",
            params![old],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO inbox_dedupe(activity_id, recipient, created_at_ms) VALUES ('act','a', ?1)",
            params![old],
        )
        .unwrap();
    }
    let note = RelayNoteIndex {
        note_id: "note-old".to_string(),
        actor_id: None,
        published_ms: None,
        content_text: "old".to_string(),
        content_html: "old".to_string(),
        note_json: "{}".to_string(),
        created_at_ms: old,
        tags: Vec::new(),
    };
    db.upsert_relay_note(&note, true).unwrap();

    assert_eq!(db.cleanup_admin_audit(1).unwrap(), 1);
    assert_eq!(db.cleanup_peer_registry(1).unwrap(), 1);
    assert_eq!(db.cleanup_relay_registry(1).unwrap(), 1);
    assert_eq!(db.cleanup_relay_user_directory(1).unwrap(), 1);
    assert_eq!(db.cleanup_inbox_dedupe(1).unwrap(), 1);
    assert_eq!(db.cleanup_relay_notes(1).unwrap(), 1);

    let conn = db.open_sqlite_conn().unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM relay_notes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn relay_search_uses_escape_and_ignores_html() {
    use fedi3_protocol::search::SearchQuery;
    let (db, _dir) = test_db();
    for (id, html) in [
        ("n1", "<p>100% off</p>"),
        ("n2", "<p>foo_bar</p>"),
        ("n3", "<p>fooXbar</p>"),
        ("n4", "<b class=\"marker\">plain</b> text<br>second line"),
    ] {
        let note = serde_json::json!({
            "id": id, "type": "Note", "attributedTo": "https://x.example/users/a",
            "to": ["https://www.w3.org/ns/activitystreams#Public"], "content": html,
            "summary": "A warning", "attachment": [{"type": "Image", "name": "A red bicycle"}],
        });
        db.upsert_relay_note(&note_to_index(&note).unwrap(), true)
            .unwrap();
    }
    let found = |q: &str| {
        let page = db
            .search_relay_notes(
                &SearchQuery::parse(q),
                10,
                None,
                None,
                SearchTotalMode::Exact,
            )
            .unwrap();
        let mut ids: Vec<String> = page
            .items
            .iter()
            .map(|json| serde_json::from_str::<serde_json::Value>(json).unwrap())
            .map(|note| note["id"].as_str().unwrap().to_string())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(found("100%"), ["n1"]);
    assert_eq!(found("foo_bar"), ["n2"]);
    assert_eq!(found("plain text second"), ["n4"]);
    // The markup is not part of the search (M-01), what a person reads is.
    assert!(found("marker").is_empty());
    assert_eq!(found("warning bicycle off"), ["n1"]);
    assert!(found("\"off a warning\"").is_empty());
}

#[tokio::test]
async fn forward_timeout_spools_and_clears_inflight() {
    let cfg = test_cfg();
    let (state, _dir) = test_state(cfg).await;
    {
        let db = state.db.clone();
        db.create_user("alice", &"t".repeat(32)).await.unwrap();
    }
    let (tx, _rx) = mpsc::channel::<TunnelRequest>(4);
    let inflight = Arc::new(RwLock::new(HashMap::new()));
    state.tunnels.write().await.insert(
        "alice".to_string(),
        TunnelHandle {
            tx,
            conn_id: 1,
            inflight: inflight.clone(),
        },
    );
    let resp = forward_to_user(
        state.clone(),
        "alice".to_string(),
        Method::POST,
        "/users/alice/outbox",
        String::new(),
        HeaderMap::new(),
        Bytes::from_static(b"{}"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::GATEWAY_TIMEOUT);
    assert!(inflight.read().await.is_empty());
    let db = state.db.clone();
    assert_eq!(db.list_spool("alice", 10).await.unwrap().len(), 1);
}

#[test]
fn public_ip_classification_rejects_ssrf_targets() {
    let public = ["8.8.8.8", "1.1.1.1", "2001:4860::1", "2606:4700::1111"];
    let non_public = [
        "127.0.0.1",
        "127.0.0.2",
        "::1",
        "0.0.0.0",
        "::",
        "10.0.0.1",
        "10.255.255.254",
        "172.16.0.1",
        "172.31.255.254",
        "192.168.0.1",
        "192.168.255.254",
        "169.254.169.254",
        "100.64.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "fc00::1",
        "fd12:3456:789a::1",
        "fe80::1",
        "::ffff:127.0.0.1",
    ];
    for raw in public {
        let ip: IpAddr = raw.parse().unwrap();
        assert!(is_public_ip(&ip), "{raw} should be public");
    }
    for raw in non_public {
        let ip: IpAddr = raw.parse().unwrap();
        assert!(!is_public_ip(&ip), "{raw} should be rejected");
    }
}

#[tokio::test]
async fn fetch_policy_rejects_non_http_and_private_literals() {
    assert!(ensure_fetch_target_allowed("ftp://example.com/x", false)
        .await
        .is_err());
    assert!(
        ensure_fetch_target_allowed("http://127.0.0.1:5432/x", false)
            .await
            .is_err()
    );
    assert!(ensure_fetch_target_allowed("http://[::1]:8080/x", false)
        .await
        .is_err());
    // The escape hatch bypasses only the address check, never the scheme.
    assert!(ensure_fetch_target_allowed("http://127.0.0.1:5432/x", true)
        .await
        .is_ok());
    assert!(ensure_fetch_target_allowed("ftp://127.0.0.1/x", true)
        .await
        .is_err());
}

#[test]
fn postgres_search_tsv_migration_is_idempotent_and_complete() {
    // Live Postgres is unavailable in this environment (no Docker), so the
    // migration statements themselves are asserted here.
    assert!(PG_SEARCH_TSV_ADD_COLUMN_SQL.contains("ADD COLUMN IF NOT EXISTS search_tsv tsvector"));
    assert!(PG_SEARCH_TSV_ADD_COLUMN_SQL.contains("GENERATED ALWAYS AS"));
    assert!(PG_SEARCH_TSV_ADD_COLUMN_SQL.contains("to_tsvector('simple'"));
    assert!(PG_SEARCH_TSV_BACKFILL_SQL.contains("UPDATE relay_notes"));
    assert!(PG_SEARCH_TSV_BACKFILL_SQL.contains("IS DISTINCT FROM"));
    assert!(PG_SEARCH_TSV_INDEX_SQL.contains("CREATE INDEX IF NOT EXISTS"));
    assert!(PG_SEARCH_TSV_INDEX_SQL.contains("USING GIN (search_tsv)"));
    assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("CREATE OR REPLACE FUNCTION"));
    assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("DROP TRIGGER IF EXISTS"));
    assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("CREATE TRIGGER relay_notes_search_tsv_tr"));
    assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("BEFORE INSERT OR UPDATE OF content_text"));

    assert!(PG_TAG_TSV_ADD_COLUMN_SQL.contains("ADD COLUMN IF NOT EXISTS tag_tsv tsvector"));
    assert!(PG_TAG_TSV_BACKFILL_SQL.contains("UPDATE relay_note_tags"));
    assert!(PG_TAG_TSV_INDEX_SQL.contains("CREATE INDEX IF NOT EXISTS"));
    assert!(PG_TAG_TSV_INDEX_SQL.contains("USING GIN (tag_tsv)"));
    assert!(PG_TAG_TSV_TRIGGER_SQL.contains("CREATE OR REPLACE FUNCTION"));
    assert!(PG_TAG_TSV_TRIGGER_SQL.contains("DROP TRIGGER IF EXISTS"));
    assert!(PG_TAG_TSV_TRIGGER_SQL.contains("CREATE TRIGGER relay_note_tags_tag_tsv_tr"));

    // Fresh installs must get the same DDL from the shipped schema.
    let schema = include_str!("../sql/postgres_schema.sql");
    assert!(schema.contains("ADD COLUMN IF NOT EXISTS search_tsv tsvector"));
    assert!(schema.contains("ADD COLUMN IF NOT EXISTS tag_tsv tsvector"));
    assert!(schema.contains("idx_relay_notes_search_tsv"));
    assert!(schema.contains("idx_relay_note_tags_tsv"));
    assert!(schema.contains("relay_notes_search_tsv_sync"));
    assert!(schema.contains("relay_note_tags_tag_tsv_sync"));
    assert!(schema.contains("CREATE TRIGGER relay_notes_search_tsv_tr"));
    assert!(schema.contains("CREATE TRIGGER relay_note_tags_tag_tsv_tr"));
}

#[test]
fn parses_directory_seeds_and_skips_self_and_invalid_entries() {
    let value = serde_json::json!({
        "schema": "fedi3-relay-directory/v1",
        "relays": [
            {"url": "https://self.example.test/"},
            {"url": "https://relay-a.example.test"},
            {"url": "ftp://ignored.example.test"},
            {"url": "https://relay-a.example.test"},
            {"url": "https://relay-b.example.test"}
        ]
    });
    let seeds = parse_directory_seeds(&value, Some("https://self.example.test"));
    assert_eq!(
        seeds,
        vec![
            "https://relay-a.example.test".to_string(),
            "https://relay-b.example.test".to_string(),
        ]
    );
}

#[test]
fn default_directory_sources_are_https() {
    assert!(!DEFAULT_RELAY_DIRECTORY_URLS.is_empty());
    for url in DEFAULT_RELAY_DIRECTORY_URLS {
        assert!(url.starts_with("https://"));
    }
}

#[tokio::test]
async fn identity_pair_and_chat_spool_roundtrip() {
    let (state, _dir) = test_state(test_cfg()).await;
    let token = "test-token-0123456789abcdef";
    state
        .db
        .verify_or_register(&state.cfg, "alice", token)
        .await
        .unwrap();
    let auth = hmap(&[("Authorization", &format!("Bearer {token}"))]);
    let peer: SocketAddr = "127.0.0.1:12345".parse().unwrap();
    let envelope = serde_json::json!({
        "v": 2,
        "alg": "aes-256-gcm",
        "kdf": "hkdf-sha256",
        "salt_b64": "AA==",
        "nonce_b64": "AA==",
        "ciphertext_b64": "AA==",
        "mac_b64": "AA=="
    });
    let body = Bytes::from(serde_json::to_vec(&envelope).unwrap());

    let response = user_identity_put(
        State(state.clone()),
        ConnectInfo(peer),
        Path("alice".to_string()),
        auth.clone(),
        body.clone(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = user_identity_get(
        State(state.clone()),
        ConnectInfo(peer),
        Path("alice".to_string()),
        auth.clone(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let stored: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(stored, envelope);

    // Once the stronger package is stored, an older client cannot put its own back.
    for (version, expected) in [
        (3, StatusCode::NO_CONTENT),
        (2, StatusCode::CONFLICT),
        (4, StatusCode::BAD_REQUEST),
        (3, StatusCode::NO_CONTENT),
    ] {
        let mut package = envelope.clone();
        package["v"] = version.into();
        let response = user_identity_put(
            State(state.clone()),
            ConnectInfo(peer),
            Path("alice".to_string()),
            auth.clone(),
            Bytes::from(serde_json::to_vec(&package).unwrap()),
        )
        .await;
        assert_eq!(response.status(), expected, "version {version}");
    }

    let code = "0123456789abcdef0123456789abcdef";
    let response = pair_session_put(
        State(state.clone()),
        ConnectInfo(peer),
        Path(code.to_string()),
        RawQuery(Some("user=alice".to_string())),
        auth.clone(),
        body.clone(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = pair_session_get(
        State(state.clone()),
        ConnectInfo(peer),
        Path(code.to_string()),
        HeaderMap::new(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let chat_envelope = serde_json::json!({
        "v": 1,
        "thread_id": "thread-1",
        "message_id": "message-1",
        "sender_actor": "https://relay.example/users/alice",
        "sender_device": "dev-1",
        "sender_peer_id": "peer-1",
        "created_at_ms": 1,
        "kem_alg": "kyber768",
        "kem_ciphertext_b64": "AA==",
        "kem_key_id": "identity",
        "nonce_b64": "AA==",
        "ciphertext_b64": "AA=="
    });
    let id = state
        .db
        .insert_chat_spool("alice", &serde_json::to_string(&chat_envelope).unwrap())
        .await
        .unwrap();
    assert!(id > 0);

    let response = chat_spool_get(
        State(state.clone()),
        ConnectInfo(peer),
        RawQuery(Some("user=alice&after=0&limit=10".to_string())),
        auth.clone(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let spool: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(spool["items"][0]["id"], id);
    assert_eq!(spool["items"][0]["envelope"]["message_id"], "message-1");
    assert_eq!(spool["latest_id"], id);

    let bad = hmap(&[("Authorization", "Bearer wrong-token-0123456789")]);
    let response = user_identity_get(
        State(state.clone()),
        ConnectInfo(peer),
        Path("alice".to_string()),
        bad,
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn chat_inbox_is_spooled_before_forwarding() {
    let (state, _dir) = test_state(test_cfg()).await;
    let token = "test-token-0123456789abcdef";
    state
        .db
        .verify_or_register(&state.cfg, "alice", token)
        .await
        .unwrap();
    let peer: SocketAddr = "127.0.0.1:12345".parse().unwrap();
    let body = signed_chat_fixture(&state).await;
    let response = forward_user_rest(
        State(state.clone()),
        ConnectInfo(peer),
        Path(("alice".to_string(), "_fedi3/chat/inbox".to_string())),
        RawQuery(None),
        Method::POST,
        HeaderMap::new(),
        body,
    )
    .await
    .into_response();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let rows = state.db.chat_spool_after("alice", 0, 10).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].1.contains("message-1"));
}
#[tokio::test]
async fn presence_reaches_a_connected_client_and_is_never_stored() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .verify_or_register(&state.cfg, "alice", "fixture-token-0123456789")
        .await
        .unwrap();
    let body = signed_chat_fixture_in(&state, "presence:https://relay.example/users/bob").await;
    let send = |state: AppState, body: Bytes| {
        spool_chat_envelope(
            state,
            "alice".into(),
            Method::POST,
            "/_fedi3/chat/inbox".into(),
            String::new(),
            HeaderMap::new(),
            body,
        )
    };

    let response = send(state.clone(), body.clone()).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);

    // An app in the background is reported as away, until it connects.
    let away_header = fedi3_protocol::chat::RECIPIENT_PRESENCE_HEADER;
    assert!(response.headers().get(away_header).is_none());
    let poll = device_sync::PollingDevice::from_query(Some("pq=keepalive&presence=away"));
    state.account_events.note_client("alice", &poll);
    let response = send(state.clone(), body.clone()).await;
    assert_eq!(
        response.headers().get(away_header).unwrap(),
        fedi3_protocol::chat::RECIPIENT_AWAY
    );

    let (tx, mut rx) = mpsc::channel::<TunnelRequest>(4);
    let tunnel = TunnelHandle {
        tx,
        conn_id: 1,
        inflight: Arc::new(RwLock::new(HashMap::new())),
    };
    assert!(install_tunnel(&state, "alice".into(), tunnel).await);
    let client = tokio::spawn(async move {
        let msg = rx.recv().await.unwrap();
        let _ = msg.resp_tx.send(RelayHttpResponse {
            id: msg.id,
            status: 200,
            headers: Vec::new(),
            body_b64: String::new(),
        });
        msg.req
    });
    let response = send(state.clone(), body.clone()).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert!(response.headers().get(away_header).is_none());
    assert_eq!(client.await.unwrap().body_b64, B64.encode(&body));

    assert!(state
        .db
        .chat_spool_after("alice", 0, 10)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(state.db.spool_stats("alice").await.unwrap().0, 0);
}

#[tokio::test]
async fn stored_presence_is_removed_and_messages_stay() {
    let (state, _dir) = test_state(test_cfg()).await;
    let message = signed_chat_fixture(&state).await;
    let presence = signed_chat_fixture_in(&state, "presence:https://relay.example/users/bob").await;
    for body in [&presence, &message, &presence] {
        let envelope = std::str::from_utf8(body).unwrap();
        state.db.insert_chat_spool("alice", envelope).await.unwrap();
    }
    assert_eq!(state.db.purge_spooled_presence().await.unwrap(), 2);
    let rows = state.db.chat_spool_after("alice", 0, 10).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1.as_bytes(), &message[..]);
    // Ids are not reused: clients keep a cursor on the last one they read.
    let next = state.db.insert_chat_spool("alice", "{}").await.unwrap();
    assert!(next > 3);
}

async fn signed_chat_fixture(state: &AppState) -> Bytes {
    signed_chat_fixture_in(state, "thread-1").await
}

async fn signed_chat_fixture_in(state: &AppState, thread_id: &str) -> Bytes {
    use fedi3_protocol::chat::ChatEnvelope;
    let private = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
    let public = fedi3_protocol::crypto::rsa_public_pem(private).unwrap();
    let actor = "https://relay.example/users/alice";
    state
        .db
        .upsert_actor_cache(
            "alice",
            &serde_json::json!({"id":actor,"publicKey":{"owner":actor,"publicKeyPem":public}})
                .to_string(),
        )
        .await
        .unwrap();
    let mut env = ChatEnvelope {
        v: 1,
        thread_id: thread_id.into(),
        message_id: "message-1".into(),
        sender_actor: actor.into(),
        sender_device: "dev-1".into(),
        sender_peer_id: "peer-1".into(),
        created_at_ms: now_ms(),
        kem_alg: "kyber768".into(),
        kem_ciphertext_b64: B64.encode([0u8; 1088]),
        kem_key_id: "identity".into(),
        nonce_b64: B64.encode([0u8; 12]),
        ciphertext_b64: B64.encode([0u8; 16]),
        signature_b64: None,
        pq_signature_b64: None,
    };
    env.signature_b64 = Some(
        B64.encode(
            fedi3_protocol::crypto::rsa_sign_sha256(private, &serde_json::to_vec(&env).unwrap())
                .unwrap(),
        ),
    );
    Bytes::from(serde_json::to_vec(&env).unwrap())
}

/// Every signal of a call is checked: reading the sender's document each time took seconds,
/// and the relay at its home refused so many requests. A new key counts at once.
#[tokio::test]
async fn the_document_of_a_remote_sender_is_read_once_until_its_key_changes() {
    use fedi3_protocol::chat::ChatEnvelope;
    let private = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
    let public = fedi3_protocol::crypto::rsa_public_pem(private).unwrap();
    let mut cfg = test_cfg();
    cfg.allow_private_actor_fetch = true;
    let (state, _dir) = test_state(cfg).await;
    let body = signed_chat_fixture(&state).await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let actor = format!("http://{}/users/bob", listener.local_addr().unwrap());
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    // The first key it shows is not the one that signs.
    let shown = Arc::new(std::sync::Mutex::new("an older key".to_string()));
    let app = {
        let (reads, shown, actor) = (reads.clone(), shown.clone(), actor.clone());
        Router::new().route(
            "/users/bob",
            get(move || async move {
                reads.fetch_add(1, Ordering::Relaxed);
                let key = shown.lock().unwrap().clone();
                axum::Json(
                    serde_json::json!({"id":actor,"publicKey":{"owner":actor,"publicKeyPem":key}}),
                )
            }),
        )
    };
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let mut env: ChatEnvelope = serde_json::from_slice(&body).unwrap();
    env.sender_actor = actor.clone();
    env.signature_b64 = None;
    let signature =
        fedi3_protocol::crypto::rsa_sign_sha256(private, &serde_json::to_vec(&env).unwrap());
    env.signature_b64 = Some(B64.encode(signature.unwrap()));
    let body = Bytes::from(serde_json::to_vec(&env).unwrap());

    let check = || pairing::validate_chat_spool_envelope(&state, &body);
    assert!(check().await.is_err());
    *shown.lock().unwrap() = public;
    for _ in 0..5 {
        check().await.unwrap();
    }
    assert_eq!(reads.load(Ordering::Relaxed), 2);
    // The known document does not fit any more: the signature decides, not the copy.
    state.signers.forget(&actor);
    *shown.lock().unwrap() = "a newer key".to_string();
    assert!(check().await.is_err());
    server.abort();
}

#[tokio::test]
async fn chat_spool_rejects_unsigned_tampered_and_disabled_without_writing() {
    let (state, _dir) = test_state(test_cfg()).await;
    state
        .db
        .verify_or_register(&state.cfg, "alice", "fixture-token-0123456789")
        .await
        .unwrap();
    let signed = signed_chat_fixture(&state).await;
    assert!(validate_chat_spool_envelope(&state, &signed).await.is_ok());
    let mut forged: serde_json::Value = serde_json::from_slice(&signed).unwrap();
    forged["message_id"] = serde_json::json!("forged");
    for body in [
        Bytes::from_static(b"{}"),
        Bytes::from(serde_json::to_vec(&forged).unwrap()),
    ] {
        let response = spool_chat_envelope(
            state.clone(),
            "alice".into(),
            Method::POST,
            "/_fedi3/chat/inbox".into(),
            String::new(),
            HeaderMap::new(),
            body,
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    assert!(state
        .db
        .chat_spool_after("alice", 0, 10)
        .await
        .unwrap()
        .is_empty());
    state.db.set_disabled("alice", true).await.unwrap();
    let response = spool_chat_envelope(
        state.clone(),
        "alice".into(),
        Method::POST,
        "/_fedi3/chat/inbox".into(),
        String::new(),
        HeaderMap::new(),
        signed,
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(state
        .db
        .chat_spool_after("alice", 0, 10)
        .await
        .unwrap()
        .is_empty());
}

#[test]
fn chat_spool_trims_by_account_count_not_global_id_distance() {
    let (db, _dir) = test_db();
    db.create_user("alice", "fixture-token-0123456").unwrap();
    db.insert_chat_spool("alice", "first").unwrap();
    let conn = db.open_sqlite_conn().unwrap();
    conn.execute(
        "INSERT INTO chat_spool(id,username,envelope,created_at_ms) VALUES(30000,'bob','other',0)",
        [],
    )
    .unwrap();
    db.insert_chat_spool("alice", "second").unwrap();
    db.trim_chat_spool("alice", 20000).unwrap();
    assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap().len(), 2);
    db.trim_chat_spool("alice", 1).unwrap();
    assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap()[0].1, "second");
}

#[test]
fn chat_spool_capacity_is_atomic_and_never_evicts_accepted_messages() {
    let (db, _dir) = test_db();
    db.create_user("alice", "fixture-token-0123456").unwrap();
    let db = Arc::new(db);
    let jobs: Vec<_> = (0..8)
        .map(|_| {
            let db = db.clone();
            std::thread::spawn(move || {
                db.insert_chat_spool_bounded("alice", "accepted", 2, 100)
                    .is_ok()
            })
        })
        .collect();
    assert_eq!(
        jobs.into_iter()
            .map(|j| j.join().unwrap())
            .filter(|ok| *ok)
            .count(),
        2
    );
    assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap().len(), 2);
    assert!(db
        .insert_chat_spool_bounded("alice", "oversize", 20, 1)
        .is_err());
    assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap().len(), 2);
}

#[test]
fn push_installations_register_concurrently_and_revoke_independently() {
    let (db, _dir) = test_db();
    db.create_user("alice", "fixture-token-0123456").unwrap();
    let db = Arc::new(db);
    db.relay_meta_set(
        "push:alice",
        &serde_json::json!({"provider":"apns","token":"legacy","expires_at_ms":now_ms()+60000})
            .to_string(),
    )
    .unwrap();
    let jobs:Vec<_>=(0..8).map(|i|{let db=db.clone();std::thread::spawn(move || db.update_push_registration("alice",&format!("installation-{i:016}"),Some(&serde_json::json!({"provider":"apns","token":format!("phone-{i}"),"expires_at_ms":now_ms()+60000}).to_string())).unwrap())}).collect();
    for job in jobs {
        job.join().unwrap();
    }
    assert_eq!(db.push_registrations("alice").unwrap().len(), 9);
    db.update_push_registration("alice", "installation-0000000000000000", None)
        .unwrap();
    assert_eq!(db.push_registrations("alice").unwrap().len(), 8);
    db.update_push_registration("alice", "legacy", None)
        .unwrap();
    assert_eq!(db.push_registrations("alice").unwrap().len(), 7);
    db.delete_user("alice").unwrap();
    assert!(db.push_registrations("alice").unwrap().is_empty());
    assert!(db
        .update_push_registration("alice", "late", Some("{}"))
        .is_err());
}

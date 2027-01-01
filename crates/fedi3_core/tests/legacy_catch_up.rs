/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Opening the app again must not read every page of everyone again.
#![allow(clippy::field_reassign_with_default)]

mod common;

use axum::extract::Path;
use common::*;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAGES: usize = 5;

#[derive(Default)]
struct Server {
    asked: Vec<usize>,
    newest: Option<Value>,
}

fn start(dir: PathBuf) -> u64 {
    let mut cfg = fedi3_core::runtime::CoreStartConfig::default();
    cfg.username = "alice".into();
    cfg.domain = "example.test".into();
    let port = free_port();
    // The identity stays the same when the port changes.
    cfg.public_base_url = "http://127.0.0.1:9".into();
    cfg.bind = format!("127.0.0.1:{port}");
    cfg.data_dir = Some(dir.to_string_lossy().into());
    cfg.internal_token = Some(INTERNAL_TOKEN.into());
    fedi3_core::runtime::start(cfg).unwrap()
}

fn meta(db: &std::path::Path, key: &str) -> Option<i64> {
    rusqlite::Connection::open(db)
        .unwrap()
        .query_row("SELECT value FROM local_meta WHERE key=?1", [key], |r| {
            r.get::<_, String>(0)
        })
        .ok()
        .and_then(|v| v.parse().ok())
}

fn set_meta(db: &std::path::Path, key: &str, value: i64) {
    let c = rusqlite::Connection::open(db).unwrap();
    c.busy_timeout(Duration::from_secs(5)).unwrap();
    c.execute(
        "INSERT INTO local_meta(key,value) VALUES(?1,?2) \
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        rusqlite::params![key, value.to_string()],
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_opening_stops_at_the_posts_it_knows() {
    ensure_test_env();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = Arc::new(Mutex::new(Server::default()));
    let (actor, pages) = (base.clone(), (base.clone(), server.clone()));
    let router = axum::Router::new()
        .route(
            "/users/bob",
            axum::routing::get(move || async move {
                axum::Json(json!({
                    "id": format!("{actor}/users/bob"), "type": "Person",
                    "preferredUsername": "bob", "inbox": format!("{actor}/inbox"),
                    "outbox": format!("{actor}/outbox/1"),
                }))
            }),
        )
        .route(
            "/outbox/{page}",
            axum::routing::get(move |Path(page): Path<usize>| async move {
                let (base, server) = pages;
                let mut server = server.lock().unwrap();
                server.asked.push(page);
                let bob = format!("{base}/users/bob");
                let mut items = vec![create_note(
                    &bob,
                    &format!("{bob}/notes/{page}"),
                    &format!("post {page}"),
                )];
                if page == 1 {
                    items.extend(server.newest.clone());
                }
                let next = (page < PAGES).then(|| format!("{base}/outbox/{}", page + 1));
                axum::Json(
                    json!({"type": "OrderedCollection", "orderedItems": items, "next": next}),
                )
            }),
        );
    let serving = tokio::spawn(async move { axum::serve(listener, router).await });

    let dir = fedi3_core::test_support::TempDir::new("catch-up");
    let db = dir.path().join("fedi3.db");
    let bob = format!("{base}/users/bob");
    let data = dir.path().to_path_buf();

    // One opening of the app: the pages it asked for, once it stops asking.
    let opening = async || {
        server.lock().unwrap().asked.clear();
        let data = data.clone();
        let handle = tokio::task::spawn_blocking(move || start(data))
            .await
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut last = (0, Instant::now());
        while Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let asked = server.lock().unwrap().asked.len();
            if asked != last.0 {
                last = (asked, Instant::now());
            }
            if asked > 0 && last.1.elapsed() > Duration::from_secs(1) {
                break;
            }
        }
        tokio::task::spawn_blocking(move || fedi3_core::runtime::stop(handle))
            .await
            .unwrap()
            .unwrap();
        server.lock().unwrap().asked.clone()
    };

    let first = {
        let data = data.clone();
        tokio::task::spawn_blocking(move || start(data))
            .await
            .unwrap()
    };
    tokio::task::spawn_blocking(move || fedi3_core::runtime::stop(first))
        .await
        .unwrap()
        .unwrap();
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute(
            "INSERT INTO following(actor_id,status,created_at_ms) VALUES(?1,1,1)",
            [&bob],
        )
        .unwrap();
    set_meta(&db, "legacy_sync_last_run_ms", 0);
    set_meta(&db, "legacy_sync_last_deep_ms", 0);

    assert_eq!(opening().await, [1, 2, 3, 4, 5], "nothing is known yet");
    let deep = meta(&db, "legacy_sync_last_deep_ms").unwrap();
    assert!(deep > 0);

    let an_hour_ago = deep - 3_600_000;
    set_meta(&db, "legacy_sync_last_run_ms", an_hour_ago);
    assert_eq!(opening().await, [1], "nothing new");

    server.lock().unwrap().newest = Some(create_note(&bob, &format!("{bob}/notes/new"), "new"));
    set_meta(&db, "legacy_sync_last_run_ms", an_hour_ago);
    assert_eq!(opening().await, [1, 2], "the page after the news is known");

    // Known posts do not prove that the older ones are here.
    set_meta(&db, "legacy_sync_last_run_ms", an_hour_ago);
    set_meta(&db, "legacy_sync_last_deep_ms", deep - 7 * 3_600_000);
    assert_eq!(opening().await, [1, 2, 3, 4, 5]);
    serving.abort();
}

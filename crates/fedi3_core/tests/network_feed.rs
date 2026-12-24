/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The Fedi3 feed holds the posts of accounts nobody here follows, read from their relay.
mod common;

use axum::{extract::Query, routing::get, Json, Router};
use common::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Queries = Arc<Mutex<Vec<HashMap<String, String>>>>;

/// A relay with one post per page, newest first.
async fn relay() -> (String, Queries) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let queries = Queries::default();
    let (seen, home) = (queries.clone(), base.clone());
    let notes = move |Query(query): Query<HashMap<String, String>>| {
        let (seen, home) = (seen.clone(), home.clone());
        async move {
            seen.lock().unwrap().push(query.clone());
            let note = |host: &str, user: &str, at: i64| {
                let actor = format!("{host}/users/{user}");
                json!({"created_at_ms": at, "note": {
                    "id": format!("{actor}/objects/{at}"), "type": "Note", "attributedTo": actor,
                    "content": user, "to": ["https://www.w3.org/ns/activitystreams#Public"]
                }})
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;
            let page = if query.contains_key("since") {
                json!({"items": [], "next": null, "deleted": []})
            } else if query.contains_key("cursor") {
                json!({"items": [note(&home, "peppe", now - 2_000)], "next": null})
            } else {
                let items = [
                    note(&home, "panormus", now - 1_000),
                    note("https://elsewhere.test", "forged", now - 1_500),
                ];
                json!({"items": items, "next": (now - 1_500).to_string(), "deleted": []})
            };
            Json(page)
        }
    };
    let app = Router::new().route("/_fedi3/relay/sync/notes", get(notes));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, queries)
}

async fn authors(core: &TestCore, timeline: &str) -> Vec<String> {
    let page: Value = core
        .get(&format!("/_fedi3/timeline/{timeline}"))
        .await
        .json()
        .await
        .unwrap();
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["object"]["content"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn the_fedi3_feed_holds_the_posts_of_every_account_of_a_relay() {
    let (relay, queries) = relay().await;
    let core = TestCore::with_config(|cfg| cfg.relay_ws = relay.replacen("http", "ws", 1)).unwrap();
    for _ in 0..100 {
        if authors(&core, "dht").await.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for timeline in ["dht", "unified", "discover"] {
        assert_eq!(
            authors(&core, timeline).await,
            ["panormus", "peppe"],
            "{timeline}"
        );
    }
    for timeline in ["home", "federated"] {
        assert!(authors(&core, timeline).await.is_empty(), "{timeline}");
    }
    let queries = queries.lock().unwrap();
    assert_eq!(queries.len(), 2);
    assert!(queries.iter().all(|query| query["home"] == "true"));
}

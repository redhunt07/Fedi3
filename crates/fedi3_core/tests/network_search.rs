/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A search reads this device and the relay, and shows only public posts.

#![allow(clippy::field_reassign_with_default)]

mod common;

use common::*;
use fedi3_core::social_db::SocialDb;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";
const TOKEN: &str = "relay-token-0123456789";

fn note(id: &str, day: u32, content: &str, to: &str) -> Value {
    json!({
        "id": format!("https://far.example/notes/{id}"),
        "type": "Note",
        "attributedTo": "https://far.example/users/bob",
        "published": format!("2026-05-{day:02}T12:00:00Z"),
        "content": content,
        "to": [to],
    })
}

/// A relay that answers every search with `notes`, newest first, as the real one does.
/// It stops answering once the returned flag is set.
async fn relay(notes: Vec<Value>) -> (String, Arc<Mutex<Vec<String>>>, Arc<AtomicBool>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let down = Arc::new(AtomicBool::new(false));
    let is_down = down.clone();
    let search =
        move |headers: axum::http::HeaderMap,
              axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>| {
            let authorized = headers["authorization"] == format!("Bearer {TOKEN}").as_str();
            log.lock().unwrap().push(format!("{}|{}", q["q"], q["tag"]));
            let cursor: Option<i64> = q.get("cursor").map(|c| c.parse().unwrap());
            let limit: usize = q["limit"].parse().unwrap();
            let published = |n: &Value| fedi3_protocol::search::published_ms(n, i64::MAX).unwrap();
            let mut items: Vec<Value> = notes
                .iter()
                .filter(|n| authorized && cursor.is_none_or(|c| published(n) < c))
                .cloned()
                .collect();
            items.sort_by_key(|n| std::cmp::Reverse(published(n)));
            items.truncate(limit);
            let next = (items.len() == limit).then(|| published(&items[limit - 1]).to_string());
            let status = if is_down.load(Ordering::SeqCst) {
                axum::http::StatusCode::SERVICE_UNAVAILABLE
            } else {
                axum::http::StatusCode::OK
            };
            let page = json!({"total": items.len(), "items": items, "next": next});
            async move { (status, axum::Json(page)) }
        };
    let app = axum::Router::new().route("/_fedi3/relay/search/notes", axum::routing::get(search));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("ws://{address}"), asked, down)
}

async fn search(core: &TestCore, query: &str) -> Value {
    let found = core
        .get(&format!("/_fedi3/search/notes?consistency=best&{query}"))
        .await;
    assert!(found.status().is_success(), "{query}");
    found.json().await.unwrap()
}

fn contents(found: &Value) -> Vec<&str> {
    found["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["object"]["content"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn a_search_merges_this_device_and_the_relay() {
    let followers = "https://far.example/users/bob/followers";
    let (relay_ws, asked, relay_down) = relay(vec![
        note("far-1", 1, "ciao dal relay, il primo", PUBLIC),
        note("far-9", 9, "ciao dal relay, l'ultimo", PUBLIC),
        note("here-5", 5, "ciao, copia del relay", PUBLIC),
        // What a relay must never send, and a device must never show.
        note("private", 8, "ciao solo per chi mi segue", followers),
        note("unrelated", 7, "tutt'altro", PUBLIC),
    ])
    .await;
    let core = TestCore::with_config(|cfg| {
        cfg.relay_ws = relay_ws.clone();
        cfg.relay_token = Some(TOKEN.into());
    })
    .unwrap();
    // The core logs the panics: without this a failed assertion says nothing.
    std::panic::set_hook(Box::new(|panic| eprintln!("{panic}")));
    let db = SocialDb::open(core.db_path()).unwrap();
    for stored in [
        note("here-3", 3, "ciao da qui, il 3", PUBLIC),
        note("here-5", 5, "ciao da qui, il 5", PUBLIC),
        note("here-6", 6, "ciao da qui, il 6", PUBLIC),
        note("mine", 10, "ciao ai soli amici", followers),
    ] {
        db.upsert_object(
            stored["id"].as_str().unwrap(),
            serde_json::to_vec(&stored).unwrap(),
        )
        .unwrap();
    }
    // A post of this account is found as soon as it is published.
    let actor = core.actor_url();
    for (id, to) in [
        ("public", PUBLIC),
        ("friends", &format!("{actor}/followers")),
    ] {
        let post = json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": format!("{actor}/activities/{id}"),
            "type": "Create",
            "actor": actor,
            "to": [to],
            "object": {
                "id": format!("{actor}/objects/{id}"),
                "type": "Note",
                "attributedTo": actor,
                "content": format!("ciao, scritto ora: {id}"),
                "to": [to],
            }
        });
        let sent = core
            .post_internal(
                &format!("/users/{}/outbox", core.username),
                &json_body(&post),
            )
            .await;
        assert!(sent.status().is_success(), "{id}: {}", sent.status());
    }

    let all = search(&core, "q=ciao").await;
    assert_eq!(
        contents(&all),
        [
            "<p>ciao, scritto ora: public</p>",
            "ciao dal relay, l'ultimo",
            "ciao da qui, il 6",
            "ciao da qui, il 5",
            "ciao da qui, il 3",
            "ciao dal relay, il primo",
        ],
        "{all}"
    );
    assert_eq!(all["network"], "ok");
    assert_eq!(all["next"], Value::Null);
    assert_eq!(all["items"][1]["fedi3SearchSource"], "relay");
    assert_eq!(all["items"][2]["fedi3SearchSource"], "local");

    // A page holds only what both sources have read in full.
    let first = search(&core, "q=ciao&limit=2").await;
    assert_eq!(
        contents(&first),
        [
            "<p>ciao, scritto ora: public</p>",
            "ciao dal relay, l'ultimo"
        ],
        "{first}"
    );
    let mut seen = contents(&first).len();
    let mut next = first["next"].as_str().map(str::to_string);
    while let Some(cursor) = next {
        let page = search(&core, &format!("q=ciao&limit=2&cursor={cursor}")).await;
        seen += contents(&page).len();
        next = page["next"].as_str().map(str::to_string);
    }
    assert_eq!(seen, 6);

    // The relay is asked with the words as they were typed.
    let filtered = search(&core, "q=ciao+from%3Abob+-primo+after%3A2026-05-04").await;
    assert_eq!(
        contents(&filtered),
        [
            "ciao dal relay, l'ultimo",
            "ciao da qui, il 6",
            "ciao da qui, il 5"
        ]
    );
    search(&core, "q=&tag=Fedi3").await;
    {
        let asked = asked.lock().unwrap();
        assert_eq!(asked[0], "ciao|");
        assert_eq!(
            asked[asked.len() - 2],
            "ciao from:bob -primo after:2026-05-04|"
        );
        assert_eq!(asked[asked.len() - 1], "|fedi3");
    }

    let local = search(&core, "q=ciao&source=local").await;
    assert_eq!(local["network"], "off");
    assert_eq!(contents(&local).len(), 4);

    // Without the relay the posts stored here are still found.
    relay_down.store(true, Ordering::SeqCst);
    let offline = search(&core, "q=ciao").await;
    assert_eq!(offline["network"], "unavailable");
    assert_eq!(contents(&offline).len(), 4, "{offline}");
}

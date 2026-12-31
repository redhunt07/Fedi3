/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Views of stories and reels, between two real cores.
#![allow(clippy::let_unit_value)]

mod common;

use common::*;
use fedi3_core::social_db::SocialDb;
use serde_json::{json, Value};
use std::time::Duration;

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

fn db(core: &TestCore) -> SocialDb {
    SocialDb::open(core.db_path()).unwrap()
}

fn core_of(username: &str) -> TestCore {
    let mut core = TestCore::with_config(|cfg| cfg.username = username.to_string()).unwrap();
    core.username = username.to_string();
    core
}

fn visual(author: &str, name: &str, kind: &str, expires: &str) -> Value {
    json!({
        "id": format!("{author}/objects/{name}"), "type": "Note",
        "attributedTo": author, "content": name, "to": [PUBLIC],
        "published": "2026-01-01T00:00:00Z",
        "fedi3MediaKind": kind, "expiresAt": expires,
        "attachment": [{"mediaType": "video/mp4", "url": "https://example.test/v.mp4"}],
    })
}

fn store(core: &TestCore, object: &Value) -> String {
    let id = object["id"].as_str().unwrap().to_string();
    db(core)
        .upsert_object_with_actor(&id, object["attributedTo"].as_str(), json_body(object))
        .unwrap();
    id
}

async fn views(core: &TestCore, id: &str) -> (u16, Value) {
    let path = format!("/_fedi3/views?object={}", urlencoding::encode(id));
    let answer = core.get(&path).await;
    let status = answer.status().as_u16();
    (status, answer.json().await.unwrap_or(Value::Null))
}

async fn wait_count(core: &TestCore, id: &str, count: u64) -> Value {
    for _ in 0..150 {
        let (_, answer) = views(core, id).await;
        if answer["count"] == count {
            return answer;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never {count} views: {:?}", views(core, id).await);
}

#[tokio::test]
async fn the_author_sees_who_watched_a_story_and_everybody_the_views_of_a_reel() {
    let alice = TestCore::new().unwrap();
    let bob = core_of("bob");
    let story = visual(&alice.actor_url(), "s", "story", "2999-01-01T00:00:00Z");
    let reel = visual(&alice.actor_url(), "r", "reel", "");
    let post = visual(&alice.actor_url(), "p", "", "");
    let mut ids = Vec::new();
    for object in [&story, &reel, &post] {
        ids.push(store(&alice, object));
        store(&bob, object);
    }
    let body = json_body(&json!({"ids": ids}));
    for _ in 0..2 {
        let answer = bob.post_internal("/_fedi3/stories/seen", &body).await;
        assert!(answer.status().is_success());
    }
    // Watching one's own story is not a view.
    alice.post_internal("/_fedi3/stories/seen", &body).await;

    let seen = wait_count(&alice, &ids[0], 1).await;
    assert_eq!(seen["viewers"][0]["actor"], bob.actor_url());
    assert_eq!(seen["viewers"][0]["liked"], false);
    let own = wait_count(&alice, &ids[1], 1).await;
    assert!(own.get("viewers").is_none(), "{own}");
    // Who watched a reel is not even stored.
    let stored = db(&alice).story_viewers(&ids[1]).unwrap();
    assert_eq!(stored.len(), 1);
    assert!(!stored[0].actor_id.contains("bob"), "{stored:?}");
    assert_eq!(db(&alice).view_count(&ids[2]).unwrap(), 0);

    // The number of a reel is public, a story says nothing to others.
    assert_eq!(wait_count(&bob, &ids[1], 1).await, json!({"count": 1}));
    assert_eq!(views(&bob, &ids[0]).await.0, 404);
    for (id, public) in [(&ids[1], json!(1)), (&ids[0], Value::Null)] {
        let object: Value = TestCore::client()
            .get(id.as_str())
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(object["views"], public, "{object}");
    }

    // The app gets the number with the reel.
    let item = json!({"id": "a", "type": "Create", "actor": alice.actor_url(), "object": reel});
    let answer = bob
        .post_internal(
            "/_fedi3/profile/hydrate",
            &json_body(&json!({"items": [item]})),
        )
        .await;
    let page: Value = answer.json().await.unwrap();
    assert_eq!(page["items"][0]["object"]["fedi3ViewCount"], 1, "{page}");
}

#[tokio::test]
async fn views_that_do_not_count_are_ignored() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let me = core.actor_url();
    let expired = store(&core, &visual(&me, "old", "story", "2020-01-01T00:00:00Z"));
    let theirs = store(
        &core,
        &visual(&mock.actor_url, "x", "story", "2999-01-01T00:00:00Z"),
    );
    let mut private = visual(&me, "private", "story", "2999-01-01T00:00:00Z");
    private["to"] = json!(["https://else.test/users/eve"]);
    let private = store(&core, &private);
    let good = store(&core, &visual(&me, "good", "story", "2999-01-01T00:00:00Z"));
    let ids = [&expired, &theirs, &private, &good, &"nowhere".to_string()].map(|id| json!(id));
    for n in 0..2 {
        let view = json!({"id": format!("{}/views/{n}", mock.actor_url), "type": "View",
            "actor": mock.actor_url, "object": ids, "published": "2999-01-01T00:00:00Z"});
        let answer = core.post_inbox_signed(&signer, &json_body(&view)).await;
        assert_eq!(answer.status(), 202);
    }
    for (id, count) in [(&expired, 0), (&theirs, 0), (&private, 0), (&good, 1)] {
        assert_eq!(db(&core).view_count(id).unwrap(), count, "{id}");
    }
    // A date in the future is not believed.
    let (_, answer) = views(&core, &good).await;
    assert!(answer["viewers"][0]["viewed_at_ms"].as_i64().unwrap() < 32_000_000_000_000);
}

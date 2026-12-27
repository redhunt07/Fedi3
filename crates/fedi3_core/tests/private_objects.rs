/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Knowing the address of a post is not permission to read it.

mod common;

use common::{create_note, json_body, MockActorServer, Signer, TestCore};
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

/// Publishes a note and returns its address.
async fn publish(core: &TestCore, content: &str, to: Value) -> String {
    let body = json_body(&json!({
        "type": "Create", "actor": core.actor_url(), "to": to,
        "object": {"type": "Note", "content": content, "to": to}
    }));
    let resp = core
        .post_internal(&format!("/users/{}/outbox", core.username), &body)
        .await;
    assert!(resp.status().is_success(), "{}", resp.status());
    let conn = rusqlite::Connection::open(core.db_path()).unwrap();
    conn.query_row(
        "SELECT object_id FROM objects WHERE CAST(object_json AS TEXT) LIKE ?1",
        [format!("%{content}%")],
        |r| r.get(0),
    )
    .unwrap()
}

async fn status(request: reqwest::RequestBuilder) -> u16 {
    request.send().await.unwrap().status().as_u16()
}

fn cached_url(core: &TestCore, object: &str) -> String {
    let query = urlencoding::encode(object);
    core.url(&format!("/_fedi3/object?url={query}"))
}

#[tokio::test]
async fn private_posts_are_served_only_to_their_audience() {
    let core = TestCore::new().unwrap();
    let friend = MockActorServer::new("friend").await.unwrap();
    let other = MockActorServer::new("other").await.unwrap();
    let friend_signer = Signer::new(friend.key_id.clone());
    let other_signer = Signer::new(other.key_id.clone());
    rusqlite::Connection::open(core.db_path())
        .unwrap()
        .execute(
            "INSERT INTO followers(actor_id, created_at_ms) VALUES (?1, 0)",
            [&friend.actor_url],
        )
        .unwrap();

    let open = publish(&core, "open-post", json!([PUBLIC])).await;
    let followers = format!("{}/followers", core.actor_url());
    let limited = publish(&core, "limited-post", json!([followers])).await;
    let direct = publish(&core, "direct-post", json!([other.actor_url])).await;

    let anonymous = |url: &str| TestCore::client().get(url);
    for url in [open.clone(), cached_url(&core, &open)] {
        assert_eq!(status(anonymous(&url)).await, 200, "{url}");
    }
    for object in [&limited, &direct] {
        for url in [object.clone(), cached_url(&core, object)] {
            assert_eq!(status(anonymous(&url)).await, 404, "{url}");
        }
    }
    for (object, friend_status, other_status) in [(&limited, 200, 404), (&direct, 404, 200)] {
        for url in [object.clone(), cached_url(&core, object)] {
            assert_eq!(
                status(friend_signer.signed_get(&url)).await,
                friend_status,
                "{url}"
            );
            assert_eq!(
                status(other_signer.signed_get(&url)).await,
                other_status,
                "{url}"
            );
        }
        // The app of the account.
        let own = cached_url(&core, object);
        assert_eq!(
            core.get(own.strip_prefix(&core.base_url).unwrap())
                .await
                .status(),
            200
        );
    }
}

#[tokio::test]
async fn received_messages_and_deleted_posts_are_not_served_to_strangers() {
    let core = TestCore::new().unwrap();
    let friend = MockActorServer::new("friend").await.unwrap();
    let signer = Signer::new(friend.key_id.clone());
    let id = format!("{}/objects/secret", friend.actor_url);
    let mut message = create_note(&friend.actor_url, &id, "for alice only");
    message["to"] = json!([core.actor_url()]);
    message["cc"] = json!([]);
    message["object"]["to"] = json!([core.actor_url()]);
    message["object"]["cc"] = json!([]);
    let resp = core.post_inbox_signed(&signer, &json_body(&message)).await;
    assert!(resp.status().is_success(), "{}", resp.status());
    let url = cached_url(&core, &id);
    let own = url.strip_prefix(&core.base_url).unwrap();
    assert_eq!(core.get(own).await.status(), 200);
    assert_eq!(status(TestCore::client().get(&url)).await, 404);

    let removed = publish(&core, "removed-post", json!([PUBLIC])).await;
    let delete = json_body(&json!({"type": "Delete", "actor": core.actor_url(),
        "to": [PUBLIC], "object": removed}));
    let resp = core
        .post_internal(&format!("/users/{}/outbox", core.username), &delete)
        .await;
    assert!(resp.status().is_success());
    assert_eq!(status(TestCore::client().get(&removed)).await, 410);
    assert_eq!(
        status(TestCore::client().get(cached_url(&core, &removed))).await,
        410
    );
}

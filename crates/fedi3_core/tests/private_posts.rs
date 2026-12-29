/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Posts for friends and for private communities travel encrypted between real cores,
//! reach only who they are for, and stay out of the chats and of the public objects.
mod common;

use common::*;
use fedi3_core::social_db::{FollowingStatus, SocialDb};
use serde_json::{json, Value};
use std::time::Duration;

/// A core behind the one thing a relay does for it here: publishing its address.
async fn published() -> TestCore {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut core = TestCore::with_config(|cfg| {
        cfg.public_base_url = base.clone();
        cfg.max_body_bytes = Some(8 << 20);
    })
    .unwrap();
    let local = std::mem::replace(&mut core.base_url, base);
    let (target, client) = (local.clone(), TestCore::client());
    let forward = move |req: axum::extract::Request| {
        let (target, client) = (target.clone(), client.clone());
        async move {
            let (parts, body) = req.into_parts();
            let path = parts.uri.path_and_query().unwrap().as_str();
            let path = path.replace("/users/alice/_fedi3/", "/_fedi3/");
            let body = axum::body::to_bytes(body, 1 << 20).await.unwrap();
            let sent = client
                .request(parts.method, format!("{target}{path}"))
                .body(body)
                .send()
                .await;
            let Ok(resp) = sent else {
                return axum::response::Response::builder()
                    .status(502)
                    .body(axum::body::Body::empty())
                    .unwrap();
            };
            let mut out = axum::response::Response::builder().status(resp.status());
            if let Some(kind) = resp.headers().get("content-type") {
                out = out.header("content-type", kind);
            }
            out.body(resp.bytes().await.unwrap().into()).unwrap()
        }
    };
    let app = axum::Router::new().fallback(forward);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    core
}

/// The app talks to the core directly.
fn local(core: &TestCore, path: &str) -> String {
    format!("http://127.0.0.1:{}{path}", core.port)
}

async fn app_get(core: &TestCore, path: &str) -> reqwest::Response {
    TestCore::client()
        .get(local(core, path))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .send()
        .await
        .unwrap()
}

async fn app_post(core: &TestCore, path: &str, body: &[u8]) -> reqwest::Response {
    TestCore::client()
        .post(local(core, path))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .body(body.to_vec())
        .send()
        .await
        .unwrap()
}

async fn wait<T, F: std::future::Future<Output = Option<T>>>(
    what: &str,
    check: impl Fn() -> F,
) -> T {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(found) = check().await {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout: {what}"))
}

async fn post_json(core: &TestCore, path: &str, body: Value) -> (u16, Value) {
    let resp = app_post(core, path, &json_body(&body)).await;
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap();
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

async fn get_json(core: &TestCore, path: &str) -> Value {
    let resp = app_get(core, path).await;
    assert_eq!(resp.status(), 200, "{path}");
    resp.json().await.unwrap()
}

fn follows(core: &TestCore, other: &TestCore) {
    SocialDb::open(core.db_path())
        .unwrap()
        .set_following(&other.actor_url(), FollowingStatus::Accepted)
        .unwrap();
}

/// The post with this text in a page of the feed, once it is there.
async fn in_feed(core: &TestCore, query: &str, text: &str) -> Option<Value> {
    let page = get_json(core, &format!("/_fedi3/private/feed?{query}")).await;
    page["items"]
        .as_array()?
        .iter()
        .find(|post| post["text"] == text)
        .cloned()
}

async fn replies(core: &TestCore, post_id: &str) -> Vec<Value> {
    let path = format!(
        "/_fedi3/private/replies?post_id={}",
        urlencoding::encode(post_id)
    );
    get_json(core, &path).await["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Nothing of a private post may be stored where public posts are.
fn public_rows(core: &TestCore, text: &str) -> i64 {
    let pattern = format!("%{text}%");
    [
        ("objects", "object_json"),
        ("outbox_items", "activity_json"),
        ("search_index", "text"),
    ]
    .iter()
    .map(|(table, column)| {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.query_row(
            &format!("SELECT COUNT(*) FROM {table} WHERE CAST({column} AS TEXT) LIKE ?1"),
            [&pattern],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    })
    .sum()
}

#[tokio::test]
async fn a_post_for_friends_reaches_the_friends_and_nobody_else() {
    let (alice, bob, carol) = (published().await, published().await, published().await);
    follows(&bob, &alice);

    // An account that publishes no chat keys cannot be a friend.
    let (status, list) = post_json(
        &alice,
        "/_fedi3/private/friends",
        json!({ "add": [bob.actor_url(), "http://127.0.0.1:9/users/nobody"] }),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(list["friends"], json!([bob.actor_url()]));
    assert_eq!(
        list["unreachable"],
        json!(["http://127.0.0.1:9/users/nobody"])
    );

    let (status, sent) = post_json(
        &alice,
        "/_fedi3/private/post",
        json!({ "audience": "friends", "text": "<p>solo per voi</p>", "summary": "attenzione" }),
    )
    .await;
    assert_eq!(status, 200, "{sent}");
    assert_eq!(sent["readers"], 1);
    let post_id = sent["id"].as_str().unwrap().to_string();

    let got = wait("post at bob", || {
        in_feed(&bob, "scope=friends", "<p>solo per voi</p>")
    })
    .await;
    assert_eq!(got["id"], post_id);
    assert_eq!(got["author"], alice.actor_url());
    assert_eq!(got["audience"], "friends");
    assert_eq!(got["summary"], "attenzione");
    assert_eq!(got["mine"], false);
    assert_eq!(get_json(&bob, "/_fedi3/private/unread").await["count"], 1);
    assert_eq!(
        app_post(&bob, "/_fedi3/private/seen", b"").await.status(),
        200
    );
    assert_eq!(get_json(&bob, "/_fedi3/private/unread").await["count"], 0);

    // Bob learns that Alice counts him as a friend, not who else she does.
    let bobs = get_json(&bob, "/_fedi3/private/friends").await;
    assert_eq!(bobs["friend_of"][0]["actor"], alice.actor_url());
    assert_eq!(bobs["friends"], json!([]));
    // A friends thread is not a chat on either side.
    for core in [&alice, &bob] {
        let chats = get_json(core, "/_fedi3/chat/threads").await;
        assert_eq!(chats["items"], json!([]), "{chats}");
        assert_eq!(public_rows(core, "solo per voi"), 0);
        // The search of the app does not find it either, not even on its own device.
        let found = get_json(core, "/_fedi3/search/notes?q=solo%20per%20voi&source=local").await;
        assert_eq!(found["items"], json!([]), "{found}");
    }

    // Bob answers and reacts: Alice sees both. He cannot post in her thread.
    let (status, _) = post_json(
        &bob,
        "/_fedi3/private/post",
        json!({ "reply_to": post_id, "text": "grazie" }),
    )
    .await;
    assert_eq!(status, 200);
    let answers = wait("answer at alice", || async {
        Some(replies(&alice, &post_id).await).filter(|r| !r.is_empty())
    })
    .await;
    assert_eq!(answers[0]["text"], "grazie");
    assert_eq!(answers[0]["author"], bob.actor_url());
    let resp = app_post(
        &bob,
        "/_fedi3/chat/react",
        &json_body(&json!({ "message_id": post_id, "reaction": "❤️" })),
    )
    .await;
    assert_eq!(resp.status(), 200);
    wait("reaction at alice", || async {
        let post = in_feed(&alice, "scope=friends", "<p>solo per voi</p>").await?;
        (post["reactions"][0]["count"] == 1 && post["replies"] == 1).then_some(())
    })
    .await;

    // Carol does not follow Alice: a post she did not ask for is dropped.
    let (_, list) = post_json(
        &alice,
        "/_fedi3/private/friends",
        json!({ "add": [carol.actor_url()] }),
    )
    .await;
    assert_eq!(list["friends"].as_array().unwrap().len(), 2);
    let (status, _) = post_json(
        &alice,
        "/_fedi3/private/post",
        json!({ "audience": "friends", "text": "secondo" }),
    )
    .await;
    assert_eq!(status, 200);
    wait("second post at bob", || {
        in_feed(&bob, "scope=friends", "secondo")
    })
    .await;
    assert!(in_feed(&carol, "scope=friends", "secondo").await.is_none());
    assert!(in_feed(&carol, "scope=friends", "<p>solo per voi</p>")
        .await
        .is_none());

    // Alice answers Bob alone, then removes him: he keeps what he has and gets no more.
    let (status, _) = post_json(
        &alice,
        "/_fedi3/private/post",
        json!({ "reply_to": post_id, "to": bob.actor_url(), "text": "prego" }),
    )
    .await;
    assert_eq!(status, 200);
    wait("answer at bob", || async {
        (replies(&bob, &post_id).await.len() == 2).then_some(())
    })
    .await;
    let (_, list) = post_json(
        &alice,
        "/_fedi3/private/friends",
        json!({ "remove": [bob.actor_url()] }),
    )
    .await;
    assert_eq!(list["friends"], json!([carol.actor_url()]));
    let (status, _) = post_json(
        &alice,
        "/_fedi3/private/post",
        json!({ "audience": "friends", "text": "dopo" }),
    )
    .await;
    assert_eq!(status, 200);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(in_feed(&bob, "scope=friends", "dopo").await.is_none());
}

#[tokio::test]
async fn a_community_shares_posts_among_its_members() {
    let (alice, bob, carol) = (published().await, published().await, published().await);
    follows(&bob, &alice);
    follows(&carol, &alice);
    let (status, made) = post_json(
        &alice,
        "/_fedi3/private/communities",
        json!({ "title": "Orto condiviso", "members": [bob.actor_url()] }),
    )
    .await;
    assert_eq!(status, 200, "{made}");
    let thread = made["thread_id"].as_str().unwrap().to_string();
    assert!(thread.starts_with("urn:fedi3:community:"));

    let listed = wait("community at bob", || async {
        let list = get_json(&bob, "/_fedi3/private/communities").await;
        list["items"].as_array()?.first().cloned()
    })
    .await;
    assert_eq!(listed["thread_id"], thread);
    assert_eq!(listed["title"], "Orto condiviso");
    assert_eq!(listed["members"], 2);
    assert_eq!(listed["role"], "member");

    let (status, sent) = post_json(
        &alice,
        "/_fedi3/private/post",
        json!({ "audience": thread, "text": "sabato si semina" }),
    )
    .await;
    assert_eq!(status, 200, "{sent}");
    let post_id = sent["id"].as_str().unwrap().to_string();
    let query = format!("thread_id={}", urlencoding::encode(&thread));
    let got = wait("post at bob", || in_feed(&bob, &query, "sabato si semina")).await;
    assert_eq!(got["audience"], "community");
    assert_eq!(got["thread_title"], "Orto condiviso");
    assert!(in_feed(&bob, "scope=communities", "sabato si semina")
        .await
        .is_some());
    assert!(in_feed(&bob, "scope=friends", "sabato si semina")
        .await
        .is_none());

    // Every member posts and answers; the community is not listed among the chats.
    let (status, _) = post_json(
        &bob,
        "/_fedi3/private/post",
        json!({ "reply_to": post_id, "text": "porto i semi" }),
    )
    .await;
    assert_eq!(status, 200);
    let (status, _) = post_json(
        &bob,
        "/_fedi3/private/post",
        json!({ "audience": thread, "text": "chi ha la zappa?" }),
    )
    .await;
    assert_eq!(status, 200);
    wait("bob's post at alice", || {
        in_feed(&alice, &query, "chi ha la zappa?")
    })
    .await;
    wait("bob's answer at alice", || async {
        (replies(&alice, &post_id).await.len() == 1).then_some(())
    })
    .await;
    for core in [&alice, &bob] {
        assert_eq!(
            get_json(core, "/_fedi3/chat/threads").await["items"],
            json!([])
        );
        assert_eq!(public_rows(core, "sabato si semina"), 0);
    }

    // Somebody outside cannot post, and what is posted does not reach them.
    let (status, _) = post_json(
        &carol,
        "/_fedi3/private/post",
        json!({ "audience": thread, "text": "posso?" }),
    )
    .await;
    assert_eq!(status, 403);
    assert!(in_feed(&carol, "scope=communities", "sabato si semina")
        .await
        .is_none());

    // The author deletes the post for everybody.
    let resp = app_post(
        &alice,
        "/_fedi3/chat/delete",
        &json_body(&json!({ "message_id": post_id })),
    )
    .await;
    assert_eq!(resp.status(), 200);
    wait("deletion at bob", || async {
        in_feed(&bob, &query, "sabato si semina")
            .await
            .is_none()
            .then_some(())
    })
    .await;
}

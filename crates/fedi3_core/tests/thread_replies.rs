/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The replies of a conversation that never reached this device, read from their server
//! when the reader opens it.

mod common;

use common::*;
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

fn note(base: &str, name: &str, in_reply_to: Option<&str>, to: &str) -> Value {
    let id = format!("{base}/users/dana/notes/{name}");
    json!({
        "id": id, "type": "Note", "attributedTo": format!("{base}/users/dana"),
        "content": name, "to": [to], "inReplyTo": in_reply_to,
        "published": "2026-12-01T10:00:00Z",
        "replies": {"id": format!("{id}/replies"), "type": "Collection"},
    })
}

/// A server with a post, two public replies to it listed on two pages, a reply to the
/// first reply, and two posts that its collection lists but that must not be taken.
async fn server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let at = |name: &str| format!("{base}/users/dana/notes/{name}");
    let mut post = note(&base, "post", None, PUBLIC);
    post["replies"] = json!({
        "id": at("post/replies"), "type": "Collection",
        "first": {"type": "CollectionPage", "items": [at("first")], "next": at("post/page2")},
    });
    let page2 = json!({
        "type": "CollectionPage",
        "items": [at("second"), {"id": at("elsewhere")}, at("private")],
    });
    let mut first = note(&base, "first", Some(&at("post")), PUBLIC);
    first["replies"]["items"] = json!([at("nested")]);
    let docs = std::collections::HashMap::from([
        ("post", post),
        ("page2", page2),
        ("first", first),
        ("second", note(&base, "second", Some(&at("post")), PUBLIC)),
        ("nested", note(&base, "nested", Some(&at("first")), PUBLIC)),
        // Listed under the post, but it answers another one.
        (
            "elsewhere",
            note(&base, "elsewhere", Some(&at("other")), PUBLIC),
        ),
        (
            "private",
            note(
                &base,
                "private",
                Some(&at("post")),
                &format!("{base}/users/dana/followers"),
            ),
        ),
    ]);
    let router = axum::Router::new().fallback(axum::routing::any(
        move |req: axum::http::Request<axum::body::Body>| {
            let name = req
                .uri()
                .path()
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_string();
            let body = docs.get(name.as_str()).cloned();
            async move {
                match body {
                    Some(body) => Ok(axum::Json(body)),
                    None => Err(axum::http::StatusCode::NOT_FOUND),
                }
            }
        },
    ));
    let join = tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });
    (base, join)
}

async fn replies(core: &TestCore, note: &str, net: bool) -> Value {
    let path = format!(
        "/_fedi3/note/replies?note={}&limit=50{}",
        urlencoding::encode(note),
        if net { "&net=1" } else { "" }
    );
    let resp = core.get(&path).await;
    assert!(resp.status().is_success(), "{}", resp.status());
    resp.json().await.unwrap()
}

fn contents(page: &Value) -> Vec<&str> {
    let mut found: Vec<&str> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["object"]["content"].as_str())
        .collect();
    found.sort();
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn opening_a_conversation_reads_its_replies_from_their_server() {
    let core = TestCore::new().unwrap();
    let (base, server) = server().await;
    let post = format!("{base}/users/dana/notes/post");
    let first = format!("{base}/users/dana/notes/first");

    // Nothing is asked to anybody until the reader opens the conversation.
    assert!(contents(&replies(&core, &post, false).await).is_empty());

    let page = replies(&core, &post, true).await;
    assert_eq!(page["fetched"], 3);
    assert_eq!(contents(&page), ["first", "second"]);
    // Each reply says how many replies it has, so that the app offers them.
    let counted = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["object"]["content"] == "first")
        .unwrap();
    assert_eq!(counted["object"]["fedi3ReplyCount"], 1);
    assert_eq!(counted["type"], "Create");
    assert_eq!(counted["actor"], format!("{base}/users/dana"));
    assert_eq!(contents(&replies(&core, &first, false).await), ["nested"]);

    // Read a moment ago: neither asked again nor listed twice.
    let again = replies(&core, &post, true).await;
    assert_eq!(again["fetched"], 0);
    assert_eq!(contents(&again), ["first", "second"]);
    server.abort();
}

/// The app climbs a conversation through the core, whose requests are signed, and learns
/// whether a post is not for this account or its server is only silent for now.
#[tokio::test]
async fn a_post_that_never_arrived_is_read_signed_or_explained() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let post = note(&base, "strict", None, PUBLIC);
    let app = axum::Router::new().fallback(
        move |uri: axum::http::Uri, headers: axum::http::HeaderMap| {
            let post = post.clone();
            async move {
                use axum::http::StatusCode;
                let status = match uri.path().rsplit('/').next().unwrap() {
                    // A server that answers only to signed requests, as many do.
                    "strict" if headers.contains_key("signature") => StatusCode::OK,
                    "strict" => StatusCode::UNAUTHORIZED,
                    "gone" => StatusCode::GONE,
                    "broken" => StatusCode::SERVICE_UNAVAILABLE,
                    _ => StatusCode::NOT_FOUND,
                };
                (status, axum::Json(post))
            }
        },
    );
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let core = TestCore::with_config(|_| {}).unwrap();
    std::panic::set_hook(Box::new(|panic| eprintln!("{panic}")));

    let ask = |name: &str, net: &str| {
        let url = urlencoding::encode(&format!("{base}/users/dana/notes/{name}")).into_owned();
        let path = format!("/_fedi3/object?url={url}{net}");
        let core = &core;
        async move { core.get(&path).await.status().as_u16() }
    };
    // Without asking the network only what is on this device is shown.
    assert_eq!(ask("strict", "").await, 404);
    assert_eq!(ask("strict", "&net=1").await, 200);
    assert_eq!(ask("strict", "").await, 200);
    assert_eq!(ask("private", "&net=1").await, 404);
    assert_eq!(ask("gone", "&net=1").await, 404);
    assert_eq!(ask("broken", "&net=1").await, 502);
}

/// A server like Mastodon: its public interface shows the whole conversation, of which its
/// `replies` collection lists nothing, and how many people reacted.
async fn mastodon() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let url = |n: u32| format!("{base}/users/dana/statuses/{n}");
    let status = |n: u32, parent: Option<u32>, likes: u32, replies: u32| {
        json!({"id": n.to_string(), "in_reply_to_id": parent.map(|p| p.to_string()),
            "uri": url(n), "url": format!("{base}/@dana/{n}"), "account": {"acct": "dana"},
            "favourites_count": likes, "reblogs_count": 2, "replies_count": replies})
    };
    let mut docs = std::collections::HashMap::from([
        ("/api/v1/statuses/1".to_string(), status(1, None, 9, 2)),
        (
            "/api/v1/statuses/1/context".to_string(),
            json!({"ancestors": [], "descendants": [
                status(2, Some(1), 4, 1), status(3, Some(2), 0, 0), status(4, Some(1), 0, 1),
                status(5, Some(4), 0, 0),
            ]}),
        ),
        ("/api/v1/statuses/2".to_string(), status(2, Some(1), 4, 1)),
    ]);
    // The fourth is listed, but its server no longer gives it.
    for (n, parent) in [(1, None), (2, Some(1)), (3, Some(2)), (5, Some(4))] {
        let mut post = note(&base, "x", parent.map(url).as_deref(), PUBLIC);
        post["id"] = url(n).into();
        post["content"] = format!("post {n}").into();
        post["replies"] = json!({"type": "Collection", "items": []});
        docs.insert(format!("/users/dana/statuses/{n}"), post);
    }
    let app = axum::Router::new().fallback(move |uri: axum::http::Uri| {
        let found = docs.get(uri.path()).cloned();
        async move {
            found
                .map(axum::Json)
                .ok_or(axum::http::StatusCode::NOT_FOUND)
        }
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_of_a_post_gives_the_whole_conversation_and_its_numbers() {
    let core = TestCore::new().unwrap();
    let base = mastodon().await;
    let url = |n: u32| format!("{base}/users/dana/statuses/{n}");

    let page = replies(&core, &url(1), true).await;
    assert_eq!(contents(&page), ["post 2"]);
    assert_eq!(page["fetched"], 3);
    // The reply to a reply, and the one under a post that is gone, which has its place.
    assert_eq!(contents(&replies(&core, &url(2), false).await), ["post 3"]);
    assert_eq!(contents(&replies(&core, &url(4), false).await), ["post 5"]);
    let missing = page["missing"].as_array().unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0]["id"], url(4));
    assert_eq!(missing[0]["parent"], url(1));
    assert!(missing[0]["author"].as_str().unwrap().starts_with("@dana@"));
    // The numbers are those of the server, though nobody reacted here.
    let second = &page["items"][0];
    assert_eq!(second["object"]["fedi3ReplyCount"], 1);
    assert_eq!(second["fedi3ReactionCounts"][0]["type"], "Like");
    assert_eq!(second["fedi3ReactionCounts"][0]["count"], 4);
    // Opened again at once: nothing is asked, what is missing is still said.
    let again = replies(&core, &url(1), true).await;
    assert_eq!(again["fetched"], 0);
    assert_eq!(again["missing"].as_array().unwrap().len(), 1);
}

/// A reply that arrived by itself has replies of its own that did not.
#[tokio::test(flavor = "multi_thread")]
async fn the_branch_under_a_reply_already_here_is_read_too() {
    let core = TestCore::new().unwrap();
    let (base, server) = server().await;
    let at = |name: &str| format!("{base}/users/dana/notes/{name}");
    let first = at("first");
    let path = format!("/_fedi3/object?url={}&net=1", urlencoding::encode(&first));
    assert!(core.get(&path).await.status().is_success());
    rusqlite::Connection::open(core.db_path())
        .unwrap()
        .execute(
            "INSERT INTO note_replies(note_id, activity_id, created_at_ms) VALUES(?1, ?2, 1)",
            [&at("post"), &format!("{first}#search")],
        )
        .unwrap();

    let page = replies(&core, &at("post"), true).await;
    assert_eq!(contents(&page), ["first", "second"]);
    assert_eq!(contents(&replies(&core, &first, false).await), ["nested"]);
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_of_posts_learns_its_numbers_and_the_posts_answered() {
    let core = TestCore::new().unwrap();
    let base = mastodon().await;
    let url = |n: u32| format!("{base}/users/dana/statuses/{n}");
    // Only the reply is here, without the post it answers.
    let path = format!("/_fedi3/object?url={}&net=1", urlencoding::encode(&url(2)));
    assert!(core.get(&path).await.status().is_success());

    let me = core.actor_url();
    let outbox = format!("/users/{}/outbox", core.username);
    for ty in ["Announce", "Like"] {
        let activity = json!({"type": ty, "actor": me, "object": url(2), "to": [PUBLIC]});
        let sent = core.post_internal(&outbox, &json_body(&activity)).await;
        assert_eq!(sent.status(), 202);
    }
    // A boost says as much of its post as the post itself.
    async fn home(core: &TestCore) -> Value {
        let page = core.get("/_fedi3/timeline/home").await;
        page.json().await.unwrap()
    }
    assert_eq!(home(&core).await["items"][0]["type"], "Announce");

    let answer: Value = core
        .post_internal(
            "/_fedi3/posts/refresh",
            &json_body(&json!({"ids": [url(2), "https://nowhere.test/1"]})),
        )
        .await
        .json()
        .await
        .unwrap();
    let post = &answer["items"][url(2)];
    assert_eq!(answer["items"].as_object().unwrap().len(), 1);
    assert_eq!(post["replies"], 1);
    assert_eq!(post["answered"]["content"], "post 1");
    let count = |reactions: &Value, ty: &str| {
        reactions
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["type"] == ty)
            .map(|r| r["count"].as_u64().unwrap())
    };
    // The server was asked after the like, so it is among its four.
    assert_eq!(count(&post["reactions"], "Like"), Some(4));

    let boost = home(&core).await["items"][0].clone();
    assert_eq!(boost["object"]["fedi3ReplyCount"], 1);
    assert_eq!(boost["object"]["fedi3InReplyToObject"]["content"], "post 1");

    // Taken back: the number goes down at once.
    let undo = json!({"type": "Undo", "actor": me, "to": [PUBLIC],
        "object": {"type": "Like", "actor": me, "object": url(2)}});
    assert_eq!(
        core.post_internal(&outbox, &json_body(&undo))
            .await
            .status(),
        202
    );
    let boost = home(&core).await["items"][0].clone();
    assert_eq!(count(&boost["fedi3ReactionCounts"], "Like"), Some(3));
}

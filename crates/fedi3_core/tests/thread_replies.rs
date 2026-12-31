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

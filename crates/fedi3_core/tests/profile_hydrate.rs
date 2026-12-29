/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A post read from the outbox of a profile gets what this device knows about it, as
//! in the timelines: here, that it has a reply and a quote.
mod common;

use common::*;
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

async fn publish(core: &TestCore, object: Value) {
    let me = core.actor_url();
    let activity = json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "type": "Create", "actor": me,
        "to": [PUBLIC], "cc": [format!("{me}/followers")],
        "object": object,
    });
    let response = core
        .post_internal(
            &format!("/users/{}/outbox", core.username),
            &json_body(&activity),
        )
        .await;
    assert_eq!(response.status(), 202);
}

#[tokio::test]
async fn a_post_from_an_outbox_learns_its_replies() {
    let core = TestCore::new().unwrap();
    publish(&core, json!({"type": "Note", "content": "first"})).await;
    let home: Value = core
        .get("/_fedi3/timeline/home")
        .await
        .json()
        .await
        .unwrap();
    let post = home["items"][0]["object"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    publish(
        &core,
        json!({"type": "Note", "content": "answer", "inReplyTo": post}),
    )
    .await;
    publish(
        &core,
        json!({"type": "Note", "content": "look at this", "quoteUrl": post}),
    )
    .await;

    // As the server of the profile publishes it: nothing of this device in it.
    let bare = json!({
        "type": "Create", "actor": core.actor_url(),
        "object": {"id": post, "type": "Note", "content": "first"},
    });
    let unknown = json!({
        "type": "Create", "actor": "https://else.test/users/bob",
        "object": {"id": "https://else.test/notes/1", "type": "Note", "content": "x"},
    });
    let answer: Value = core
        .post_internal(
            "/_fedi3/profile/hydrate",
            &json_body(&json!({"items": [bare, unknown]})),
        )
        .await
        .json()
        .await
        .unwrap();
    let items = answer["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["object"]["fedi3ReplyCount"], 1);
    assert_eq!(items[0]["object"]["fedi3QuoteCount"], 1);
    assert_eq!(items[1]["object"]["id"], "https://else.test/notes/1");
    assert!(items[1]["object"].get("fedi3ReplyCount").is_none());

    // The quotes of a post are listed apart from its replies.
    let list = |extra: &'static str| {
        let path = format!(
            "/_fedi3/note/replies?note={}{extra}",
            post.replace(':', "%3A").replace('/', "%2F")
        );
        let core = &core;
        async move {
            let page: Value = core.get(&path).await.json().await.unwrap();
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| {
                    a["object"]["source"]["content"]
                        .as_str()
                        .unwrap()
                        .to_string()
                })
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(list("").await, ["answer"]);
    assert_eq!(list("&quotes=1").await, ["look at this"]);
}

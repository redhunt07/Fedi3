/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A poll, a post with limited replies and a quote stay in the Home of their author
//! when the feed is read again.
mod common;

use common::*;
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

/// Publishes `object` as the app does.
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
    assert_eq!(response.status(), 202, "{}", object["content"]);
}

async fn contents(core: &TestCore, path: &str) -> Vec<String> {
    let page: Value = core.get(path).await.json().await.unwrap();
    let mut contents: Vec<String> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            a["object"]["source"]["content"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    contents.sort();
    contents
}

#[tokio::test]
async fn every_kind_of_own_post_stays_in_home() {
    let core = TestCore::new().unwrap();
    let me = core.actor_url();
    publish(&core, json!({"type": "Note", "content": "plain"})).await;
    publish(
        &core,
        json!({"type": "Question", "content": "poll", "oneOf": ["a", "b"],
               "fedi3PollExpiresIn": 3600}),
    )
    .await;
    publish(
        &core,
        json!({"type": "Question", "content": "poll many", "anyOf": ["a", "b", "c"],
               "fedi3PollExpiresIn": 3600}),
    )
    .await;
    publish(
        &core,
        json!({"type": "Note", "content": "limited", "interactionPolicy": {
            "canReply": {"automaticApproval": [format!("{me}/followers")]}}}),
    )
    .await;
    publish(
        &core,
        json!({"type": "Note", "content": "quote",
               "quoteUrl": "http://127.0.0.1:9/notes/quoted"}),
    )
    .await;

    let all = ["limited", "plain", "poll", "poll many", "quote"];
    for path in [
        "/_fedi3/timeline/home",
        "/_fedi3/timeline/unified",
        "/_fedi3/timeline/home?order=ranked",
        "/_fedi3/timeline/unified?order=ranked",
        "/_fedi3/timeline/dht",
    ] {
        assert_eq!(contents(&core, path).await, all, "{path}");
    }
}

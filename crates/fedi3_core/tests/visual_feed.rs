/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A desktop core receives visual posts through the normal signed AP inbox.
mod common;

use common::*;
use reqwest::StatusCode;
use serde_json::{json, Value};

#[tokio::test]
async fn signed_visual_posts_are_browsable_but_not_publishable_on_desktop() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());

    for (name, kind, expiry, mime) in [
        ("recent", "story", "2999-01-01T00:00:00Z", "image/jpeg"),
        ("expired", "story", "2000-01-01T00:00:00Z", "image/jpeg"),
        ("video", "reel", "", "video/mp4"),
        ("old video", "reel", "", "video/mp4"),
        ("text", "", "", ""),
    ] {
        let id = format!("{}/objects/{}", mock.actor_url, name.replace(' ', "-"));
        let mut activity = create_note(&mock.actor_url, &id, name);
        // The helper dates its notes months ago, too old for the reels feed.
        if name == "video" {
            activity["object"]["published"] = json!("2999-01-01T00:00:00Z");
        }
        if kind.is_empty() {
            assert_eq!(
                core.post_inbox_signed(&signer, &json_body(&activity))
                    .await
                    .status(),
                StatusCode::ACCEPTED
            );
            continue;
        }
        activity["object"]["fedi3MediaKind"] = json!(kind);
        activity["object"]["attachment"] = json!([{
            "type": if kind == "reel" {"Video"} else {"Image"},
            "mediaType": mime, "url": format!("{}/media/{name}",mock.actor_url)
        }]);
        if !expiry.is_empty() {
            activity["object"]["expiresAt"] = json!(expiry);
        }
        assert_eq!(
            core.post_inbox_signed(&signer, &json_body(&activity))
                .await
                .status(),
            StatusCode::ACCEPTED
        );
    }

    let stories: Value = core
        .get("/_fedi3/timeline/stories")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(stories["items"].as_array().unwrap().len(), 1);
    assert_eq!(stories["items"][0]["object"]["content"], "recent");
    assert_eq!(
        stories["items"][0]["object"]["attachment"][0]["mediaType"],
        "image/jpeg"
    );
    let reels: Value = core
        .get("/_fedi3/timeline/reels")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(reels["items"].as_array().unwrap().len(), 1);
    assert_eq!(reels["items"][0]["object"]["content"], "video");
    // The text timelines only hold ordinary posts.
    let unified: Value = core
        .get("/_fedi3/timeline/unified")
        .await
        .json()
        .await
        .unwrap();
    let texts: Vec<_> = unified["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["object"]["content"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["text"]);
    assert_eq!(
        TestCore::client()
            .get(core.url("/_fedi3/timeline/stories"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    let creation = json!({
        "type":"Create", "actor":core.actor_url(),
        "to":["https://www.w3.org/ns/activitystreams#Public"],
        "object":{"type":"Note","fedi3MediaKind":"reel","attachment":[
            {"mediaType":"video/mp4","url":"https://example.test/video.mp4"}
        ]}
    });
    let path = format!("/users/{}/outbox", core.username);
    assert_eq!(
        core.post_internal(&path, &json_body(&creation))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
}

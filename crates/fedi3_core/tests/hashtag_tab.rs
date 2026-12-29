/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A post written in Fedi3 with a hashtag is found in the tab of that hashtag.
mod common;

use common::*;
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

#[tokio::test]
async fn a_hashtag_in_the_text_of_an_own_post_fills_its_tab() {
    let core = TestCore::new().unwrap();
    let me = core.actor_url();
    for object in [
        json!({"type": "Note", "content": "Sunset in #Palermo today"}),
        // As the editor of the app sends it: the hashtag is already a link to itself.
        json!({"type": "Note", "content":
               "<p>Cappella Palatina</p><p><a href=\"#palermo\" class=\"hashtag\">#palermo</a> <a href=\"#sicilia\" class=\"hashtag\">#sicilia</a></p>"}),
        json!({"type": "Note", "mediaType": "text/markdown",
               "content": "**Market** #palermo",
               "source": {"content": "**Market** #palermo", "mediaType": "text/markdown"}}),
    ] {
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
    let page: Value = core
        .get("/_fedi3/timeline/tag?tag=palermo&net=0")
        .await
        .json()
        .await
        .unwrap();
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 3, "{page}");
    // The other servers get a link that leads somewhere.
    let rich = items
        .iter()
        .find(|a| {
            a["object"]["content"]
                .as_str()
                .unwrap()
                .contains("Cappella")
        })
        .unwrap();
    let content = rich["object"]["content"].as_str().unwrap();
    assert!(content.contains("/tags/palermo\""), "{content}");
    assert!(!content.contains("href=\"#"), "{content}");
}

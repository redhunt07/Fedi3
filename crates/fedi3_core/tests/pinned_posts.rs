/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Posts at the top of a profile, and the style that the app draws it with.
#![allow(clippy::let_unit_value)]

mod common;

use common::*;
use fedi3_core::social_db::SocialDb;
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

fn store(core: &TestCore, author: &str, name: &str, to: &str) -> String {
    let id = format!("{author}/objects/{name}");
    let post = json!({
        "id": id, "type": "Note", "attributedTo": author, "content": name, "to": [to],
    });
    SocialDb::open(core.db_path())
        .unwrap()
        .upsert_object_with_actor(&id, Some(author), json_body(&post))
        .unwrap();
    id
}

async fn pin(core: &TestCore, id: &str, pinned: bool) -> u16 {
    let body = json_body(&json!({ "id": id, "pinned": pinned }));
    core.post_internal("/_fedi3/profile/pinned", &body)
        .await
        .status()
        .as_u16()
}

#[tokio::test]
async fn pinned_posts_are_published_until_they_are_unpinned_or_deleted() {
    let core = TestCore::new().unwrap();
    let me = core.actor_url();
    let posts: Vec<String> = (0..6)
        .map(|n| store(&core, &me, &format!("p{n}"), PUBLIC))
        .collect();
    let hidden = store(&core, &me, "hidden", &format!("{me}/followers"));
    let other = store(&core, "https://other.test/u/bob", "b", PUBLIC);
    assert_eq!(pin(&core, &hidden, true).await, 400);
    assert_eq!(pin(&core, &other, true).await, 400);
    for id in &posts[..5] {
        assert_eq!(pin(&core, id, true).await, 200);
    }
    assert_eq!(pin(&core, &posts[5], true).await, 409);
    assert_eq!(pin(&core, &posts[4], false).await, 200);
    SocialDb::open(core.db_path())
        .unwrap()
        .mark_object_deleted(&posts[3])
        .unwrap();

    let path = format!("/users/{}", core.username);
    let featured: Value = core
        .get(&format!("{path}/collections/featured"))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(featured["totalItems"], 3);
    assert_eq!(featured["orderedItems"][0]["id"], posts[2]);
    assert_eq!(featured["orderedItems"][0]["content"], "p2");
    let actor: Value = core.get(&path).await.json().await.unwrap();
    assert_eq!(
        actor["fedi3Profile"]["pinned"],
        json!([posts[2], posts[1], posts[0]])
    );
}

#[tokio::test]
async fn the_style_is_published_without_anything_but_short_names() {
    let core = TestCore::with_config(|cfg| {
        let style = [("frame", "neon"), ("accent", "#ff8800"), ("x", "<b>no</b>")];
        cfg.profile_style = Some(
            style
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .into(),
        );
    })
    .unwrap();
    let actor: Value = core
        .get(&format!("/users/{}", core.username))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(
        actor["fedi3Profile"],
        json!({ "style": { "accent": "#ff8800", "frame": "neon" } })
    );
}

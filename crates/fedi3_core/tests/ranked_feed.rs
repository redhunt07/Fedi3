/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! `order=ranked`: popular posts rise, pages stay still, and nothing the reader does counts.
mod common;

use common::*;
use fedi3_core::social_db::SocialDb;
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

fn ago(minutes: i64) -> String {
    (time::OffsetDateTime::now_utc() - time::Duration::minutes(minutes))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap()
}

/// Stores a post by its own author, published `minutes` ago, and returns its id.
fn publish(db: &SocialDb, host: &str, name: &str, minutes: i64, reel: bool) -> String {
    let id = format!("{host}/notes/{name}");
    let actor = format!("{host}/users/{name}");
    let mut activity = json!({
        "id": format!("{host}/activities/{name}"), "type": "Create", "actor": actor,
        "to": [PUBLIC], "published": ago(minutes),
        "object": {"id": id, "type": "Note", "attributedTo": actor, "content": name,
                   "to": [PUBLIC], "published": ago(minutes)}
    });
    if reel {
        activity["object"]["fedi3MediaKind"] = json!("reel");
        activity["object"]["attachment"] =
            json!([{"type": "Video", "mediaType": "video/mp4", "url": format!("{host}/{name}")}]);
    }
    let activity_id = activity["id"].as_str().unwrap().to_string();
    db.insert_federated_feed_item(&activity_id, Some(&actor), json_body(&activity))
        .unwrap();
    id
}

async fn page(core: &TestCore, path: &str) -> Value {
    core.get(path).await.json().await.unwrap()
}

fn names(page: &Value) -> Vec<String> {
    let items = page["items"].as_array().unwrap();
    items
        .iter()
        .map(|a| a["object"]["content"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn popular_posts_rise_and_pages_do_not_move() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    // Nobody answers there: the totals stay unknown.
    let host = "http://127.0.0.1:9";
    for i in 0..60 {
        publish(&db, host, &format!("quiet{i:02}"), 10 * i, false);
    }
    let popular = publish(&db, host, "popular", 595, false);
    for i in 0..12 {
        db.upsert_reaction(
            &format!("like{i}"),
            "Like",
            &format!("https://x.test/{i}"),
            &popular,
        )
        .unwrap();
    }
    let base = "/_fedi3/timeline/unified?order=ranked&limit=25";
    let first = page(&core, base).await;
    assert_eq!(names(&first)[0], "popular");
    assert!(
        first["items"][0]["fedi3Rank"]["popularity"]
            .as_f64()
            .unwrap()
            > 10.0
    );
    assert_eq!(first["newest"].as_array().unwrap().len(), 40);

    // What arrives while reading does not move the pages.
    publish(&db, host, "late", 0, false);
    let mut all = names(&first);
    let mut next = first["next"].as_str().map(str::to_string);
    while let Some(cursor) = next {
        let cursor = urlencoding::encode(&cursor).into_owned();
        let more = page(&core, &format!("{base}&cursor={cursor}")).await;
        all.extend(names(&more));
        next = more["next"].as_str().map(str::to_string);
    }
    assert_eq!(all.len(), 61);
    let distinct: std::collections::HashSet<_> = all.iter().collect();
    assert_eq!(distinct.len(), 61);

    // The usual order is untouched.
    let recent = page(&core, "/_fedi3/timeline/unified").await;
    assert_eq!(names(&recent)[0], "late");
    assert!(recent["items"][0].get("fedi3Rank").is_none());

    // An order the core no longer has is made again instead of failing.
    let again = page(&core, &format!("{base}&cursor=ranked%3A1%3A5")).await;
    assert_eq!(names(&again).len(), 25);
    let bad = core.get(&format!("{base}&cursor=ranked%3Ax")).await;
    assert_eq!(bad.status(), 400);
}

#[tokio::test]
async fn what_the_reader_likes_changes_nothing() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    let host = "http://127.0.0.1:9";
    let liked = publish(&db, host, "liked", 90, false);
    for i in 0..20 {
        publish(&db, host, &format!("other{i}"), i, false);
    }
    let path = "/_fedi3/timeline/unified?order=ranked";
    let before = page(&core, path).await;
    db.upsert_reaction("mine", "Like", &core.actor_url(), &liked)
        .unwrap();
    let after = page(&core, path).await;
    assert_eq!(names(&before), names(&after));
}

#[tokio::test]
async fn reels_start_from_the_popular_and_end_with_the_watched() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    let host = "http://127.0.0.1:9";
    let hit = publish(&db, host, "hit", 600, true);
    let watched = publish(&db, host, "watched", 1, true);
    for i in 0..8 {
        publish(&db, host, &format!("reel{i}"), 5 + i, true);
        let actor = format!("https://x.test/{i}");
        db.upsert_reaction(&format!("a{i}"), "Announce", &actor, &hit)
            .unwrap();
    }
    publish(&db, host, "text", 0, false);
    rusqlite::Connection::open(core.db_path())
        .unwrap()
        .execute(
            "INSERT INTO stories_seen VALUES(?1,?2,1)",
            rusqlite::params![
                watched,
                time::OffsetDateTime::now_utc().unix_timestamp() * 1000
            ],
        )
        .unwrap();
    let reels = names(&page(&core, "/_fedi3/timeline/reels?order=ranked").await);
    assert_eq!(reels.len(), 10);
    assert_eq!(reels[0], "hit");
    assert_eq!(reels[9], "watched");
}

#[tokio::test]
async fn totals_are_asked_to_the_server_of_the_post() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let served = host.clone();
    let app = axum::Router::new().route(
        "/notes/{name}",
        axum::routing::get(
            move |axum::extract::Path(name): axum::extract::Path<String>| {
                let id = format!("{served}/notes/{name}");
                async move {
                    let likes = if name == "loved" { 900 } else { 0 };
                    axum::Json(json!({"id": id, "type": "Note",
                        "likes": {"type": "Collection", "totalItems": likes}}))
                }
            },
        ),
    );
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let loved = publish(&db, &host, "loved", 180, false);
    for i in 0..30 {
        publish(&db, &host, &format!("other{i}"), i, false);
    }
    let path = "/_fedi3/timeline/unified?order=ranked";
    assert_ne!(names(&page(&core, path).await)[0], "loved");
    let ids = [loved.clone()];
    for _ in 0..100 {
        if db.declared_totals(&ids).unwrap().contains_key(&loved) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(db.declared_totals(&ids).unwrap()[&loved].0.likes, 900);
    assert_eq!(names(&page(&core, path).await)[0], "loved");
}

#[tokio::test]
async fn own_public_posts_declare_totals_without_names() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    let actor = core.actor_url();
    for (name, to) in [
        ("public", PUBLIC.to_string()),
        ("friends", format!("{actor}/followers")),
    ] {
        let id = format!("{actor}/objects/{name}");
        let note = json!({"id": id, "type": "Note", "attributedTo": actor, "content": "x",
            "to": [to]});
        db.upsert_object(&id, json_body(&note)).unwrap();
        db.upsert_reaction(name, "Like", "https://x.test/users/ann", &id)
            .unwrap();
    }
    // A public reply is listed, one for few people is not.
    for (name, to) in [("open", PUBLIC), ("closed", "https://x.test/users/ann")] {
        let reply = format!("https://x.test/notes/{name}");
        let note = json!({"id": reply, "type": "Note", "attributedTo": "https://x.test/users/b",
            "content": "y", "to": [to], "inReplyTo": format!("{actor}/objects/public")});
        db.upsert_object(&reply, json_body(&note)).unwrap();
        db.upsert_note_reply(
            &format!("{actor}/objects/public"),
            &format!("{reply}#search"),
            1,
        )
        .unwrap();
    }
    let path = format!("/users/{}/objects/public", core.username);
    let response = TestCore::client()
        .get(core.url(&path))
        .send()
        .await
        .unwrap();
    let body = response.text().await.unwrap();
    let note: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(note["likes"]["totalItems"], 1);
    assert_eq!(note["shares"]["totalItems"], 0);
    assert_eq!(
        note["replies"]["first"]["items"],
        json!(["https://x.test/notes/open"])
    );
    assert!(!body.contains("ann"));
    let private = TestCore::client()
        .get(core.url(&path.replace("public", "friends")))
        .send()
        .await
        .unwrap();
    assert_eq!(private.status(), 404);
}

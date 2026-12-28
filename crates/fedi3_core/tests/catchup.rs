/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! "What I missed" and the boosts of one post shown once, as the app asks for them.
mod common;

use common::*;
use serde_json::{json, Value};

const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;
const HOST: &str = "http://127.0.0.1:9";

fn now_ms() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

fn actor(name: &str) -> String {
    format!("{HOST}/users/{name}")
}

fn note(author: &str, name: &str) -> Value {
    json!({"id": format!("{HOST}/notes/{name}"), "type": "Note",
           "attributedTo": actor(author), "content": name})
}

struct Home {
    core: TestCore,
    db: rusqlite::Connection,
}

impl Home {
    /// A core that was last open ten hours ago.
    fn new() -> Self {
        let core = TestCore::new().unwrap();
        let db = rusqlite::Connection::open(core.db_path()).unwrap();
        db.execute(
            "INSERT OR REPLACE INTO local_meta(key, value) VALUES ('catchup_last_open_ms', ?1)",
            [(now_ms() - 10 * HOUR_MS).to_string()],
        )
        .unwrap();
        Self { core, db }
    }

    fn follow(&self, name: &str) {
        self.db
            .execute(
                "INSERT INTO following(actor_id, status, created_at_ms) VALUES (?1, 1, ?2)",
                rusqlite::params![actor(name), now_ms() - 60 * DAY_MS],
            )
            .unwrap();
    }

    fn receive(&self, kind: &str, by: &str, post: Value, hours_ago: i64) {
        let id = format!(
            "{HOST}/activities/{by}-{kind}-{hours_ago}-{}",
            post["content"]
        );
        let activity = json!({"id": id, "type": kind, "actor": actor(by), "object": post});
        self.db
            .execute(
                "INSERT INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    id,
                    now_ms() - hours_ago * HOUR_MS,
                    actor(by),
                    kind,
                    json_body(&activity)
                ],
            )
            .unwrap();
    }

    async fn get(&self, path: &str) -> Value {
        self.core.get(path).await.json().await.unwrap()
    }
}

fn contents(items: &Value) -> Vec<&str> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["object"]["content"].as_str().unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn after_hours_away_quiet_accounts_and_shared_posts_are_found_again() {
    let home = Home::new();
    for name in ["anna", "bruno", "rare"] {
        home.follow(name);
    }
    // Anna posts all day; "rare" wrote once this month.
    for n in 0..6 {
        home.receive("Create", "anna", note("anna", &format!("anna{n}")), 5 + n);
    }
    home.receive("Create", "rare", note("rare", "a rare post"), 6);
    home.receive("Announce", "bruno", note("carla", "worth sharing"), 7);
    home.receive("Announce", "anna", note("carla", "worth sharing"), 3);
    home.receive("Announce", "anna", note("dario", "boosted once"), 4);
    // Before the app was closed, and after it was opened again: not missed.
    home.receive("Create", "rare", note("rare", "already read"), 20);
    home.receive("Announce", "stranger", note("carla", "worth sharing"), 5);

    let page = home.get("/_fedi3/timeline/catchup").await;
    assert_eq!(contents(&page["quiet"]), ["a rare post"]);
    assert_eq!(contents(&page["shared"]), ["worth sharing"]);
    let shared = &page["shared"][0];
    assert_eq!(shared["actor"], json!(actor("anna")));
    assert_eq!(shared["fedi3BoostedBy"], json!([actor("bruno")]));

    // The same posts as long as the app stays open, whatever arrives.
    home.receive("Create", "rare", note("rare", "just now"), 0);
    let again = home.get("/_fedi3/timeline/catchup").await;
    assert_eq!(again["since"], page["since"]);
    assert_eq!(contents(&again["quiet"]), ["a rare post"]);

    // A muted word hides here as in any timeline.
    let mute = json_body(&json!({"word": "rare post", "muted": true}));
    let resp = home.core.post_internal("/_fedi3/muted_words", &mute).await;
    assert!(resp.status().is_success());
    let muted = home.get("/_fedi3/timeline/catchup").await;
    assert!(contents(&muted["quiet"]).is_empty());

    let seen = home
        .core
        .post_internal("/_fedi3/timeline/catchup/seen", b"")
        .await;
    assert!(seen.status().is_success());
    let closed = home.get("/_fedi3/timeline/catchup").await;
    assert!(contents(&closed["shared"]).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn several_boosts_of_one_post_are_one_entry_in_both_orders() {
    let home = Home::new();
    for name in ["anna", "bruno", "carla"] {
        home.follow(name);
    }
    home.receive("Announce", "carla", note("dario", "shared"), 3);
    home.receive("Announce", "bruno", note("dario", "shared"), 2);
    home.receive("Announce", "anna", note("dario", "shared"), 1);
    home.receive("Announce", "anna", note("elena", "alone"), 4);

    let recent = home.get("/_fedi3/timeline/home").await;
    assert_eq!(contents(&recent["items"]), ["shared", "alone"]);
    let shared = &recent["items"][0];
    assert_eq!(shared["actor"], json!(actor("anna")));
    assert_eq!(
        shared["fedi3BoostedBy"],
        json!([actor("bruno"), actor("carla")])
    );
    assert!(recent["items"][1].get("fedi3BoostedBy").is_none());

    let ranked = home.get("/_fedi3/timeline/home?order=ranked").await;
    let item = ranked["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["object"]["content"] == "shared")
        .unwrap();
    let mut everyone: Vec<String> = item["fedi3BoostedBy"]
        .as_array()
        .unwrap()
        .iter()
        .chain([&item["actor"]])
        .map(|a| a.as_str().unwrap().to_string())
        .collect();
    everyone.sort();
    assert_eq!(everyone, [actor("anna"), actor("bruno"), actor("carla")]);
}

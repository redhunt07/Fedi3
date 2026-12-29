/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Blocking, muting and reporting as the app does them.

mod common;

use common::*;
use serde_json::{json, Value};

async fn post(core: &TestCore, path: &str, body: Value) -> reqwest::Response {
    core.post_internal(path, &json_body(&body)).await
}

async fn federated_posts(core: &TestCore) -> String {
    core.get("/_fedi3/timeline/federated?limit=50")
        .await
        .text()
        .await
        .unwrap()
}

async fn receive_note(core: &TestCore, from: &MockActorServer, id: &str, text: &str) {
    let note = create_note(
        &from.actor_url,
        &format!("{}/notes/{id}", from.actor_url),
        text,
    );
    let resp = core
        .post_inbox_signed(&Signer::new(&from.key_id), &json_body(&note))
        .await;
    assert!(resp.status().is_success(), "{}", resp.status());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_muted_account_disappears_and_comes_back() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    receive_note(&core, &bob, "1", "hello from bob").await;
    assert!(federated_posts(&core).await.contains("hello from bob"));

    let mute = |muted| json!({"actor": bob.actor_url, "muted": muted});
    assert!(post(&core, "/_fedi3/mutes", mute(true))
        .await
        .status()
        .is_success());
    assert!(!federated_posts(&core).await.contains("hello from bob"));
    let listed: Value = core.get("/_fedi3/mutes").await.json().await.unwrap();
    assert_eq!(listed["actors"], json!([bob.actor_url]));

    assert!(post(&core, "/_fedi3/mutes", mute(false))
        .await
        .status()
        .is_success());
    assert!(federated_posts(&core).await.contains("hello from bob"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_muted_word_or_hashtag_hides_posts_until_it_is_unmuted() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    receive_note(&core, &bob, "1", "<p>Two CATS on the sofa</p>").await;
    receive_note(&core, &bob, "2", "<p>a category of things</p>").await;
    receive_note(&core, &bob, "3", "<p>match day #Football</p>").await;

    let mute = |word: &str, muted| json!({"word": word, "muted": muted});
    let stored: Value = post(&core, "/_fedi3/muted_words", mute("  Cats ", true))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(stored["word"], "cats");
    assert!(post(&core, "/_fedi3/muted_words", mute("#football", true))
        .await
        .status()
        .is_success());
    let posts = federated_posts(&core).await;
    assert!(!posts.contains("on the sofa"));
    assert!(!posts.contains("match day"));
    assert!(posts.contains("a category of things"));

    // Words are not accounts: the two lists stay apart.
    let words: Value = core.get("/_fedi3/muted_words").await.json().await.unwrap();
    assert_eq!(words["words"], json!(["#football", "cats"]));
    let accounts: Value = core.get("/_fedi3/mutes").await.json().await.unwrap();
    assert_eq!(accounts["actors"], json!([]));

    let nothing = post(&core, "/_fedi3/muted_words", mute(" # ", true)).await;
    assert_eq!(nothing.status(), reqwest::StatusCode::BAD_REQUEST);

    assert!(post(&core, "/_fedi3/muted_words", mute("CATS", false))
        .await
        .status()
        .is_success());
    let posts = federated_posts(&core).await;
    assert!(posts.contains("on the sofa"));
    assert!(!posts.contains("match day"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_block_hides_posts_ends_the_follow_and_refuses_new_ones() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    receive_note(&core, &bob, "1", "before the block").await;
    let follow = post(
        &core,
        "/_fedi3/social/follow",
        json!({"actor": bob.actor_url}),
    )
    .await;
    assert!(follow.status().is_success(), "{}", follow.status());
    let following = "SELECT COUNT(*) FROM following";
    assert_eq!(sqlite_count(&core.db_path(), following, &[]), 1);

    let block = |blocked| json!({"actor": bob.actor_url, "blocked": blocked});
    assert!(post(&core, "/_fedi3/blocks", block(true))
        .await
        .status()
        .is_success());
    assert_eq!(sqlite_count(&core.db_path(), following, &[]), 0);
    assert!(!federated_posts(&core).await.contains("before the block"));

    // The sender cannot tell a block from a delivery.
    let note = create_note(
        &bob.actor_url,
        &format!("{}/notes/2", bob.actor_url),
        "after the block",
    );
    core.post_inbox_signed(&Signer::new(&bob.key_id), &json_body(&note))
        .await;
    let listed: Value = core.get("/_fedi3/blocks").await.json().await.unwrap();
    assert_eq!(listed["actors"], json!([bob.actor_url]));

    assert!(post(&core, "/_fedi3/blocks", block(false))
        .await
        .status()
        .is_success());
    let posts = federated_posts(&core).await;
    assert!(posts.contains("before the block"));
    assert!(!posts.contains("after the block"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_server_hides_all_its_accounts() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    receive_note(&core, &bob, "1", "hello from bob").await;
    let resp = post(
        &core,
        "/_fedi3/blocks",
        json!({"domain": bob.base_url, "blocked": true}),
    )
    .await;
    assert!(resp.status().is_success());
    assert!(!federated_posts(&core).await.contains("hello from bob"));
    let resp = post(
        &core,
        "/_fedi3/blocks",
        json!({"domain": "*", "blocked": true}),
    )
    .await;
    assert_eq!(resp.status(), reqwest::StatusCode::BAD_REQUEST);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_reaches_the_other_server() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let resp = post(
        &core,
        "/_fedi3/report",
        json!({"actor": bob.actor_url, "objects": [], "comment": "spam"}),
    )
    .await;
    assert!(resp.status().is_success(), "{}", resp.status());
    let body: Value = resp.json().await.unwrap();
    assert_eq!(
        body,
        json!({"ok": true, "relay": false, "remote": true}),
        "without a relay the report goes to the other server only"
    );
    let own = post(&core, "/_fedi3/report", json!({"actor": core.actor_url()})).await;
    assert_eq!(own.status(), reqwest::StatusCode::BAD_REQUEST);
}

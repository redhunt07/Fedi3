/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Two real cores without a relay: a public post goes from one to the other by gossip
//! and is kept only because its author signed it.
mod common;

use common::*;
use fedi3_core::p2p::P2pConfig;
use serde_json::{json, Value};
use std::time::Duration;

fn core(bootstrap: Vec<String>) -> (TestCore, u16) {
    let p2p_port = free_port();
    let core = TestCore::with_config(|cfg| {
        cfg.p2p = Some(P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            listen: Some(format!("/ip4/127.0.0.1/tcp/{p2p_port}")),
            announce: Some(vec![format!("/ip4/127.0.0.1/tcp/{p2p_port}")]),
            bootstrap: Some(bootstrap.clone()),
            discovery_enable: Some(false),
            gossip_enable: Some(true),
            sync_enable: Some(false),
            device_sync_enable: Some(false),
            ..Default::default()
        });
    })
    .unwrap();
    (core, p2p_port)
}

async fn publish(core: &TestCore, content: &str) -> reqwest::StatusCode {
    let actor = core.actor_url();
    let post = json!({
        "type": "Create",
        "actor": actor,
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [format!("{actor}/followers")],
        "object": {"type": "Note", "content": content}
    });
    core.post_internal(
        &format!("/users/{}/outbox", core.username),
        &json_body(&post),
    )
    .await
    .status()
}

fn stored(core: &TestCore, actor: &str) -> Vec<Value> {
    let conn = rusqlite::Connection::open(core.db_path()).unwrap();
    let mut rows = conn
        .prepare("SELECT activity_json FROM global_feed WHERE actor_id=?1")
        .unwrap();
    let found = rows
        .query_map([actor], |row| row.get::<_, Vec<u8>>(0))
        .unwrap()
        .map(|bytes| serde_json::from_slice(&bytes.unwrap()).unwrap())
        .collect();
    found
}

#[tokio::test]
async fn a_post_reaches_another_core_by_gossip_with_the_signature_of_its_author() {
    let (reader, reader_port) = core(Vec::new());
    let profile: Value = reader
        .get(&format!("/users/{}", reader.username))
        .await
        .json()
        .await
        .unwrap();
    let peer = profile["endpoints"]["fedi3PeerId"]
        .as_str()
        .or(profile["fedi3PeerId"].as_str())
        .expect("the actor names its peer");
    let (author, _) = core(vec![format!("/ip4/127.0.0.1/tcp/{reader_port}/p2p/{peer}")]);
    let actor = author.actor_url();

    // Gossip needs the two to be connected: post until one arrives.
    let arrived = tokio::time::timeout(Duration::from_secs(40), async {
        let mut n = 0;
        loop {
            n += 1;
            assert!(publish(&author, &format!("post {n}")).await.is_success());
            let posts = stored(&reader, &actor);
            if let Some(post) = posts.into_iter().next() {
                break post;
            }
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
    })
    .await
    .expect("the post did not arrive by gossip");

    assert_eq!(arrived["actor"], actor.as_str());
    assert_eq!(arrived["object"]["attributedTo"], actor.as_str());
    let proof = fedi3_core::post_proof::read(&arrived).expect("the stored post is signed");
    assert_eq!(proof.key_id, format!("{actor}#main-key"));

    // What the reader shows comes from that post.
    let feed: Value = reader
        .get("/_fedi3/global/timeline")
        .await
        .json()
        .await
        .unwrap();
    assert!(
        feed.to_string().contains("post "),
        "the network feed does not show the post: {feed}"
    );

    // The author deletes it: the reader, who does not follow the author, drops it.
    let post_id = arrived["object"]["id"].as_str().unwrap().to_string();
    let delete = json!({
        "type": "Delete",
        "actor": actor,
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "object": {"id": post_id, "type": "Tombstone", "formerType": "Note"}
    });
    let sent = author
        .post_internal(
            &format!("/users/{}/outbox", author.username),
            &json_body(&delete),
        )
        .await;
    assert!(sent.status().is_success(), "{}", sent.status());
    let kept = |core: &TestCore| {
        stored(core, &actor)
            .iter()
            .any(|post| post["object"]["id"] == post_id.as_str())
    };
    tokio::time::timeout(Duration::from_secs(20), async {
        while kept(&reader) {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    })
    .await
    .expect("the deleted post is still in the network feed of the reader");
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What strangers can read from the relay: only public notes, and no deleted ones.

mod common;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use common::{spawn_mock_actor, Signer, TestRelay};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::Message;

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";
const TOKEN: &str = "user-token-0123456789abcdef";

async fn signed_inbox_post(relay: &TestRelay, signer: &Signer, body: &Value) -> u16 {
    let bytes = serde_json::to_vec(body).unwrap();
    let host = format!("127.0.0.1:{}", relay.port);
    let mut req = relay
        .client
        .post(format!("{}/inbox", relay.base_url()))
        .header("Content-Type", "application/activity+json")
        .body(bytes.clone());
    for (k, v) in signer.headers("POST", "/inbox", &host, &bytes, true) {
        req = req.header(k, v);
    }
    req.send().await.unwrap().status().as_u16()
}

/// Everything that peer sync shows without a token.
async fn synced(relay: &TestRelay) -> Value {
    relay
        .get("/_fedi3/relay/sync/notes")
        .await
        .json()
        .await
        .unwrap()
}

fn note_ids(sync: &Value) -> Vec<String> {
    let mut ids: Vec<String> = sync["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["note"]["id"].as_str().unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

async fn wait_for_ids(relay: &TestRelay, expected: &[String]) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let ids = note_ids(&synced(relay).await);
        if ids == expected {
            return;
        }
        assert!(Instant::now() < deadline, "{ids:?} != {expected:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn reindex(relay: &TestRelay) {
    let resp = relay
        .post_json_with(
            "/_fedi3/relay/reindex",
            &json!({}),
            &[("Authorization", &relay.admin_bearer())],
        )
        .await;
    assert!(resp.status().is_success(), "reindex: {}", resp.status());
}

#[tokio::test]
async fn shared_inbox_shows_public_notes_until_their_author_deletes_them() {
    let relay = TestRelay::start().await;
    relay.register("alice", TOKEN).await;
    let mock = spawn_mock_actor(String::new()).await;
    let bob = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(bob.actor_json("bob"));
    let other = spawn_mock_actor(String::new()).await;
    let eve = Signer::new(&other.base_url, "eve");
    other.set_actor_json(eve.actor_json("eve"));

    let alice = format!("{}/users/alice", relay.base_url());
    let create = |name: &str, to: Value| {
        let id = format!("{}/{name}", bob.actor_url);
        json!({"id": format!("{id}/create"), "type": "Create", "actor": bob.actor_url, "to": to,
            "object": {"id": id, "type": "Note", "attributedTo": bob.actor_url, "content": name, "to": to}})
    };
    let open = create("open", json!([PUBLIC, alice]));
    let open_id = open["object"]["id"].as_str().unwrap().to_string();
    assert_eq!(signed_inbox_post(&relay, &bob, &open).await, 202);
    let direct = create("direct", json!([alice]));
    assert_eq!(signed_inbox_post(&relay, &bob, &direct).await, 202);
    let followers = create(
        "followers",
        json!([format!("{}/followers", bob.actor_url), alice]),
    );
    assert_eq!(signed_inbox_post(&relay, &bob, &followers).await, 202);
    assert_eq!(note_ids(&synced(&relay).await), vec![open_id.clone()]);

    // Addressed like Mastodon does: only to the public collection.
    let delete = |signer: &Signer| {
        json!({"id": format!("{}#delete", signer.actor_url), "type": "Delete", "actor": signer.actor_url,
            "to": [PUBLIC], "object": {"id": open_id, "type": "Tombstone"}})
    };
    assert_eq!(signed_inbox_post(&relay, &eve, &delete(&eve)).await, 202);
    assert_eq!(note_ids(&synced(&relay).await), vec![open_id.clone()]);
    assert_eq!(signed_inbox_post(&relay, &bob, &delete(&bob)).await, 202);
    let after = synced(&relay).await;
    assert!(note_ids(&after).is_empty());
    assert_eq!(after["deleted"], json!([open_id]));

    // A late copy does not bring it back.
    let mut again = open.clone();
    again["id"] = json!(format!("{open_id}/again"));
    assert_eq!(signed_inbox_post(&relay, &bob, &again).await, 202);
    assert!(note_ids(&synced(&relay).await).is_empty());
}

/// Two outbox pages of a device that sends an `ETag`, as the app does.
#[derive(Default)]
struct PagedOutbox {
    pages: Mutex<[Vec<Value>; 2]>,
    /// How many times each page was sent in full.
    sent: Mutex<[u32; 2]>,
    /// How many times each page was confirmed as unchanged.
    confirmed: Mutex<[u32; 2]>,
}

impl PagedOutbox {
    fn answer(&self, request: &Value) -> Value {
        if !request["path"].as_str().unwrap().ends_with("/outbox") {
            return json!({"id": request["id"], "status": 404, "headers": [], "body_b64": ""});
        }
        let page = usize::from(request["query"].as_str().unwrap().contains("cursor=2"));
        let mut body = json!({"type": "OrderedCollectionPage",
            "orderedItems": self.pages.lock().unwrap()[page]});
        if page == 0 {
            body["next"] = json!("page=true&cursor=2");
        }
        let body = B64.encode(body.to_string());
        let etag = format!("W/\"{body}\"");
        let known = request["headers"].as_array().unwrap().iter().any(|h| {
            h[0].as_str().unwrap().eq_ignore_ascii_case("if-none-match") && h[1] == json!(etag)
        });
        let counter = if known { &self.confirmed } else { &self.sent };
        counter.lock().unwrap()[page] += 1;
        json!({"id": request["id"], "status": if known { 304 } else { 200 },
            "headers": [["etag", etag]], "body_b64": if known { "" } else { &body }})
    }

    /// Connects the device, which makes the relay read the outbox, and waits for
    /// the second page to be asked for.
    async fn connect_and_wait(self: &Arc<Self>, relay: &TestRelay) -> tokio::task::JoinHandle<()> {
        let asked = |o: &PagedOutbox| o.sent.lock().unwrap()[1] + o.confirmed.lock().unwrap()[1];
        let before = asked(self);
        let url = relay.ws_url(&format!("/tunnel/alice?token={TOKEN}"));
        let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
        let outbox = self.clone();
        let device = tokio::spawn(async move {
            while let Some(Ok(message)) = ws.next().await {
                let Message::Text(text) = message else {
                    continue;
                };
                let answer = outbox.answer(&serde_json::from_str(&text).unwrap());
                if ws
                    .send(Message::Text(answer.to_string().into()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
        let deadline = Instant::now() + Duration::from_secs(15);
        while asked(self) == before {
            assert!(Instant::now() < deadline, "outbox not read");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        device
    }
}

#[tokio::test]
async fn unchanged_outbox_pages_are_not_sent_again() {
    // Only connections make this relay read the outbox during the test.
    let relay =
        TestRelay::start_with_env(&[("FEDI3_RELAY_OUTBOX_INDEX_INTERVAL_SECS", "3600")]).await;
    relay.register("alice", TOKEN).await;
    let actor = format!("{}/users/alice", relay.base_url());
    let id = |name: &str| format!("{actor}/objects/{name}");
    let item = |name: &str, text: &str| {
        json!({"type": "Create", "actor": actor, "to": [PUBLIC], "object": {
            "id": id(name), "type": "Note", "attributedTo": actor, "content": text,
            "to": [PUBLIC], "published": "2026-12-01T00:00:00Z"}})
    };
    let outbox = Arc::new(PagedOutbox::default());
    *outbox.pages.lock().unwrap() = [
        vec![item("new", "new")],
        vec![item("old", "old"), item("older", "older")],
    ];
    let all = vec![id("new"), id("old"), id("older")];
    let device = outbox.connect_and_wait(&relay).await;
    wait_for_ids(&relay, &all).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    device.abort();
    assert_eq!(*outbox.sent.lock().unwrap(), [1, 1]);

    let device = outbox.connect_and_wait(&relay).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    device.abort();
    assert_eq!(
        *outbox.sent.lock().unwrap(),
        [1, 1],
        "a page was sent again"
    );
    assert_eq!(*outbox.confirmed.lock().unwrap(), [1, 1]);
    assert_eq!(note_ids(&synced(&relay).await), all);

    // An edit and a deletion on the second page: only that page is sent.
    outbox.pages.lock().unwrap()[1] = vec![item("old", "edited")];
    let device = outbox.connect_and_wait(&relay).await;
    wait_for_ids(&relay, &[id("new"), id("old")]).await;
    assert_eq!(*outbox.sent.lock().unwrap(), [1, 2]);
    let after = synced(&relay).await;
    assert_eq!(after["deleted"], json!([id("older")]));
    assert!(after.to_string().contains("edited"));

    // An administrator who asks for a new index gets a complete read.
    reindex(&relay).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while *outbox.sent.lock().unwrap() != [2, 3] {
        assert!(Instant::now() < deadline, "{:?}", outbox.sent.lock());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    device.abort();
}

#[tokio::test]
async fn local_outbox_hides_followers_posts_and_forgets_deleted_ones() {
    let relay = TestRelay::start().await;
    relay.register("alice", TOKEN).await;
    let actor = format!("{}/users/alice", relay.base_url());
    let item = |name: &str, to: String| {
        json!({"type": "Create", "actor": actor, "to": [to], "object": {
            "id": format!("{actor}/objects/{name}"), "type": "Note", "attributedTo": actor,
            "content": name, "to": [to], "published": "2026-12-01T00:00:00Z",
            "tag": [{"type": "Hashtag", "name": "#relay"}]}})
    };
    let public_items = Arc::new(Mutex::new(vec![
        item("kept", PUBLIC.into()),
        item("removed", PUBLIC.into()),
    ]));
    let secret = item("secret", format!("{actor}/followers"));

    // A core that, like the real one, shows followers-only posts to signed readers.
    let url = relay.ws_url(&format!("/tunnel/alice?token={TOKEN}"));
    let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let items = public_items.clone();
    let core = tokio::spawn(async move {
        while let Some(Ok(message)) = ws.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            let request: Value = serde_json::from_str(&text).unwrap();
            let signed = request["headers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|h| h[0].as_str().unwrap().eq_ignore_ascii_case("signature"));
            let outbox = request["path"].as_str().unwrap().ends_with("/outbox");
            let mut visible = items.lock().unwrap().clone();
            if signed {
                visible.push(secret.clone());
            }
            let body = json!({"type": "OrderedCollectionPage", "orderedItems": visible});
            let response = json!({"id": request["id"], "status": if outbox { 200 } else { 404 },
                "headers": [], "body_b64": B64.encode(body.to_string())});
            if ws
                .send(Message::Text(response.to_string().into()))
                .await
                .is_err()
            {
                break;
            }
        }
    });
    let kept = format!("{actor}/objects/kept");
    let removed = format!("{actor}/objects/removed");
    wait_for_ids(&relay, &[kept.clone(), removed.clone()]).await;

    let page = "/users/alice/outbox?page=true";
    let follower = relay
        .get_with(page, &[("Signature", "keyId=\"follower\"")])
        .await
        .text()
        .await
        .unwrap();
    assert!(follower.contains("objects/secret"));
    assert_eq!(
        note_ids(&synced(&relay).await),
        vec![kept.clone(), removed.clone()]
    );

    // Clients do not tell the relay about their deletions: the outbox does.
    public_items.lock().unwrap().pop();
    reindex(&relay).await;
    wait_for_ids(&relay, std::slice::from_ref(&kept)).await;
    assert_eq!(synced(&relay).await["deleted"], json!([removed]));
    let bearer = format!("Bearer {TOKEN}");
    let found: Value = relay
        .get_with(
            "/_fedi3/relay/search/notes?username=alice&tag=relay",
            &[("Authorization", &bearer)],
        )
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(found["items"].as_array().unwrap().len(), 1);
    assert_eq!(found["items"][0]["id"], json!(kept));

    // Offline, a stranger gets the public copy. The signed read must not be in it.
    core.abort();
    let _ = core.await;
    let deadline = Instant::now() + Duration::from_secs(10);
    let offline = loop {
        let resp = relay.get(page).await;
        if resp.status() == 200 {
            break resp.text().await.unwrap();
        }
        assert!(Instant::now() < deadline, "no offline copy");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    assert!(offline.contains("objects/kept"));
    assert!(!offline.contains("objects/secret") && !offline.contains("objects/removed"));

    // Being offline is not a deletion.
    reindex(&relay).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(note_ids(&synced(&relay).await), vec![kept]);
}

#[tokio::test]
async fn only_the_author_changes_an_indexed_note() {
    let relay = TestRelay::start().await;
    relay.register("alice", TOKEN).await;
    let mock = spawn_mock_actor(String::new()).await;
    let bob = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(bob.actor_json("bob"));
    let other = spawn_mock_actor(String::new()).await;
    let eve = Signer::new(&other.base_url, "eve");
    other.set_actor_json(eve.actor_json("eve"));

    let to = json!([PUBLIC, format!("{}/users/alice", relay.base_url())]);
    let post = |signer: &Signer, n: u32, id: &str, content: &str| {
        json!({"id": format!("{}/activities/{n}", signer.actor_url), "type": "Create",
            "actor": signer.actor_url, "to": to, "object": {"id": id, "type": "Note",
            "attributedTo": signer.actor_url, "content": content, "to": to}})
    };
    // Bob's identity is on one host and his second post on another.
    let own = format!("{}/objects/1", bob.actor_url);
    let elsewhere = "https://posts.example/users/bob/objects/2".to_string();
    let content = |sync: &Value, id: &str| {
        let items = sync["items"].as_array().unwrap();
        let item = items.iter().find(|item| item["note"]["id"] == *id).unwrap();
        item["note"]["content"].as_str().unwrap().to_string()
    };
    for (n, id) in [own, elsewhere].iter().enumerate() {
        let n = n as u32 * 10;
        let first = post(&bob, n, id, "first");
        assert_eq!(signed_inbox_post(&relay, &bob, &first).await, 202);
        let forged = post(&eve, n, id, "forged");
        signed_inbox_post(&relay, &eve, &forged).await;
        assert_eq!(content(&synced(&relay).await, id), "first");
        let edited = post(&bob, n + 1, id, "edited");
        assert_eq!(signed_inbox_post(&relay, &bob, &edited).await, 202);
        assert_eq!(content(&synced(&relay).await, id), "edited");
    }
}

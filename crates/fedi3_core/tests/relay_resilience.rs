/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Losing a relay must not lose the account: the identity on the person's own
//! domain is checked before it is used, turning it on moves the followers, the
//! backup relay keeps the name, and a relay that was down during a move is
//! remembered.

#![allow(clippy::field_reassign_with_default, clippy::let_unit_value)]

mod common;

use common::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type Documents = Arc<Mutex<HashMap<String, (u16, String, String)>>>;

/// Any other host: a static site, a relay, a follower's server.
struct Host {
    base: String,
    /// path -> (status, content type, body)
    documents: Documents,
    /// (path, body) of every POST.
    posts: Arc<Mutex<Vec<(String, Value)>>>,
    /// Status answered to POSTs, by path.
    post_status: Arc<Mutex<HashMap<String, u16>>>,
}

/// Starts a core. The core routes panics to its log, so afterwards the hook is
/// put back: a failing test must still say why.
fn start(f: impl FnMut(&mut fedi3_core::runtime::CoreStartConfig)) -> TestCore {
    let core = TestCore::with_config(f);
    std::panic::set_hook(Box::new(|info| eprintln!("{info}")));
    core.expect("core start")
}

impl Host {
    async fn new() -> Self {
        ensure_test_env();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let documents: Documents = Arc::default();
        let posts = Arc::new(Mutex::new(Vec::new()));
        let post_status = Arc::new(Mutex::new(HashMap::<String, u16>::new()));
        let (docs, seen, statuses) = (documents.clone(), posts.clone(), post_status.clone());
        let app = axum::Router::new().fallback(axum::routing::any(
            move |req: axum::http::Request<axum::body::Body>| {
                let (docs, seen, statuses) = (docs.clone(), seen.clone(), statuses.clone());
                async move {
                    let (parts, body) = req.into_parts();
                    let path = parts.uri.path().to_string();
                    let answer = |status: u16, ty: &str, body: String| {
                        axum::response::Response::builder()
                            .status(status)
                            .header("content-type", ty)
                            .body(axum::body::Body::from(body))
                            .unwrap()
                    };
                    if parts.method == axum::http::Method::POST {
                        let body = axum::body::to_bytes(body, 1 << 20).await.unwrap();
                        let json = serde_json::from_slice(&body).unwrap_or(Value::Null);
                        seen.lock().unwrap().push((path.clone(), json));
                        let status = statuses.lock().unwrap().get(&path).copied().unwrap_or(202);
                        return answer(status, "text/plain", "created".into());
                    }
                    match docs.lock().unwrap().get(&path) {
                        Some((status, ty, body)) => answer(*status, ty, body.clone()),
                        None => answer(404, "text/plain", String::new()),
                    }
                }
            },
        ));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base,
            documents,
            posts,
            post_status,
        }
    }

    fn serve(&self, path: &str, ty: &str, doc: &Value) {
        self.documents
            .lock()
            .unwrap()
            .insert(path.to_string(), (200, ty.to_string(), doc.to_string()));
    }

    async fn posted(&self, wanted: impl Fn(&str, &Value) -> bool) -> Value {
        for _ in 0..200 {
            if let Some((_, found)) = self
                .posts
                .lock()
                .unwrap()
                .iter()
                .find(|(path, v)| wanted(path, v))
            {
                return found.clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("never received: {:#?}", self.posts.lock().unwrap());
    }
}

async fn internal_get(base: &str, path: &str) -> Value {
    let answer = TestCore::client()
        .get(format!("{base}{path}"))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .send()
        .await
        .unwrap();
    assert!(answer.status().is_success(), "{path}: {}", answer.status());
    answer.json().await.unwrap()
}

/// Publishes on `site` the files the core asks to publish for that domain.
async fn publish_identity(core_base: &str, site: &Host, actor_type: &str) -> Value {
    let base = urlencoding::encode(&site.base).to_string();
    let files = internal_get(core_base, &format!("/_fedi3/anchor?base={base}")).await;
    assert_eq!(files["actor_path"], "users/alice");
    site.serve("/users/alice", actor_type, &files["actor"]);
    site.serve(
        "/.well-known/webfinger",
        "application/jrd+json",
        &files["webfinger"],
    );
    files
}

#[tokio::test]
async fn published_identity_files_are_checked_before_use() {
    let core = start(|_| {});
    let site = Host::new().await;
    let base = urlencoding::encode(&site.base).to_string();
    let verify = format!("/_fedi3/anchor/verify?base={base}");

    // Nothing online yet.
    let report = internal_get(&core.base_url, &verify).await;
    assert_eq!(report["ok"], false);
    assert_eq!(report["checks"][0]["code"], "http_status");

    // A host that serves the actor as a plain file: other servers refuse it.
    let files = publish_identity(&core.base_url, &site, "application/octet-stream").await;
    assert_eq!(files["actor"]["id"], format!("{}/users/alice", site.base));
    assert_eq!(
        files["actor"]["inbox"],
        format!("{}/users/alice/inbox", core.base_url),
        "deliveries keep going to the relay"
    );
    let report = internal_get(&core.base_url, &verify).await;
    assert_eq!(report["checks"][0]["code"], "ok", "{report}");
    assert_eq!(report["checks"][1]["code"], "wrong_content_type");

    publish_identity(&core.base_url, &site, "application/activity+json").await;
    let report = internal_get(&core.base_url, &verify).await;
    assert_eq!(report["ok"], true, "{report}");

    // Asking for the files changed nothing: the identity is still on the relay.
    let status = internal_get(&core.base_url, "/_fedi3/resilience").await;
    assert_eq!(status["anchor"], Value::Null);
    assert_eq!(status["actor"], core.actor_url());
}

#[tokio::test]
async fn turning_the_own_domain_on_moves_the_followers() {
    let data = fedi3_core::test_support::TempDir::new("resilience");
    let dir = data.path().to_string_lossy().to_string();
    let site = Host::new().await;
    let follower = Host::new().await;
    let bob = format!("{}/users/bob", follower.base);
    let key = format!("{bob}#main-key");
    follower.serve(
        "/users/bob",
        "application/activity+json",
        &json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": bob, "type": "Person", "preferredUsername": "bob",
            "inbox": format!("{bob}/inbox"), "outbox": format!("{bob}/outbox"),
            "publicKey": {"id": key, "owner": bob, "publicKeyPem": shared_public_pem()},
        }),
    );

    let first = start(|cfg| cfg.data_dir = Some(dir.clone()));
    let (port, relay_base, relay_actor) = (first.port, first.base_url.clone(), first.actor_url());
    let follow = json!({"id": format!("{}/f/1", follower.base), "type": "Follow",
        "actor": bob, "object": relay_actor});
    let answer = first
        .post_inbox_signed(&Signer::new(&key), &json_body(&follow))
        .await;
    assert_eq!(answer.status(), 202);
    follower.posted(|_, v| v["type"] == "Accept").await;
    publish_identity(&relay_base, &site, "application/activity+json").await;
    drop(first);

    // Same account, same relay, identity now on the person's own domain.
    let anchor = site.base.clone();
    let second = start(|cfg| {
        cfg.data_dir = Some(dir.clone());
        cfg.bind = format!("127.0.0.1:{port}");
        cfg.public_base_url = relay_base.clone();
        cfg.anchor_actor_url = Some(anchor.clone());
    });
    let own_actor = format!("{}/users/alice", site.base);
    let moved = follower.posted(|_, v| v["type"] == "Move").await;
    assert_eq!(moved["actor"], relay_actor);
    assert_eq!(moved["object"], relay_actor);
    assert_eq!(moved["target"], own_actor);

    let status = internal_get(&relay_base, "/_fedi3/resilience").await;
    assert_eq!(status["actor"], own_actor);
    assert_eq!(status["anchor"]["base"], site.base);
    // The new identity names the old one, or the Move would be refused.
    let files = internal_get(&relay_base, "/_fedi3/anchor").await;
    let aliases = files["actor"]["alsoKnownAs"].as_array().unwrap();
    assert!(
        aliases.contains(&Value::String(relay_actor.clone())),
        "{aliases:?}"
    );
    drop(second);

    // A later start has nothing left to announce.
    follower.posts.lock().unwrap().clear();
    let third = start(|cfg| {
        cfg.data_dir = Some(dir.clone());
        cfg.bind = format!("127.0.0.1:{port}");
        cfg.public_base_url = relay_base.clone();
        cfg.anchor_actor_url = Some(anchor.clone());
    });
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    assert!(!follower
        .posts
        .lock()
        .unwrap()
        .iter()
        .any(|(_, v)| v["type"] == "Move"));
    drop(third);
}

#[tokio::test]
async fn backup_relay_keeps_the_name_and_a_dead_relay_is_remembered() {
    let data = fedi3_core::test_support::TempDir::new("resilience");
    let dir = data.path().to_string_lossy().to_string();
    let old_relay = Host::new().await;
    let new_relay = Host::new().await;
    let backup = Host::new().await;
    backup
        .post_status
        .lock()
        .unwrap()
        .insert("/register".into(), 201);
    // The relay being left does not answer: that is why it is being left.
    old_relay
        .post_status
        .lock()
        .unwrap()
        .insert("/_fedi3/relay/move".into(), 503);

    let old_base = old_relay.base.clone();
    let first = start(|cfg| {
        cfg.data_dir = Some(dir.clone());
        cfg.public_base_url = old_base.clone();
    });
    let local = first.base_url.clone();
    let status = internal_get(&local, "/_fedi3/resilience").await;
    assert_eq!(status["backup"], Value::Null);
    assert_eq!(status["old_relay_pending"], Value::Null);
    // The new relay has taken the account: it answers for it with its key.
    new_relay.serve(
        "/users/alice",
        "application/activity+json",
        &serde_json::json!({ "publicKey": { "publicKeyPem": public_key(&local).await } }),
    );
    let port = first.port;
    drop(first);

    let (new_base, backup_base) = (new_relay.base.clone(), backup.base.clone());
    let second = start(|cfg| {
        cfg.data_dir = Some(dir.clone());
        cfg.bind = format!("127.0.0.1:{port}");
        cfg.public_base_url = new_base.clone();
        cfg.previous_public_base_url = Some(old_base.clone());
        cfg.previous_relay_token = Some("old-relay-token-0123456789".into());
        cfg.backup_relay = Some(fedi3_core::relay_standby::BackupRelay {
            public_base_url: backup_base.clone(),
            relay_ws: String::new(),
            relay_token: "backup-relay-token-0123456789".into(),
        });
    });

    let told = old_relay
        .posted(|path, _| path == "/_fedi3/relay/move")
        .await;
    assert_eq!(
        told["moved_to_actor"],
        format!("{}/users/alice", new_relay.base)
    );

    let registered = backup.posted(|path, _| path == "/register").await;
    assert_eq!(registered["username"], "alice");
    assert_eq!(registered["token"], "backup-relay-token-0123456789");

    let mut status = Value::Null;
    for _ in 0..100 {
        status = internal_get(&local, "/_fedi3/resilience").await;
        if status["backup"]["state"] == "reserved" && status["old_relay_pending"] != Value::Null {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(status["backup"]["state"], "reserved", "{status}");
    assert_eq!(status["backup"]["base"], backup.base);
    assert_eq!(status["old_relay_pending"]["old_base"], old_relay.base);
    assert_eq!(status["primary"]["connected"], false);
    drop(second);
}

/// The core starts also on a relay that refuses the account. Until that relay
/// answers for the account, the old one must not be told that it moved there.
#[tokio::test]
async fn a_relay_that_refuses_the_account_is_not_announced() {
    let data = fedi3_core::test_support::TempDir::new("resilience");
    let dir = data.path().to_string_lossy().to_string();
    let old_relay = Host::new().await;
    let new_relay = Host::new().await;

    let old_base = old_relay.base.clone();
    let first = start(|cfg| {
        cfg.data_dir = Some(dir.clone());
        cfg.public_base_url = old_base.clone();
    });
    let (local, port) = (first.base_url.clone(), first.port);
    let key = public_key(&local).await;
    drop(first);

    let new_base = new_relay.base.clone();
    let moved = |cfg: &mut fedi3_core::runtime::CoreStartConfig| {
        cfg.data_dir = Some(dir.clone());
        cfg.bind = format!("127.0.0.1:{port}");
        cfg.public_base_url = new_base.clone();
        cfg.previous_public_base_url = Some(old_base.clone());
        cfg.previous_relay_token = Some("old-relay-token-0123456789".into());
    };
    let second = start(moved);
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    assert!(
        old_relay.posts.lock().unwrap().is_empty(),
        "announced a relay that does not serve the account"
    );
    drop(second);

    // Once the relay has taken the account, the next start announces the move.
    new_relay.serve(
        "/users/alice",
        "application/activity+json",
        &serde_json::json!({ "publicKey": { "publicKeyPem": key } }),
    );
    let third = start(moved);
    let told = old_relay
        .posted(|path, _| path == "/_fedi3/relay/move")
        .await;
    assert_eq!(
        told["moved_to_actor"],
        format!("{}/users/alice", new_relay.base)
    );
    drop(third);
}

async fn public_key(local: &str) -> String {
    internal_get(local, "/_fedi3/anchor").await["actor"]["publicKey"]["publicKeyPem"]
        .as_str()
        .unwrap()
        .to_string()
}

/// The app does not choose the directory: the core derives it from the address
/// of the account. A new address must lead back to the same account.
#[tokio::test]
async fn a_new_address_keeps_the_key_and_the_data() {
    let data = fedi3_core::test_support::TempDir::new("resilience");
    let root = data.path().to_string_lossy().to_string();
    let site = Host::new().await;
    let at = |relay: &'static str, previous: Option<&'static str>, anchor: Option<String>| {
        let root = root.clone();
        move |cfg: &mut fedi3_core::runtime::CoreStartConfig| {
            cfg.data_dir = None;
            cfg.data_dir_base = Some(root.clone());
            cfg.public_base_url = relay.to_string();
            cfg.previous_public_base_url = previous.map(str::to_string);
            cfg.anchor_actor_url = anchor.clone();
        }
    };

    let core = start(at("http://relay-a.test", None, None));
    let key = public_key(&core.base_url).await;
    drop(core);

    // Moved to another relay.
    let core = start(at("http://relay-b.test", Some("http://relay-a.test"), None));
    assert_eq!(public_key(&core.base_url).await, key);
    drop(core);

    // Identity moved to the person's own domain, then the relay changed again.
    let core = start(at(
        "http://relay-b.test",
        Some("http://relay-a.test"),
        Some(site.base.clone()),
    ));
    assert_eq!(public_key(&core.base_url).await, key);
    drop(core);
    let core = start(at(
        "http://relay-c.test",
        Some("http://relay-b.test"),
        Some(site.base.clone()),
    ));
    assert_eq!(public_key(&core.base_url).await, key);
    drop(core);

    // The same name on a relay this account never used is somebody else.
    let core = start(at("http://relay-z.test", None, None));
    assert_ne!(public_key(&core.base_url).await, key);
    drop(core);
}

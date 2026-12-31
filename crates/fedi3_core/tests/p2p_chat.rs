//! Real local cores: encrypted chat, receipts, presence and call signaling over P2P.
mod common;

use common::*;
use fedi3_core::p2p::P2pConfig;
use fedi3_core::runtime::CoreStartConfig;
use serde_json::{json, Value};
use std::time::Duration;

fn core() -> TestCore {
    core_with(|_| {})
}

fn core_with(change: impl Fn(&mut CoreStartConfig)) -> TestCore {
    let p2p_port = free_port();
    TestCore::with_config(|cfg| {
        cfg.p2p = Some(P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            listen: Some(format!("/ip4/127.0.0.1/tcp/{p2p_port}")),
            announce: Some(vec![format!("/ip4/127.0.0.1/tcp/{p2p_port}")]),
            discovery_enable: Some(false),
            gossip_enable: Some(false),
            sync_enable: Some(false),
            device_sync_enable: Some(false),
            ..Default::default()
        });
        change(cfg);
    })
    .unwrap()
}

async fn post(core: &TestCore, path: &str, body: Value) -> Value {
    let response = tokio::time::timeout(
        Duration::from_secs(8),
        core.post_internal(path, &serde_json::to_vec(&body).unwrap()),
    )
    .await
    .expect("local API stalled");
    let status = response.status();
    let text = response.text().await.unwrap();
    assert!(status.is_success(), "{path}: {status}: {text}");
    serde_json::from_str(&text).unwrap()
}

#[tokio::test]
async fn known_chat_peer_remains_reachable_when_public_http_profile_is_offline() {
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, OnceLock,
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let public_base = format!("http://{}", listener.local_addr().unwrap());
    let online = Arc::new(AtomicBool::new(true));
    let requests = Arc::new(AtomicUsize::new(0));
    let target = Arc::new(OnceLock::<String>::new());
    let proxy = {
        let online = online.clone();
        let target = target.clone();
        let requests = requests.clone();
        axum::Router::new().fallback(move |uri: axum::http::Uri| {
            let online = online.clone();
            let target = target.clone();
            let requests = requests.clone();
            async move {
                // The message itself also goes over HTTP when the direct way takes more
                // than 300 ms, which a busy machine easily does.
                if !uri.path().ends_with("/chat/inbox") {
                    requests.fetch_add(1, Ordering::Relaxed);
                }
                if !online.load(Ordering::Relaxed) {
                    return (axum::http::StatusCode::SERVICE_UNAVAILABLE, Vec::new());
                }
                let response = reqwest::get(format!("{}{}", target.get().unwrap(), uri.path()))
                    .await
                    .unwrap();
                (response.status(), response.bytes().await.unwrap().to_vec())
            }
        })
    };
    let server = tokio::spawn(async move {
        axum::serve(listener, proxy).await.unwrap();
    });
    let p2p_port = free_port();
    let b = TestCore::with_config(|cfg| {
        cfg.public_base_url = public_base.clone();
        cfg.p2p = Some(P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            listen: Some(format!("/ip4/127.0.0.1/tcp/{p2p_port}")),
            announce: Some(vec![format!("/ip4/127.0.0.1/tcp/{p2p_port}")]),
            discovery_enable: Some(false),
            gossip_enable: Some(false),
            sync_enable: Some(false),
            ..Default::default()
        });
    })
    .unwrap();
    target.set(b.base_url.clone()).unwrap();
    let actor = format!("{public_base}/users/alice");
    let a = core();
    let first = post(
        &a,
        "/_fedi3/chat/send",
        json!({"recipients": [actor], "text": "First contact"}),
    )
    .await;
    assert_eq!(first["sent"], 1);
    online.store(false, Ordering::Relaxed);
    let before = requests.load(Ordering::Relaxed);
    let second = post(
        &a,
        "/_fedi3/chat/send",
        json!({"recipients": [actor], "text": "HTTP relay offline"}),
    )
    .await;
    assert_eq!(second["sent"], 1);
    assert_eq!(second["queued"], 0);
    assert_eq!(
        requests.load(Ordering::Relaxed),
        before,
        "a fresh binding must not ask for the account again"
    );
    // Expire the fresh window, retaining a trusted binding inside its seven-day
    // lifetime. A 503 from the HTTP origin must still allow direct delivery.
    let conn = rusqlite::Connection::open(a.db_path()).unwrap();
    conn.execute(
        "UPDATE chat_actor_cache SET fetched_at_ms=fetched_at_ms-7200000",
        [],
    )
    .unwrap();
    let third = post(
        &a,
        "/_fedi3/chat/send",
        json!({"recipients": [actor], "text": "Cached binding fallback"}),
    )
    .await;
    assert_eq!(third["sent"], 1);
    assert!(requests.load(Ordering::Relaxed) > before);
    let query = format!(
        "/_fedi3/chat/threads/{}",
        urlencoding::encode(third["thread_id"].as_str().unwrap())
    );
    let received: Value = b.get(&query).await.json().await.unwrap();
    assert!(received["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["message_id"] == third["message_id"]));
    server.abort();
}

#[tokio::test]
async fn encrypted_message_exact_receipt_presence_and_call_reach_other_core() {
    let a = core();
    let b = core();
    let sent = post(
        &a,
        "/_fedi3/chat/send",
        json!({
            "recipients": [b.actor_url()], "text": "P2P regression test",
        }),
    )
    .await;
    assert_eq!(
        sent["sent"], 1,
        "message must reach recipient, not just a mailbox: {sent}"
    );
    assert_eq!(sent["queued"], 0);
    let thread = sent["thread_id"].as_str().unwrap();
    let message = sent["message_id"].as_str().unwrap();
    let query = format!("/_fedi3/chat/threads/{}", urlencoding::encode(thread));
    let received: Value = b.get(&query).await.json().await.unwrap();
    assert!(received["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["message_id"] == message));
    let db = fedi3_core::social_db::SocialDb::open(a.db_path()).unwrap();
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let statuses = db
                .list_chat_message_statuses(&[message.to_string()])
                .unwrap();
            if statuses
                .iter()
                .any(|s| s.1 == b.actor_url() && s.2 == "delivered")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("exact message delivery receipt missing");

    post(&a, "/_fedi3/presence", json!({"status": "busy"})).await;
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let presence: Value = b.get("/_fedi3/presence").await.json().await.unwrap();
            if presence["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["actor_id"] == a.actor_url() && p["status"] == "busy")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("P2P presence missing");

    let call = post(
        &a,
        "/_fedi3/chat/call/signal",
        json!({
            "thread_id": thread, "call_id": "regression-call", "action": "offer",
            "to": b.actor_url(), "data": {"media": "audio", "sdp": "test-signaling-only"},
        }),
    )
    .await;
    assert_eq!(call["sent"], 1);
    let signals: Value = b
        .get(&format!(
            "/_fedi3/chat/call/signals?thread_id={}&after_ms=0",
            urlencoding::encode(thread)
        ))
        .await
        .json()
        .await
        .unwrap();
    assert!(signals["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["call_id"] == "regression-call"
            && s["from_actor"] == a.actor_url()
            && s["data"]["sdp"] == "test-signaling-only"
            && s["data"]["media"] == "audio"));
}

/// A core reached below the address of its account through what stands in for the relay.
/// Once `dead` is set, the connections opened before swallow everything, like those of a
/// phone that changed network; new ones work.
async fn core_behind_relay(dead: Option<tokio::sync::watch::Receiver<bool>>) -> (TestCore, String) {
    let gate = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let public_base = format!("http://{}", gate.local_addr().unwrap());
    let core = core_with(|cfg| cfg.public_base_url = public_base.clone());
    let target = core.base_url.clone();
    let relay = axum::Router::new().fallback(
        move |method: axum::http::Method, uri: axum::http::Uri, body: axum::body::Bytes| async move {
            let path = uri.path();
            let path = path.strip_prefix("/users/alice/").map_or_else(
                || path.to_string(),
                |rest| format!("/{rest}"),
            );
            let response = reqwest::Client::new()
                .request(method, format!("{target}{path}"))
                .header("content-type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            (response.status(), response.bytes().await.unwrap().to_vec())
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let inner = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, relay).await.unwrap() });
    tokio::spawn(async move {
        while let Ok((mut outside, _)) = gate.accept().await {
            let mut dead = dead.clone().filter(|dead| !*dead.borrow());
            tokio::spawn(async move {
                let mut inside = tokio::net::TcpStream::connect(inner).await.unwrap();
                let died = async {
                    match dead.as_mut() {
                        Some(dead) => drop(dead.wait_for(|dead| *dead).await),
                        None => std::future::pending().await,
                    }
                };
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut outside, &mut inside) => return,
                    () = died => {}
                }
                // Open for the other side, but nobody reads or answers.
                std::future::pending::<()>().await;
            });
        }
    });
    (core, format!("{public_base}/users/alice"))
}

/// Makes `core` believe that the only device of `actor` is one that takes connections and
/// never answers, as long as the listener lives.
fn unpublish_device(core: &TestCore, actor: &str) -> std::net::TcpListener {
    let conn = rusqlite::Connection::open(core.db_path()).unwrap();
    let bytes: Vec<u8> = conn
        .query_row(
            "SELECT actor_json FROM chat_actor_cache WHERE actor_id=?1",
            [actor],
            |row| row.get(0),
        )
        .unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    let off = libp2p::identity::Keypair::generate_ed25519()
        .public()
        .to_peer_id()
        .to_string();
    // Its address takes connections and never answers.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("/ip4/127.0.0.1/tcp/{}", silent.local_addr().unwrap().port());
    doc["endpoints"]["fedi3PeerAddrs"] = json!([address]);
    doc["fedi3PeerId"] = json!(off);
    doc["endpoints"]["fedi3PeerId"] = json!(off);
    conn.execute(
        "UPDATE chat_actor_cache SET actor_json=?1 WHERE actor_id=?2",
        rusqlite::params![serde_json::to_vec(&doc).unwrap(), actor],
    )
    .unwrap();
    silent
}

/// The published keys belong to another device of the account than the one that is
/// addressed, and that one is switched off.
#[tokio::test]
async fn a_switched_off_device_does_not_delay_a_call() {
    let a = core();
    let (_b, actor) = core_behind_relay(None).await;
    let sent = post(
        &a,
        "/_fedi3/chat/send",
        json!({"recipients": [actor], "text": "First contact"}),
    )
    .await;
    assert_eq!(sent["sent"], 1);
    let _silent = unpublish_device(&a, &actor);

    let started = std::time::Instant::now();
    let call = post(
        &a,
        "/_fedi3/chat/call/signal",
        json!({
            "thread_id": sent["thread_id"], "call_id": "fast-call", "action": "offer",
            "to": actor, "data": {"sdp": "test"},
        }),
    )
    .await;
    assert_eq!(call["sent"], 1, "{call}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the signal took {:?}",
        started.elapsed()
    );
}

/// The phone wakes up on another network: the open connections look fine and are dead.
#[tokio::test]
async fn a_call_signal_leaves_although_the_old_connections_are_dead() {
    let (die, dead) = tokio::sync::watch::channel(false);
    let a = core();
    let (_b, actor) = core_behind_relay(Some(dead)).await;
    let sent = post(
        &a,
        "/_fedi3/chat/send",
        json!({"recipients": [actor], "text": "First contact"}),
    )
    .await;
    assert_eq!(sent["sent"], 1);
    // Only the relay reaches the other core from here on.
    unpublish_device(&a, &actor);
    let signal = |call: &str| {
        json!({
            "thread_id": sent["thread_id"], "call_id": call, "action": "accept",
            "to": actor, "data": {},
        })
    };
    let before = post(&a, "/_fedi3/chat/call/signal", signal("before")).await;
    assert_eq!(before["sent"], 1, "{before}");
    die.send(true).unwrap();

    let started = std::time::Instant::now();
    let after = post(&a, "/_fedi3/chat/call/signal", signal("after")).await;
    assert_eq!(after["sent"], 1, "{after}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the signal took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn group_thread_is_announced_and_messages_reach_members() {
    let a = core();
    let b = core();
    let created = post(
        &a,
        "/_fedi3/chat/thread/create",
        json!({
            "recipients": [b.actor_url()], "kind": "group", "title": "Team P2P",
        }),
    )
    .await;
    let thread = created["thread_id"].as_str().unwrap().to_string();
    assert_eq!(created["kind"], "group");

    // Creating a group must introduce it to the members, otherwise they reject
    // the first message as an unknown thread.
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let threads: Value = b
                .get("/_fedi3/chat/threads?limit=20")
                .await
                .json()
                .await
                .unwrap();
            if threads["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["thread_id"] == thread.as_str() && t["title"] == "Team P2P")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("group thread was not announced to the member");

    // The member list must expose the peer actor URL so clients can resolve the
    // interlocutor's avatar and nickname for direct threads.
    let threads: Value = b
        .get("/_fedi3/chat/threads?limit=20")
        .await
        .json()
        .await
        .unwrap();
    let item = threads["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["thread_id"] == thread.as_str())
        .expect("group thread missing from member list");
    assert!(item["peer_actors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v.as_str() == Some(a.actor_url().as_str())));

    // The creator also sees the group notice in its own history.
    let own: Value = a
        .get(&format!(
            "/_fedi3/chat/threads/{}",
            urlencoding::encode(&thread)
        ))
        .await
        .json()
        .await
        .unwrap();
    assert!(
        own["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["body_json"]
                .as_str()
                .unwrap_or_default()
                .contains("create_group")),
        "creator must keep the group notice: {own}"
    );

    let sent = post(
        &a,
        "/_fedi3/chat/send",
        json!({
            "thread_id": thread,
            "recipients": [b.actor_url()],
            "text": "group hello",
        }),
    )
    .await;
    assert_eq!(
        sent["sent"], 1,
        "group message must reach the member: {sent}"
    );
    let message = sent["message_id"].as_str().unwrap();
    let query = format!("/_fedi3/chat/threads/{}", urlencoding::encode(&thread));
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let received: Value = b.get(&query).await.json().await.unwrap();
            if received["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["message_id"] == message)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("group message missing on the member core");
}

/// The next event of the open chats of `core`, once `act` was done.
async fn chat_event(core: &TestCore, wanted: &str, act: impl std::future::Future) -> Value {
    let mut stream = TestCore::client()
        .get(format!("{}/_fedi3/stream?kind=chat", core.base_url))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .send()
        .await
        .unwrap();
    act.await;
    let mut text = String::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let chunk = stream.chunk().await.unwrap().expect("stream closed");
            text.push_str(&String::from_utf8_lossy(&chunk));
            let found = text
                .lines()
                .filter_map(|line| line.strip_prefix("data:"))
                .filter_map(|data| serde_json::from_str::<Value>(data).ok())
                .find(|event| {
                    event["activity_type"]
                        .as_str()
                        .is_some_and(|ty| ty.starts_with(wanted))
                });
            if let Some(event) = found {
                return event;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {wanted} event: {text}"))
}

#[tokio::test]
async fn the_other_member_hears_who_is_writing_and_when_a_message_was_read() {
    let a = core();
    let b = core();
    let sent = post(
        &a,
        "/_fedi3/chat/send",
        json!({"recipients": [b.actor_url()], "text": "hello"}),
    )
    .await;
    let thread = sent["thread_id"].as_str().unwrap();
    let message = sent["message_id"].as_str().unwrap();
    let typing = |core| async move {
        let body = serde_json::to_vec(&json!({"thread_id": thread})).unwrap();
        let answer = TestCore::post_internal(core, "/_fedi3/chat/typing", &body).await;
        assert!(answer.status().is_success());
    };

    let event = chat_event(&b, "typing:", typing(&a)).await;
    assert_eq!(event["activity_type"], format!("typing:{}", a.actor_url()));
    assert_eq!(event["activity_id"], thread);
    // It is no message.
    let query = format!("/_fedi3/chat/threads/{}", urlencoding::encode(thread));
    let received: Value = b.get(&query).await.json().await.unwrap();
    assert_eq!(received["items"].as_array().unwrap().len(), 1);

    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let seen = async {
        let body = json!({"thread_id": thread, "message_id": message});
        let body = serde_json::to_vec(&body).unwrap();
        let answer = b.post_internal("/_fedi3/chat/seen", &body).await;
        assert!(answer.status().is_success());
    };
    let db = fedi3_core::social_db::SocialDb::open(a.db_path()).unwrap();
    let read_at = |ids: &[String]| {
        db.list_chat_message_statuses(ids)
            .unwrap()
            .into_iter()
            .find(|s| s.1 == b.actor_url() && s.2 == "seen")
            .map(|s| s.3)
    };
    seen.await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while read_at(&[message.to_string()]).is_none() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("read receipt missing");
    assert!(read_at(&[message.to_string()]).unwrap() >= before);

    // Somebody who is not in the chat cannot appear in it.
    fedi3_core::social_db::SocialDb::open(b.db_path())
        .unwrap()
        .remove_chat_member(thread, &a.actor_url())
        .unwrap();
    let quiet = tokio::time::timeout(
        Duration::from_secs(3),
        chat_event(&b, "typing:", typing(&a)),
    )
    .await;
    assert!(quiet.is_err(), "a stranger was shown: {quiet:?}");
}

/// Everything said while a member cannot be reached arrives when it is back, in order:
/// also the notices of the group and the reactions, not only the messages.
#[tokio::test]
async fn notices_and_reactions_reach_a_member_that_was_unreachable() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock,
    };
    // The member is reachable only through this address, which can be switched off.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let public_base = format!("http://{}", listener.local_addr().unwrap());
    let online = Arc::new(AtomicBool::new(false));
    let target = Arc::new(OnceLock::<String>::new());
    let proxy = {
        let (online, target) = (online.clone(), target.clone());
        axum::Router::new().fallback(move |request: axum::extract::Request| {
            let (online, target) = (online.clone(), target.clone());
            async move {
                if !online.load(Ordering::Relaxed) {
                    return (axum::http::StatusCode::SERVICE_UNAVAILABLE, Vec::new());
                }
                let (parts, body) = request.into_parts();
                let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
                // Like a relay, hand what is for the user to the core itself.
                let path = match parts.uri.path().split_once("/_fedi3/") {
                    Some((_user, rest)) => format!("/_fedi3/{rest}"),
                    None => parts.uri.path().to_string(),
                };
                let response = reqwest::Client::new()
                    .request(parts.method, format!("{}{path}", target.get().unwrap()))
                    .body(body)
                    .send()
                    .await
                    .unwrap();
                (response.status(), response.bytes().await.unwrap().to_vec())
            }
        })
    };
    let server = tokio::spawn(async move {
        axum::serve(listener, proxy).await.unwrap();
    });
    let a = core();
    let b = TestCore::with_config(|cfg| {
        cfg.public_base_url = public_base.clone();
        cfg.p2p = Some(P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            discovery_enable: Some(false),
            gossip_enable: Some(false),
            sync_enable: Some(false),
            device_sync_enable: Some(false),
            ..Default::default()
        });
    })
    .unwrap();
    target.set(b.base_url.clone()).unwrap();
    let member = format!("{public_base}/users/{}", b.username);

    let created = post(
        &a,
        "/_fedi3/chat/thread/create",
        json!({ "recipients": [member], "kind": "group", "title": "First name" }),
    )
    .await;
    let thread = created["thread_id"].as_str().unwrap().to_string();
    let renamed = a
        .post_internal(
            "/_fedi3/chat/thread/update",
            &serde_json::to_vec(&json!({ "thread_id": thread, "title": "Second name" })).unwrap(),
        )
        .await;
    assert!(renamed.status().is_success());
    let asked = std::time::Instant::now();
    let sent = post(
        &a,
        "/_fedi3/chat/send",
        json!({ "thread_id": thread, "recipients": [], "text": "hello", "wait": false }),
    )
    .await;
    assert!(
        asked.elapsed() < Duration::from_secs(2),
        "a member who is offline must not hold the answer"
    );
    assert_eq!((&sent["sent"], &sent["queued"]), (&json!(0), &json!(1)));
    let message = sent["message_id"].as_str().unwrap();
    post(
        &a,
        "/_fedi3/chat/react",
        json!({ "message_id": message, "reaction": "👍" }),
    )
    .await;

    online.store(true, Ordering::Relaxed);
    tokio::time::timeout(Duration::from_secs(40), async {
        loop {
            let threads: Value = b
                .get("/_fedi3/chat/threads?limit=20")
                .await
                .json()
                .await
                .unwrap();
            let reactions = post(
                &b,
                "/_fedi3/chat/reactions",
                json!({ "message_ids": [message] }),
            )
            .await;
            let known = threads["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["thread_id"] == thread.as_str() && t["title"] == "Second name");
            if known && reactions.to_string().contains("👍") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the member did not catch up");
    server.abort();
}

/// The core of a phone in the background is stopped: its relay answers for it.
#[tokio::test]
async fn contact_in_the_background_is_shown_away_as_its_relay_says() {
    use std::sync::{Arc, OnceLock};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let public_base = format!("http://{}", listener.local_addr().unwrap());
    let target = Arc::new(OnceLock::<String>::new());
    let relay = {
        let target = target.clone();
        axum::Router::new().fallback(move |method: axum::http::Method, uri: axum::http::Uri| {
            let target = target.clone();
            async move {
                let mut headers = axum::http::HeaderMap::new();
                if method == axum::http::Method::POST {
                    headers.insert(
                        fedi3_protocol::chat::RECIPIENT_PRESENCE_HEADER,
                        fedi3_protocol::chat::RECIPIENT_AWAY.parse().unwrap(),
                    );
                    return (axum::http::StatusCode::ACCEPTED, headers, Vec::new());
                }
                match reqwest::get(format!("{}{}", target.get().unwrap(), uri.path())).await {
                    Ok(response) => (
                        response.status(),
                        headers,
                        response.bytes().await.unwrap().to_vec(),
                    ),
                    Err(_) => (
                        axum::http::StatusCode::SERVICE_UNAVAILABLE,
                        headers,
                        Vec::new(),
                    ),
                }
            }
        })
    };
    let server = tokio::spawn(async move { axum::serve(listener, relay).await.unwrap() });
    let p2p_port = free_port();
    let b = TestCore::with_config(|cfg| {
        cfg.public_base_url = public_base.clone();
        cfg.p2p = Some(P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            listen: Some(format!("/ip4/127.0.0.1/tcp/{p2p_port}")),
            announce: Some(vec![format!("/ip4/127.0.0.1/tcp/{p2p_port}")]),
            discovery_enable: Some(false),
            gossip_enable: Some(false),
            sync_enable: Some(false),
            device_sync_enable: Some(false),
            ..Default::default()
        });
    })
    .unwrap();
    target.set(b.base_url.clone()).unwrap();
    let actor = format!("{public_base}/users/alice");
    let a = core();
    post(
        &a,
        "/_fedi3/chat/send",
        json!({"recipients": [actor], "text": "Before the phone sleeps"}),
    )
    .await;
    // What the phone said while it was in use is over once the relay speaks for it.
    fedi3_core::social_db::SocialDb::open(a.db_path())
        .unwrap()
        .upsert_actor_presence(&actor, "phone", "online")
        .unwrap();
    drop(b);

    post(&a, "/_fedi3/presence", json!({"status": "online"})).await;
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let presence: Value = a.get("/_fedi3/presence").await.json().await.unwrap();
            let items = presence["items"].as_array().unwrap();
            if items
                .iter()
                .any(|p| p["actor_id"] == actor && p["status"] == "afk")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the contact is not shown away");
    server.abort();
}

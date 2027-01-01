//! Hybrid post-quantum chat and account state between real cores and a real relay.
mod common;
use common::TestRelay;
use fedi3_core::runtime::{self, CoreStartConfig};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

const TOKEN: &str = "account-test-token-0123456789";

struct Core {
    handle: u64,
    bind: String,
    p2p_port: u16,
}

fn free_port() -> u16 {
    // The port is released before its server binds it, so the system may hand the same one to
    // another test of this binary in the meantime: never give out a port twice.
    static GIVEN: std::sync::Mutex<std::collections::BTreeSet<u16>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    loop {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().expect("local addr").port();
        let mut given = GIVEN.lock().unwrap_or_else(|e| e.into_inner());
        if given.insert(port) {
            return port;
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        let _ = runtime::stop(self.handle);
    }
}

impl Core {
    fn start(
        relay: &TestRelay,
        user: &str,
        dir: &Path,
        pem: &str,
        chat_identity: Option<&Value>,
        bootstrap: Option<&str>,
    ) -> Self {
        let bind = format!("127.0.0.1:{}", free_port());
        let p2p_port = free_port();
        let chat_key = |name: &str| Some(chat_identity?[name].as_str().unwrap().to_string());
        let handle = runtime::start(CoreStartConfig {
            username: user.into(),
            domain: "127.0.0.1".into(),
            public_base_url: relay.base_url(),
            relay_ws: relay.ws_url(""),
            relay_token: Some(TOKEN.into()),
            bind: bind.clone(),
            data_dir: Some(dir.display().to_string()),
            identity_private_key_pem: Some(pem.into()),
            chat_identity_public_b64: chat_key("chat_identity_public_b64"),
            chat_identity_secret_b64: chat_key("chat_identity_secret_b64"),
            internal_token: Some("test-internal-token".into()),
            p2p: Some(fedi3_core::p2p::P2pConfig {
                enable: true,
                mdns_enable: Some(false),
                public_discovery_enable: Some(false),
                gossip_enable: Some(false),
                sync_enable: Some(false),
                device_sync_enable: Some(true),
                device_sync_poll_secs: Some(2),
                listen: Some(format!("/ip4/127.0.0.1/tcp/{p2p_port}")),
                bootstrap: bootstrap.map(|address| vec![address.to_string()]),
                ..Default::default()
            }),
            ..Default::default()
        })
        .unwrap();
        Self {
            handle,
            bind,
            p2p_port,
        }
    }

    async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Value {
        let mut request = reqwest::Client::new()
            .request(method, format!("http://{}{path}", self.bind))
            .header("X-Fedi3-Internal", "test-internal-token");
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        let text = response.text().await.unwrap();
        assert!(status.is_success(), "{path}: {status} {text}");
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    async fn send(&self, to: &str, text: &str) -> String {
        let sent = self
            .call(
                reqwest::Method::POST,
                "/_fedi3/chat/send",
                Some(json!({"recipients": [to], "text": text})),
            )
            .await;
        sent["message_id"].as_str().unwrap().to_string()
    }
}

fn database(dir: &Path) -> rusqlite::Connection {
    let connection = rusqlite::Connection::open(dir.join("fedi3.db")).unwrap();
    connection.busy_timeout(Duration::from_secs(5)).unwrap();
    connection
}

fn query<T: rusqlite::types::FromSql>(dir: &Path, sql: &str, arg: &str) -> Option<T> {
    database(dir).query_row(sql, [arg], |row| row.get(0)).ok()
}

fn body(dir: &Path, message: &str) -> Option<String> {
    query(
        dir,
        "SELECT body_json FROM chat_messages WHERE message_id=?1",
        message,
    )
}

async fn until(what: &str, seconds: u64, check: impl Fn() -> bool) {
    let started = Instant::now();
    while !check() {
        assert!(
            started.elapsed() < Duration::from_secs(seconds),
            "timeout: {what}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("{what}: {:?}", started.elapsed());
}

/// The envelope the relay holds for one message.
/// The copy for `user`: the sender's other devices get one too, with the sender's keys.
fn spooled(relay: &TestRelay, user: &str, message: &str) -> Value {
    let connection = relay.db();
    let mut statement = connection
        .prepare("SELECT envelope FROM chat_spool WHERE username=?1")
        .unwrap();
    let envelope = statement
        .query_map([user], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|row| serde_json::from_str::<Value>(&row.unwrap()).unwrap())
        .find(|envelope| envelope["message_id"] == message)
        .expect("message is not in the relay spool");
    envelope
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn linked_devices_share_post_quantum_chat_history_and_state() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_test_writer()
        .try_init();
    std::env::set_var("FEDI3_ALLOW_PRIVATE_ACTOR_FETCH", "true");
    let relay = TestRelay::start_with_env(&[
        ("FEDI3_RELAY_DIRECTORY_URLS", ""),
        ("FEDI3_RELAY_PQ_GRACE_SECS", "0"),
    ])
    .await;
    let dirs = ["desktop", "phone", "tablet", "bob"]
        .map(|name| fedi3_core::test_support::TempDir::new(&format!("pq-{name}")));
    let [desktop_dir, phone_dir, tablet_dir, bob_dir] = &dirs;
    let pem = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    let bob_pem = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    let alice = format!("{}/users/alice", relay.base_url());

    let desktop = Core::start(&relay, "alice", desktop_dir.path(), &pem, None, None);
    let identity = desktop
        .call(reqwest::Method::GET, "/_fedi3/identity/export", None)
        .await;
    // The devices find each other through one known node, as they do through the P2P
    // node that is installed with a relay.
    let mut peer = None;
    for _ in 0..100 {
        let peers = relay.get("/_fedi3/relay/peers").await;
        let peers: Value = peers.json().await.unwrap();
        peer = peers["items"][0]["peer_id"].as_str().map(str::to_string);
        if peer.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let bootstrap = format!(
        "/ip4/127.0.0.1/tcp/{}/p2p/{}",
        desktop.p2p_port,
        peer.expect("the relay does not list the first device")
    );
    let _phone = Core::start(
        &relay,
        "alice",
        phone_dir.path(),
        &pem,
        Some(&identity),
        Some(&bootstrap),
    );
    let bob = Core::start(&relay, "bob", bob_dir.path(), &bob_pem, None, None);

    // A message reaches both devices at once, and the relay only sees the hybrid form.
    let text = "messaggio riservato ".repeat(20);
    let message = bob.send(&alice, &text).await;
    until("message on both devices", 15, || {
        body(desktop_dir.path(), &message).is_some() && body(phone_dir.path(), &message).is_some()
    })
    .await;
    for dir in [desktop_dir, phone_dir] {
        assert!(body(dir.path(), &message).unwrap().contains(text.trim()));
    }
    let envelope = spooled(&relay, "alice", &message);
    assert_eq!(envelope["v"], 2);
    assert_eq!(envelope["kem_alg"], "x-wing-768");
    assert!(!envelope.to_string().contains("riservato"));

    // The account state on the relay no longer depends on the RSA key either.
    until("account state re-encrypted", 30, || {
        let db = relay.db();
        let count = |filter: &str| {
            db.query_row(
                &format!(
                    "SELECT COUNT(*) FROM account_state WHERE username='alice' AND envelope {filter} '{{\"v\":2,%'"
                ),
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap()
        };
        count("LIKE") > 0 && count("NOT LIKE") == 0
    })
    .await;

    // Something the relay never carried, as with messages it has already forgotten.
    let connection = database(desktop_dir.path());
    connection
        .execute_batch(
            "INSERT INTO chat_threads VALUES('old-thread','dm',NULL,1,1);
             INSERT INTO chat_members(thread_id,actor_id,role,added_at_ms) VALUES('old-thread','https://old.example/u','member',1);
             INSERT INTO chat_messages(message_id,thread_id,sender_actor,sender_device,created_at_ms,body_json)
             VALUES('old-message','old-thread','https://old.example/u','d',1,'{\"op\":\"message\",\"text\":\"anni fa\"}');",
        )
        .unwrap();
    // Watched on the desktop, and no longer in the spool.
    connection
        .execute(
            "INSERT INTO stories_seen VALUES('https://old.example/s/1',?1,1)",
            [envelope["created_at_ms"].as_i64().unwrap()],
        )
        .unwrap();
    let tablet = Core::start(
        &relay,
        "alice",
        tablet_dir.path(),
        &pem,
        Some(&identity),
        Some(&bootstrap),
    );
    until("history on the new device", 60, || {
        body(tablet_dir.path(), "old-message").is_some()
            && body(tablet_dir.path(), &message).is_some()
    })
    .await;
    // The new device says when the copy is complete.
    let started = Instant::now();
    loop {
        let sync = tablet
            .call(reqwest::Method::GET, "/_fedi3/sync/initial", None)
            .await;
        if sync["done"] == true {
            assert_eq!(sync["percent"], 100);
            assert!(sync["account"]["items"].as_u64().unwrap() > 0, "{sync}");
            assert!(sync["chat"]["items"].as_u64().unwrap() > 0, "{sync}");
            assert!(sync["history"]["items"].as_u64().unwrap() > 0, "{sync}");
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "{sync}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let seen = tablet
        .call(reqwest::Method::GET, "/_fedi3/stories/seen", None)
        .await;
    assert_eq!(seen["items"], json!(["https://old.example/s/1"]));

    // The same message is news before the device is linked again, and history after.
    for kind in ["message", "sync"] {
        let mut events = reqwest::Client::new()
            .get(format!("http://{}/_fedi3/stream?kind=chat", tablet.bind))
            .header("X-Fedi3-Internal", "test-internal-token")
            .send()
            .await
            .unwrap();
        let received = {
            let anew = if kind == "sync" { "9999999999999" } else { "0" };
            database(tablet_dir.path())
                .execute(
                    "UPDATE local_meta SET value=?1 WHERE key='notification_alert_epoch'",
                    [anew],
                )
                .unwrap();
            let posted = reqwest::Client::new()
                .post(format!("http://{}/_fedi3/chat/inbox", tablet.bind))
                .json(&envelope)
                .send()
                .await
                .unwrap();
            assert!(posted.status().is_success());
            let expected = format!("\"activity_type\":\"{kind}\"");
            let mut buffer = String::new();
            tokio::time::timeout(Duration::from_secs(10), async {
                while !buffer.contains(&expected) {
                    let chunk = events.chunk().await.unwrap().expect("stream closed");
                    buffer.push_str(&String::from_utf8_lossy(&chunk));
                }
            })
            .await
        };
        assert!(received.is_ok(), "no {kind} event");
    }
    connection
        .execute(
            "UPDATE chat_messages SET deleted=1 WHERE message_id='old-message'",
            [],
        )
        .unwrap();
    until("deletion on every device", 60, || {
        [phone_dir, tablet_dir].iter().all(|dir| {
            query::<i64>(
                dir.path(),
                "SELECT deleted FROM chat_messages WHERE message_id=?1",
                "old-message",
            ) == Some(1)
        })
    })
    .await;

    // Blocking somebody on one device holds on all of them.
    let bob_actor = format!("{}/users/bob", relay.base_url());
    let block = |blocked: bool| {
        desktop.call(
            reqwest::Method::POST,
            "/_fedi3/blocks",
            Some(json!({"actor": bob_actor, "blocked": blocked})),
        )
    };
    let phone_blocks = || {
        query::<String>(
            phone_dir.path(),
            "SELECT actor_id FROM blocked_actors WHERE actor_id=?1",
            &bob_actor,
        )
        .is_some()
    };
    block(true).await;
    until("block on the other device", 30, phone_blocks).await;
    for (path, change) in [
        (
            "/_fedi3/mutes",
            json!({"actor": "https://loud.example/users/x", "muted": true}),
        ),
        (
            "/_fedi3/blocks",
            json!({"domain": "spam.example", "blocked": true}),
        ),
        // A family added after the hybrid format: the relay keeps it without knowing it.
        (
            "/_fedi3/feeds/tags",
            json!({"tag": "Fedi3", "followed": true}),
        ),
        // The feeds of the news reader, as another reader exports them.
        (
            "/_fedi3/news/import",
            json!({"opml": "<opml><body><outline text=\"Tech\"><outline text=\"Blog\" xmlUrl=\"https://blog.example/feed.xml\"/></outline></body></opml>"}),
        ),
    ] {
        desktop
            .call(reqwest::Method::POST, path, Some(change))
            .await;
    }
    until("mute and blocked server on the other device", 30, || {
        let found = |sql, value| query::<i64>(phone_dir.path(), sql, value) == Some(1);
        found(
            "SELECT COUNT(*) FROM muted_actors WHERE actor_id=?1",
            "https://loud.example/users/x",
        ) && found(
            "SELECT COUNT(*) FROM blocked_domains WHERE domain=?1",
            "spam.example",
        ) && found("SELECT COUNT(*) FROM followed_tags WHERE tag=?1", "fedi3")
            && found(
                "SELECT COUNT(*) FROM news_feeds WHERE folder='Tech' AND feed_url=?1",
                "https://blog.example/feed.xml",
            )
    })
    .await;
    let unwanted = bob.send(&alice, "indesiderato").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    for dir in [desktop_dir, phone_dir, tablet_dir] {
        assert!(body(dir.path(), &unwanted).is_none());
    }
    block(false).await;
    until("unblock on the other device", 30, || !phone_blocks()).await;

    // A client of an older version shows up, or a relay claims that one did: nothing
    // goes back to the format without X25519.
    let older: Value = relay
        .client
        .get(format!("{}/_fedi3/chat/spool?user=alice", relay.base_url()))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(older["pq"]["ready"], false);
    tokio::time::sleep(Duration::from_secs(3)).await;
    // Contacts keep a profile, and the key in it, for up to one hour.
    database(bob_dir.path())
        .execute("DELETE FROM chat_actor_cache", [])
        .unwrap();
    let message = bob.send(&alice, "ciao").await;
    until("message delivered", 15, || {
        body(phone_dir.path(), &message).is_some()
    })
    .await;
    assert_eq!(spooled(&relay, "alice", &message)["kem_alg"], "x-wing-768");
}

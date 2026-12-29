mod common;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use common::{spawn_expect_failure, spawn_mock_actor, temp_dir, Signer, TestRelay};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

fn user_token() -> String {
    "user-token-0123456789abcdef".to_string()
}

fn relay_host(relay: &TestRelay) -> String {
    format!("127.0.0.1:{}", relay.port)
}

fn local_actor_url(relay: &TestRelay, user: &str) -> String {
    format!("http://{}/users/{user}", relay_host(relay))
}

fn activity_to(_relay: &TestRelay, id: &str, actor: &str, recipients: &[String]) -> Value {
    json!({
        "id": id,
        "type": "Create",
        "actor": actor,
        "to": recipients,
        "object": { "id": format!("{id}/note"), "type": "Note", "content": "hello" }
    })
}

async fn signed_post(
    relay: &TestRelay,
    signer: &Signer,
    path: &str,
    body: &Value,
    include_digest: bool,
) -> reqwest::Response {
    let bytes = serde_json::to_vec(body).unwrap();
    let headers = signer.headers("POST", path, &relay_host(relay), &bytes, include_digest);
    let mut req = relay
        .client
        .post(format!("{}{path}", relay.base_url()))
        .header("Content-Type", "application/activity+json")
        .body(bytes);
    for (k, v) in headers {
        req = req.header(k, v);
    }
    req.send().await.unwrap()
}

fn corrupt_signature(headers: &mut [(String, String)]) {
    for (k, v) in headers.iter_mut() {
        if k.eq_ignore_ascii_case("Signature") {
            if let Some(idx) = v.find("signature=\"") {
                let pos = idx + "signature=\"".len();
                let replacement = if v.as_bytes()[pos] == b'A' { "B" } else { "A" };
                v.replace_range(pos..pos + 1, replacement);
            }
        }
    }
}

fn audit_count(relay: &TestRelay) -> i64 {
    relay
        .db()
        .query_row("SELECT COUNT(*) FROM admin_audit", [], |r| r.get(0))
        .unwrap()
}

fn spool_count(relay: &TestRelay, user: &str) -> i64 {
    relay
        .db()
        .query_row(
            "SELECT COUNT(*) FROM inbox_spool WHERE username=?1",
            [user],
            |r| r.get(0),
        )
        .unwrap()
}

fn insert_users(relay: &TestRelay, users: &[String]) {
    let conn = relay.db();
    for user in users {
        conn.execute(
            "INSERT OR IGNORE INTO users(username, token_sha256, created_at_ms) VALUES (?1, ?2, ?3)",
            rusqlite::params![user, "x".repeat(64), 0i64],
        )
        .unwrap();
    }
}

#[tokio::test]
async fn relay_starts_without_redis_or_meili_and_health_has_no_audit() {
    let relay = TestRelay::start().await;
    let health = relay.get("/healthz").await;
    assert_eq!(health.status(), 200);
    let ready = relay.get("/readyz").await;
    assert_eq!(ready.status(), 200);
    assert_eq!(audit_count(&relay), 0);
}

#[tokio::test]
async fn readyz_reports_media_failure() {
    let dir = temp_dir("media-file");
    let file = dir.join("media-is-a-file");
    std::fs::write(&file, b"x").unwrap();
    let relay =
        TestRelay::start_with_env(&[("FEDI3_RELAY_MEDIA_DIR", file.to_str().unwrap())]).await;
    let ready = relay.get("/readyz").await;
    assert_eq!(ready.status(), 503);
    assert_eq!(audit_count(&relay), 0);
}

#[tokio::test]
async fn self_move_is_cleared_instead_of_causing_a_redirect_loop() {
    let relay = TestRelay::start().await;
    insert_users(&relay, &["alice".to_string()]);
    let self_actor = local_actor_url(&relay, "alice");
    let resp = relay
        .client
        .post(format!("{}/_fedi3/relay/move", relay.base_url()))
        .header("Authorization", relay.admin_bearer())
        .json(&json!({"username": "alice", "moved_to_actor": self_actor}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let count: i64 = relay
        .db()
        .query_row(
            "SELECT COUNT(*) FROM user_moves WHERE username='alice'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 0, "self move must be stored as no move");
}

#[tokio::test]
async fn admin_token_authentication() {
    let relay = TestRelay::start().await;
    let ok = relay
        .get_with("/admin/users", &[("Authorization", &relay.admin_bearer())])
        .await;
    assert_eq!(ok.status(), 200);
    let wrong = relay
        .get_with("/admin/users", &[("Authorization", "Bearer wrong-token")])
        .await;
    assert_eq!(wrong.status(), 401);
    let token = relay.admin_token.clone();
    let almost = format!("{}x", &token[..token.len() - 1]);
    let almost = format!("Bearer {almost}");
    let resp = relay
        .get_with("/admin/users", &[("Authorization", &almost)])
        .await;
    assert_eq!(resp.status(), 401);
    let missing = relay.get("/admin/users").await;
    assert_eq!(missing.status(), 401);
}

#[tokio::test]
async fn invalid_numeric_config_fails_startup() {
    let (code, stderr) = spawn_expect_failure(&[("FEDI3_RELAY_MAX_BODY_BYTES", "64M")]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("MAX_BODY_BYTES"), "stderr: {stderr}");
}

#[tokio::test]
async fn invalid_db_driver_fails_startup() {
    let (code, stderr) = spawn_expect_failure(&[("FEDI3_RELAY_DB_DRIVER", "pg16")]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("DB_DRIVER"), "stderr: {stderr}");
}

#[tokio::test]
async fn invalid_search_backend_fails_startup() {
    let (code, stderr) = spawn_expect_failure(&[("FEDI3_RELAY_SEARCH_BACKEND", "meilisearch")]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("SEARCH_BACKEND"), "stderr: {stderr}");
}

#[tokio::test]
async fn short_admin_token_fails_startup() {
    let (code, stderr) = spawn_expect_failure(&[("FEDI3_RELAY_ADMIN_TOKEN", "short")]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("ADMIN_TOKEN"), "stderr: {stderr}");
}

#[tokio::test]
async fn inbox_rejects_missing_signature() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let body = activity_to(
        &relay,
        "https://remote.example/activities/1",
        "https://remote.example/users/bob",
        &[local_actor_url(&relay, "alice")],
    );
    let resp = relay.post_json("/inbox", &body).await;
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn inbox_rejects_corrupted_signature() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let mock = spawn_mock_actor(String::new()).await;
    let signer = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(signer.actor_json("bob"));
    let body = activity_to(
        &relay,
        "https://remote.example/activities/2",
        &signer.actor_url,
        &[local_actor_url(&relay, "alice")],
    );
    let bytes = serde_json::to_vec(&body).unwrap();
    let mut headers = signer.headers("POST", "/inbox", &relay_host(&relay), &bytes, true);
    corrupt_signature(&mut headers);
    let mut req = relay
        .client
        .post(format!("{}/inbox", relay.base_url()))
        .header("Content-Type", "application/activity+json")
        .body(bytes);
    for (k, v) in headers {
        req = req.header(k, v);
    }
    assert_eq!(req.send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn inbox_requires_digest_header() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let mock = spawn_mock_actor(String::new()).await;
    let signer = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(signer.actor_json("bob"));
    let body = activity_to(
        &relay,
        "https://remote.example/activities/3",
        &signer.actor_url,
        &[local_actor_url(&relay, "alice")],
    );
    let resp = signed_post(&relay, &signer, "/inbox", &body, false).await;
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn inbox_accepts_valid_signature_and_spools_offline_user() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let mock = spawn_mock_actor(String::new()).await;
    let signer = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(signer.actor_json("bob"));
    let body = activity_to(
        &relay,
        "https://remote.example/activities/10",
        &signer.actor_url,
        &[local_actor_url(&relay, "alice")],
    );
    let resp = signed_post(&relay, &signer, "/inbox", &body, true).await;
    let status = resp.status();
    let text = resp.text().await.unwrap();
    assert_eq!(status, 202, "relay said: {text}");
    assert_eq!(spool_count(&relay, "alice"), 1);

    // Replaying the same activity id must not enqueue it twice (RI-06).
    let resp = signed_post(&relay, &signer, "/inbox", &body, true).await;
    assert_eq!(resp.status(), 202);
    assert_eq!(spool_count(&relay, "alice"), 1);
}

#[tokio::test]
async fn inbox_rejects_non_local_recipients() {
    let relay = TestRelay::start().await;
    let mock = spawn_mock_actor(String::new()).await;
    let signer = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(signer.actor_json("bob"));
    let body = activity_to(
        &relay,
        "https://remote.example/activities/11",
        &signer.actor_url,
        &["https://remote.example/users/carol".to_string()],
    );
    let resp = signed_post(&relay, &signer, "/inbox", &body, true).await;
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn inbox_rejects_valid_signature_claiming_another_actor() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let mock = spawn_mock_actor(String::new()).await;
    let signer = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(signer.actor_json("bob"));
    for claimed in [
        json!("https://innocent.example/users/someone"),
        json!({"id": "https://innocent.example/users/someone"}),
    ] {
        let mut activity = activity_to(
            &relay,
            "https://remote.example/activities/forged",
            &signer.actor_url,
            &[local_actor_url(&relay, "alice")],
        );
        activity["actor"] = claimed;
        assert_eq!(
            signed_post(&relay, &signer, "/inbox", &activity, true)
                .await
                .status(),
            401
        );
        assert_eq!(spool_count(&relay, "alice"), 0);
    }
}

#[tokio::test]
async fn inbox_rejects_fanout_over_limit() {
    let relay = TestRelay::start().await;
    let users: Vec<String> = (0..30).map(|i| format!("user{i}")).collect();
    insert_users(&relay, &users);
    let recipients: Vec<String> = users.iter().map(|u| local_actor_url(&relay, u)).collect();
    let mock = spawn_mock_actor(String::new()).await;
    let signer = Signer::new(&mock.base_url, "bob");
    mock.set_actor_json(signer.actor_json("bob"));
    let body = activity_to(
        &relay,
        "https://remote.example/activities/12",
        &signer.actor_url,
        &recipients,
    );
    let resp = signed_post(&relay, &signer, "/inbox", &body, true).await;
    assert_eq!(resp.status(), 413);
}

#[tokio::test]
async fn media_upload_requires_token_and_rejects_html() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let no_token = relay
        .post_bytes_with(
            "/users/alice/media",
            b"data",
            &[("Content-Type", "image/png")],
        )
        .await;
    assert_eq!(no_token.status(), 401);

    let bearer = format!("Bearer {}", user_token());
    let html = relay
        .post_bytes_with(
            "/users/alice/media",
            b"<p>hi</p>",
            &[
                ("Content-Type", "text/html"),
                ("X-Filename", "a.html"),
                ("Authorization", &bearer),
            ],
        )
        .await;
    assert_eq!(html.status(), 415);
}

#[tokio::test]
async fn media_video_poster_is_served_as_preview() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let bearer = format!("Bearer {}", user_token());
    let mut mp4 = Vec::new();
    mp4.extend_from_slice(&24u32.to_be_bytes());
    mp4.extend_from_slice(b"ftypmp42");
    mp4.extend_from_slice(&0u32.to_be_bytes());
    mp4.extend_from_slice(b"mp42isom");
    let upload = relay
        .post_bytes_with(
            "/users/alice/media",
            &mp4,
            &[
                ("Content-Type", "video/mp4"),
                ("X-Filename", "clip.mp4"),
                ("Authorization", &bearer),
            ],
        )
        .await;
    assert_eq!(upload.status(), 201);
    let value: Value = upload.json().await.unwrap();
    let id = value["id"].as_str().unwrap().to_string();
    assert!(id.ends_with(".mp4"));

    let missing = relay.get(&format!("/users/alice/media/{id}?thumb=1")).await;
    assert_eq!(missing.status(), 404);

    let jpeg = B64.decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAAIAAgDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwDIooor68+VP//Z").unwrap();
    let poster = relay
        .post_bytes_with(
            &format!("/users/alice/media/{id}/poster"),
            &jpeg,
            &[("Content-Type", "image/jpeg"), ("Authorization", &bearer)],
        )
        .await;
    assert_eq!(poster.status(), 201);

    let invalid = relay
        .post_bytes_with(
            &format!("/users/alice/media/{id}/poster"),
            b"not an image",
            &[("Content-Type", "image/jpeg"), ("Authorization", &bearer)],
        )
        .await;
    assert_eq!(invalid.status(), 415);

    let thumb = relay.get(&format!("/users/alice/media/{id}?thumb=1")).await;
    assert_eq!(thumb.status(), 200);
    assert_eq!(thumb.headers()["content-type"], "image/jpeg");
    assert_eq!(thumb.bytes().await.unwrap(), jpeg);
}

#[tokio::test]
async fn media_image_upload_serves_a_derived_preview() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let bearer = format!("Bearer {}", user_token());
    let png = B64
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
        .unwrap();
    let upload = relay
        .post_bytes_with(
            "/users/alice/media",
            &png,
            &[
                ("Content-Type", "image/png"),
                ("X-Filename", "pixel.png"),
                ("Authorization", &bearer),
            ],
        )
        .await;
    assert_eq!(upload.status(), 201);
    let value: Value = upload.json().await.unwrap();
    let id = value["id"].as_str().unwrap().to_string();
    assert!(value["width"].as_u64().unwrap() >= 1);
    assert!(value["height"].as_u64().unwrap() >= 1);
    assert!(!value["blurhash"].as_str().unwrap_or_default().is_empty());

    let thumb = relay.get(&format!("/users/alice/media/{id}?thumb=1")).await;
    assert_eq!(thumb.status(), 200);
    assert_eq!(thumb.headers()["content-type"], "image/webp");
    assert!(!thumb.bytes().await.unwrap().is_empty());
}

#[tokio::test]
async fn media_upload_get_delete_roundtrip() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let bearer = format!("Bearer {}", user_token());
    let upload = relay
        .post_bytes_with(
            "/users/alice/media",
            b"\x89PNG\r\n\x1a\nfake",
            &[
                ("Content-Type", "image/png"),
                ("X-Filename", "pic.png"),
                ("Authorization", &bearer),
            ],
        )
        .await;
    assert_eq!(upload.status(), 201);
    let value: Value = upload.json().await.unwrap();
    let id = value["id"].as_str().unwrap().to_string();
    assert_eq!(
        relay
            .db()
            .query_row("SELECT COUNT(*) FROM media_items", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );

    let get = relay.get(&format!("/users/alice/media/{id}")).await;
    assert_eq!(get.status(), 200);
    let etag = get.headers()["etag"].to_str().unwrap().to_string();
    assert_eq!(get.headers()["accept-ranges"], "bytes");
    assert!(get.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .contains("sandbox"));
    assert_eq!(
        get.bytes().await.unwrap().as_ref(),
        b"\x89PNG\r\n\x1a\nfake"
    );
    let url = format!("/users/alice/media/{id}");
    let part = relay.get_with(&url, &[("Range", "bytes=1-3")]).await;
    assert_eq!(part.status(), 206);
    assert_eq!(part.headers()["content-range"], "bytes 1-3/12");
    assert_eq!(part.bytes().await.unwrap().as_ref(), b"PNG");
    let suffix = relay.get_with(&url, &[("Range", "bytes=-4")]).await;
    assert_eq!(suffix.status(), 206);
    assert_eq!(suffix.bytes().await.unwrap().as_ref(), b"fake");
    assert_eq!(
        relay
            .get_with(&url, &[("Range", "bytes=100-")])
            .await
            .status(),
        416
    );
    assert_eq!(
        relay
            .get_with(&url, &[("If-None-Match", &etag)])
            .await
            .status(),
        304
    );
    assert_eq!(
        relay
            .get_with(&url, &[("Range", "bytes=1-3"), ("If-Range", "\"old\"")])
            .await
            .status(),
        200
    );

    let del = relay
        .delete_with(
            &format!("/users/alice/media/{id}"),
            &[("Authorization", &bearer)],
        )
        .await;
    assert_eq!(del.status(), 200);
    assert_eq!(
        relay
            .get(&format!("/users/alice/media/{id}"))
            .await
            .status(),
        404
    );
}

#[tokio::test]
async fn media_get_rejects_bad_id() {
    let relay = TestRelay::start().await;
    let resp = relay.get("/users/alice/media/..%2Fetc").await;
    assert_eq!(resp.status(), 400);
}

#[tokio::test]
async fn webfinger_returns_local_actor_and_validates_host() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let resp = relay
        .get("/.well-known/webfinger?resource=acct:alice@127.0.0.1")
        .await;
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(
        body["subject"],
        format!("acct:alice@{}", relay_host(&relay))
    );
    assert!(body["links"][0]["href"]
        .as_str()
        .unwrap()
        .ends_with("/users/alice"));
}

#[tokio::test]
async fn webfinger_rejects_invalid_host_with_base_domain() {
    let relay = TestRelay::start_with_env(&[
        ("FEDI3_RELAY_BASE_DOMAIN", "relay.example"),
        ("FEDI3_RELAY_PUBLIC_URL", "http://relay.example"),
    ])
    .await;
    relay.register("alice", &user_token()).await;

    let bad = relay
        .get_with(
            "/.well-known/webfinger?resource=acct:alice@evil.example",
            &[("Host", "evil.example")],
        )
        .await;
    assert_eq!(bad.status(), 421);

    let ok = relay
        .get_with(
            "/.well-known/webfinger?resource=acct:alice@alice.relay.example",
            &[("Host", "alice.relay.example")],
        )
        .await;
    assert_eq!(ok.status(), 200);
    let body: Value = ok.json().await.unwrap();
    assert_eq!(body["subject"], "acct:alice@alice.relay.example");
    assert_eq!(
        body["links"][0]["href"],
        "http://alice.relay.example/users/alice"
    );
}

#[tokio::test]
async fn webfinger_redirects_to_canonical_origin_with_port() {
    let relay = TestRelay::start().await;
    let resp = relay
        .get_with(
            "/.well-known/webfinger?resource=acct:alice@127.0.0.1",
            &[("Host", "127.0.0.1")],
        )
        .await;
    assert_eq!(resp.status(), 308);
    let location = resp.headers().get("Location").unwrap().to_str().unwrap();
    assert_eq!(
        location,
        format!(
            "http://127.0.0.1:{}/.well-known/webfinger?resource=acct:alice@127.0.0.1",
            relay.port
        )
    );

    let same = relay
        .get_with(
            "/.well-known/webfinger?resource=acct:alice@127.0.0.1",
            &[("Host", &relay_host(&relay))],
        )
        .await;
    // alice exists? Not registered here: redirect is evaluated before lookup,
    // so with the canonical Host we get 404 instead of another redirect.
    assert_eq!(same.status(), 404);
}

#[tokio::test]
async fn tunnel_accepts_valid_token_and_bearer_header() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let url = relay.ws_url(&format!("/tunnel/alice?token={}", user_token()));
    let (ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    drop(ws);

    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut req = relay.ws_url("/tunnel/alice").into_client_request().unwrap();
    req.headers_mut().insert(
        "Authorization",
        tokio_tungstenite::tungstenite::http::HeaderValue::from_str(&format!(
            "Bearer {}",
            user_token()
        ))
        .unwrap(),
    );
    let (ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    drop(ws);
}

#[tokio::test]
async fn tunnel_rejects_invalid_username() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let url = relay.ws_url(&format!("/tunnel/Alice?token={}", user_token()));
    if let Ok((mut ws, _)) = tokio_tungstenite::connect_async(url).await {
        // The server drops the socket without upgrading.
        let next = ws.next().await;
        assert!(next.is_none() || next.unwrap().is_err());
    }
    // The invalid username must not have been created.
    let exists: i64 = relay
        .db()
        .query_row(
            "SELECT COUNT(*) FROM users WHERE username='Alice'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(exists, 0);
}

#[tokio::test]
async fn forward_to_offline_user_spools_and_returns_503() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let resp = relay
        .post_json("/users/alice/outbox", &json!({ "type": "Create" }))
        .await;
    assert_eq!(resp.status(), 503);
    assert_eq!(spool_count(&relay, "alice"), 1);
}

#[tokio::test]
async fn slow_tunnel_times_out_and_spools() {
    let relay = TestRelay::start_with_env(&[
        ("FEDI3_RELAY_TUNNEL_TIMEOUT_SECS", "1"),
        ("FEDI3_RELAY_MAX_INFLIGHT_PER_USER", "32"),
    ])
    .await;
    relay.register("alice", &user_token()).await;
    let url = relay.ws_url(&format!("/tunnel/alice?token={}", user_token()));
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    // A 101 response precedes the async tunnel registration. Wait for the first
    // request from the relay before testing a timeout, rather than racing it.
    let (registered, ready) = tokio::sync::oneshot::channel();
    let hold = tokio::spawn(async move {
        if let Some(Ok(_)) = ws.next().await {
            let _ = registered.send(());
        }
        while let Some(Ok(_)) = ws.next().await {}
    });
    tokio::time::timeout(Duration::from_secs(3), ready)
        .await
        .unwrap()
        .unwrap();
    let resp = relay
        .post_json("/users/alice/outbox", &json!({ "type": "Create" }))
        .await;
    assert_eq!(resp.status(), 504);
    assert_eq!(spool_count(&relay, "alice"), 1);
    hold.abort();
}

/// Tunnel of alice that reads every request and never answers.
async fn silent_tunnel(relay: &TestRelay) -> tokio::task::JoinHandle<()> {
    let url = relay.ws_url(&format!("/tunnel/alice?token={}", user_token()));
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    // The relay asks for the hello as soon as the tunnel is registered.
    tokio::time::timeout(Duration::from_secs(3), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    tokio::spawn(async move { while let Some(Ok(_)) = ws.next().await {} })
}

#[tokio::test]
async fn oversized_request_does_not_close_the_tunnel() {
    let relay = TestRelay::start_with_env(&[("FEDI3_RELAY_TUNNEL_TIMEOUT_SECS", "1")]).await;
    relay.register("alice", &user_token()).await;
    let tunnel = silent_tunnel(&relay).await;
    let resp = relay
        .post_bytes_with("/users/alice/inbox", &vec![b'x'; 13 * 1024 * 1024], &[])
        .await;
    assert_eq!(resp.status(), 413);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!tunnel.is_finished(), "anybody could disconnect the device");
    // A stored copy would close every later tunnel as well.
    assert_eq!(spool_count(&relay, "alice"), 0);
    tunnel.abort();
}

#[tokio::test]
async fn sender_that_hangs_up_does_not_lose_the_activity() {
    let relay = TestRelay::start_with_env(&[("FEDI3_RELAY_TUNNEL_TIMEOUT_SECS", "2")]).await;
    relay.register("alice", &user_token()).await;
    let tunnel = silent_tunnel(&relay).await;
    let actor = spawn_mock_actor(String::new()).await;
    let signer = Signer::new(&actor.base_url, "bob");
    actor.set_actor_json(signer.actor_json("bob"));
    let activity = activity_to(
        &relay,
        "https://remote.example/activities/hang-up",
        &signer.actor_url,
        &[local_actor_url(&relay, "alice")],
    );
    let impatient = tokio::time::timeout(
        Duration::from_millis(1000),
        signed_post(&relay, &signer, "/inbox", &activity, true),
    )
    .await;
    assert!(impatient.is_err(), "the sender must hang up first");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(spool_count(&relay, "alice"), 1);
    tunnel.abort();
}

#[tokio::test]
async fn reconnect_does_not_lose_new_tunnel() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let url = relay.ws_url(&format!("/tunnel/alice?token={}", user_token()));
    let relay_base = relay.base_url();
    let (ws1, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let (mut ws2, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let responder = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws2.next().await {
            if let tokio_tungstenite::tungstenite::Message::Text(text) = msg {
                let v: Value = serde_json::from_str(&text).unwrap();
                let id = v["id"].as_str().unwrap_or_default().to_string();
                let actor = json!({
                    "@context": "https://www.w3.org/ns/activitystreams",
                    "id": format!("{relay_base}/users/alice"),
                    "type": "Person",
                    "preferredUsername": "alice"
                });
                let resp = json!({
                    "id": id,
                    "status": 200,
                    "headers": [["content-type", "application/activity+json"]],
                    "body_b64": B64.encode(actor.to_string())
                });
                ws2.send(tokio_tungstenite::tungstenite::Message::Text(
                    resp.to_string().into(),
                ))
                .await
                .unwrap();
            }
        }
    });

    // Disconnect the *old* socket after the new one is registered: its cleanup
    // must not remove the new tunnel entry (H-30 / RT-04).
    drop(ws1);
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Wait until the new tunnel is visible to forwards.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut status = 0;
    while Instant::now() < deadline {
        let resp = relay
            .get_with("/users/alice", &[("Accept", "application/activity+json")])
            .await;
        status = resp.status().as_u16();
        if status == 200 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(status, 200, "new tunnel was removed by old disconnect");
    responder.abort();
}

#[tokio::test]
async fn search_notes_uses_db_backend_and_escapes_like() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    {
        let conn = relay.db();
        conn.execute(
            "INSERT INTO relay_notes(note_id, actor_id, content_text, content_html, note_json, created_at_ms) VALUES (?1, 'https://far.example/users/bob', ?2, ?3, ?4, ?5)",
            rusqlite::params![
                "n1",
                "100% off",
                "<b>marker</b>",
                r##"{"id":"n1","type":"Note","to":"https://www.w3.org/ns/activitystreams#Public","attributedTo":"https://far.example/users/bob","content":"<b class=\"marker\">100% off</b>","tag":[{"type":"Hashtag","name":"#Sale"}]}"##,
                (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO relay_note_tags(note_id, tag) VALUES ('n1', 'Sale')",
            [],
        )
        .unwrap();
    }
    let bearer = format!("Bearer {}", user_token());
    let resp = relay
        .get_with(
            "/_fedi3/relay/search/notes?username=alice&q=100%25",
            &[("Authorization", &bearer)],
        )
        .await;
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 1);
    assert_eq!(body["items"][0]["id"], "n1");

    let resp = relay
        .get_with(
            "/_fedi3/relay/search/notes?username=alice&q=marker",
            &[("Authorization", &bearer)],
        )
        .await;
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 0);

    // Filters, and the hashtag as clients before 0.20.0 send it.
    for (query, found) in [
        ("q=off+100%25+from%3Abob", 1),
        ("q=%22100%25+off%22+-other", 1),
        ("q=off+from%3Aalice", 0),
        ("q=off+-100%25", 0),
        ("q=off+has%3Amedia", 0),
        ("q=%23sale", 1),
        ("q=&tag=Sale", 1),
        ("q=off&tag=other", 0),
        ("q=-off", 0),
    ] {
        let resp = relay
            .get_with(
                &format!("/_fedi3/relay/search/notes?username=alice&{query}"),
                &[("Authorization", &bearer)],
            )
            .await;
        assert_eq!(resp.status(), 200, "{query}");
        let body: Value = resp.json().await.unwrap();
        assert_eq!(body["items"].as_array().unwrap().len(), found, "{query}");
    }
}

#[tokio::test]
async fn webrtc_signal_requires_signature() {
    let relay = TestRelay::start().await;
    let body = json!({
        "to_peer_id": "peer-1",
        "session_id": "session-1",
        "kind": "offer",
        "payload": { "sdp": "x" }
    });
    let resp = relay.post_json("/_fedi3/webrtc/send", &body).await;
    assert_eq!(resp.status(), 401);
}

#[tokio::test]
async fn signed_move_notice_fanout_is_accepted_by_peer_relay() {
    let relay_a = TestRelay::start().await;
    let relay_b = TestRelay::start().await;
    let admin = relay_a.admin_bearer();

    // Exchange signed telemetry so each relay pins the other's Ed25519 key.
    let a_stats: Value = relay_a
        .get_with("/_fedi3/relay/stats", &[("Authorization", &admin)])
        .await
        .json()
        .await
        .unwrap();
    let admin_b = relay_b.admin_bearer();
    let b_stats: Value = relay_b
        .get_with("/_fedi3/relay/stats", &[("Authorization", &admin_b)])
        .await
        .json()
        .await
        .unwrap();
    let resp = relay_b.post_json("/_fedi3/relay/telemetry", &a_stats).await;
    assert_eq!(resp.status(), 200);
    let resp = relay_a.post_json("/_fedi3/relay/telemetry", &b_stats).await;
    assert_eq!(resp.status(), 200);
    // The post-quantum key is pinned too, so the notice below needs both signatures.
    let pinned: Option<String> = relay_b
        .db()
        .query_row(
            "SELECT pq_sign_pubkey_b64 FROM relay_registry WHERE sign_pubkey_b64=?1",
            [a_stats["sign_pubkey_b64"].as_str().unwrap()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(pinned.as_deref(), a_stats["pq_sign_pubkey_b64"].as_str());
    assert!(pinned.is_some());

    let notice = json!({
        "username": "alice",
        "moved_to_actor": "https://new.example/users/alice",
        "ts_ms": (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64,
        "nonce": "n-1"
    });
    let resp = relay_a
        .post_json_with(
            "/_fedi3/relay/move_notice",
            &notice,
            &[("Authorization", &relay_a.admin_bearer())],
        )
        .await;
    assert_eq!(resp.status(), 200);

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut moved = None;
    while Instant::now() < deadline {
        moved = relay_b
            .db()
            .query_row(
                "SELECT moved_to_actor FROM user_moves WHERE username='alice'",
                [],
                |r| r.get::<_, String>(0),
            )
            .ok();
        if moved.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(
        moved.as_deref(),
        Some("https://new.example/users/alice"),
        "signed fan-out was not accepted by the peer relay"
    );
}

#[tokio::test]
async fn another_relay_cannot_move_a_local_account() {
    let relay_a = TestRelay::start().await;
    let relay_b = TestRelay::start().await;
    let stats = |relay: &TestRelay| {
        let admin = relay.admin_bearer();
        let url = format!("{}/_fedi3/relay/stats", relay.base_url());
        async move {
            reqwest::Client::new()
                .get(url)
                .header("Authorization", admin)
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap()
        }
    };
    let (a_stats, b_stats) = (stats(&relay_a).await, stats(&relay_b).await);
    relay_b.post_json("/_fedi3/relay/telemetry", &a_stats).await;
    relay_a.post_json("/_fedi3/relay/telemetry", &b_stats).await;
    let account = json!({"username": "alice", "token": "alice-token-123456789"});
    assert!(relay_b
        .post_json("/register", &account)
        .await
        .status()
        .is_success());

    let notice = |user: &str, nonce: &str| {
        json!({
            "username": user,
            "moved_to_actor": format!("https://evil.example/users/{user}"),
            "ts_ms": (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64,
            "nonce": nonce
        })
    };
    let moved = |user: &str| -> Option<String> {
        relay_b
            .db()
            .query_row(
                "SELECT moved_to_actor FROM user_moves WHERE username=?1",
                [user],
                |r| r.get(0),
            )
            .ok()
    };
    // Relay A passes both on; the second shows when B has received them.
    for (user, nonce) in [("alice", "n-1"), ("carol", "n-2")] {
        let resp = relay_a
            .post_json_with(
                "/_fedi3/relay/move_notice",
                &notice(user, nonce),
                &[("Authorization", &relay_a.admin_bearer())],
            )
            .await;
        assert_eq!(resp.status(), 200);
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while moved("carol").is_none() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(moved("carol").is_some(), "the fan-out did not arrive");
    assert_eq!(moved("alice"), None);

    // The account itself still moves, and a new account starts without an old move.
    let bearer = "Bearer alice-token-123456789";
    let resp = relay_b
        .post_json_with(
            "/_fedi3/relay/move_notice",
            &notice("alice", "n-3"),
            &[("Authorization", bearer)],
        )
        .await;
    assert_eq!(resp.status(), 200);
    assert!(moved("alice").is_some());
    let account = json!({"username": "carol", "token": "carol-token-123456789"});
    relay_b.post_json("/register", &account).await;
    assert_eq!(moved("carol"), None);
}

#[tokio::test]
async fn loopback_relay_url_is_skipped_without_private_fetch_escape_hatch() {
    let mock = common::spawn_counting_server().await;
    let relay = TestRelay::start_with_env(&[
        ("FEDI3_RELAY_SEED_RELAYS", mock.base_url.as_str()),
        ("FEDI3_ALLOW_PRIVATE_REMOTE_FETCH", "false"),
    ])
    .await;

    // Both the telemetry and relay-sync workers tick immediately on startup.
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(
        mock.hits(),
        0,
        "relay fetched a loopback URL even though private remote fetch is disabled"
    );
    drop(relay);
}

#[tokio::test]
async fn loopback_relay_url_is_fetched_with_private_fetch_escape_hatch() {
    let mock = common::spawn_counting_server().await;
    let relay = TestRelay::start_with_env(&[
        ("FEDI3_RELAY_SEED_RELAYS", mock.base_url.as_str()),
        ("FEDI3_ALLOW_PRIVATE_REMOTE_FETCH", "true"),
    ])
    .await;

    let deadline = Instant::now() + Duration::from_secs(5);
    while mock.hits() == 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        mock.hits() > 0,
        "relay did not fetch the loopback URL despite the escape hatch"
    );
    drop(relay);
}

#[tokio::test]
async fn infra_identity_file_can_appear_after_relay_start() {
    let dir = common::temp_dir("late-infra");
    let path = dir.join("peer_id");
    let relay =
        TestRelay::start_with_env(&[("FEDI3_P2P_INFRA_PEER_ID_FILE", path.to_str().unwrap())])
            .await;
    let id = "12D3KooWPpcLibPJjBRmyk296HPrNjGdbGSkZqAEV8jEftUHPe9i";
    std::fs::write(&path, id).unwrap();
    let response: Value = relay
        .get("/_fedi3/relay/p2p_infra")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(response["peer_id"], id);
}

#[cfg(unix)]
#[tokio::test]
async fn sigterm_exits_cleanly_and_preserves_database() {
    let mut relay = TestRelay::start().await;
    let response = relay
        .post_json(
            "/register",
            &json!({"username":"shutdown-user", "token":"shutdown-user-token-12345"}),
        )
        .await;
    assert!(response.status().is_success());
    relay.stop_gracefully().await;
    let count: i64 = relay
        .db()
        .query_row(
            "SELECT COUNT(*) FROM users WHERE username='shutdown-user'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[cfg(unix)]
#[tokio::test]
async fn sigterm_drains_a_request_already_sent_through_a_tunnel() {
    let mut relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    let url = relay.ws_url(&format!("/tunnel/alice?token={}", user_token()));
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let url = format!("{}/users/alice/drain-probe", relay.base_url());
    let request = tokio::spawn(async move { reqwest::get(url).await.unwrap() });
    let original = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let message = ws.next().await.unwrap().unwrap();
            if let tokio_tungstenite::tungstenite::Message::Text(raw) = message {
                let req: fedi3_protocol::RelayHttpRequest = serde_json::from_str(&raw).unwrap();
                if req.path.ends_with("drain-probe") {
                    break req;
                }
                let response = fedi3_protocol::RelayHttpResponse {
                    id: req.id,
                    status: 404,
                    headers: vec![],
                    body_b64: String::new(),
                };
                ws.send(tokio_tungstenite::tungstenite::Message::Text(
                    serde_json::to_string(&response).unwrap().into(),
                ))
                .await
                .unwrap();
            }
        }
    })
    .await
    .unwrap();
    relay.signal_terminate();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let response = fedi3_protocol::RelayHttpResponse {
        id: original.id,
        status: 200,
        headers: vec![],
        body_b64: String::new(),
    };
    ws.send(tokio_tungstenite::tungstenite::Message::Text(
        serde_json::to_string(&response).unwrap().into(),
    ))
    .await
    .unwrap();
    assert_eq!(request.await.unwrap().status(), 200);
    drop(ws);
    relay.wait_for_clean_exit().await;
}

#[tokio::test]
async fn concurrent_media_uploads_obey_quota_and_account_deletion_removes_blobs() {
    let relay = TestRelay::start_with_env(&[("FEDI3_RELAY_MEDIA_MAX_BYTES_PER_USER", "32")]).await;
    relay.register("alice", &user_token()).await;
    let body = b"\x89PNG\r\n\x1a\n0123456789abcdef".to_vec();
    let requests = (0..8).map(|_| {
        relay
            .client
            .post(format!("{}/users/alice/media", relay.base_url()))
            .bearer_auth(user_token())
            .header("Content-Type", "image/png")
            .body(body.clone())
            .send()
    });
    let results = futures_util::future::join_all(requests).await;
    let statuses: Vec<_> = results
        .into_iter()
        .map(|r| r.unwrap().status().as_u16())
        .collect();
    assert_eq!(statuses.iter().filter(|s| **s == 201).count(), 1);
    assert_eq!(statuses.iter().filter(|s| **s == 413).count(), 7);
    let used: i64 = relay
        .db()
        .query_row(
            "SELECT COALESCE(SUM(size),0) FROM media_items WHERE username='alice'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(used, 24);
    let paths: Vec<String> = relay
        .db()
        .prepare("SELECT storage_key FROM media_items WHERE username='alice'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    for key in &paths {
        assert!(relay.dir.join("media").join(key).exists());
    }
    let response = relay
        .client
        .delete(format!("{}/admin/users/alice", relay.base_url()))
        .bearer_auth(&relay.admin_token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    for key in paths {
        assert!(!relay.dir.join("media").join(key).exists());
    }
}

#[tokio::test]
async fn invitation_page_exists_only_for_accounts_of_the_relay() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;

    let page = relay
        .get_with("/invite/alice", &[("Accept-Language", "it-IT,it;q=0.9")])
        .await;
    assert_eq!(page.status(), 200);
    let html = page.text().await.unwrap();
    assert!(html.contains("@alice ti ha invitato su Fedi3"));
    assert!(html.contains("fedi3://invite?relay="));

    assert_eq!(relay.get("/invite/nobody").await.status(), 404);
    assert_eq!(relay.get("/invite/a%22b").await.status(), 404);
}

#[tokio::test]
async fn landing_page_is_served_and_nodeinfo_identifies_the_project() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;

    let root = relay.get("/").await;
    assert_eq!(root.status(), 200);
    let content_type = root
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(content_type.starts_with("text/html"));
    let html = root.text().await.unwrap();
    assert!(html.contains("Fedi3"));
    assert!(html.contains("/assets/landing/style.css"));
    assert!(!html.contains("{{origin}}"));
    assert!(!html.contains("{{version}}"));

    let italian = relay.get("/it").await;
    assert_eq!(italian.status(), 200);
    let italian_html = italian.text().await.unwrap();
    assert!(italian_html.contains("lang=\"it\""));
    assert!(italian_html.contains("Social federato, l'account"));

    let css = relay.get("/assets/landing/style.css").await;
    assert_eq!(css.status(), 200);
    assert!(css
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/css"));
    assert_eq!(
        relay.get("/assets/landing/timeline.png").await.status(),
        200
    );
    assert_eq!(relay.get("/assets/landing/missing.png").await.status(), 404);

    let english_alias = relay.get("/en").await;
    assert_eq!(english_alias.status(), 308);
    assert_eq!(
        english_alias
            .headers()
            .get("location")
            .unwrap()
            .to_str()
            .unwrap(),
        "/"
    );

    let nodeinfo = relay.get("/nodeinfo/2.0").await;
    assert_eq!(nodeinfo.status(), 200);
    let body: Value = nodeinfo.json().await.unwrap();
    assert_eq!(body["software"]["name"], "fedi3");
    assert_eq!(body["software"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(body["usage"]["users"]["total"], 1);
    assert_eq!(
        body["metadata"]["repository"],
        "https://github.com/redhunt07/Fedi3"
    );
    assert_eq!(body["metadata"]["nodeType"], "relay");
}

#[tokio::test]
async fn user_subdomain_root_is_still_forwarded_to_the_core() {
    let relay = TestRelay::start_with_env(&[
        ("FEDI3_RELAY_BASE_DOMAIN", "relay.example"),
        ("FEDI3_RELAY_PUBLIC_URL", "http://relay.example"),
    ])
    .await;
    relay.register("alice", &user_token()).await;

    // The relay host itself serves the landing page.
    let landing = relay.get_with("/", &[("Host", "relay.example")]).await;
    assert_eq!(landing.status(), 200);

    // A user subdomain keeps forwarding its root: no tunnel is connected in
    // this test, so the forwarder answers with an error instead of the page.
    let forwarded = relay
        .get_with("/", &[("Host", "alice.relay.example")])
        .await;
    assert_ne!(forwarded.status(), 200);
}

#[tokio::test]
async fn live_endpoint_is_public_aggregate_only_and_not_cached() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;

    let resp = relay.get("/_fedi3/relay/live").await;
    assert_eq!(resp.status(), 200);
    assert_eq!(
        resp.headers()
            .get("cache-control")
            .unwrap()
            .to_str()
            .unwrap(),
        "no-store"
    );
    let body: Value = resp.json().await.unwrap();

    assert_eq!(body["users"]["total"], 1);
    assert_eq!(body["users"]["online"], 0);
    assert_eq!(body["relays"]["total"], 0);
    assert!(body["relays"]["items"].is_array());
    assert!(body["traffic"]["tunnel_request_bytes"].is_number());
    assert!(body["traffic"]["fetch_bytes"].is_number());
    assert!(body["mesh"]["sync_secs"].as_u64().unwrap() >= 5);
    assert!(body["uptime_secs"].is_number());
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));

    // No usernames or peer ids leak into the aggregate snapshot.
    assert!(body.get("users").unwrap().get("username").is_none());
    assert!(body["relays"]["items"].as_array().unwrap().is_empty());

    // The snapshot is cached for a few seconds so a busy landing page does not
    // hit the database once per visitor.
    let cached: Value = relay.get("/_fedi3/relay/live").await.json().await.unwrap();
    assert_eq!(cached["timestamp_ms"], body["timestamp_ms"]);
}

#[tokio::test]
async fn landing_page_references_the_live_view_assets() {
    let relay = TestRelay::start().await;
    let html = relay.get("/").await.text().await.unwrap();
    assert!(html.contains("id=\"live-mesh\""));
    assert!(html.contains("/assets/landing/live.js?v="));
    assert!(html.contains("data-live-endpoint=\"/_fedi3/relay/live\""));

    let js = relay.get("/assets/landing/live.js").await;
    assert_eq!(js.status(), 200);
    assert!(js
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/javascript"));
}

#[tokio::test]
async fn connection_signals_reach_only_the_named_account() {
    let relay = TestRelay::start().await;
    let mut signers = Vec::new();
    // Eve writes Bob's device id in her own profile.
    for (user, peer) in [("alice", "peer-a"), ("bob", "peer-b"), ("eve", "peer-b")] {
        let mock = spawn_mock_actor(String::new()).await;
        let signer = Signer::new(&mock.base_url, user);
        let mut actor: Value = serde_json::from_str(&signer.actor_json(user)).unwrap();
        actor["endpoints"] = json!({"fedi3PeerId": peer});
        mock.set_actor_json(actor.to_string());
        signers.push((mock, signer));
    }
    let [(_a, alice), (_b, bob), (_e, eve)] = &signers[..] else {
        unreachable!()
    };
    let host = format!("127.0.0.1:{}", relay.port);
    let send = |signer: &Signer, path: &str, body: Value| {
        let bytes = serde_json::to_vec(&body).unwrap();
        let mut req = relay
            .client
            .post(format!("{}{path}", relay.base_url()))
            .header("Content-Type", "application/json")
            .body(bytes.clone());
        for (k, v) in signer.headers("POST", path, &host, &bytes, true) {
            req = req.header(k, v);
        }
        async move { req.send().await.unwrap() }
    };
    let poll = |signer: &Signer| {
        let path = "/_fedi3/webrtc/poll?to_peer_id=peer-b&limit=200";
        let mut req = relay.client.get(format!("{}{path}", relay.base_url()));
        for (k, v) in signer.headers("GET", path, &host, b"", false) {
            req = req.header(k, v);
        }
        async move {
            let answer: Value = req.send().await.unwrap().json().await.unwrap();
            answer["messages"].as_array().unwrap().clone()
        }
    };
    let signal = json!({"to_peer_id": "peer-b", "to_actor": bob.actor_url,
        "session_id": "s", "kind": "offer", "payload": {}});
    let sent = send(alice, "/_fedi3/webrtc/send", signal.clone()).await;
    assert_eq!(sent.status(), 200);

    assert!(poll(eve).await.is_empty());
    let waiting = poll(bob).await;
    assert_eq!(waiting.len(), 1);
    let ack = json!({"to_peer_id": "peer-b", "ids": [waiting[0]["id"]]});
    send(eve, "/_fedi3/webrtc/ack", ack.clone()).await;
    assert_eq!(poll(bob).await.len(), 1);
    send(bob, "/_fedi3/webrtc/ack", ack).await;
    assert!(poll(bob).await.is_empty());

    // One account cannot fill the queue, and earlier apps do not name the recipient.
    let mut old = signal;
    old.as_object_mut().unwrap().remove("to_actor");
    let mut refused = false;
    for _ in 0..101 {
        refused = send(eve, "/_fedi3/webrtc/send", old.clone()).await.status() == 429;
    }
    assert!(refused);
    let sent = send(alice, "/_fedi3/webrtc/send", old).await;
    assert_eq!(sent.status(), 200);
    assert_eq!(poll(bob).await.len(), 101);
}

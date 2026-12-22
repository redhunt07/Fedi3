/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Files sent in chat stay unreadable outside the two devices, and a contact whose key
//! changes is noticed. Two real cores talk over loopback HTTP.
mod common;

use common::*;
use fedi3_core::{
    chat_media::{address_signature, Source},
    contact_keys::Decision,
    social_db::SocialDb,
};
use serde_json::{json, Value};
use std::time::Duration;

/// A core behind the one thing a relay does for it here: publishing its address.
async fn published() -> TestCore {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut core = TestCore::with_config(|cfg| {
        cfg.public_base_url = base.clone();
        cfg.max_body_bytes = Some(8 << 20);
    })
    .unwrap();
    let local = std::mem::replace(&mut core.base_url, base);
    let (target, client) = (local.clone(), TestCore::client());
    let forward = move |req: axum::extract::Request| {
        let (target, client) = (target.clone(), client.clone());
        async move {
            let (parts, body) = req.into_parts();
            let path = parts.uri.path_and_query().unwrap().as_str();
            let path = path.replace("/users/alice/_fedi3/", "/_fedi3/");
            let body = axum::body::to_bytes(body, 1 << 20).await.unwrap();
            let sent = client
                .request(parts.method, format!("{target}{path}"))
                .body(body)
                .send()
                .await;
            let Ok(resp) = sent else {
                return axum::response::Response::builder()
                    .status(502)
                    .body(axum::body::Body::empty())
                    .unwrap();
            };
            let mut out = axum::response::Response::builder().status(resp.status());
            if let Some(kind) = resp.headers().get("content-type") {
                out = out.header("content-type", kind);
            }
            out.body(resp.bytes().await.unwrap().into()).unwrap()
        }
    };
    let app = axum::Router::new().fallback(forward);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    core
}

/// The app talks to the core directly.
fn local(core: &TestCore, path: &str) -> String {
    format!("http://127.0.0.1:{}{path}", core.port)
}

async fn app_get(core: &TestCore, path: &str) -> reqwest::Response {
    TestCore::client()
        .get(local(core, path))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .send()
        .await
        .unwrap()
}

async fn app_post(core: &TestCore, path: &str, body: &[u8]) -> reqwest::Response {
    TestCore::client()
        .post(local(core, path))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .body(body.to_vec())
        .send()
        .await
        .unwrap()
}

async fn upload(core: &TestCore, path: &str, name: &str, mime: &str, bytes: &[u8]) -> Value {
    let resp = TestCore::client()
        .post(local(core, path))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .header("X-Filename", name)
        .header("Content-Type", mime)
        .body(bytes.to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    resp.json().await.unwrap()
}

fn local_path(src: &str, media_type: &str, preview: &str) -> String {
    format!(
        "/_fedi3/chat/media/file?src={}&type={}&preview={}&sig={}",
        urlencoding::encode(src),
        urlencoding::encode(media_type),
        urlencoding::encode(preview),
        address_signature(INTERNAL_TOKEN, src, media_type, preview)
    )
}

async fn plain_get(core: &TestCore, path: &str) -> reqwest::Response {
    TestCore::client()
        .get(local(core, path))
        .send()
        .await
        .unwrap()
}

async fn wait<T, F: std::future::Future<Output = Option<T>>>(
    what: &str,
    check: impl Fn() -> F,
) -> T {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(found) = check().await {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout: {what}"))
}

async fn send(from: &TestCore, to: &TestCore, text: &str, attachments: Value) -> String {
    let resp = app_post(
        from,
        "/_fedi3/chat/send",
        &json_body(&json!({
            "recipients": [to.actor_url()], "text": text, "attachments": attachments,
        })),
    )
    .await;
    assert_eq!(resp.status(), 200);
    let sent: Value = resp.json().await.unwrap();
    sent["message_id"].as_str().unwrap().to_string()
}

async fn received(core: &TestCore, message_id: &str) -> Option<Value> {
    let body = SocialDb::open(core.db_path())
        .unwrap()
        .get_chat_message_body(message_id)
        .unwrap()?;
    serde_json::from_str(&body).ok()
}

fn photo() -> Vec<u8> {
    let img = image::RgbImage::from_fn(1400, 900, |x, y| {
        image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x * y) % 239) as u8])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

#[tokio::test]
async fn a_photo_travels_encrypted_and_only_the_recipient_opens_it() {
    let (alice, bob) = (published().await, published().await);
    let media = upload(
        &alice,
        "/_fedi3/chat/media",
        "mare.jpg",
        "image/jpeg",
        &photo(),
    )
    .await;
    assert_eq!(media["mediaType"], "image/jpeg");
    assert_eq!(
        (&media["width"], &media["height"]),
        (&json!(1400), &json!(900))
    );
    let url = media["url"].as_str().unwrap();
    let thumb = media["thumb"].as_str().unwrap();

    // Whoever holds the bare address (the relay, a curious visitor) gets ciphertext.
    for reference in [url, thumb] {
        let source = Source::parse(reference).unwrap();
        let public = reqwest::get(&source.url).await.unwrap();
        assert_eq!(public.status(), 200);
        assert_eq!(public.headers()["content-type"], "application/octet-stream");
        let stored = public.bytes().await.unwrap();
        assert_eq!(
            fedi3_media::sniff(&stored, None).kind,
            fedi3_media::MediaKind::Other
        );
        assert!(source.open(&stored).unwrap().starts_with(b"\xff\xd8\xff"));
    }

    let mut attachment = media.clone();
    attachment["name"] = json!("mare.jpg");
    let id = send(&alice, &bob, "", json!([attachment])).await;
    let message = wait("message", || received(&bob, &id)).await;
    let got = &message["attachments"][0];
    assert_eq!(got["url"], media["url"]);
    assert_eq!(got["thumb"], media["thumb"]);

    let path = local_path(got["url"].as_str().unwrap(), "image/jpeg", thumb);
    let full = plain_get(&bob, &path).await;
    assert_eq!(full.status(), 200);
    assert_eq!(full.headers()["content-type"], "image/jpeg");
    assert_eq!(full.headers()["x-content-type-options"], "nosniff");
    let full = full.bytes().await.unwrap();
    assert_eq!(fedi3_media::image_dimensions(&full), Some((1400, 900)));
    let preview = plain_get(&bob, &format!("{path}&thumb=1")).await;
    assert_eq!(preview.status(), 200);
    assert!(preview.bytes().await.unwrap().len() < full.len());
    let part = TestCore::client()
        .get(local(&bob, &path))
        .header("Range", "bytes=0-2")
        .send()
        .await
        .unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.bytes().await.unwrap().as_ref(), b"\xff\xd8\xff");

    // The address works only as the app signed it.
    let unsigned = path.split("&sig=").next().unwrap();
    assert_eq!(plain_get(&bob, unsigned).await.status(), 403);
    let html = path.replace("image%2Fjpeg", "text%2Fhtml");
    assert_eq!(plain_get(&bob, &html).await.status(), 403);
    assert_eq!(app_get(&bob, unsigned).await.status(), 200);

    // The copy on the disk is encrypted too, and it is enough without the author.
    drop(alice);
    assert_eq!(plain_get(&bob, &path).await.status(), 200);
    for file in std::fs::read_dir(bob.data_dir.path().join("media")).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!bytes.starts_with(b"\xff\xd8\xff"));
    }
}

#[tokio::test]
async fn documents_and_posters_are_encrypted_and_scripts_are_not_served() {
    let alice = published().await;
    let page = b"<script>alert(1)</script>";
    let doc = upload(
        &alice,
        "/_fedi3/chat/media",
        "conto.html",
        "text/html",
        page,
    )
    .await;
    assert_eq!(doc["thumb"], Value::Null);
    let path = local_path(doc["url"].as_str().unwrap(), "text/html", "");
    let resp = plain_get(&alice, &path).await;
    assert_eq!(resp.headers()["content-type"], "application/octet-stream");
    assert_eq!(resp.bytes().await.unwrap().as_ref(), page);
    assert_eq!(
        plain_get(&alice, &format!("{path}&thumb=1")).await.status(),
        404
    );

    let poster = upload(
        &alice,
        "/_fedi3/chat/media?poster=1",
        "p.jpg",
        "image/jpeg",
        &photo(),
    )
    .await;
    assert_eq!(poster["thumb"], Value::Null);
    let path = local_path("", "", poster["url"].as_str().unwrap());
    let resp = plain_get(&alice, &format!("{path}&thumb=1")).await;
    assert_eq!(resp.status(), 200);
    let size = fedi3_media::image_dimensions(&resp.bytes().await.unwrap()).unwrap();
    assert!(size.0.max(size.1) <= 960);
}

#[tokio::test]
async fn an_altered_file_is_refused_and_not_kept() {
    let alice = published().await;
    let bob = published().await;
    let doc = upload(&alice, "/_fedi3/chat/media", "a.txt", "text/plain", b"ciao").await;
    let reference = doc["url"].as_str().unwrap();
    let source = Source::parse(reference).unwrap();
    let id = doc["id"].as_str().unwrap();
    let stored = alice.data_dir.path().join("media").join(id);
    let good = std::fs::read(&stored).unwrap();
    let mut bad = good.clone();
    *bad.last_mut().unwrap() ^= 1;
    std::fs::write(&stored, bad).unwrap();
    let path = local_path(reference, "text/plain", "");
    assert_eq!(plain_get(&bob, &path).await.status(), 404);
    let db = SocialDb::open(bob.db_path()).unwrap();
    assert!(db.get_media(&source.cache_id()).unwrap().is_none());
    std::fs::write(&stored, good).unwrap();
    assert_eq!(plain_get(&bob, &path).await.status(), 200);
}

async fn contact(core: &TestCore, actor: &str) -> Value {
    let path = format!(
        "/_fedi3/chat/contact_keys?actor={}",
        urlencoding::encode(actor)
    );
    let resp = app_get(core, &path).await;
    assert_eq!(resp.status(), 200);
    resp.json::<Value>().await.unwrap()["items"][0].clone()
}

async fn decide(core: &TestCore, key: &Value, action: &str) -> u16 {
    let body = json!({"actor": key["actor"], "fingerprint": key["fingerprint"], "action": action});
    let resp = app_post(core, "/_fedi3/chat/contact_keys", &json_body(&body)).await;
    resp.status().as_u16()
}

#[tokio::test]
async fn both_people_see_the_same_safety_number() {
    let (alice, bob) = (published().await, published().await);
    let hers = contact(&alice, &bob.actor_url()).await;
    let his = contact(&bob, &alice.actor_url()).await;
    assert_eq!(hers["safety_number"], his["safety_number"]);
    assert_ne!(hers["fingerprint"], his["fingerprint"]);
    assert_eq!(
        (&hers["verified"], &hers["changed"]),
        (&json!(false), &json!(false))
    );

    assert_eq!(decide(&alice, &hers, "verify").await, 200);
    assert_eq!(contact(&alice, &bob.actor_url()).await["verified"], true);
    let mut stale = hers.clone();
    stale["fingerprint"] = json!("another");
    assert_eq!(decide(&alice, &stale, "accept").await, 409);
}

#[tokio::test]
async fn nothing_reaches_a_verified_contact_with_another_key_until_it_is_accepted() {
    let (alice, bob) = (published().await, published().await);
    // Alice verified Bob when he had another key.
    let db = SocialDb::open(alice.db_path()).unwrap();
    db.decide_contact_key(&bob.actor_url(), "earlier-key", Decision::Verify, 1)
        .unwrap();

    let id = send(&alice, &bob, "segreto", json!([])).await;
    wait("change", || async {
        db.get_contact_key(&bob.actor_url())
            .unwrap()
            .filter(|k| k.held())
    })
    .await;
    db.reschedule_chat_delivery(1, 0, 0).unwrap();
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert!(received(&bob, &id).await.is_none());

    let thread: Value = app_get(&alice, "/_fedi3/chat/threads")
        .await
        .json()
        .await
        .unwrap();
    let thread = thread["items"][0]["thread_id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = format!(
        "/_fedi3/chat/contact_keys?thread_id={}",
        urlencoding::encode(&thread)
    );
    let keys: Value = app_get(&alice, &path).await.json().await.unwrap();
    let key = &keys["items"][0];
    assert_eq!(
        (&key["changed"], &key["was_verified"], &key["verified"]),
        (&json!(true), &json!(true), &json!(false))
    );

    assert_eq!(decide(&alice, key, "accept").await, 200);
    let message = wait("delivery", || received(&bob, &id)).await;
    assert_eq!(message["text"], "segreto");
}

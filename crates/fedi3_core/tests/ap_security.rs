/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

#![allow(clippy::field_reassign_with_default, clippy::let_unit_value)]

mod common;

use base64::Engine as _;
use common::*;
use reqwest::StatusCode;
use sha2::Digest as _;

async fn text(resp: reqwest::Response) -> String {
    resp.text().await.unwrap_or_default()
}

#[tokio::test]
async fn a01_actor_document_has_required_fields() {
    let core = TestCore::new().unwrap();
    let resp = core.get(&format!("/users/{}", core.username)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let v: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
    assert!(v["@context"].is_array() || v["@context"].is_string());
    assert_eq!(v["type"], "Person");
    assert_eq!(v["preferredUsername"], core.username);
    assert!(v["inbox"].as_str().unwrap().ends_with("/inbox"));
    assert!(v["outbox"].as_str().unwrap().ends_with("/outbox"));
    assert!(v["followers"].as_str().unwrap().ends_with("/followers"));
    assert!(v["publicKey"]["publicKeyPem"]
        .as_str()
        .unwrap()
        .contains("BEGIN PUBLIC KEY"));
    assert_eq!(
        v["publicKey"]["id"].as_str().unwrap(),
        format!("{}/users/{}#main-key", core.base_url, core.username)
    );
}

#[tokio::test]
async fn a02_actor_document_is_activitypub_compatible() {
    let core = TestCore::new().unwrap();
    let resp = core.get(&format!("/users/{}", core.username)).await;
    let v: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
    // Mastodon/Misskey require endpoints.sharedInbox, inbox, outbox and a public key owner.
    assert!(v["endpoints"]["sharedInbox"].is_string());
    assert!(v["publicKey"]["owner"].is_string());
    assert_eq!(v["publicKey"]["owner"], v["id"]);
}

#[tokio::test]
async fn a03_webfinger_returns_self_link() {
    let core = TestCore::new().unwrap();
    let url = format!(
        "{}/.well-known/webfinger?resource=acct:{}@example.test",
        core.base_url, core.username
    );
    let resp = TestCore::client().get(url).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let v: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
    assert_eq!(v["subject"], format!("acct:{}@example.test", core.username));
    let links = v["links"].as_array().unwrap();
    assert!(links.iter().any(|l| l["rel"] == "self"));
}

#[tokio::test]
async fn a04_webfinger_unknown_resource_is_404() {
    let core = TestCore::new().unwrap();
    let url = format!(
        "{}/.well-known/webfinger?resource=acct:bob@example.test",
        core.base_url
    );
    let resp = TestCore::client().get(url).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a05_nodeinfo_schema() {
    let core = TestCore::new().unwrap();
    let resp = core.get("/nodeinfo/2.0").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let v: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
    assert_eq!(v["version"], "2.0");
    assert!(v["software"]["name"].is_string());
    assert!(v["protocols"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p == "activitypub"));
}

#[tokio::test]
async fn a06_followers_collection() {
    let core = TestCore::new().unwrap();
    let resp = core
        .get(&format!("/users/{}/followers", core.username))
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let v: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
    assert_eq!(v["type"], "OrderedCollection");
    assert!(v["totalItems"].is_number());
}

/// The app follows the `next` links of its own lists. A cursor holds an actor
/// address and used to go into the link as it was: the app sent `|` back as
/// `%7C`, the core did not read it and answered the first page again, so a list
/// stopped at 20 people.
#[tokio::test]
async fn a06b_followers_and_following_pages_reach_everyone() {
    let core = TestCore::new().unwrap();
    let conn = rusqlite::Connection::open(core.db_path()).unwrap();
    for table in ["followers", "following"] {
        let mut expected = Vec::new();
        for i in 0..97 {
            // Addresses with characters that break an unescaped link.
            let actor = format!("https://remote.test/users/u{i}?a=1&b=x+y#main");
            let sql = if table == "following" {
                "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,1,?2)"
            } else {
                "INSERT INTO followers(actor_id,created_at_ms) VALUES (?1,?2)"
            };
            // Several share a time, as after an import.
            conn.execute(sql, rusqlite::params![actor, 1000 + (i / 7)])
                .unwrap();
            expected.push(actor);
        }
        let top: serde_json::Value = core
            .get(&format!("/users/{}/{table}", core.username))
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(top["totalItems"], 97);
        let mut link = top["first"].as_str().unwrap().to_string();
        let mut seen = Vec::new();
        for _ in 0..10 {
            let query = link.split_once('?').unwrap().1;
            assert!(!query.contains('|'), "cursor not escaped: {link}");
            assert!(!query.contains('#'), "cursor not escaped: {link}");
            let page: serde_json::Value = core
                .get(&format!("/users/{}/{table}?{query}", core.username))
                .await
                .json()
                .await
                .unwrap();
            assert_eq!(page["id"], link);
            for item in page["orderedItems"].as_array().unwrap() {
                seen.push(item.as_str().unwrap().to_string());
            }
            match page["next"].as_str() {
                Some(next) => link = next.to_string(),
                None => break,
            }
        }
        seen.sort();
        expected.sort();
        assert_eq!(seen, expected, "{table}");
    }
}

#[tokio::test]
async fn a07_health_endpoints() {
    let core = TestCore::new().unwrap();
    let resp = TestCore::client()
        .get(core.url("/healthz"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = TestCore::client()
        .get(core.url("/readyz"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = core.get("/_fedi3/health").await;
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn a08_internal_endpoint_without_token_is_rejected() {
    let core = TestCore::new().unwrap();
    let resp = TestCore::client()
        .get(core.url("/_fedi3/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a09_internal_endpoint_with_wrong_token_is_rejected() {
    let core = TestCore::new().unwrap();
    let resp = TestCore::client()
        .get(core.url("/_fedi3/health"))
        .header("X-Fedi3-Internal", "wrong-token")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a10_internal_endpoint_with_token_is_allowed() {
    let core = TestCore::new().unwrap();
    let resp = core.get("/_fedi3/health").await;
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn i01_inbox_without_signature_is_401() {
    let core = TestCore::new().unwrap();
    let body = json_body(&create_note(
        "https://remote.test/users/bob",
        "https://remote.test/objects/1",
        "hi",
    ));
    let resp = TestCore::client()
        .post(core.url("/inbox"))
        .header("Content-Type", "application/activity+json")
        .header(
            "Date",
            httpdate::fmt_http_date(std::time::SystemTime::now()),
        )
        .header(
            "Digest",
            format!(
                "SHA-256={}",
                base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(&body))
            ),
        )
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn i02_inbox_with_invalid_signature_is_401() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&create_note(
        &mock.actor_url,
        &format!("{}/objects/1", mock.actor_url),
        "hi",
    ));
    let resp = signer
        .signed_post(
            &core.url("/inbox"),
            &body,
            SignOptions {
                tamper_signature: true,
                ..Default::default()
            },
        )
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn i03_valid_signed_activity_is_accepted_and_stored() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let note_id = format!("{}/objects/1", mock.actor_url);
    let activity = create_note(&mock.actor_url, &note_id, "hello federation");
    let body = json_body(&activity);
    let resp = core.post_inbox_signed(&signer, &body).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    assert!(sqlite_exists(
        &core.db_path(),
        "SELECT COUNT(*) FROM objects WHERE object_id=?1 AND deleted=0",
        &[&note_id]
    ));
}

#[tokio::test]
async fn i04_signed_activity_with_foreign_actor_is_not_believed() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    // Signed by bob's key but claims to be eve.
    let eve = "https://evil.test/users/eve";
    let body = json_body(&create_note(
        eve,
        "https://evil.test/objects/9",
        "impersonation",
    ));
    // Taken as an activity that bob passed on: nothing of it is kept, and the relay is not
    // told to offer it again.
    let resp = core.post_inbox_signed(&signer, &body).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    assert!(!sqlite_exists(
        &core.db_path(),
        "SELECT COUNT(*) FROM objects WHERE object_id=?1",
        &[&"https://evil.test/objects/9"]
    ));
    assert!(!timeline_json(&core, "federated")
        .await
        .to_string()
        .contains("impersonation"));
}

#[tokio::test]
async fn i04b_a_reply_passed_on_by_another_account_is_read_from_its_own_server() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(bob.key_id.clone());
    let objects = std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
    let (base, server) = lemmy(objects.clone()).await;
    let author = format!("{base}/u/carol");
    let reply = serde_json::json!({
        "id": format!("{base}/comment/9"), "type": "Note", "attributedTo": author,
        "inReplyTo": format!("{}/statuses/1", bob.actor_url), "content": "the real reply",
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
    });
    objects
        .lock()
        .unwrap()
        .insert("/comment/9".to_string(), reply.clone());
    // What Mastodon does with a reply to bob: the activity of carol, signed as bob.
    let forwarded = |n: u32, kind: &str, object: serde_json::Value| {
        json_body(&serde_json::json!({
            "id": format!("{base}/activities/{}/{n}", kind.to_lowercase()),
            "type": kind, "actor": author, "object": object,
        }))
    };
    let mut claimed = reply.clone();
    claimed["content"] = "hijacked".into();
    let mut missing = reply.clone();
    missing["id"] = format!("{base}/comment/10").into();
    let mut elsewhere = reply.clone();
    elsewhere["id"] = "http://127.0.0.1:1/comment/11".into();
    for body in [
        forwarded(1, "Create", claimed.clone()),
        forwarded(1, "Create", claimed),
        forwarded(2, "Create", missing),
        forwarded(3, "Create", elsewhere),
        forwarded(4, "Like", reply["id"].clone()),
    ] {
        let resp = core.post_inbox_signed(&signer, &body).await;
        assert_eq!(resp.status(), StatusCode::ACCEPTED);
    }
    let stored = stored_object(&core, reply["id"].as_str().unwrap()).unwrap();
    assert!(stored.contains("the real reply"));
    assert!(!stored.contains("hijacked"));
    assert!(stored_object(&core, &format!("{base}/comment/10")).is_none());
    assert!(stored_object(&core, "http://127.0.0.1:1/comment/11").is_none());
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM audit_events WHERE detail='forwarded: fetched'",
            &[]
        ),
        1
    );

    // An edit makes the reply be read again; a deletion that its server confirms removes it.
    let mut edited = reply.clone();
    edited["content"] = "edited by carol".into();
    objects
        .lock()
        .unwrap()
        .insert("/comment/9".to_string(), edited);
    let mut lie = reply.clone();
    lie["content"] = "hijacked".into();
    let resp = core
        .post_inbox_signed(&signer, &forwarded(5, "Update", lie))
        .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let stored = stored_object(&core, reply["id"].as_str().unwrap()).unwrap();
    assert!(stored.contains("edited by carol"));
    server.abort();
}

#[tokio::test]
async fn i05_post_without_digest_in_signed_headers_is_401() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&create_note(
        &mock.actor_url,
        &format!("{}/objects/2", mock.actor_url),
        "x",
    ));
    let opts = SignOptions {
        signed_headers: vec![
            "(request-target)".to_string(),
            "host".to_string(),
            "date".to_string(),
        ],
        ..Default::default()
    };
    let resp = signer
        .signed_post(&core.url("/inbox"), &body, opts)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn i06_post_with_wrong_digest_is_401() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&create_note(
        &mock.actor_url,
        &format!("{}/objects/3", mock.actor_url),
        "x",
    ));
    let wrong = "SHA-256=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    let opts = SignOptions {
        extra_headers: vec![("digest".to_string(), wrong.to_string())],
        ..Default::default()
    };
    let resp = signer
        .signed_post(&core.url("/inbox"), &body, opts)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

/// The newer signatures of the fediverse (RFC 9421), the only ones that Loops sends.
#[tokio::test]
async fn i06b_a_message_signature_is_accepted() {
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
    use sha2::Digest as _;

    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let note = format!("{}/objects/new-signature", mock.actor_url);
    let body = json_body(&create_note(&mock.actor_url, &note, "x"));
    let url = core.url("/inbox");
    let digest = format!("sha-256=:{}:", B64.encode(sha2::Sha256::digest(&body)));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let send = |created: u64, signed_url: String, body: Vec<u8>| {
        let params = format!(
            r#"("@method" "@target-uri" "content-digest");created={created};keyid="{}""#,
            signer.key_id
        );
        let base = format!(
            "\"@method\": POST\n\"@target-uri\": {signed_url}\n\"content-digest\": {digest}\n\"@signature-params\": {params}"
        );
        let signature =
            fedi3_core::http_sig::sign_bytes_rsa_sha256(&signer.private_pem, base.as_bytes())
                .unwrap();
        TestCore::client()
            .post(&url)
            .header("content-type", "application/activity+json")
            .header("content-digest", &digest)
            .header("signature-input", format!("sig1={params}"))
            .header("signature", format!("sig1=:{}:", B64.encode(signature)))
            .body(body)
            .send()
    };
    let refused = StatusCode::UNAUTHORIZED;
    let old = send(now - 3600, url.clone(), body.clone()).await.unwrap();
    assert_eq!(old.status(), refused);
    let elsewhere = send(now, core.url("/outbox"), body.clone()).await.unwrap();
    assert_eq!(elsewhere.status(), refused);
    let changed = send(now, url.clone(), b"{}".to_vec()).await.unwrap();
    assert_eq!(changed.status(), refused);
    assert!(stored_object(&core, &note).is_none());

    let sent = send(now, url.clone(), body.clone()).await.unwrap();
    assert!(sent.status().is_success(), "{}", text(sent).await);
    assert!(stored_object(&core, &note).is_some());
}

#[tokio::test]
async fn i07_date_skew_beyond_300s_is_401() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&create_note(
        &mock.actor_url,
        &format!("{}/objects/4", mock.actor_url),
        "x",
    ));
    let opts = SignOptions {
        date_offset_secs: 3600,
        ..Default::default()
    };
    let resp = signer
        .signed_post(&core.url("/inbox"), &body, opts)
        // Only the core knows how long a request waited in a mailbox.
        .header("x-fedi3-spooled-skew-secs", "604800")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn i08_duplicate_activity_is_not_stored_twice() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let activity = create_note(
        &mock.actor_url,
        &format!("{}/objects/5", mock.actor_url),
        "dup",
    );
    let body = json_body(&activity);
    let first = core.post_inbox_signed(&signer, &body).await;
    assert_eq!(first.status(), StatusCode::ACCEPTED);
    let second = core.post_inbox_signed(&signer, &body).await;
    assert_eq!(second.status(), StatusCode::ACCEPTED);
    assert_eq!(text(second).await, "duplicate");
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM inbox_items WHERE activity_id=?1",
            &[&activity["id"].as_str().unwrap()]
        ),
        1
    );
}

#[tokio::test]
async fn i09_failed_processing_is_retried_and_dedup_happens_after_success() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let note_id = format!("{}/objects/6", mock.actor_url);
    let activity = create_note(&mock.actor_url, &note_id, "retry me");
    let body = json_body(&activity);

    // Deterministic, fast processing failure: a trigger aborts the inbox_items insert.
    {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.execute_batch(
            r#"
            CREATE TRIGGER fail_inbox_insert
            BEFORE INSERT ON inbox_items
            WHEN NEW.activity_id LIKE '%boom%'
            BEGIN
              SELECT RAISE(ABORT, 'simulated failure');
            END;
            "#,
        )
        .unwrap();
    }

    let failing = create_note(&mock.actor_url, &note_id, "retry me");
    let mut failing = failing;
    failing["id"] = serde_json::json!(format!("{}/activities/boom-1", mock.actor_url));
    let first = core.post_inbox_signed(&signer, &json_body(&failing)).await;
    assert_eq!(
        first.status(),
        StatusCode::BAD_GATEWAY,
        "processing failure must return 5xx so the sender retries"
    );

    // Remove the fault and retry: the activity must be reprocessed, not reported as duplicate.
    {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.execute_batch("DROP TRIGGER fail_inbox_insert;")
            .unwrap();
    }
    let retry = core.post_inbox_signed(&signer, &json_body(&failing)).await;
    assert_eq!(retry.status(), StatusCode::ACCEPTED);
    assert_ne!(text(retry).await, "duplicate");
    assert!(sqlite_exists(
        &core.db_path(),
        "SELECT COUNT(*) FROM objects WHERE object_id=?1",
        &[&note_id]
    ));
    // The original body (with the same note) can still be processed as a distinct activity.
    let other = core.post_inbox_signed(&signer, &body).await;
    assert_eq!(other.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn i13_accept_from_wrong_actor_does_not_mark_accepted() {
    let core = TestCore::new().unwrap();
    let mock_a = MockActorServer::new("alice").await.unwrap();
    let mock_b = MockActorServer::new("bob").await.unwrap();
    let signer_a = Signer::new(mock_a.key_id.clone());

    // Seed a pending follow towards bob.
    {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.execute(
            "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,0,?2)",
            rusqlite::params![mock_b.actor_url, 1i64],
        )
        .unwrap();
    }

    let me = core.actor_url();
    let follow = serde_json::json!({
        "id": format!("{}/activities/follow-1", me),
        "type": "Follow",
        "actor": me,
        "object": mock_b.actor_url,
    });
    let accept = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/accept-1", mock_a.actor_url),
        "type": "Accept",
        "actor": mock_a.actor_url,
        "object": follow,
    });
    let resp = core.post_inbox_signed(&signer_a, &json_body(&accept)).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let status: i64 = sqlite_count(
        &core.db_path(),
        "SELECT status FROM following WHERE actor_id=?1",
        &[&mock_b.actor_url],
    );
    assert_eq!(status, 0, "wrong accept actor must not mark accepted");
}

#[tokio::test]
async fn i13b_correct_accept_marks_follow_accepted() {
    let core = TestCore::new().unwrap();
    let mock_b = MockActorServer::new("bob").await.unwrap();
    let signer_b = Signer::new(mock_b.key_id.clone());
    {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.execute(
            "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,0,?2)",
            rusqlite::params![mock_b.actor_url, 1i64],
        )
        .unwrap();
    }
    let me = core.actor_url();
    let follow = serde_json::json!({
        "id": format!("{}/activities/follow-2", me),
        "type": "Follow",
        "actor": me,
        "object": mock_b.actor_url,
    });
    let accept = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/accept-2", mock_b.actor_url),
        "type": "Accept",
        "actor": mock_b.actor_url,
        "object": follow,
    });
    let resp = core.post_inbox_signed(&signer_b, &json_body(&accept)).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let status: i64 = sqlite_count(
        &core.db_path(),
        "SELECT status FROM following WHERE actor_id=?1",
        &[&mock_b.actor_url],
    );
    assert_eq!(status, 1);
}

#[tokio::test]
async fn i13c_same_origin_actor_alias_accept_marks_follow_accepted() {
    let core = TestCore::new().unwrap();
    let mock_b = MockActorServer::new("bob").await.unwrap();
    let signer_b = Signer::new(mock_b.key_id.clone());
    // Mastodon publishes /users/<name> via WebFinger but signs Accept as the
    // canonical /ap/users/<id> actor on the same origin.
    let alias = mock_b
        .actor_url
        .replace("/users/bob", "/ap/users/bob-canonical");
    {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.execute(
            "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,0,?2)",
            rusqlite::params![alias, 1i64],
        )
        .unwrap();
    }
    let me = core.actor_url();
    let follow = serde_json::json!({
        "id": format!("{}/activities/follow-alias", me),
        "type": "Follow",
        "actor": me,
        "object": alias,
    });
    let accept = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/accept-alias", mock_b.actor_url),
        "type": "Accept",
        "actor": mock_b.actor_url,
        "object": follow,
    });
    let resp = core.post_inbox_signed(&signer_b, &json_body(&accept)).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let status: i64 = sqlite_count(
        &core.db_path(),
        "SELECT status FROM following WHERE actor_id=?1",
        &[&alias],
    );
    assert_eq!(
        status, 1,
        "same-origin canonical alias must mark the follow accepted"
    );
}

#[tokio::test]
async fn i15_public_note_appears_in_federated_feed() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let note_id = format!("{}/objects/7", mock.actor_url);
    let activity = create_note(&mock.actor_url, &note_id, "public note");
    let resp = core.post_inbox_signed(&signer, &json_body(&activity)).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    assert!(sqlite_exists(
        &core.db_path(),
        "SELECT COUNT(*) FROM federated_feed WHERE activity_id=?1",
        &[&activity["id"].as_str().unwrap()]
    ));
}

#[tokio::test]
async fn i17_update_of_someone_elses_note_is_ignored() {
    let core = TestCore::new().unwrap();
    let mock_a = MockActorServer::new("alice").await.unwrap();
    let mock_b = MockActorServer::new("bob").await.unwrap();
    let signer_a = Signer::new(mock_a.key_id.clone());
    let signer_b = Signer::new(mock_b.key_id.clone());
    let note_id = format!("{}/objects/8", mock_a.actor_url);

    let create = create_note(&mock_a.actor_url, &note_id, "original");
    assert_eq!(
        core.post_inbox_signed(&signer_a, &json_body(&create))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    // Bob tries to overwrite alice's note (attributedTo stays alice).
    let update = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/update-1", mock_b.actor_url),
        "type": "Update",
        "actor": mock_b.actor_url,
        "object": {
            "id": note_id,
            "type": "Note",
            "attributedTo": mock_a.actor_url,
            "content": "hijacked"
        }
    });
    let resp = core.post_inbox_signed(&signer_b, &json_body(&update)).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let json: String = {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.query_row(
            "SELECT CAST(object_json AS TEXT) FROM objects WHERE object_id=?1",
            rusqlite::params![note_id],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert!(
        json.contains("original"),
        "object must not be overwritten: {json}"
    );
    assert!(!json.contains("hijacked"));
}

fn stored_object(core: &TestCore, id: &str) -> Option<String> {
    let conn = rusqlite::Connection::open(core.db_path()).unwrap();
    conn.query_row(
        "SELECT CAST(object_json AS TEXT) FROM objects WHERE object_id=?1",
        rusqlite::params![id],
        |r| r.get(0),
    )
    .ok()
}

fn claimed_note(actor: &str, kind: &str, n: u32, object: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{actor}/activities/claim-{n}"),
        "type": kind,
        "actor": actor,
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "object": object,
    })
}

#[tokio::test]
async fn i17b_claiming_authorship_does_not_replace_or_delete_a_note() {
    let core = TestCore::new().unwrap();
    let alice = MockActorServer::new("alice").await.unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let signer_a = Signer::new(alice.key_id.clone());
    let signer_b = Signer::new(bob.key_id.clone());
    let note_id = format!("{}/objects/80", alice.actor_url);
    let create = create_note(&alice.actor_url, &note_id, "original");
    core.post_inbox_signed(&signer_a, &json_body(&create)).await;

    // Bob names himself as the author of Alice's note, also inside a wrapper.
    let forged = serde_json::json!({
        "id": note_id, "type": "Note", "attributedTo": bob.actor_url, "content": "hijacked"
    });
    let wrapped = serde_json::json!({
        "id": format!("{}/activities/inner", bob.actor_url),
        "type": "Create", "attributedTo": bob.actor_url, "object": forged,
    });
    for (n, (kind, object)) in [
        ("Update", forged.clone()),
        ("Create", forged),
        ("Create", wrapped),
        ("Delete", serde_json::json!(note_id)),
    ]
    .into_iter()
    .enumerate()
    {
        let activity = claimed_note(&bob.actor_url, kind, n as u32, object);
        let resp = core
            .post_inbox_signed(&signer_b, &json_body(&activity))
            .await;
        assert_eq!(resp.status(), StatusCode::ACCEPTED);
        let json = stored_object(&core, &note_id).unwrap();
        assert!(
            json.contains("original"),
            "{kind} replaced the note: {json}"
        );
        assert!(!timeline_json(&core, "federated")
            .await
            .to_string()
            .contains("hijacked"));
    }
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT deleted FROM objects WHERE object_id=?1",
            &[&note_id]
        ),
        0
    );
}

#[tokio::test]
async fn i17c_a_note_cannot_be_introduced_by_another_account() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(bob.key_id.clone());
    // Unknown note of the local user, and of a neighbour on Bob's own server.
    for (n, id) in [
        format!("{}/objects/unknown", core.actor_url()),
        format!("{}/users/carol/objects/1", bob.base_url),
        format!("{}by/objects/1", bob.actor_url),
    ]
    .into_iter()
    .enumerate()
    {
        let object = serde_json::json!({
            "id": id, "type": "Note", "attributedTo": bob.actor_url, "content": "hijacked"
        });
        let activity = claimed_note(&bob.actor_url, "Create", n as u32, object);
        core.post_inbox_signed(&signer, &json_body(&activity)).await;
        assert_eq!(stored_object(&core, &id), None, "{id}");
    }
}

/// An account with its identity on a static site keeps its posts on the relay.
#[tokio::test]
async fn i17d_a_note_on_another_host_is_accepted_when_that_host_confirms_the_author() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(bob.key_id.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let note_id = format!("{base}/users/bob/objects/1");
    let note = serde_json::json!({
        "id": note_id, "type": "Note", "attributedTo": bob.actor_url, "content": "from the relay"
    });
    let served = note.clone();
    let server = tokio::spawn(async move {
        let app = axum::Router::new().fallback(axum::routing::get(move || {
            let served = served.clone();
            async move { axum::Json(served) }
        }));
        axum::serve(listener, app).await.ok();
    });
    let activity = claimed_note(&bob.actor_url, "Create", 1, note);
    core.post_inbox_signed(&signer, &json_body(&activity)).await;
    server.abort();
    assert!(stored_object(&core, &note_id)
        .unwrap()
        .contains("from the relay"));
    assert!(timeline_json(&core, "federated")
        .await
        .to_string()
        .contains("from the relay"));
}

#[tokio::test]
async fn i17e_a_boost_does_not_carry_the_content_of_the_note() {
    let core = TestCore::new().unwrap();
    let alice = MockActorServer::new("alice").await.unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(bob.key_id.clone());
    let object = serde_json::json!({
        "id": format!("{}/objects/90", alice.actor_url),
        "type": "Note", "attributedTo": alice.actor_url, "content": "hijacked"
    });
    let activity = claimed_note(&bob.actor_url, "Announce", 1, object);
    core.post_inbox_signed(&signer, &json_body(&activity)).await;
    let timeline = timeline_json(&core, "federated").await.to_string();
    assert!(timeline.contains("claim-1"));
    assert!(!timeline.contains("hijacked"));
}

/// A Lemmy server: its posts and comments, and 410 for the deleted ones.
async fn lemmy(
    objects: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, serde_json::Value>>>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let app = axum::Router::new().fallback(axum::routing::get(move |uri: axum::http::Uri| {
            let object = objects.lock().unwrap().get(uri.path()).cloned();
            async move {
                match object {
                    Some(serde_json::Value::Null) => Err(axum::http::StatusCode::GONE),
                    Some(object) => Ok(axum::Json(object)),
                    None => Err(axum::http::StatusCode::BAD_REQUEST),
                }
            }
        }));
        axum::serve(listener, app).await.ok();
    });
    (base, server)
}

#[tokio::test]
async fn i17f_posts_and_comments_of_a_lemmy_community_are_shown() {
    let core = TestCore::new().unwrap();
    let group = MockActorServer::new("news").await.unwrap();
    let signer = Signer::new(group.key_id.clone());
    let objects = std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
    let (base, server) = lemmy(objects.clone()).await;
    let author = format!("{base}/u/carol");
    let page = serde_json::json!({
        "id": format!("{base}/post/1"), "type": "Page", "attributedTo": author,
        "name": "The title", "content": "from its server"
    });
    let comment = serde_json::json!({
        "id": format!("{base}/comment/1"), "type": "Note", "attributedTo": author,
        "inReplyTo": page["id"], "content": "a comment"
    });
    objects.lock().unwrap().extend([
        ("/post/1".to_string(), page.clone()),
        ("/comment/1".to_string(), comment.clone()),
    ]);
    let relayed = |kind: &str, n: u32, object: serde_json::Value| {
        let inner = serde_json::json!({
            "id": format!("{base}/activities/{}/{n}", kind.to_lowercase()),
            "type": kind, "actor": author, "object": object,
        });
        json_body(&claimed_note(&group.actor_url, "Announce", n, inner))
    };
    let mut claimed = page.clone();
    claimed["content"] = "hijacked".into();
    let mut stray = comment.clone();
    stray["inReplyTo"] = format!("{base}/post/2").into();
    for body in [
        relayed("Create", 1, claimed),
        // The same post again: with other ids, as in the outbox, and as a plain boost.
        relayed("Create", 2, page.clone()),
        json_body(&claimed_note(
            &group.actor_url,
            "Announce",
            3,
            page["id"].clone(),
        )),
        relayed("Create", 4, comment.clone()),
        relayed("Like", 5, page["id"].clone()),
        relayed("Undo", 6, serde_json::json!({"type": "Like"})),
    ] {
        let resp = core.post_inbox_signed(&signer, &body).await;
        assert_eq!(resp.status(), StatusCode::ACCEPTED);
    }
    let timeline = timeline_json(&core, "federated").await;
    let mut shown: Vec<_> = timeline["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["object"]["content"].as_str().unwrap_or("?"))
        .collect();
    shown.sort();
    assert_eq!(shown, ["a comment", "from its server"]);

    let replies = |post: String| {
        let core = &core;
        async move {
            let resp = core.get(&format!("/_fedi3/note/replies?note={post}")).await;
            let page: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
            page["items"].as_array().unwrap().clone()
        }
    };
    let listed = replies(format!("{base}/post/1")).await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["type"], "Create");
    assert_eq!(listed[0]["actor"], author);
    // The community cannot move a comment under another post.
    stray["id"] = format!("{base}/comment/2").into();
    let mut real = stray.clone();
    real["inReplyTo"] = page["id"].clone();
    objects
        .lock()
        .unwrap()
        .insert("/comment/2".to_string(), real);
    core.post_inbox_signed(&signer, &relayed("Create", 7, stray))
        .await;
    assert!(replies(format!("{base}/post/2")).await.is_empty());

    // Edits and deletions are read from the server of the post.
    let mut edited = page.clone();
    edited["content"] = "second version".into();
    objects
        .lock()
        .unwrap()
        .insert("/post/1".to_string(), edited);
    core.post_inbox_signed(&signer, &relayed("Update", 8, page.clone()))
        .await;
    let timeline = timeline_json(&core, "federated").await.to_string();
    assert!(timeline.contains("second version") && !timeline.contains("from its server"));
    core.post_inbox_signed(&signer, &relayed("Delete", 9, page["id"].clone()))
        .await;
    assert!(timeline_json(&core, "federated")
        .await
        .to_string()
        .contains("second version"));
    objects
        .lock()
        .unwrap()
        .insert("/post/1".to_string(), serde_json::Value::Null);
    core.post_inbox_signed(&signer, &relayed("Delete", 10, page["id"].clone()))
        .await;
    assert!(!timeline_json(&core, "federated")
        .await
        .to_string()
        .contains("second version"));
    server.abort();
}

#[tokio::test]
async fn i13d_only_the_followed_account_can_reject_a_follow() {
    let core = TestCore::new().unwrap();
    let alice = MockActorServer::new("alice").await.unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let db = fedi3_core::social_db::SocialDb::open(core.db_path()).unwrap();
    db.set_following(
        &alice.actor_url,
        fedi3_core::social_db::FollowingStatus::Accepted,
    )
    .unwrap();
    let reject = |actor: &str| {
        serde_json::json!({
            "id": format!("{actor}/activities/reject"), "type": "Reject", "actor": actor,
            "object": {"type": "Follow", "actor": core.actor_url(), "object": alice.actor_url}
        })
    };
    let forged = json_body(&reject(&bob.actor_url));
    core.post_inbox_signed(&Signer::new(bob.key_id.clone()), &forged)
        .await;
    assert!(db.get_following_status(&alice.actor_url).unwrap().is_some());
    let real = json_body(&reject(&alice.actor_url));
    core.post_inbox_signed(&Signer::new(alice.key_id.clone()), &real)
        .await;
    assert!(db.get_following_status(&alice.actor_url).unwrap().is_none());
}

#[tokio::test]
async fn i13e_only_the_author_can_undo_a_reaction() {
    let core = TestCore::new().unwrap();
    let alice = MockActorServer::new("alice").await.unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let like = format!("{}/activities/like", alice.actor_url);
    let db = fedi3_core::social_db::SocialDb::open(core.db_path()).unwrap();
    db.upsert_reaction_with_content(&like, "Like", &alice.actor_url, "https://x.test/1", None)
        .unwrap();
    let count = || {
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM reactions WHERE reaction_id=?1",
            &[&like],
        )
    };
    assert_eq!(count(), 1);
    let undo = |actor: &str, n: u32, object: serde_json::Value| {
        json_body(&claimed_note(actor, "Undo", n, object))
    };
    let bob_signer = Signer::new(bob.key_id.clone());
    let embedded = serde_json::json!({"id": like, "type": "Like"});
    for (n, object) in [serde_json::json!(like), embedded.clone()]
        .into_iter()
        .enumerate()
    {
        core.post_inbox_signed(&bob_signer, &undo(&bob.actor_url, n as u32, object))
            .await;
        assert_eq!(count(), 1);
    }
    core.post_inbox_signed(
        &Signer::new(alice.key_id.clone()),
        &undo(&alice.actor_url, 9, embedded),
    )
    .await;
    assert_eq!(count(), 0);
}

#[tokio::test]
async fn i18_delete_of_someone_elses_note_is_ignored() {
    let core = TestCore::new().unwrap();
    let mock_a = MockActorServer::new("alice").await.unwrap();
    let mock_b = MockActorServer::new("bob").await.unwrap();
    let signer_a = Signer::new(mock_a.key_id.clone());
    let signer_b = Signer::new(mock_b.key_id.clone());
    let note_id = format!("{}/objects/9", mock_a.actor_url);
    let create = create_note(&mock_a.actor_url, &note_id, "keep me");
    assert_eq!(
        core.post_inbox_signed(&signer_a, &json_body(&create))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    let delete = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/delete-1", mock_b.actor_url),
        "type": "Delete",
        "actor": mock_b.actor_url,
        "object": note_id,
    });
    let resp = core.post_inbox_signed(&signer_b, &json_body(&delete)).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let deleted: i64 = sqlite_count(
        &core.db_path(),
        "SELECT deleted FROM objects WHERE object_id=?1",
        &[&note_id],
    );
    assert_eq!(deleted, 0);
}

#[tokio::test]
async fn i19_owner_can_delete_own_note() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let note_id = format!("{}/objects/10", mock.actor_url);
    let create = create_note(&mock.actor_url, &note_id, "delete me");
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&create))
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    let delete = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/delete-2", mock.actor_url),
        "type": "Delete",
        "actor": mock.actor_url,
        "object": note_id,
    });
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&delete))
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    let deleted: i64 = sqlite_count(
        &core.db_path(),
        "SELECT deleted FROM objects WHERE object_id=?1",
        &[&note_id],
    );
    assert_eq!(deleted, 1);
}

#[tokio::test]
async fn i23_blocked_actor_is_forbidden() {
    let mock = MockActorServer::new("bob").await.unwrap();
    let blocked = mock.actor_url.clone();
    let core = TestCore::with_config(|c| c.blocked_actors = Some(vec![blocked.clone()])).unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&create_note(
        &mock.actor_url,
        &format!("{}/objects/11", mock.actor_url),
        "blocked",
    ));
    let resp = core.post_inbox_signed(&signer, &body).await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn i27_invalid_json_is_400() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let resp = core.post_inbox_signed(&signer, b"not json").await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn o01_outbox_post_without_token_or_signature_is_401() {
    let core = TestCore::new().unwrap();
    let body = json_body(&serde_json::json!({
        "type": "Create",
        "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "object": {"type": "Note", "content": "hi"}
    }));
    let resp = TestCore::client()
        .post(core.url(&format!("/users/{}/outbox", core.username)))
        .header("Content-Type", "application/activity+json")
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn o02_outbox_post_with_internal_token_is_accepted() {
    let core = TestCore::new().unwrap();
    let body = json_body(&serde_json::json!({
        "type": "Create",
        "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [format!("{}/followers", core.actor_url())],
        "object": {"type": "Note", "content": "hello"}
    }));
    let resp = core
        .post_internal(&format!("/users/{}/outbox", core.username), &body)
        .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn o03_outbox_post_with_foreign_actor_is_forbidden() {
    let core = TestCore::new().unwrap();
    let body = json_body(&serde_json::json!({
        "type": "Create",
        "actor": "https://evil.test/users/eve",
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "object": {"type": "Note", "content": "hi"}
    }));
    let resp = core
        .post_internal(&format!("/users/{}/outbox", core.username), &body)
        .await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn o04_outbox_post_invalid_json_is_400() {
    let core = TestCore::new().unwrap();
    let resp = core
        .post_internal(&format!("/users/{}/outbox", core.username), b"{")
        .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn o05_outbox_get_returns_collection() {
    let core = TestCore::new().unwrap();
    let body = json_body(&serde_json::json!({
        "type": "Create",
        "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [format!("{}/followers", core.actor_url())],
        "object": {"type": "Note", "content": "paged"}
    }));
    assert_eq!(
        core.post_internal(&format!("/users/{}/outbox", core.username), &body)
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    let resp = TestCore::client()
        .get(core.url(&format!("/users/{}/outbox?page=true", core.username)))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let etag = resp.headers()["etag"].clone();
    let v: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
    assert_eq!(v["type"], "OrderedCollectionPage");
    assert!(!v["orderedItems"].as_array().unwrap().is_empty());

    // The relay reads the outbox every few minutes: the same posts are not sent twice.
    let read_again = || {
        TestCore::client()
            .get(core.url(&format!("/users/{}/outbox?page=true", core.username)))
            .header("If-None-Match", etag.clone())
            .send()
    };
    let unchanged = read_again().await.unwrap();
    assert_eq!(unchanged.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(unchanged.headers()["etag"], etag);
    assert!(text(unchanged).await.is_empty());
    let body = json_body(&serde_json::json!({
        "type": "Create",
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [format!("{}/followers", core.actor_url())],
        "object": {"type": "Note", "content": "another"}
    }));
    assert_eq!(
        core.post_internal(&format!("/users/{}/outbox", core.username), &body)
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    let changed = read_again().await.unwrap();
    assert_eq!(changed.status(), StatusCode::OK);
    assert!(text(changed).await.contains("another"));
}

#[tokio::test]
async fn m01_media_upload_with_token_creates_file() {
    let core = TestCore::new().unwrap();
    let png = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
        .unwrap();
    let resp = TestCore::client()
        .post(core.url(&format!("/users/{}/media", core.username)))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .header("X-Filename", "pixel.png")
        .header("Content-Type", "image/png")
        .body(png)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let v: serde_json::Value = serde_json::from_str(&text(resp).await).unwrap();
    let id = v["id"].as_str().unwrap();
    // The media codec re-encodes PNG to lossless WebP when that is smaller;
    // both extensions are valid for an accepted image upload.
    assert!(id.ends_with(".png") || id.ends_with(".webp"));
    assert!(core.data_dir.path().join("media").join(id).exists());
}

#[tokio::test]
async fn m02_media_upload_without_token_is_rejected() {
    let core = TestCore::new().unwrap();
    let resp = TestCore::client()
        .post(core.url(&format!("/users/{}/media", core.username)))
        .header("X-Filename", "pixel.png")
        .body(vec![1u8, 2, 3])
        .send()
        .await
        .unwrap();
    assert!(matches!(
        resp.status(),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ));
}

#[tokio::test]
async fn m03_media_upload_over_limit_is_413() {
    let core = TestCore::new().unwrap();
    let big = vec![0u8; 2 * 1024 * 1024];
    let resp = TestCore::client()
        .post(core.url(&format!("/users/{}/media", core.username)))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .header("X-Filename", "big.png")
        .header("Content-Type", "image/png")
        .body(big)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn m07_media_get_with_invalid_id_is_400() {
    let core = TestCore::new().unwrap();
    let resp = TestCore::client()
        .get(core.url(&format!("/users/{}/media/a..b", core.username)))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn receipt_with_foreign_actor_is_401() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&serde_json::json!({
        "activity_id": "https://example.test/activities/1",
        "actor": "https://evil.test/users/eve",
    }));
    let resp = signer
        .signed_post(&core.url("/.fedi3/receipt"), &body, SignOptions::default())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn receipt_with_valid_actor_is_ok() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&serde_json::json!({
        "activity_id": "https://example.test/activities/2",
        "actor": mock.actor_url,
    }));
    let resp = signer
        .signed_post(&core.url("/.fedi3/receipt"), &body, SignOptions::default())
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn receipt_without_digest_is_401() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let body = json_body(&serde_json::json!({"activity_id": "x"}));
    let opts = SignOptions {
        signed_headers: vec!["(request-target)".into(), "host".into(), "date".into()],
        ..Default::default()
    };
    let resp = signer
        .signed_post(&core.url("/.fedi3/receipt"), &body, opts)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn global_ingest_rejects_activity_from_foreign_origin() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let note_id = format!("{}/objects/12", mock.actor_url);
    let activity = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": "https://evil.test/activities/1",
        "type": "Create",
        "actor": mock.actor_url,
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "object": {
            "id": note_id,
            "type": "Note",
            "attributedTo": mock.actor_url,
            "content": "foreign id"
        }
    });
    let resp = core
        .post_internal("/_fedi3/global/ingest", &json_body(&activity))
        .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    assert_eq!(text(resp).await, "ignored (activity id origin)");
}

/// Sends `activity` as gossip would and returns what the core answered.
async fn gossip(core: &TestCore, activity: &serde_json::Value) -> String {
    let resp = core
        .post_internal("/_fedi3/global/ingest", &json_body(activity))
        .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    text(resp).await
}

fn in_global_feed(core: &TestCore, activity: &serde_json::Value) -> bool {
    sqlite_exists(
        &core.db_path(),
        "SELECT COUNT(*) FROM global_feed WHERE activity_id=?1",
        &[&activity["id"].as_str().unwrap()],
    )
}

#[tokio::test]
async fn global_ingest_accepts_a_post_signed_by_its_author() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let note_id = format!("{}/objects/13", mock.actor_url);
    let mut activity = create_note(&mock.actor_url, &note_id, "gossip");
    fedi3_core::post_proof::sign(
        &mut activity,
        &shared_private_pem(),
        &fedi3_core::pq::AccountKeys::derive(&[1; 2400]).unwrap(),
        &mock.key_id,
    )
    .unwrap();
    assert_eq!(gossip(&core, &activity).await, "ok");
    assert!(in_global_feed(&core, &activity));
}

#[tokio::test]
async fn global_ingest_drops_a_post_its_author_did_not_sign() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let note = |n: u32| format!("{}/objects/{n}", mock.actor_url);

    // As clients up to 0.12.16 send it, and as anyone can write it.
    let unsigned = create_note(&mock.actor_url, &note(20), "unsigned");
    assert_eq!(gossip(&core, &unsigned).await, "ignored (unsigned)");
    assert!(!in_global_feed(&core, &unsigned));

    // Signed, but not with the key of the account.
    let other_key = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    let mut forged = create_note(&mock.actor_url, &note(21), "forged");
    fedi3_core::post_proof::sign(
        &mut forged,
        &other_key,
        &fedi3_core::pq::AccountKeys::derive(&[1; 2400]).unwrap(),
        &mock.key_id,
    )
    .unwrap();
    assert_eq!(gossip(&core, &forged).await, "ignored (bad signature)");
    assert!(!in_global_feed(&core, &forged));

    // A real post, changed on the way.
    let mut changed = create_note(&mock.actor_url, &note(22), "original");
    fedi3_core::post_proof::sign(
        &mut changed,
        &shared_private_pem(),
        &fedi3_core::pq::AccountKeys::derive(&[1; 2400]).unwrap(),
        &mock.key_id,
    )
    .unwrap();
    changed["object"]["content"] = "changed".into();
    assert_eq!(gossip(&core, &changed).await, "ignored (bad signature)");
    assert!(!in_global_feed(&core, &changed));

    // The signature of one account on the post of another.
    let eve = MockActorServer::new("eve").await.unwrap();
    let mut borrowed = create_note(&mock.actor_url, &note(23), "borrowed");
    fedi3_core::post_proof::sign(
        &mut borrowed,
        &other_key,
        &fedi3_core::pq::AccountKeys::derive(&[1; 2400]).unwrap(),
        &eve.key_id,
    )
    .unwrap();
    assert_eq!(
        gossip(&core, &borrowed).await,
        "ignored (signed by another account)"
    );
    assert!(!in_global_feed(&core, &borrowed));

    // An account that signs a post carrying the name of another.
    let mut renamed = create_note(&mock.actor_url, &note(24), "renamed");
    renamed["object"]["attributedTo"] = eve.actor_url.clone().into();
    fedi3_core::post_proof::sign(
        &mut renamed,
        &shared_private_pem(),
        &fedi3_core::pq::AccountKeys::derive(&[1; 2400]).unwrap(),
        &mock.key_id,
    )
    .unwrap();
    assert_eq!(
        gossip(&core, &renamed).await,
        "ignored (object of another author)"
    );
    assert!(!in_global_feed(&core, &renamed));
}

#[tokio::test]
async fn global_ingest_drops_a_post_whose_author_has_no_key_to_show() {
    let core = TestCore::new().unwrap();
    // Nothing listens there.
    let actor = "http://127.0.0.1:9/users/ghost";
    let mut activity = create_note(actor, &format!("{actor}/objects/1"), "ghost");
    let key = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    fedi3_core::post_proof::sign(
        &mut activity,
        &key,
        &fedi3_core::pq::AccountKeys::derive(&[1; 2400]).unwrap(),
        &format!("{actor}#main-key"),
    )
    .unwrap();
    assert_eq!(
        gossip(&core, &activity).await,
        "ignored (author key not found)"
    );
    assert!(!in_global_feed(&core, &activity));
}

#[tokio::test]
async fn empty_internal_token_is_generated_and_does_not_allow_anonymous_access() {
    let core = TestCore::with_config(|cfg| {
        cfg.internal_token = Some("   ".to_string());
    })
    .unwrap();
    let response = TestCore::client()
        .get(core.url("/_fedi3/chat/threads"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn device_sync_requires_digest_and_all_signed_request_headers() {
    let core = TestCore::new().unwrap();
    let private =
        std::fs::read_to_string(core.data_dir.path().join("identity_private_key.pem")).unwrap();
    let uri: http::Uri = core.url("/.fedi3/device/outbox").parse().unwrap();
    for signed in [
        vec!["date"],
        vec!["(request-target)", "host", "date"],
        vec!["(request-target)", "host", "date", "digest"],
    ] {
        let mut headers = http::HeaderMap::new();
        headers.insert("Host", format!("127.0.0.1:{}", core.port).parse().unwrap());
        fedi3_core::http_sig::sign_request_rsa_sha256(
            &private,
            &format!("{}#main-key", core.actor_url()),
            &http::Method::GET,
            &uri,
            &mut headers,
            &[],
            &signed,
        )
        .unwrap();
        let response = TestCore::client()
            .get(uri.to_string())
            .headers(headers)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            if signed.len() == 4 {
                StatusCode::OK
            } else {
                StatusCode::UNAUTHORIZED
            }
        );
    }
}

// ---------------------------------------------------------------------------
// Edit/Delete persistence: a refresh must never resurrect stale content.
// ---------------------------------------------------------------------------

async fn timeline_json(core: &TestCore, kind: &str) -> serde_json::Value {
    let resp = core.get(&format!("/_fedi3/timeline/{kind}")).await;
    assert_eq!(resp.status(), StatusCode::OK);
    serde_json::from_str(&text(resp).await).unwrap()
}

async fn outbox_page_json(core: &TestCore) -> serde_json::Value {
    let resp = TestCore::client()
        .get(core.url(&format!("/users/{}/outbox?page=true", core.username)))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    serde_json::from_str(&text(resp).await).unwrap()
}

fn activity_note_id(activity: &serde_json::Value) -> String {
    let obj = &activity["object"];
    obj["id"]
        .as_str()
        .or_else(|| obj["object"]["id"].as_str())
        .unwrap_or("")
        .to_string()
}

#[tokio::test]
async fn i20_remote_edit_is_reflected_after_timeline_refresh() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let note_id = format!("{}/objects/20", mock.actor_url);
    let create = create_note(&mock.actor_url, &note_id, "original content");
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&create))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    let update = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/update-20", mock.actor_url),
        "type": "Update",
        "actor": mock.actor_url,
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [format!("{}/followers", mock.actor_url)],
        "object": {
            "id": note_id,
            "type": "Note",
            "attributedTo": mock.actor_url,
            "content": "edited content",
            "published": "2026-01-01T00:00:00Z",
            "to": ["https://www.w3.org/ns/activitystreams#Public"],
            "cc": [format!("{}/followers", mock.actor_url)]
        }
    });
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&update))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    let timeline = timeline_json(&core, "federated").await;
    let matches: Vec<_> = timeline["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| activity_note_id(a) == note_id)
        .collect();
    assert_eq!(matches.len(), 1, "edit must not duplicate the post");
    assert!(matches[0]["object"]["content"]
        .as_str()
        .unwrap()
        .contains("edited content"));
    assert_eq!(matches[0]["object"]["published"], "2026-01-01T00:00:00Z");

    let stored: String = {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.query_row(
            "SELECT CAST(object_json AS TEXT) FROM objects WHERE object_id=?1",
            rusqlite::params![note_id],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert!(stored.contains("edited content"));
    assert!(!stored.contains("original content"));
}

#[tokio::test]
async fn i21_remote_delete_stays_deleted_even_if_a_create_is_replayed() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let note_id = format!("{}/objects/21", mock.actor_url);
    let create = create_note(&mock.actor_url, &note_id, "delete me");
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&create))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    let delete = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/delete-21", mock.actor_url),
        "type": "Delete",
        "actor": mock.actor_url,
        "object": {
            "id": note_id,
            "type": "Tombstone",
            "formerType": "Note",
            "deleted": "2026-01-02T00:00:00Z"
        }
    });
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&delete))
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT deleted FROM objects WHERE object_id=?1",
            &[&note_id]
        ),
        1
    );

    // A legacy outbox replay can re-send the old Create with a different activity id.
    let mut replay = create.clone();
    replay["id"] = serde_json::json!(format!("{}/statuses/21-replay", mock.actor_url));
    replay["object"]["content"] = serde_json::json!("delete me");
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&replay))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    let timeline = timeline_json(&core, "federated").await;
    assert!(
        timeline["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| activity_note_id(a) != note_id),
        "a deleted post must not reappear after a refresh"
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT deleted FROM objects WHERE object_id=?1",
            &[&note_id]
        ),
        1,
        "Delete is terminal: a replayed Create must not clear the tombstone"
    );
}

#[tokio::test]
async fn an_edit_takes_away_the_warning_the_media_and_the_old_hashtags() {
    let core = TestCore::new().unwrap();
    let outbox = format!("/users/{}/outbox", core.username);
    let public = "https://www.w3.org/ns/activitystreams#Public";
    let create = serde_json::json!({
        "type": "Create", "actor": core.actor_url(), "to": [public],
        "object": {
            "type": "Note", "content": "about #cats", "summary": "careful", "sensitive": true,
            "attachment": [{"type": "Image", "mediaType": "image/png", "url": "https://a.test/1.png"}],
        }
    });
    let sent = core.post_internal(&outbox, &json_body(&create)).await;
    assert_eq!(sent.status(), StatusCode::ACCEPTED);
    let page = outbox_page_json(&core).await;
    let before = &page["orderedItems"][0]["object"];
    assert_eq!(before["tag"][0]["name"], "#cats");

    let update = serde_json::json!({
        "type": "Update", "actor": core.actor_url(), "to": [public],
        "object": {
            "type": "Note", "id": before["id"], "content": "<p>about #dogs</p>",
            "summary": "", "sensitive": false, "attachment": [],
        }
    });
    let sent = core.post_internal(&outbox, &json_body(&update)).await;
    assert_eq!(sent.status(), StatusCode::ACCEPTED);
    let page = outbox_page_json(&core).await;
    let after = &page["orderedItems"][0]["object"];
    let content = after["content"].as_str().unwrap();
    assert!(content.starts_with("<p>about <a "), "{content}");
    assert!(content.ends_with(">#dogs</a></p>"), "{content}");
    assert_eq!(after["summary"], "");
    assert_eq!(after["sensitive"], false);
    assert_eq!(after["attachment"], serde_json::json!([]));
    assert_eq!(after["tag"].as_array().unwrap().len(), 1, "{after}");
    assert_eq!(after["tag"][0]["name"], "#dogs");
    assert!(after.get("source").is_none(), "{after}");
}

#[tokio::test]
async fn o06_local_edit_and_delete_are_reflected_in_outbox_and_timeline() {
    let core = TestCore::new().unwrap();
    let followers = format!("{}/followers", core.actor_url());
    let create = serde_json::json!({
        "type": "Create",
        "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [followers],
        "object": {"type": "Note", "content": "first version"}
    });
    assert_eq!(
        core.post_internal(
            &format!("/users/{}/outbox", core.username),
            &json_body(&create)
        )
        .await
        .status(),
        StatusCode::ACCEPTED
    );

    let page = outbox_page_json(&core).await;
    let items = page["orderedItems"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    let object_id = items[0]["object"]["id"].as_str().unwrap().to_string();
    let published = items[0]["object"]["published"]
        .as_str()
        .unwrap()
        .to_string();

    let update = serde_json::json!({
        "type": "Update",
        "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [followers],
        "object": {"id": object_id, "type": "Note", "content": "second version"}
    });
    assert_eq!(
        core.post_internal(
            &format!("/users/{}/outbox", core.username),
            &json_body(&update)
        )
        .await
        .status(),
        StatusCode::ACCEPTED
    );

    let page = outbox_page_json(&core).await;
    let items = page["orderedItems"].as_array().unwrap();
    let posts: Vec<_> = items
        .iter()
        .filter(|a| activity_note_id(a) == object_id)
        .collect();
    assert_eq!(posts.len(), 1, "the edit must replace the original post");
    assert!(posts[0]["object"]["content"]
        .as_str()
        .unwrap()
        .contains("second version"));
    assert_eq!(posts[0]["object"]["published"], published);
    assert!(items
        .iter()
        .all(|a| a["type"] == "Create" || a["type"] == "Announce"));

    let timeline = timeline_json(&core, "home").await;
    let posts: Vec<_> = timeline["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| activity_note_id(a) == object_id)
        .collect();
    assert_eq!(posts.len(), 1);
    assert!(posts[0]["object"]["content"]
        .as_str()
        .unwrap()
        .contains("second version"));

    let delete = serde_json::json!({
        "type": "Delete",
        "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [followers],
        "object": {
            "id": object_id,
            "type": "Tombstone",
            "formerType": "Note",
            "deleted": "2026-01-03T00:00:00Z"
        }
    });
    assert_eq!(
        core.post_internal(
            &format!("/users/{}/outbox", core.username),
            &json_body(&delete)
        )
        .await
        .status(),
        StatusCode::ACCEPTED
    );

    let page = outbox_page_json(&core).await;
    assert!(
        page["orderedItems"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| activity_note_id(a) != object_id),
        "a deleted local post must disappear from the profile outbox"
    );

    let timeline = timeline_json(&core, "home").await;
    assert!(
        timeline["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| activity_note_id(a) != object_id),
        "a deleted local post must disappear from the timeline"
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT deleted FROM objects WHERE object_id=?1",
            &[&object_id]
        ),
        1
    );
}

#[tokio::test]
async fn i09b_an_activity_cannot_take_the_place_of_another() {
    let core = TestCore::new().unwrap();
    let alice = MockActorServer::new("alice").await.unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let note = |author: &str| {
        serde_json::json!({
            "id": format!("{author}/objects/91"), "type": "Note", "attributedTo": author,
            "content": "hello", "to": "https://www.w3.org/ns/activitystreams#Public"
        })
    };
    let real = claimed_note(&alice.actor_url, "Create", 91, note(&alice.actor_url));
    let mut early = claimed_note(&bob.actor_url, "Create", 91, note(&bob.actor_url));
    early["id"] = real["id"].clone();
    let bob_signer = Signer::new(bob.key_id.clone());
    let alice_signer = Signer::new(alice.key_id.clone());
    for _ in 0..2 {
        core.post_inbox_signed(&bob_signer, &json_body(&early))
            .await;
        core.post_inbox_signed(&alice_signer, &json_body(&real))
            .await;
    }
    let timeline = timeline_json(&core, "federated").await;
    let items = timeline["items"].as_array().unwrap();
    for author in [&alice.actor_url, &bob.actor_url] {
        let count = items.iter().filter(|v| v["actor"] == **author).count();
        assert_eq!(count, 1, "{author}: {timeline}");
    }
}

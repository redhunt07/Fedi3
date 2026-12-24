/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Remote access to the client API: client tokens, scopes, revocation, rotation and CORS,
//! exercised against a real core.

mod common;

use common::*;
use reqwest::StatusCode;
use serde_json::{json, Value};

async fn internal_post(core: &TestCore, path: &str, body: Value) -> reqwest::Response {
    TestCore::client()
        .post(core.url(path))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn issue(core: &TestCore, name: &str, scopes: &[&str]) -> (String, String) {
    let resp = internal_post(
        core,
        "/_fedi3/client/tokens",
        json!({"name": name, "scopes": scopes}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    assert_eq!(resp.headers()["cache-control"], "no-store");
    let v: Value = resp.json().await.unwrap();
    (
        v["token"].as_str().unwrap().to_string(),
        v["id"].as_str().unwrap().to_string(),
    )
}

fn bearer(
    core: &TestCore,
    method: reqwest::Method,
    path: &str,
    token: &str,
) -> reqwest::RequestBuilder {
    TestCore::client()
        .request(method, core.url(path))
        .header("Authorization", format!("Bearer {token}"))
}

#[tokio::test]
async fn client_token_lifecycle_scopes_and_allowlist() {
    let core = TestCore::new().unwrap();
    let (read_token, read_id) = issue(&core, "reader", &["read"]).await;
    let (rw_token, rw_id) = issue(&core, "web", &["read", "write"]).await;

    // Session introspection works with any valid token and never returns the secret.
    let resp = bearer(
        &core,
        reqwest::Method::GET,
        "/_fedi3/client/session",
        &read_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let v: Value = resp.json().await.unwrap();
    assert_eq!(v["auth"], "client_token");
    assert_eq!(v["token"]["id"], read_id);
    assert_eq!(v["token"]["scopes"], json!(["read"]));
    // The secret may contain the separator too.
    let secret = read_token.strip_prefix(&format!("f3c_{read_id}_")).unwrap();
    assert!(!v.to_string().contains(secret));

    // Read scope reaches read endpoints.
    let resp = bearer(
        &core,
        reqwest::Method::GET,
        "/_fedi3/timeline/home",
        &read_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Read scope cannot write.
    let resp = bearer(&core, reqwest::Method::POST, "/_fedi3/blocks", &read_token)
        .json(&json!({"domains": [], "actors": []}))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    assert!(resp.headers()["www-authenticate"]
        .to_str()
        .unwrap()
        .contains("insufficient_scope"));

    // Internal-only endpoints stay closed to every client token.
    for path in [
        "/_fedi3/identity/export",
        "/_fedi3/client/tokens",
        "/_fedi3/client/cors",
        "/_fedi3/net/metrics",
        "/_fedi3/audit/recent",
    ] {
        let resp = bearer(&core, reqwest::Method::GET, path, &rw_token)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{path}");
    }
    let resp = bearer(
        &core,
        reqwest::Method::POST,
        "/_fedi3/client/tokens",
        &rw_token,
    )
    .json(&json!({"name": "escalate", "scopes": ["write"]}))
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Public routes ignore the token instead of failing.
    let resp = bearer(
        &core,
        reqwest::Method::GET,
        &format!("/users/{}", core.username),
        &read_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // A bad secret is 401 with a Bearer challenge.
    let forged = format!("f3c_{read_id}_{}", "x".repeat(43));
    let resp = bearer(
        &core,
        reqwest::Method::GET,
        "/_fedi3/timeline/home",
        &forged,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert!(resp.headers()["www-authenticate"]
        .to_str()
        .unwrap()
        .contains("invalid_token"));

    // Rotation: old secret dies, new one works.
    let resp = internal_post(
        &core,
        &format!("/_fedi3/client/tokens/{rw_id}/rotate"),
        json!({}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let rotated: Value = resp.json().await.unwrap();
    let new_token = rotated["token"].as_str().unwrap().to_string();
    let old = bearer(
        &core,
        reqwest::Method::GET,
        "/_fedi3/timeline/home",
        &rw_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(old.status(), StatusCode::UNAUTHORIZED);
    let new = bearer(
        &core,
        reqwest::Method::GET,
        "/_fedi3/timeline/home",
        &new_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(new.status(), StatusCode::OK);

    // Owner revocation.
    let resp = internal_post(
        &core,
        &format!("/_fedi3/client/tokens/{read_id}/revoke"),
        json!({}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = bearer(
        &core,
        reqwest::Method::GET,
        "/_fedi3/timeline/home",
        &read_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Self-revocation (logout).
    let resp = bearer(
        &core,
        reqwest::Method::POST,
        "/_fedi3/client/session/revoke",
        &new_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = bearer(
        &core,
        reqwest::Method::GET,
        "/_fedi3/client/session",
        &new_token,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // The owner's list shows both revoked tokens, without secrets.
    let resp = core.get("/_fedi3/client/tokens").await;
    let list: Value = resp.json().await.unwrap();
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|t| t["revoked_at_ms"].is_i64()));
    assert!(items.iter().all(|t| t.get("token").is_none()));
}

#[tokio::test]
async fn cors_allowlist_controls_browser_access() {
    let core = TestCore::new().unwrap();
    let (token, _) = issue(&core, "browser", &["read"]).await;
    let origin = "https://web.example";

    // No origin allowed yet: preflight refused, no CORS headers on responses.
    let preflight = |o: &'static str, method: &'static str, headers: &'static str| {
        TestCore::client()
            .request(reqwest::Method::OPTIONS, core.url("/_fedi3/timeline/home"))
            .header("Origin", o)
            .header("Access-Control-Request-Method", method)
            .header("Access-Control-Request-Headers", headers)
            .send()
    };
    let resp = preflight(origin, "GET", "authorization").await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let resp = internal_post(
        &core,
        "/_fedi3/client/cors",
        json!({"origins": ["https://web.example/"]}),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let v: Value = resp.json().await.unwrap();
    assert_eq!(v["origins"], json!(["https://web.example"]));
    let resp = internal_post(&core, "/_fedi3/client/cors", json!({"origins": ["*"]})).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    let resp = preflight(origin, "GET", "authorization").await.unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert_eq!(resp.headers()["access-control-allow-origin"], origin);
    let allow_headers = resp.headers()["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .to_ascii_lowercase();
    assert!(allow_headers.contains("authorization"));
    assert!(!allow_headers.contains("x-fedi3-internal"));

    // The internal token header can never be requested by a page.
    let resp = preflight(origin, "GET", "x-fedi3-internal").await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    // Other origins stay refused.
    let resp = preflight("https://evil.example", "GET", "authorization")
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Actual request from the allowed origin carries the CORS headers.
    let resp = bearer(&core, reqwest::Method::GET, "/_fedi3/timeline/home", &token)
        .header("Origin", origin)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()["access-control-allow-origin"], origin);

    // Internal-only routes never get CORS headers, even from an allowed origin.
    let resp = TestCore::client()
        .get(core.url("/_fedi3/identity/export"))
        .header("Origin", origin)
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .send()
        .await
        .unwrap();
    assert!(resp.headers().get("access-control-allow-origin").is_none());
}

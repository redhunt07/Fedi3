/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The administration endpoints that the web panel and `relayctl` use: the panel
//! itself, the browser session, the user filters, the runtime settings, the queues,
//! the analytics and the live log.

mod common;

use common::TestRelay;
use serde_json::{json, Value};

fn user_token() -> String {
    "user-token-0123456789abcdef".to_string()
}

impl TestRelay {
    async fn put_json_with(
        &self,
        path: &str,
        body: &Value,
        headers: &[(&str, &str)],
    ) -> reqwest::Response {
        let mut req = self
            .client
            .put(format!("{}{path}", self.base_url()))
            .json(body);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        req.send().await.unwrap()
    }
}

#[tokio::test]
async fn the_panel_and_its_assets_are_served_with_a_strict_policy() {
    let relay = TestRelay::start().await;

    let page = relay.get("/admin").await;
    assert_eq!(page.status(), 200);
    assert_eq!(page.headers()["content-type"], "text/html; charset=utf-8");
    let csp = page.headers()["content-security-policy"].to_str().unwrap();
    assert!(csp.contains("default-src 'none'"), "{csp}");
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    // The page holds no data of its own; it is safe without a token.
    assert!(page.text().await.unwrap().contains("<!doctype html>"));

    for (name, content_type) in [
        ("app.js", "text/javascript; charset=utf-8"),
        ("style.css", "text/css; charset=utf-8"),
        ("texts.js", "text/javascript; charset=utf-8"),
        ("charts.js", "text/javascript; charset=utf-8"),
    ] {
        let asset = relay.get(&format!("/admin/assets/{name}")).await;
        assert_eq!(asset.status(), 200, "{name}");
        assert_eq!(asset.headers()["content-type"], content_type, "{name}");
    }
    assert_eq!(relay.get("/admin/assets/secrets.env").await.status(), 404);
}

/// The cookie alone is not enough: a request also needs the header that only the
/// panel's own script sends, so another site cannot ride on the cookie.
#[tokio::test]
async fn a_browser_session_needs_the_panel_header() {
    let relay = TestRelay::start().await;

    let anonymous = relay.post_json("/admin/session", &json!({})).await;
    assert_eq!(anonymous.status(), 401);

    let login = relay
        .post_json_with(
            "/admin/session",
            &json!({}),
            &[("Authorization", &relay.admin_bearer())],
        )
        .await;
    assert_eq!(login.status(), 200);
    let set_cookie = login.headers()["set-cookie"].to_str().unwrap().to_string();
    assert!(set_cookie.contains("fedi3_admin="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(set_cookie.contains("Path=/admin"));
    let cookie = set_cookie.split(';').next().unwrap().to_string();

    let without_header = relay.get_with("/admin/users", &[("Cookie", &cookie)]).await;
    assert_eq!(without_header.status(), 401);

    let with_header = relay
        .get_with(
            "/admin/users",
            &[("Cookie", &cookie), ("X-Fedi3-Admin", "1")],
        )
        .await;
    assert_eq!(with_header.status(), 200);
}

#[tokio::test]
async fn the_user_list_filters_sorts_and_counts() {
    let relay = TestRelay::start().await;
    relay.register("alice", &user_token()).await;
    relay.register("bob", &user_token()).await;
    let admin = relay.admin_bearer();

    let all = relay
        .get_with("/admin/users", &[("Authorization", &admin)])
        .await;
    assert_eq!(all.status(), 200);
    assert_eq!(all.headers()["x-total-count"], "2");

    let filtered = relay
        .get_with("/admin/users?q=ali", &[("Authorization", &admin)])
        .await;
    assert_eq!(filtered.headers()["x-total-count"], "1");
    let rows: Value = filtered.json().await.unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["username"], "alice");
    assert_eq!(rows[0]["disabled"], false);

    // An account the admin creates reports its token exactly once.
    let created = relay
        .post_json_with(
            "/admin/users",
            &json!({ "username": "carol" }),
            &[("Authorization", &admin)],
        )
        .await;
    assert_eq!(created.status(), 201);
    let body: Value = created.json().await.unwrap();
    assert!(body["token"].as_str().is_some_and(|t| t.len() >= 16));

    relay
        .post_json_with(
            "/admin/users/bob/disable",
            &json!({}),
            &[("Authorization", &admin)],
        )
        .await;
    let disabled = relay
        .get_with("/admin/users?status=disabled", &[("Authorization", &admin)])
        .await;
    let rows: Value = disabled.json().await.unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["username"], "bob");
}

/// Turning registrations off at runtime takes effect without a restart, and the
/// setting the panel reads back matches.
#[tokio::test]
async fn the_registration_switch_takes_effect_at_runtime() {
    let relay = TestRelay::start().await;
    let admin = relay.admin_bearer();

    let before: Value = relay
        .get_with("/admin/settings", &[("Authorization", &admin)])
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(before["allow_self_register"]["value"], true);

    let put = relay
        .put_json_with(
            "/admin/settings",
            &json!({ "allow_self_register": false }),
            &[("Authorization", &admin)],
        )
        .await;
    assert_eq!(put.status(), 200);

    assert_eq!(relay.register("mallory", &user_token()).await.status(), 401);

    let after: Value = relay
        .get_with("/admin/settings", &[("Authorization", &admin)])
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(after["allow_self_register"]["value"], false);

    // Back to the value from the environment.
    relay
        .put_json_with(
            "/admin/settings",
            &json!({ "allow_self_register": null }),
            &[("Authorization", &admin)],
        )
        .await;
    assert_eq!(relay.register("mallory", &user_token()).await.status(), 201);
}

#[tokio::test]
async fn analytics_overview_and_diagnostics_answer() {
    let relay = TestRelay::start().await;
    let admin = relay.admin_bearer();

    let analytics: Value = relay
        .get_with("/admin/analytics?hours=24", &[("Authorization", &admin)])
        .await
        .json()
        .await
        .unwrap();
    assert!(analytics["step_ms"].as_i64().unwrap() > 0);
    assert!(!analytics["times_ms"].as_array().unwrap().is_empty());
    assert!(analytics["series"]["requests"].is_array());

    let overview: Value = relay
        .get_with("/admin/overview", &[("Authorization", &admin)])
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(overview["registrations_open"], true);

    let diagnostics: Value = relay
        .get_with("/admin/diagnostics", &[("Authorization", &admin)])
        .await
        .json()
        .await
        .unwrap();
    let checks = diagnostics["checks"].as_array().unwrap();
    assert!(!checks.is_empty());
    assert!(checks
        .iter()
        .all(|c| c["status"].is_string() && c["title"].is_string()));
}

#[tokio::test]
async fn the_log_is_captured_and_its_level_can_be_raised() {
    let relay = TestRelay::start().await;
    let admin = relay.admin_bearer();

    let logs: Value = relay
        .get_with("/admin/logs?limit=50", &[("Authorization", &admin)])
        .await
        .json()
        .await
        .unwrap();
    assert!(logs["last"].is_number());
    assert!(logs["lines"].is_array());

    let raised = relay
        .put_json_with(
            "/admin/logs/level",
            &json!({ "level": "debug", "minutes": 1 }),
            &[("Authorization", &admin)],
        )
        .await;
    assert_eq!(raised.status(), 200);
}

#[tokio::test]
async fn the_new_endpoints_refuse_a_wrong_token() {
    let relay = TestRelay::start().await;
    for path in [
        "/admin/overview",
        "/admin/analytics",
        "/admin/settings",
        "/admin/logs",
    ] {
        let bad = relay
            .get_with(path, &[("Authorization", "Bearer wrong-token")])
            .await;
        assert_eq!(bad.status(), 401, "{path}");
        assert_eq!(relay.get(path).await.status(), 401, "{path} without token");
    }
}

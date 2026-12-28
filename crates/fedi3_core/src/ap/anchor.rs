/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Identity on the user's own domain: the documents to publish there and the
//! check that the published copies are the right ones.
use super::*;

/// Where the last check of the configured anchor is kept.
pub(crate) const ANCHOR_CHECK_META: &str = "anchor_check_json";

const MAX_DOCUMENT_BYTES: usize = 256 * 1024;

/// `https://host[:port]` of an anchor, or `None` when the value cannot be one.
pub fn normalize_anchor_base(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_end_matches('/');
    let uri: Uri = raw.parse().ok()?;
    let scheme = uri.scheme_str()?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let authority = uri.authority()?.as_str();
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if !matches!(uri.path(), "" | "/") || uri.query().is_some() {
        return None;
    }
    Some(format!("{scheme}://{}", authority.to_ascii_lowercase()))
}

/// The configuration as it would be with the identity on `base`.
fn config_on_anchor(state: &ApState, base: Option<&str>) -> ApConfig {
    let mut cfg = crate::account_sync::effective_config(state);
    if let Some(base) = base {
        cfg.anchor_actor_url = Some(base.to_string());
    }
    cfg
}

/// `GET /_fedi3/anchor[?base=https://alice.example]`: the two documents to
/// publish. With `base` they are built for a domain that is not active yet, so
/// the files can be online before the identity moves there.
pub(super) fn anchor_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let candidate = match req.uri().query().and_then(|q| query_text(q, "base")) {
        Some(raw) => match normalize_anchor_base(&raw) {
            Some(base) => Some(base),
            None => return simple(StatusCode::BAD_REQUEST, "invalid base"),
        },
        None => None,
    };
    let cfg = config_on_anchor(state, candidate.as_deref());
    let (actor, webfinger) = anchor_documents(&cfg);
    let body = serde_json::json!({
        "base": cfg.anchor_actor_url,
        "actor": actor,
        "webfinger": webfinger,
        "actor_path": format!("users/{}", cfg.username),
        "webfinger_path": ".well-known/webfinger",
    });
    (
        StatusCode::OK,
        [("Content-Type", "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

/// One published document compared with the one this account expects.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AnchorCheck {
    /// `webfinger` or `actor`.
    pub document: String,
    pub url: String,
    pub ok: bool,
    /// Machine code the app translates: `ok`, `unreachable`, `http_status`,
    /// `not_json`, `wrong_content_type`, `subject_mismatch`, `link_mismatch`,
    /// `id_mismatch`, `key_mismatch`, `stale_inbox`.
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AnchorReport {
    pub base: String,
    pub ok: bool,
    pub checks: Vec<AnchorCheck>,
    pub checked_ms: i64,
}

/// What a fetch of a published document gave back.
pub(crate) struct Fetched {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

fn check(document: &str, url: &str, code: &str, detail: Option<String>) -> AnchorCheck {
    AnchorCheck {
        document: document.to_string(),
        url: url.to_string(),
        ok: code == "ok",
        code: code.to_string(),
        detail,
    }
}

fn is_activity_content_type(content_type: &str) -> bool {
    let media = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    media == "application/activity+json" || media == "application/ld+json"
}

/// Compares the published WebFinger with the expected one.
pub(crate) fn check_webfinger(
    url: &str,
    fetched: std::result::Result<Fetched, String>,
    expected: &Value,
) -> AnchorCheck {
    let fetched = match fetched {
        Ok(v) => v,
        Err(e) => return check("webfinger", url, "unreachable", Some(e)),
    };
    if fetched.status != 200 {
        return check(
            "webfinger",
            url,
            "http_status",
            Some(fetched.status.to_string()),
        );
    }
    let Ok(doc) = serde_json::from_slice::<Value>(&fetched.body) else {
        return check("webfinger", url, "not_json", None);
    };
    if doc.get("subject").and_then(Value::as_str) != expected.get("subject").and_then(Value::as_str)
    {
        return check(
            "webfinger",
            url,
            "subject_mismatch",
            doc.get("subject")
                .and_then(Value::as_str)
                .map(str::to_string),
        );
    }
    let expected_href = expected["links"][0]["href"].as_str().unwrap_or_default();
    let has_self = doc
        .get("links")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|l| {
            l.get("rel").and_then(Value::as_str) == Some("self")
                && l.get("href").and_then(Value::as_str) == Some(expected_href)
        });
    if !has_self {
        return check("webfinger", url, "link_mismatch", None);
    }
    check("webfinger", url, "ok", None)
}

/// Compares the published actor with the expected one. Only what other servers
/// need to reach and trust the account is compared: the name or the avatar may
/// lag behind without breaking anything.
pub(crate) fn check_actor(
    url: &str,
    fetched: std::result::Result<Fetched, String>,
    expected: &Value,
) -> AnchorCheck {
    let fetched = match fetched {
        Ok(v) => v,
        Err(e) => return check("actor", url, "unreachable", Some(e)),
    };
    if fetched.status != 200 {
        return check(
            "actor",
            url,
            "http_status",
            Some(fetched.status.to_string()),
        );
    }
    let Ok(doc) = serde_json::from_slice::<Value>(&fetched.body) else {
        return check("actor", url, "not_json", None);
    };
    // Mastodon and others refuse an actor that is not served as ActivityPub.
    if !is_activity_content_type(&fetched.content_type) {
        return check(
            "actor",
            url,
            "wrong_content_type",
            Some(fetched.content_type.clone()),
        );
    }
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    if text(&doc, "id") != text(expected, "id") {
        return check("actor", url, "id_mismatch", text(&doc, "id"));
    }
    let pem = |v: &Value| {
        v["publicKey"]["publicKeyPem"]
            .as_str()
            .map(|s| s.split_whitespace().collect::<String>())
    };
    if pem(&doc) != pem(expected) || doc["publicKey"]["id"] != expected["publicKey"]["id"] {
        return check("actor", url, "key_mismatch", None);
    }
    // After a change of relay the published copy still points at the old one.
    if text(&doc, "inbox") != text(expected, "inbox")
        || text(&doc, "outbox") != text(expected, "outbox")
    {
        return check("actor", url, "stale_inbox", text(&doc, "inbox"));
    }
    check("actor", url, "ok", None)
}

async fn fetch_document(
    http: &reqwest::Client,
    url: &str,
    accept: &str,
) -> std::result::Result<Fetched, String> {
    let mut resp = http
        .get(url)
        .header("Accept", accept)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    let status = resp.status().as_u16();
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let mut body = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| e.without_url().to_string())?
    {
        if body.len() + chunk.len() > MAX_DOCUMENT_BYTES {
            return Err("document too large".to_string());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Fetched {
        status,
        content_type,
        body,
    })
}

/// Downloads the two documents from `base` and compares them with the ones this
/// account would publish there.
pub async fn verify_anchor(state: &ApState, base: &str) -> AnchorReport {
    let cfg = config_on_anchor(state, Some(base));
    let (actor, webfinger) = anchor_documents(&cfg);
    let subject = webfinger["subject"].as_str().unwrap_or_default();
    let webfinger_url = format!(
        "{base}/.well-known/webfinger?resource={}",
        urlencoding::encode(subject)
    );
    let actor_url = actor["id"].as_str().unwrap_or_default().to_string();
    let (wf, ac) = tokio::join!(
        fetch_document(
            &state.http,
            &webfinger_url,
            "application/jrd+json, application/json"
        ),
        fetch_document(&state.http, &actor_url, "application/activity+json"),
    );
    let checks = vec![
        check_webfinger(&webfinger_url, wf, &webfinger),
        check_actor(&actor_url, ac, &actor),
    ];
    AnchorReport {
        base: base.to_string(),
        ok: checks.iter().all(|c| c.ok),
        checks,
        checked_ms: now_ms(),
    }
}

/// Checks the configured anchor and keeps the result for the status screen.
pub async fn verify_configured_anchor(state: &ApState) -> Option<AnchorReport> {
    let base = state
        .cfg
        .anchor_actor_url
        .as_deref()
        .and_then(normalize_anchor_base)?;
    let report = verify_anchor(state, &base).await;
    if let Ok(json) = serde_json::to_string(&report) {
        let _ = state.social.set_local_meta(ANCHOR_CHECK_META, &json);
    }
    Some(report)
}

/// The last stored check, when it is about the anchor configured now.
pub(crate) fn stored_anchor_report(state: &ApState) -> Option<AnchorReport> {
    let base = state
        .cfg
        .anchor_actor_url
        .as_deref()
        .and_then(normalize_anchor_base)?;
    let raw = state.social.get_local_meta(ANCHOR_CHECK_META).ok()??;
    serde_json::from_str::<AnchorReport>(&raw)
        .ok()
        .filter(|r| r.base == base)
}

/// `GET /_fedi3/anchor/verify[?base=…]`: with `base` checks a domain that is
/// not active yet, without it the configured one.
pub(super) async fn anchor_verify_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let report = match req.uri().query().and_then(|q| query_text(q, "base")) {
        Some(raw) => match normalize_anchor_base(&raw) {
            Some(base) => verify_anchor(state, &base).await,
            None => return simple(StatusCode::BAD_REQUEST, "invalid base"),
        },
        None => match verify_configured_anchor(state).await {
            Some(report) => report,
            None => return simple(StatusCode::NOT_FOUND, "no anchor configured"),
        },
    };
    axum::Json(report).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetched(content_type: &str, body: Value) -> std::result::Result<Fetched, String> {
        Ok(Fetched {
            status: 200,
            content_type: content_type.to_string(),
            body: serde_json::to_vec(&body).unwrap(),
        })
    }

    fn expected_actor() -> Value {
        serde_json::json!({
            "id": "https://alice.test/users/alice",
            "inbox": "https://relay.test/users/alice/inbox",
            "outbox": "https://relay.test/users/alice/outbox",
            "publicKey": {
                "id": "https://alice.test/users/alice#main-key",
                "publicKeyPem": "-----BEGIN PUBLIC KEY-----\nAAA\n-----END PUBLIC KEY-----\n"
            }
        })
    }

    #[test]
    fn anchor_base_is_an_origin_only() {
        assert_eq!(
            normalize_anchor_base(" https://Alice.Example/ ").as_deref(),
            Some("https://alice.example")
        );
        assert_eq!(
            normalize_anchor_base("http://localhost:8080").as_deref(),
            Some("http://localhost:8080")
        );
        for bad in [
            "",
            "alice.example",
            "ftp://alice.example",
            "https://alice.example/users/alice",
            "https://alice.example?x=1",
            "https://user@alice.example",
        ] {
            assert_eq!(normalize_anchor_base(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_matching_actor_passes() {
        let c = check_actor(
            "u",
            fetched("application/activity+json; charset=utf-8", expected_actor()),
            &expected_actor(),
        );
        assert!(c.ok, "{c:?}");
    }

    #[test]
    fn the_key_may_be_wrapped_differently() {
        let mut published = expected_actor();
        published["publicKey"]["publicKeyPem"] =
            "-----BEGIN PUBLIC KEY-----\r\nAAA\r\n-----END PUBLIC KEY-----".into();
        let c = check_actor(
            "u",
            fetched("application/ld+json", published),
            &expected_actor(),
        );
        assert!(c.ok, "{c:?}");
    }

    #[test]
    fn an_actor_served_as_plain_file_is_refused() {
        let c = check_actor(
            "u",
            fetched("application/octet-stream", expected_actor()),
            &expected_actor(),
        );
        assert_eq!(c.code, "wrong_content_type");
    }

    #[test]
    fn an_actor_of_the_old_relay_is_stale() {
        let mut published = expected_actor();
        published["inbox"] = "https://old.test/users/alice/inbox".into();
        let c = check_actor(
            "u",
            fetched("application/activity+json", published),
            &expected_actor(),
        );
        assert_eq!(c.code, "stale_inbox");
    }

    #[test]
    fn another_key_or_id_is_refused() {
        let mut published = expected_actor();
        published["publicKey"]["publicKeyPem"] = "other".into();
        let c = check_actor(
            "u",
            fetched("application/activity+json", published),
            &expected_actor(),
        );
        assert_eq!(c.code, "key_mismatch");

        let mut published = expected_actor();
        published["id"] = "https://evil.test/users/alice".into();
        let c = check_actor(
            "u",
            fetched("application/activity+json", published),
            &expected_actor(),
        );
        assert_eq!(c.code, "id_mismatch");
    }

    #[test]
    fn missing_documents_are_reported() {
        let c = check_actor("u", Err("dns".into()), &expected_actor());
        assert_eq!(c.code, "unreachable");
        let c = check_actor(
            "u",
            Ok(Fetched {
                status: 404,
                content_type: String::new(),
                body: Vec::new(),
            }),
            &expected_actor(),
        );
        assert_eq!(
            (c.code.as_str(), c.detail.as_deref()),
            ("http_status", Some("404"))
        );
        let c = check_webfinger(
            "u",
            Ok(Fetched {
                status: 200,
                content_type: "text/html".into(),
                body: b"<html>".to_vec(),
            }),
            &serde_json::json!({}),
        );
        assert_eq!(c.code, "not_json");
    }

    #[test]
    fn webfinger_must_name_the_account_and_the_actor() {
        let expected = serde_json::json!({
            "subject": "acct:alice@alice.test",
            "links": [{"rel": "self", "type": "application/activity+json",
                       "href": "https://alice.test/users/alice"}]
        });
        assert!(
            check_webfinger(
                "u",
                fetched("application/json", expected.clone()),
                &expected
            )
            .ok
        );

        let mut other = expected.clone();
        other["subject"] = "acct:bob@alice.test".into();
        assert_eq!(
            check_webfinger("u", fetched("application/json", other), &expected).code,
            "subject_mismatch"
        );

        let mut other = expected.clone();
        other["links"][0]["href"] = "https://relay.test/users/alice".into();
        assert_eq!(
            check_webfinger("u", fetched("application/json", other), &expected).code,
            "link_mismatch"
        );
    }
}

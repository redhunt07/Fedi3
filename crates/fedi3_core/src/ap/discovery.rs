/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! WebFinger, host-meta, NodeInfo and the anchor documents.
use super::*;

#[derive(Serialize)]
pub(super) struct Webfinger {
    pub(super) subject: String,
    pub(super) links: Vec<WebfingerLink>,
}

#[derive(Serialize)]
pub(super) struct WebfingerLink {
    pub(super) rel: String,
    #[serde(rename = "type")]
    pub(super) ty: String,
    pub(super) href: String,
}

pub(super) fn nodeinfo_links(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let body = serde_json::json!({
      "links": [{
        "rel": "http://nodeinfo.diaspora.software/ns/schema/2.0",
        "href": format!("{base}/nodeinfo/2.0")
      }]
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

pub(super) fn nodeinfo_2_0(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let body = serde_json::json!({
      "version": "2.0",
      "software": { "name": "fedi3", "version": env!("CARGO_PKG_VERSION") },
      "protocols": ["activitypub"],
      "services": { "inbound": [], "outbound": [] },
      "openRegistrations": false,
      "usage": { "users": { "total": 1 } },
      "metadata": {
        "nodeName": "Fedi3",
        "actor": format!("{base}/users/{}", cfg.username),
      }
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

pub(super) fn host_meta(cfg: &ApConfig) -> Response<Body> {
    // Minimal host-meta for LRDD/WebFinger discovery.
    let base = cfg.public_base_url.trim_end_matches('/');
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<XRD xmlns="http://docs.oasis-open.org/ns/xri/xrd-1.0">
  <Link rel="lrdd" type="application/jrd+json" template="{base}/.well-known/webfinger?resource={{uri}}"/>
</XRD>"#
    );
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/xrd+xml; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        xml,
    )
        .into_response()
}

pub(super) fn host_meta_json(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let body = serde_json::json!({
      "links": [{
        "rel": "lrdd",
        "type": "application/jrd+json",
        "template": format!("{base}/.well-known/webfinger?resource={{uri}}")
      }]
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

pub(super) fn well_known_links(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let actor = format!("{base}/users/{}", cfg.username);
    let body = serde_json::json!({
      "links": [
        {
          "rel": "lrdd",
          "type": "application/jrd+json",
          "template": format!("{base}/.well-known/webfinger?resource={{uri}}")
        },
        {
          "rel": "self",
          "type": "application/activity+json",
          "href": actor
        },
        {
          "rel": "http://nodeinfo.diaspora.software/ns/schema/2.0",
          "href": format!("{base}/nodeinfo/2.0")
        }
      ]
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

/// Canonical actor URL: the identity anchor when configured, otherwise the relay base.
pub fn canonical_actor_url(cfg: &ApConfig) -> String {
    match cfg
        .anchor_actor_url
        .as_deref()
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())
    {
        Some(anchor) => format!("{anchor}/users/{}", cfg.username),
        None => format!(
            "{}/users/{}",
            cfg.public_base_url.trim_end_matches('/'),
            cfg.username
        ),
    }
}

pub(super) fn webfinger(cfg: &ApConfig, req: Request<Body>) -> Response<Body> {
    let resource = req
        .uri()
        .query()
        .and_then(|q| q.split('&').find(|p| p.starts_with("resource=")))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();

    let actor_url = canonical_actor_url(cfg);
    let canonical_domain = cfg
        .anchor_actor_url
        .as_deref()
        .and_then(|u| u.parse::<http::Uri>().ok())
        .and_then(|u| u.host().map(|h| h.to_string()))
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| cfg.domain.clone());
    let expected_acct = format!("acct:{}@{}", cfg.username, canonical_domain);

    if resource.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing resource");
    }

    // Respond only for our local user; tolerate `acct:` with different domain in dev,
    // but always require matching username.
    let mut ok = false;
    if resource == expected_acct {
        ok = true;
    } else if resource == actor_url {
        ok = true;
    } else if let Some(rest) = resource.strip_prefix("acct:") {
        if let Some((user, _domain)) = rest.split_once('@') {
            ok = user == cfg.username;
        }
    }
    if !ok {
        return simple(StatusCode::NOT_FOUND, "not found");
    }

    let body = Webfinger {
        subject: expected_acct,
        links: vec![
            WebfingerLink {
                rel: "self".to_string(),
                ty: "application/activity+json".to_string(),
                href: actor_url,
            },
            WebfingerLink {
                rel: "http://webfinger.net/rel/profile-page".to_string(),
                ty: "text/html".to_string(),
                href: format!(
                    "{}/users/{}",
                    cfg.public_base_url.trim_end_matches('/'),
                    cfg.username
                ),
            },
        ],
    };

    jrd(StatusCode::OK, &body)
}

/// Public anchor documents: the static actor + WebFinger pair a user can host on a cheap
/// static domain so that the identity does not belong to the relay operator.
pub fn anchor_documents(cfg: &ApConfig) -> (Value, Value) {
    let actor = serde_json::to_value(build_local_actor(cfg)).unwrap_or(Value::Null);
    let actor_url = canonical_actor_url(cfg);
    let domain = actor_url
        .parse::<http::Uri>()
        .ok()
        .and_then(|u| u.host().map(|h| h.to_string()))
        .unwrap_or_else(|| cfg.domain.clone());
    let webfinger = serde_json::json!({
        "subject": format!("acct:{}@{}", cfg.username, domain),
        "links": [{
            "rel": "self",
            "type": "application/activity+json",
            "href": actor_url
        }]
    });
    (actor, webfinger)
}

pub(super) fn anchor_get(state: &ApState) -> Response<Body> {
    let (actor, webfinger) = anchor_documents(&state.cfg);
    let body = serde_json::json!({"actor": actor, "webfinger": webfinger});
    (
        StatusCode::OK,
        [("Content-Type", "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! WebFinger, host-meta and NodeInfo.
use super::*;

#[derive(Debug, Deserialize)]
pub(super) struct WebfingerQuery {
    pub(super) resource: Option<String>,
}

#[derive(serde::Serialize)]
pub(super) struct NodeInfoLinks {
    pub(super) links: Vec<NodeInfoLink>,
}

#[derive(serde::Serialize)]
pub(super) struct NodeInfoLink {
    pub(super) rel: String,
    pub(super) href: String,
}

#[allow(non_snake_case)]
#[derive(serde::Serialize)]
pub(super) struct NodeInfo2 {
    pub(super) version: String,
    pub(super) software: NodeInfoSoftware,
    pub(super) protocols: Vec<String>,
    pub(super) services: NodeInfoServices,
    pub(super) openRegistrations: bool,
    pub(super) usage: NodeInfoUsage,
    pub(super) metadata: serde_json::Value,
}

#[derive(serde::Serialize)]
pub(super) struct NodeInfoSoftware {
    pub(super) name: String,
    pub(super) version: String,
}

#[derive(serde::Serialize)]
pub(super) struct NodeInfoServices {
    pub(super) inbound: Vec<String>,
    pub(super) outbound: Vec<String>,
}

#[derive(serde::Serialize)]
pub(super) struct NodeInfoUsage {
    pub(super) users: NodeInfoUsers,
}

#[derive(serde::Serialize)]
pub(super) struct NodeInfoUsers {
    pub(super) total: u64,
}

pub(super) async fn webfinger(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    Query(q): Query<WebfingerQuery>,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &Method::GET,
        "/.well-known/webfinger",
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }
    // Reject requests whose Host is outside the configured base domain instead
    // of echoing it back in `subject`/`href` (M-03 / RW-02).
    if !host_allowed_for_cfg(&state.cfg, &authority_from_headers(&headers)) {
        return (StatusCode::MISDIRECTED_REQUEST, "invalid host").into_response();
    }
    let Some(resource) = q.resource else {
        return (StatusCode::BAD_REQUEST, "missing resource").into_response();
    };

    let acct = resource.strip_prefix("acct:").unwrap_or(&resource);
    let user = acct.split('@').next().unwrap_or("").to_string();
    if user.is_empty() {
        return (StatusCode::BAD_REQUEST, "invalid resource").into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let db = state.db.clone();
    let enabled = db.is_user_enabled(&user).await.unwrap_or(false);
    let moved = db.get_user_move(&user).await.ok().flatten().is_some();
    drop(db);
    if !enabled && !moved {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let mut actor_url = format!("{scheme}://{host}/users/{user}");
    {
        let db = state.db.clone();
        let cached = db.get_actor_cache(&user).await.ok().flatten();
        drop(db);
        if let Some(anchor) = anchor_actor_id(&state, &user, cached.as_deref()) {
            actor_url = anchor;
        }
    }
    let body = serde_json::json!({
      "subject": format!("acct:{user}@{host}"),
      "links": [{
        "rel": "self",
        "type": "application/activity+json",
        "href": actor_url
      }]
    });

    (
        StatusCode::OK,
        [("Content-Type", "application/jrd+json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

pub(super) async fn host_meta(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &Method::GET,
        "/.well-known/host-meta",
        None,
    ) {
        return resp.into_response();
    }
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let template = format!("{scheme}://{host}/.well-known/webfinger?resource={{uri}}");
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<XRD xmlns="http://docs.oasis-open.org/ns/xri/xrd-1.0">
  <Link rel="lrdd" type="application/xrd+xml" template="{template}"/>
</XRD>
"#
    );
    (
        StatusCode::OK,
        [("Content-Type", "application/xrd+xml; charset=utf-8")],
        body,
    )
        .into_response()
}

pub(super) async fn nodeinfo_links(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &Method::GET,
        "/.well-known/nodeinfo",
        None,
    ) {
        return resp.into_response();
    }
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let href = format!("{scheme}://{host}/nodeinfo/2.0");
    axum::Json(NodeInfoLinks {
        links: vec![NodeInfoLink {
            rel: "http://nodeinfo.diaspora.software/ns/schema/2.0".to_string(),
            href,
        }],
    })
    .into_response()
}

pub(super) async fn nodeinfo_2(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let total_users = {
        let db = state.db.clone();
        db.count_users().await.unwrap_or(0)
    };
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);

    axum::Json(NodeInfo2 {
        version: "2.0".to_string(),
        // Directory crawlers (FediDB, fediverse.observer) group servers by
        // software.name. Report the project name, not the internal binary
        // name, or the relay shows up as an unknown "fedi3-relay" product.
        software: NodeInfoSoftware {
            name: "fedi3".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        },
        protocols: vec!["activitypub".to_string()],
        services: NodeInfoServices {
            inbound: vec![],
            outbound: vec![],
        },
        openRegistrations: state.cfg.allow_self_register.get(),
        usage: NodeInfoUsage {
            users: NodeInfoUsers { total: total_users },
        },
        metadata: serde_json::json!({
            "nodeName": "Fedi3 relay",
            "nodeType": "relay",
            "repository": "https://github.com/redhunt07/Fedi3",
            "homepage": format!("{scheme}://{host}/"),
        }),
    })
}

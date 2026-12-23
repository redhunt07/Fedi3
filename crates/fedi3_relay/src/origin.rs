/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Public addresses of the relay and of its users.
use super::*;

pub(super) fn relay_self_base(cfg: &RelayConfig) -> String {
    if let Some(public_url) = cfg.public_url.as_ref() {
        return public_url.trim_end_matches('/').to_string();
    }
    let ip = cfg.bind.ip();
    let host = if ip.is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        ip.to_string()
    };
    format!("http://{}:{}", host, cfg.bind.port())
}

pub(super) fn origin_host(url: &str) -> Option<String> {
    url.parse::<http::Uri>().ok()?.host().map(|h| h.to_string())
}

pub(super) fn origin_of(url: &str) -> Option<String> {
    let u = url.parse::<http::Uri>().ok()?;
    let scheme = u.scheme_str()?;
    let host = u.host()?;
    Some(match u.port_u16() {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

/// Canonical actor id of a local user when it lives on a different origin (identity anchor).
pub(super) fn anchor_actor_id(
    state: &AppState,
    user: &str,
    cached_json: Option<&str>,
) -> Option<String> {
    let json = cached_json?;
    let (actor_id, _) = extract_actor_ids_from_json(json);
    let actor_id = actor_id?;
    let relay_origin = origin_of(&user_base_url(&state.cfg, user));
    let self_origin = origin_of(&relay_self_base(&state.cfg));
    let actor_origin = origin_of(&actor_id);
    if actor_origin != relay_origin && actor_origin != self_origin {
        Some(actor_id)
    } else {
        None
    }
}

pub(super) fn user_base_url(cfg: &RelayConfig, user: &str) -> String {
    if let Some(base_domain) = cfg.base_domain.as_ref() {
        let scheme = cfg
            .public_url
            .as_ref()
            .and_then(|u| u.parse::<http::Uri>().ok())
            .and_then(|u| u.scheme_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "https".to_string());
        return format!("{scheme}://{}.{}", user, base_domain);
    }
    relay_self_base(cfg)
}

pub(super) fn user_base_template(cfg: &RelayConfig) -> String {
    if let Some(base_domain) = cfg.base_domain.as_ref() {
        let scheme = cfg
            .public_url
            .as_ref()
            .and_then(|u| u.parse::<http::Uri>().ok())
            .and_then(|u| u.scheme_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "https".to_string());
        return format!("{scheme}://{{user}}.{base_domain}");
    }
    relay_self_base(cfg)
}

pub(super) fn normalize_host(host: String) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

pub(super) fn user_from_host(cfg: &RelayConfig, headers: &HeaderMap) -> Option<String> {
    let base = cfg.base_domain.as_ref()?;
    let host = headers.get("Host")?.to_str().ok()?;
    let host = normalize_host(host.split(':').next().unwrap_or(host).to_string());

    // Expect: <user>.<base_domain>
    let suffix = format!(".{base}");
    if !host.ends_with(&suffix) {
        return None;
    }
    let prefix = host.strip_suffix(&suffix)?;
    if prefix.is_empty() || prefix.contains('.') {
        return None;
    }
    let user = prefix.to_string();
    if is_valid_username(&user) {
        Some(user)
    } else {
        None
    }
}

pub(super) fn host_only(headers: &HeaderMap) -> &str {
    headers
        .get("Host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost")
        .split(':')
        .next()
        .unwrap_or("localhost")
}

/// Full Host authority including an explicit port (M-04).
pub(super) fn authority_from_headers(headers: &HeaderMap) -> String {
    headers
        .get("Host")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "localhost".to_string())
}

pub(super) fn split_authority(authority: &str) -> (String, Option<String>) {
    let authority = authority.trim().trim_end_matches('.').to_ascii_lowercase();
    if let Some(rest) = authority.strip_prefix('[') {
        // [ipv6]:port
        if let Some((host, port)) = rest.split_once("]:") {
            return (format!("[{host}]"), Some(port.to_string()));
        }
        return (authority, None);
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (host.to_string(), Some(port.to_string()))
        }
        _ => (authority, None),
    }
}

pub(super) fn host_without_port(authority: &str) -> String {
    split_authority(authority)
        .0
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string()
}

/// Normalized `scheme://authority` used for canonical comparisons; default
/// ports are dropped so `http://host` and `http://host:80` compare equal.
pub(super) fn normalized_origin(scheme: &str, authority: &str) -> String {
    let (host, port) = split_authority(authority);
    let scheme = scheme.trim().to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => Some("80".to_string()),
        "https" => Some("443".to_string()),
        _ => None,
    };
    match port {
        Some(p) if Some(&p) == default_port.as_ref() => format!("{scheme}://{host}"),
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    }
}

/// M-03: in host-routing mode only `base_domain` and its subdomains are
/// accepted, so a spoofed `Host: evil.example` cannot leak into actor URLs.
pub(super) fn host_allowed_for_cfg(cfg: &RelayConfig, authority: &str) -> bool {
    let Some(base) = cfg.base_domain.as_deref() else {
        return true;
    };
    let host = host_without_port(authority);
    host == base || host.ends_with(&format!(".{base}"))
}

pub(super) fn actor_stub_json(username: &str, base_template: &str) -> serde_json::Value {
    let base = base_template
        .replace("{user}", username)
        .trim_end_matches('/')
        .to_string();
    let id = if base.contains("/users/") {
        base.clone()
    } else {
        format!("{base}/users/{username}")
    };
    let inbox = format!("{base}/inbox");
    let outbox = format!("{base}/users/{username}/outbox");
    serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": id,
      "type": "Person",
      "preferredUsername": username,
      "inbox": inbox,
      "outbox": outbox,
    })
}

pub(super) fn actor_stub_from_actor_url(
    username: &str,
    actor_url: &str,
    fallback_base: &str,
) -> serde_json::Value {
    if actor_url.trim().is_empty() {
        return actor_stub_json(username, fallback_base);
    }
    serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": actor_url.trim(),
      "type": "Person",
      "preferredUsername": username,
    })
}

pub(super) fn origin_for_links_with_cfg(
    cfg: &RelayConfig,
    headers: &HeaderMap,
) -> (String, String) {
    let scheme = scheme_from_headers(headers).to_string();
    let authority = authority_from_headers(headers);
    if cfg.base_domain.is_some() {
        if host_allowed_for_cfg(cfg, &authority) {
            return (scheme, authority);
        }
        // Invalid Host: derive the origin from the configured canonical URL
        // instead of trusting the client-supplied header (M-03).
        if let Some((s, h)) = canonical_origin(cfg) {
            return (s, h);
        }
        return (scheme, cfg.base_domain.clone().unwrap_or(authority));
    }
    if let Some((s, h)) = canonical_origin(cfg) {
        return (s, h);
    }
    (scheme, authority)
}

pub(super) fn canonical_origin(cfg: &RelayConfig) -> Option<(String, String)> {
    let public_url = cfg.public_url.as_ref()?;
    let uri: http::Uri = public_url.parse().ok()?;
    let scheme = uri.scheme_str()?.to_string();
    let authority = uri.authority()?.as_str().to_string();
    Some((scheme, authority))
}

pub(super) fn maybe_redirect_canonical(
    cfg: &RelayConfig,
    headers: &HeaderMap,
    method: &Method,
    path: &str,
    raw_query: Option<&str>,
) -> Option<Response> {
    // Never redirect non-idempotent requests: POST inbox signatures would break.
    if *method != Method::GET && *method != Method::HEAD {
        return None;
    }
    // Only enforce canonical origin in path-based mode.
    if cfg.base_domain.is_some() {
        return None;
    }
    let (canon_scheme, canon_authority) = canonical_origin(cfg)?;

    let cur_scheme = scheme_from_headers(headers);
    let cur_authority = authority_from_headers(headers);
    // Compare the full authority, including an explicit port: comparing only
    // the hostname made `http://localhost:8787` redirect to itself forever (M-04).
    if normalized_origin(cur_scheme, &cur_authority)
        == normalized_origin(&canon_scheme, &canon_authority)
    {
        return None;
    }

    let qs = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    let location = format!("{canon_scheme}://{canon_authority}{path}{qs}");
    Some((StatusCode::PERMANENT_REDIRECT, [("Location", location)], "").into_response())
}

pub(super) fn scheme_from_headers(headers: &HeaderMap) -> &str {
    if let Some(v) = headers
        .get("X-Forwarded-Proto")
        .and_then(|v| v.to_str().ok())
    {
        if v.eq_ignore_ascii_case("https") {
            return "https";
        }
        if v.eq_ignore_ascii_case("http") {
            return "http";
        }
    }
    if let Some(v) = headers.get("Forwarded").and_then(|v| v.to_str().ok()) {
        // Forwarded: for=...;proto=https;host=...
        let lower = v.to_ascii_lowercase();
        if lower.contains("proto=https") {
            return "https";
        }
    }
    "http"
}

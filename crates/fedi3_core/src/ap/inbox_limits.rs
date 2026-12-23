/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Request limits and quotas of the inbox.
use super::*;

pub(super) fn client_ip_from_request(parts: &http::request::Parts) -> Option<String> {
    if let Some(axum::extract::ConnectInfo(peer)) = parts
        .extensions
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
    {
        return Some(peer.ip().to_string());
    }
    parts.extensions.get::<AuthenticatedRelayForward>()?;
    // The relay/Caddy appends the observed sender; an attacker-controlled prefix
    // must not select the limiter bucket. P2P requests have no trusted marker.
    parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next_back())
        .or_else(|| parts.headers.get("x-real-ip").and_then(|v| v.to_str().ok()))
        .and_then(|v| v.trim().parse::<std::net::IpAddr>().ok())
        .map(|ip| ip.to_string())
}

pub(super) async fn inbox_rate_limit(
    state: &ApState,
    key_id: &str,
    bytes: u64,
) -> Result<(), Response<Body>> {
    let limits = state.inbox_limits.clone();
    rate_limit_with(
        state,
        key_id,
        bytes,
        limits.max_reqs_per_min,
        limits.max_bytes_per_min,
    )
    .await
}

/// Shared fixed-window limiter. Media uploads are single, large requests from the
/// local app, so they get their own key namespace and a much bigger byte budget
/// than small federated inbox activities.
pub(super) async fn rate_limit_with(
    state: &ApState,
    key_id: &str,
    bytes: u64,
    max_reqs_per_min: u32,
    max_bytes_per_min: u64,
) -> Result<(), Response<Body>> {
    let now = now_ms();
    let mut guard = state.inbox_limiter.lock().await;
    let st = guard.entry(key_id.to_string()).or_default();
    if now.saturating_sub(st.window_start_ms) >= 60_000 {
        st.window_start_ms = now;
        st.reqs = 0;
        st.bytes = 0;
    }
    if st.reqs.saturating_add(1) > max_reqs_per_min.max(1) {
        return Err(simple(StatusCode::TOO_MANY_REQUESTS, "rate limited"));
    }
    if st.bytes.saturating_add(bytes) > max_bytes_per_min.max(1024) {
        return Err(simple(StatusCode::TOO_MANY_REQUESTS, "rate limited"));
    }
    st.reqs = st.reqs.saturating_add(1);
    st.bytes = st.bytes.saturating_add(bytes);
    // H-47: hard cap with eviction. A flood of unique keys in the window cannot grow the map
    // beyond the cap because the retain alone may remove nothing.
    const MAX_LIMITER_ENTRIES: usize = 50_000;
    if guard.len() > MAX_LIMITER_ENTRIES {
        guard.retain(|_, v| now.saturating_sub(v.window_start_ms) < 10 * 60_000);
        if guard.len() > MAX_LIMITER_ENTRIES {
            let overflow = guard.len() - MAX_LIMITER_ENTRIES;
            let victims: Vec<String> = guard.keys().take(overflow).cloned().collect();
            for k in victims {
                guard.remove(&k);
            }
        }
    }
    Ok(())
}

pub(super) fn inbox_quota_limit(
    state: &ApState,
    key: &str,
    bytes: u64,
) -> Result<(), Response<Body>> {
    let limits = state.inbox_limits.clone();
    let window_ms: i64 = 24 * 3600 * 1000;
    let ok = state
        .social
        .bump_inbox_quota(
            key,
            window_ms,
            limits.max_reqs_per_day,
            limits.max_bytes_per_day,
            bytes,
        )
        .unwrap_or(true);
    if !ok {
        return Err(simple(StatusCode::TOO_MANY_REQUESTS, "rate limited"));
    }
    Ok(())
}

pub(super) fn short_hash(s: &str) -> String {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(s.as_bytes());
    hex::encode(&h.finalize()[..8])
}

pub(super) fn abuse_key_for_key_id(key_id: &str) -> String {
    format!("key:{}", short_hash(key_id))
}

pub(super) fn abuse_key_for_actor(actor_url: &str) -> String {
    format!("actor:{}", short_hash(actor_url))
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Public statistics and live status.
use super::*;

// The live snapshot is polled by every visitor: cache the serialized body for a
// few seconds so a busy landing page cannot turn into a database load test.
pub(super) static LIVE_CACHE: OnceLock<Mutex<(Instant, String)>> = OnceLock::new();

pub(super) const LIVE_CACHE_TTL: Duration = Duration::from_secs(5);

pub(super) const LIVE_RATE_LIMIT_PER_MIN: u32 = 600;

pub(super) async fn relay_stats(
    State(state): State<AppState>,
    Query(q): Query<RelayTelemetryQuery>,
) -> impl IntoResponse {
    let _ = q;
    let telemetry = match build_self_telemetry(&state).await {
        Ok(t) => t,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response()
        }
    };
    axum::Json(telemetry).into_response()
}

/// Public aggregate snapshot for the landing page animation.
///
/// Everything here is a count or a process-wide byte counter: no usernames, no
/// peer ids, no per-account data. Counters reset on restart, so clients must
/// treat a decrease as a restart instead of negative traffic.
pub(super) async fn relay_live(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "live",
            LIVE_RATE_LIMIT_PER_MIN,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let cache =
        LIVE_CACHE.get_or_init(|| Mutex::new((Instant::now() - LIVE_CACHE_TTL, String::new())));
    {
        let guard = cache.lock().await;
        if !guard.1.is_empty() && guard.0.elapsed() < LIVE_CACHE_TTL {
            return live_response(guard.1.clone());
        }
    }

    let now = now_ms();
    let online_users = state.tunnels.read().await.len() as u64;
    let online_peers = online_peer_sessions(&*state.peer_sessions.read().await, now).len() as u64;
    let peers_seen_cutoff_ms = now.saturating_sub(30 * 24 * 3600 * 1000);

    let (total_users, peers_seen, known_peers, relay_rows) = {
        let db = state.db.clone();
        let total_users = db.count_users_total().await.unwrap_or(0);
        let peers_seen = db
            .count_peers_seen_since(peers_seen_cutoff_ms)
            .await
            .unwrap_or(0);
        let known_peers = db
            .list_peer_directory("", 500)
            .await
            .map(|v| v.len() as u64)
            .unwrap_or(0);
        let relay_rows = db.list_relays(200).await.unwrap_or_default();
        (total_users, peers_seen, known_peers, relay_rows)
    };

    // A relay that synced within three mesh intervals is reachable; below that
    // it is shown as offline instead of pretending the mesh is complete.
    let online_window_secs = state.cfg.peer_sync_secs.saturating_mul(3).max(300);
    let online_window_ms = (online_window_secs as i64) * 1000;
    let self_url = state
        .cfg
        .public_url
        .as_deref()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();

    let mut relays_online = 0u64;
    let mut relays_offline = 0u64;
    let mut items = Vec::new();
    for (url, base_domain, last_seen_ms, _, _) in relay_rows {
        if url.trim_end_matches('/') == self_url {
            continue;
        }
        let online = last_seen_ms > 0 && last_seen_ms >= now.saturating_sub(online_window_ms);
        if online {
            relays_online += 1;
        } else {
            relays_offline += 1;
        }
        items.push(serde_json::json!({
            "url": url,
            "base_domain": base_domain,
            "last_seen_ms": last_seen_ms,
            "online": online,
        }));
    }

    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let uptime_secs = STARTED_AT
        .get()
        .map(|started| started.elapsed().as_secs())
        .unwrap_or(0);

    let body = serde_json::json!({
        "relay_url": format!("{scheme}://{host}"),
        "timestamp_ms": now,
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_secs": uptime_secs,
        "users": { "online": online_users, "total": total_users },
        "peers": {
            "online": online_peers,
            "seen_30d": peers_seen,
            "known": known_peers,
        },
        "relays": {
            "online": relays_online,
            "offline": relays_offline,
            "total": relays_online + relays_offline,
            "items": items,
        },
        "mesh": {
            "sync_secs": state.cfg.peer_sync_secs,
            "max_hops": state.cfg.peer_max_hops,
            "online_window_secs": online_window_secs,
        },
        "traffic": {
            "forward_requests": FORWARD_REQUESTS.load(Ordering::Relaxed),
            "tunnel_request_bytes": TUNNEL_REQUEST_BYTES.load(Ordering::Relaxed),
            "tunnel_response_bytes": TUNNEL_RESPONSE_BYTES.load(Ordering::Relaxed),
            "fetch_requests": FETCH_REQUESTS.load(Ordering::Relaxed),
            "fetch_bytes": FETCH_BYTES.load(Ordering::Relaxed),
        },
    });

    let body = body.to_string();
    {
        let mut guard = cache.lock().await;
        *guard = (Instant::now(), body.clone());
    }
    live_response(body)
}

pub(super) fn live_response(body: String) -> Response {
    (
        StatusCode::OK,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_TYPE, "application/json"),
        ],
        body,
    )
        .into_response()
}

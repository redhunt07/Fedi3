/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Health, metrics and power mode.
use super::*;

/// Internal: switches the background polling profile. The Flutter client uses
/// the FFI call on mobile; this endpoint keeps the same control available to
/// desktop builds and to integration tests.
pub(super) async fn power_set(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let raw = parts
        .uri
        .query()
        .unwrap_or_default()
        .split('&')
        .find_map(|kv| kv.strip_prefix("mode="))
        .unwrap_or_default();
    let Some(mode) = crate::power::parse_mode(raw) else {
        return simple(
            StatusCode::BAD_REQUEST,
            "mode must be foreground, background or doze",
        );
    };
    crate::power::set_mode(mode);
    simple(StatusCode::OK, "ok")
}

pub(super) async fn net_metrics_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let queue_stats = state.queue.stats().await.ok();
    let db_ok = state.social.health_check().is_ok();
    let mut snapshot = state.net.snapshot_json();
    if let Value::Object(map) = &mut snapshot {
        if let Some(stats) = queue_stats {
            map.insert(
                "queue".to_string(),
                serde_json::json!({
                    "pending": stats.pending,
                    "delivered": stats.delivered,
                    "dead": stats.dead
                }),
            );
        }
        map.insert("db".to_string(), serde_json::json!({ "ok": db_ok }));
        map.insert(
            "p2p_config".to_string(),
            serde_json::json!({
                "peer_id": state.cfg.p2p_peer_id,
                "peer_addrs": state.cfg.p2p_peer_addrs,
            }),
        );
        if let Some(Value::Object(relay)) = map.get_mut("relay") {
            relay.insert(
                "base_url".to_string(),
                serde_json::json!(state.cfg.relay_base_url),
            );
        } else {
            map.insert(
                "relay".to_string(),
                serde_json::json!({
                    "base_url": state.cfg.relay_base_url,
                }),
            );
        }
    }
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        snapshot.to_string(),
    )
        .into_response()
}

pub(super) async fn net_metrics_prom(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let queue_stats = state.queue.stats().await.ok();
    let db_ok = state.social.health_check().is_ok();
    let net = &state.net;
    let mut out = String::new();
    out.push_str("# TYPE fedi3_core_relay_connected gauge\n");
    out.push_str(&format!(
        "fedi3_core_relay_connected {}\n",
        if net.relay_connected.load(Ordering::Relaxed) {
            1
        } else {
            0
        }
    ));
    out.push_str("# TYPE fedi3_core_relay_rx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_relay_rx_bytes {}\n",
        net.relay_rx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_relay_tx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_relay_tx_bytes {}\n",
        net.relay_tx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_relay_rtt_ms gauge\n");
    out.push_str(&format!(
        "fedi3_core_relay_rtt_ms {}\n",
        net.relay_rtt_ema_ms.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_enabled gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_enabled {}\n",
        if net.p2p_enabled.load(Ordering::Relaxed) {
            1
        } else {
            0
        }
    ));
    out.push_str("# TYPE fedi3_core_p2p_connected_peers gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_connected_peers {}\n",
        net.p2p_connected_peers.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_active_peers gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_active_peers {}\n",
        net.p2p_active_peers.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_rx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_p2p_rx_bytes {}\n",
        net.p2p_rx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_tx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_p2p_tx_bytes {}\n",
        net.p2p_tx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_rtt_ms gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_rtt_ms {}\n",
        net.p2p_rtt_ema_ms.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_webrtc_active_peers gauge\n");
    out.push_str(&format!(
        "fedi3_core_webrtc_active_peers {}\n",
        net.webrtc_active_peers.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_webrtc_rx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_webrtc_rx_bytes {}\n",
        net.webrtc_rx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_webrtc_tx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_webrtc_tx_bytes {}\n",
        net.webrtc_tx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_http_timeouts counter\n");
    out.push_str(&format!(
        "fedi3_core_http_timeouts {}\n",
        net.http_timeouts.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_http_errors counter\n");
    out.push_str(&format!(
        "fedi3_core_http_errors {}\n",
        net.http_errors.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_auth_failures counter\n");
    out.push_str(&format!(
        "fedi3_core_auth_failures {}\n",
        net.auth_failures.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_rate_limit_hits counter\n");
    out.push_str(&format!(
        "fedi3_core_rate_limit_hits {}\n",
        net.rate_limit_hits.load(Ordering::Relaxed)
    ));
    if let Some(stats) = queue_stats {
        out.push_str("# TYPE fedi3_core_queue_pending gauge\n");
        out.push_str(&format!("fedi3_core_queue_pending {}\n", stats.pending));
        out.push_str("# TYPE fedi3_core_queue_delivered counter\n");
        out.push_str(&format!("fedi3_core_queue_delivered {}\n", stats.delivered));
        out.push_str("# TYPE fedi3_core_queue_dead counter\n");
        out.push_str(&format!("fedi3_core_queue_dead {}\n", stats.dead));
    }
    out.push_str("# TYPE fedi3_core_chat_direct_total counter\n");
    out.push_str(&format!(
        "fedi3_core_chat_direct_total {}\n",
        net.chat_direct_total.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_chat_relay_total counter\n");
    out.push_str(&format!(
        "fedi3_core_chat_relay_total {}\n",
        net.chat_relay_total.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_chat_queued_total counter\n");
    out.push_str(&format!(
        "fedi3_core_chat_queued_total {}\n",
        net.chat_queued_total.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_db_ok gauge\n");
    out.push_str(&format!("fedi3_core_db_ok {}\n", if db_ok { 1 } else { 0 }));
    (
        StatusCode::OK,
        [
            ("Content-Type", "text/plain; version=0.0.4"),
            ("Cache-Control", "no-store"),
        ],
        out,
    )
        .into_response()
}

pub(super) async fn core_health(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let db_ok = state.social.health_check().is_ok();
    let queue_stats = state.queue.stats().await.ok();
    let net = &state.net;
    let body = serde_json::json!({
        "ok": db_ok,
        "db": { "ok": db_ok },
        "queue": queue_stats.map(|s| serde_json::json!({
            "pending": s.pending,
            "delivered": s.delivered,
            "dead": s.dead,
        })),
        "relay": {
            "connected": net.relay_connected.load(Ordering::Relaxed),
            "rtt_ms": net.relay_rtt_ema_ms.load(Ordering::Relaxed),
        },
        "p2p": {
            "enabled": net.p2p_enabled.load(Ordering::Relaxed),
            "connected_peers": net.p2p_connected_peers.load(Ordering::Relaxed),
        },
        "webrtc": {
            "sessions": net.webrtc_sessions.load(Ordering::Relaxed),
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

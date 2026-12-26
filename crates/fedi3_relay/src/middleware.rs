/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Health checks, metrics and what applies to every request.
use super::*;

pub(super) async fn healthz() -> impl IntoResponse {
    // Liveness probe: unauthenticated, no DB access, no audit row (H-23 / C6).
    (StatusCode::OK, "ok").into_response()
}

pub(super) async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    // Readiness probe: unauthenticated, read-only DB ping, no audit side effect.
    let db_ok = {
        let db = state.db.clone();
        matches!(
            tokio::time::timeout(Duration::from_secs(1), db.health_check()).await,
            Ok(Ok(()))
        )
    };
    if !db_ok {
        return (StatusCode::SERVICE_UNAVAILABLE, "db not ready").into_response();
    }
    if state.media_backend.health_check().await.is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE, "media not ready").into_response();
    }
    (StatusCode::OK, "ready").into_response()
}

pub(super) async fn add_security_headers(
    State(state): State<AppState>,
    req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let req_headers = req.headers();
    let request_id = req_headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_else(next_request_id);
    let correlation = req_headers
        .get("x-correlation-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        "X-Request-Id",
        HeaderValue::from_str(&request_id).unwrap_or_else(|_| HeaderValue::from_static("req")),
    );
    if let Some(correlation) = correlation {
        headers.insert(
            "X-Correlation-Id",
            HeaderValue::from_str(&correlation)
                .unwrap_or_else(|_| HeaderValue::from_static("corr")),
        );
    }
    headers
        .entry("X-Content-Type-Options")
        .or_insert(HeaderValue::from_static("nosniff"));
    headers
        .entry("X-Frame-Options")
        .or_insert(HeaderValue::from_static("DENY"));
    headers
        .entry("Referrer-Policy")
        .or_insert(HeaderValue::from_static("no-referrer"));
    headers
        .entry("Permissions-Policy")
        .or_insert(HeaderValue::from_static(
            "geolocation=(), microphone=(), camera=()",
        ));
    if state.cfg.hsts_max_age_secs > 0 {
        let value = format!("max-age={}; includeSubDomains", state.cfg.hsts_max_age_secs);
        headers.insert(
            "Strict-Transport-Security",
            HeaderValue::from_str(&value).unwrap_or_else(|_| HeaderValue::from_static("max-age=0")),
        );
    }
    if let Some(csp) = &state.cfg.csp {
        // What users serve has a stricter one.
        headers.entry("Content-Security-Policy").or_insert(
            HeaderValue::from_str(csp)
                .unwrap_or_else(|_| HeaderValue::from_static("default-src 'none'")),
        );
    }
    resp
}

pub(super) async fn ensure_request_ids(
    mut req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let headers = req.headers_mut();
    if headers.get("x-request-id").is_none() {
        let request_id = next_request_id();
        headers.insert(
            "x-request-id",
            HeaderValue::from_str(&request_id).unwrap_or_else(|_| HeaderValue::from_static("req")),
        );
    }
    if headers.get("x-correlation-id").is_none() {
        if let Some(req_id) = headers.get("x-request-id").and_then(|v| v.to_str().ok()) {
            headers.insert(
                "x-correlation-id",
                HeaderValue::from_str(req_id).unwrap_or_else(|_| HeaderValue::from_static("corr")),
            );
        }
    }
    next.run(req).await
}

pub(super) async fn enforce_ip_policy(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let ip = client_ip_addr(&state.cfg, &peer, req.headers());
    if !is_ip_allowed(&state.cfg, ip) {
        return (StatusCode::FORBIDDEN, "ip blocked").into_response();
    }
    if let Some(retry_secs) = state.limiter.noisy_block_remaining(&ip.to_string()).await {
        let mut resp = (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
        resp.headers_mut().insert(
            "Retry-After",
            HeaderValue::from_str(&retry_secs.to_string())
                .unwrap_or_else(|_| HeaderValue::from_static("60")),
        );
        return resp;
    }
    next.run(req).await
}

pub(super) async fn relay_metrics_json(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<RelayTelemetryQuery>,
) -> impl IntoResponse {
    let _ = q;
    let audit = match admin_guard(&state, &peer, &headers, "admin_metrics_json", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let telemetry = match build_self_telemetry(&state).await {
        Ok(t) => t,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response()
        }
    };
    let _ = state
        .db
        .clone()
        .insert_admin_audit(
            "admin_metrics_json",
            None,
            None,
            Some(&audit.ip),
            true,
            None,
            &audit.meta,
        )
        .await;
    axum::Json(telemetry).into_response()
}

pub(super) async fn relay_metrics_prom(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_metrics_prom", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let telemetry = match build_self_telemetry(&state).await {
        Ok(t) => t,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response()
        }
    };
    let mut out = String::new();
    out.push_str("# TYPE fedi3_relay_online_users gauge\n");
    out.push_str(&format!(
        "fedi3_relay_online_users {}\n",
        telemetry.online_users
    ));
    out.push_str("# TYPE fedi3_relay_online_peers gauge\n");
    out.push_str(&format!(
        "fedi3_relay_online_peers {}\n",
        telemetry.online_peers
    ));
    out.push_str("# TYPE fedi3_relay_total_users gauge\n");
    out.push_str(&format!(
        "fedi3_relay_total_users {}\n",
        telemetry.total_users
    ));
    out.push_str("# TYPE fedi3_relay_total_peers_seen gauge\n");
    out.push_str(&format!(
        "fedi3_relay_total_peers_seen {}\n",
        telemetry.total_peers_seen
    ));
    out.push_str("# TYPE fedi3_relay_relays_total gauge\n");
    out.push_str(&format!(
        "fedi3_relay_relays_total {}\n",
        telemetry.relays.len()
    ));
    if let Some(v) = telemetry.search_indexed_users {
        out.push_str("# TYPE fedi3_relay_search_indexed_users gauge\n");
        out.push_str(&format!("fedi3_relay_search_indexed_users {v}\n"));
    }
    for (name, counter) in [
        ("forward_requests", &FORWARD_REQUESTS),
        ("spool_queued", &SPOOL_QUEUED),
        ("spool_refused", &SPOOL_REFUSED),
        ("spool_delivered", &SPOOL_DELIVERED),
        ("db_busy", &DB_BUSY),
        ("uploads_refused", &UPLOADS_REFUSED),
        ("redis_failures", &REDIS_FAILURES),
    ] {
        out.push_str(&format!(
            "# TYPE fedi3_relay_{name}_total counter\nfedi3_relay_{name}_total {}\n",
            counter.load(Ordering::Relaxed)
        ));
    }
    let resp = (
        StatusCode::OK,
        [("Content-Type", "text/plain; version=0.0.4")],
        out,
    )
        .into_response();
    let _ = state
        .db
        .clone()
        .insert_admin_audit(
            "admin_metrics_prom",
            None,
            None,
            Some(&audit.ip),
            true,
            None,
            &audit.meta,
        )
        .await;
    resp
}

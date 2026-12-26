/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Administration endpoints.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct AdminAuditContext {
    pub(super) ip: String,
    pub(super) meta: AuditMeta,
}

impl AdminAuditContext {
    /// Records a change that was made.
    pub(super) async fn done(
        &self,
        state: &AppState,
        action: &str,
        username: Option<&str>,
        detail: Option<&str>,
    ) {
        let _ = state
            .db
            .insert_admin_audit(
                action,
                username,
                None,
                Some(&self.ip),
                true,
                detail,
                &self.meta,
            )
            .await;
    }
}

#[derive(Debug, serde::Serialize)]
pub(super) struct AdminRotateResponse {
    pub(super) token: String,
}

#[allow(clippy::result_large_err)]
pub(super) async fn admin_guard(
    state: &AppState,
    peer: &SocketAddr,
    headers: &HeaderMap,
    action: &str,
    username: Option<&str>,
) -> std::result::Result<AdminAuditContext, Response> {
    let ip = client_ip(&state.cfg, peer, headers);
    let meta = audit_meta_from_headers(headers);
    if !state
        .limiter
        .check(ip.clone(), "admin", state.cfg.rate_limit_admin_per_min)
        .await
    {
        let _ = state
            .db
            .clone()
            .insert_admin_audit(
                action,
                username,
                None,
                Some(&ip),
                false,
                Some("rate limited"),
                &meta,
            )
            .await;
        return Err((StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response());
    }
    if !is_authorized_admin(&state.cfg, headers) {
        let _ = state
            .db
            .clone()
            .insert_admin_audit(
                action,
                username,
                None,
                Some(&ip),
                false,
                Some("unauthorized"),
                &meta,
            )
            .await;
        return Err((StatusCode::UNAUTHORIZED, "admin token required").into_response());
    }
    Ok(AdminAuditContext { ip, meta })
}

#[derive(Debug, Deserialize)]
pub(super) struct PeerReq {
    pub(super) url: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct UserBlocksReq {
    #[serde(default)]
    pub(super) blocked_actors: Vec<String>,
    #[serde(default)]
    pub(super) blocked_domains: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct BlockReq {
    pub(super) kind: String,
    pub(super) value: String,
    #[serde(default)]
    pub(super) reason: Option<String>,
    #[serde(default)]
    pub(super) expires_at_ms: Option<i64>,
}

pub(super) async fn admin_list_peers(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_peers", None).await {
        return resp;
    }
    let db = state.db.clone();
    let peers = db.list_peers().await.unwrap_or_default();
    drop(db);
    let body = serde_json::json!({
        "peers": peers
            .into_iter()
            .map(|(url, seen)| serde_json::json!({"url": url, "last_seen_ms": seen}))
            .collect::<Vec<_>>()
    });
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

pub(super) async fn admin_add_peer(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<PeerReq>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_add_peer", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let url = req.url.trim().trim_end_matches('/').to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid peer url").into_response();
    }
    let db = state.db.clone();
    match db.upsert_peer(&url).await {
        Ok(()) => {
            audit.done(&state, "admin_add_peer", None, Some(&url)).await;
            (StatusCode::OK, "ok").into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

pub(super) async fn admin_delete_peer(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_delete_peer", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let Some(url) = q
        .get("url")
        .map(|s| s.trim().trim_end_matches('/').to_string())
    else {
        return (StatusCode::BAD_REQUEST, "missing url").into_response();
    };
    let db = state.db.clone();
    match db.delete_peer(&url).await {
        Ok(()) => {
            audit
                .done(&state, "admin_delete_peer", None, Some(&url))
                .await;
            (StatusCode::OK, "ok").into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

pub(super) async fn admin_list_blocks(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_blocks", None).await {
        return resp;
    }
    let db = state.db.clone();
    let blocks = db.list_relay_blocks().await.unwrap_or_default();
    drop(db);
    let body = serde_json::json!({
        "blocks": blocks
            .into_iter()
            .map(|row| serde_json::json!({
                "kind": row.kind,
                "value": row.value,
                "reason": row.reason,
                "expires_at_ms": row.expires_at_ms,
                "created_at_ms": row.created_at_ms,
            }))
            .collect::<Vec<_>>()
    });
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

pub(super) async fn admin_add_block(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<BlockReq>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_add_block", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let kind = req.kind.trim().to_lowercase();
    if kind != "actor" && kind != "domain" {
        return (StatusCode::BAD_REQUEST, "kind must be actor or domain").into_response();
    }
    let value = req.value.trim().trim_end_matches('/').to_string();
    if value.is_empty() {
        return (StatusCode::BAD_REQUEST, "empty value").into_response();
    }
    let db = state.db.clone();
    match db
        .upsert_relay_block(
            &kind,
            &value,
            req.reason.as_deref(),
            Some("admin"),
            req.expires_at_ms,
        )
        .await
    {
        Ok(()) => {
            let detail = format!("{} {}", kind.trim(), value.trim());
            audit
                .done(&state, "admin_add_block", None, Some(&detail))
                .await;
            (StatusCode::OK, "ok").into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

pub(super) async fn admin_delete_block(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_delete_block", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let (Some(kind), Some(value)) = (q.get("kind"), q.get("value")) else {
        return (StatusCode::BAD_REQUEST, "missing kind or value").into_response();
    };
    let db = state.db.clone();
    match db
        .delete_relay_block(kind.trim(), value.trim().trim_end_matches('/'))
        .await
    {
        Ok(()) => {
            let detail = format!("{} {}", kind.trim(), value.trim());
            audit
                .done(&state, "admin_delete_block", None, Some(&detail))
                .await;
            (StatusCode::OK, "ok").into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

/// Per-user blocklist pushed by the core over the relay token. The relay enforces it on the
/// inbox path, so a user's moderation choices apply before the core is even reached.
pub(super) async fn user_blocks_put(
    State(state): State<AppState>,
    Path(user): Path<String>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<UserBlocksReq>,
) -> impl IntoResponse {
    let token = headers
        .get("x-fedi3-relay-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if token.is_empty() {
        return (StatusCode::UNAUTHORIZED, "missing relay token").into_response();
    }
    let db = state.db.clone();
    if !db.verify_token(&user, token).await.unwrap_or(false) {
        return (StatusCode::UNAUTHORIZED, "invalid relay token").into_response();
    }
    match db
        .replace_user_blocks(&user, &req.blocked_actors, &req.blocked_domains)
        .await
    {
        Ok(()) => (StatusCode::OK, "ok").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

pub(super) async fn admin_list_users(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_list_users", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let filter = admin_api::AccountFilter::new(&state, &q).await;
    let db = state.db.clone();
    match db.run(move |db| db.admin_accounts(&filter)).await {
        Ok(found) => {
            audit.done(&state, "admin_list_users", None, None).await;
            admin_api::accounts_response(Ok(found))
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_list_users",
                    None,
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            db_unavailable(&e)
        }
    }
}

pub(super) async fn admin_get_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_get_user", Some(&user)).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }

    let online = state.tunnels.read().await.contains_key(&user);
    let db = state.db.clone();
    let row = match db.get_user(&user).await {
        Ok(v) => v,
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_get_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            return db_unavailable(&e);
        }
    };
    let Some((created_at_ms, disabled)) = row else {
        let _ = db
            .insert_admin_audit(
                "admin_get_user",
                Some(&user),
                None,
                Some(&audit.ip),
                false,
                Some("not found"),
                &audit.meta,
            )
            .await;
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let (spool_count, spool_bytes) = db.spool_stats(&user).await.unwrap_or((0, 0));
    let spool_delivery = db.spool_delivery_stats(&user).await.ok();
    let name = user.clone();
    let (media, errors) = db
        .run(move |db| Ok((db.admin_media_usage(&name)?, db.admin_queue_errors(&name)?)))
        .await
        .unwrap_or_default();
    let moved_to = db.get_user_move(&user).await.ok().flatten();
    let _ = db
        .insert_admin_audit(
            "admin_get_user",
            Some(&user),
            None,
            Some(&audit.ip),
            true,
            None,
            &audit.meta,
        )
        .await;

    axum::Json(serde_json::json!({
      "username": user,
      "created_at_ms": created_at_ms,
      "disabled": disabled != 0,
      "online": online,
      "spool": { "count": spool_count, "bytes": spool_bytes, "delivery": spool_delivery, "errors": errors },
      "media": { "count": media.0, "bytes": media.1 },
      "connection": admin_api::connection_of(&state, &user).await,
      "actor_url": format!("{}/users/{user}", user_base_url(&state.cfg, &user)),
      "moved_to": moved_to.map(|(actor, _)| actor)
    }))
    .into_response()
}

pub(super) async fn admin_disable_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_disable_user", Some(&user)).await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let db = state.db.clone();
    match db.set_disabled(&user, true).await {
        Ok(()) => {
            disconnect_user_tunnels(&state, &user).await;
            let _ = db
                .insert_admin_audit(
                    "admin_disable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            (StatusCode::OK, "disabled").into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_disable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            db_unavailable(&e)
        }
    }
}

pub(super) async fn admin_enable_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_enable_user", Some(&user)).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let db = state.db.clone();
    match db.set_disabled(&user, false).await {
        Ok(()) => {
            let _ = db
                .insert_admin_audit(
                    "admin_enable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            (StatusCode::OK, "enabled").into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_enable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            db_unavailable(&e)
        }
    }
}

pub(super) async fn admin_rotate_token(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_rotate_token", Some(&user)).await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let token = generate_token();
    let db = state.db.clone();
    match db.rotate_token(&user, &token).await {
        Ok(()) => {
            disconnect_user_tunnels(&state, &user).await;
            let _ = db
                .insert_admin_audit(
                    "admin_rotate_token",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            axum::Json(AdminRotateResponse { token }).into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_rotate_token",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            db_unavailable(&e)
        }
    }
}

pub(super) async fn admin_delete_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_delete_user", Some(&user)).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }

    // Disable before collecting blobs: new quota reservations are refused.
    if state.db.set_disabled(&user, true).await.is_err() {
        return (StatusCode::BAD_GATEWAY, "cannot prepare account deletion").into_response();
    }
    disconnect_user_tunnels(&state, &user).await;
    loop {
        let batch = match state.db.list_user_media(&user).await {
            Ok(batch) => batch,
            Err(_) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    "media cleanup pending; retry deletion",
                )
                    .into_response()
            }
        };
        if batch.is_empty() {
            break;
        }
        for item in batch {
            if item
                .backend
                .strip_prefix("pending:")
                .unwrap_or(&item.backend)
                != state.media_cfg.backend
            {
                return (
                    StatusCode::CONFLICT,
                    "configure original media backend and retry deletion",
                )
                    .into_response();
            }
            if delete_media_blobs(&state, &item.storage_key).await.is_err()
                || state.db.delete_media_item(&user, &item.id).await.is_err()
            {
                return (
                    StatusCode::BAD_GATEWAY,
                    "media cleanup pending; account disabled; retry deletion",
                )
                    .into_response();
            }
        }
    }

    let db = state.db.clone();
    match db.delete_user(&user).await {
        Ok(true) => {
            state.outbox_reads.forget(&user);
            let _ = db
                .insert_admin_audit(
                    "admin_delete_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            (StatusCode::OK, "deleted").into_response()
        }
        Ok(false) => {
            let _ = db
                .insert_admin_audit(
                    "admin_delete_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("not found"),
                    &audit.meta,
                )
                .await;
            (StatusCode::NOT_FOUND, "not found").into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_delete_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            db_unavailable(&e)
        }
    }
}

pub(super) async fn admin_audit_list(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_audit_list", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let limit = q
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200)
        .min(500);
    let offset = q
        .get("offset")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    if q.get("changes").is_some_and(|v| v == "true") {
        return admin_api::changes(&state, limit, offset).await;
    }
    let db = state.db.clone();
    match db.list_admin_audit(limit, offset).await {
        Ok(rows) => {
            let _ = db
                .insert_admin_audit(
                    "admin_audit_list",
                    None,
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            axum::Json(
                rows.into_iter()
                    .map(
                        |(
                            id,
                            action,
                            username,
                            actor,
                            ip,
                            ok,
                            detail,
                            created_at_ms,
                            request_id,
                            correlation_id,
                            user_agent,
                        )| {
                            serde_json::json!({
                                "id": id,
                                "action": action,
                                "username": username,
                                "actor": actor,
                                "ip": ip,
                                "ok": ok,
                                "detail": detail,
                                "created_at_ms": created_at_ms,
                                "request_id": request_id,
                                "correlation_id": correlation_id,
                                "user_agent": user_agent
                            })
                        },
                    )
                    .collect::<Vec<_>>(),
            )
            .into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_audit_list",
                    None,
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            db_unavailable(&e)
        }
    }
}

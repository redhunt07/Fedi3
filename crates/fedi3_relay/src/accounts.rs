/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Registration and the account of the caller.
use super::*;

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelayMeQuery {
    pub(super) username: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct RegisterRequest {
    pub(super) username: String,
    pub(super) token: String,
}

pub(super) async fn register(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<RegisterRequest>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "register",
            state.cfg.rate_limit_register_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if !is_valid_username(&req.username) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    if req.token.len() < 16 {
        return (StatusCode::BAD_REQUEST, "token too short").into_response();
    }

    if !state.cfg.allow_self_register && !is_authorized_admin(&state.cfg, &headers) {
        return (StatusCode::UNAUTHORIZED, "admin token required").into_response();
    }

    let db = state.db.clone();
    let result = db
        .upsert_user_token(&state.cfg, &headers, &req.username, &req.token)
        .await;
    drop(db);
    if matches!(
        result,
        Ok(UpsertUserResult::Created | UpsertUserResult::Updated)
    ) {
        let actor_url = format!("{}/users/{}", relay_self_base(&state.cfg), req.username);
        let stub =
            actor_stub_from_actor_url(&req.username, &actor_url, &user_base_template(&state.cfg));
        let doc = MeiliUserDoc {
            id: meili_doc_id(&actor_url),
            username: req.username.clone(),
            actor_url: actor_url.clone(),
            actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
            updated_at_ms: now_ms(),
        };
        state.meili_index_user(doc);
    }
    match result {
        Ok(UpsertUserResult::Created) => (StatusCode::CREATED, "created").into_response(),
        Ok(UpsertUserResult::Exists) => (StatusCode::OK, "exists").into_response(),
        Ok(UpsertUserResult::Updated) => (StatusCode::OK, "updated").into_response(),
        Ok(UpsertUserResult::Unauthorized) => {
            (StatusCode::UNAUTHORIZED, "invalid token").into_response()
        }
        Err(e) => (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
}

/// Public relay directory used by peers to learn which users are hosted here.
pub(super) async fn relay_user_directory(State(state): State<AppState>) -> impl IntoResponse {
    let db = state.db.clone();
    let users = db.list_local_usernames().await.unwrap_or_default();
    drop(db);
    let body = serde_json::json!({
        "relay": relay_self_base(&state.cfg),
        "users": users,
    });
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

pub(super) async fn relay_me(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RelayMeQuery>,
) -> impl IntoResponse {
    if !is_valid_username(&q.username) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let Some(tok) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };

    let online = { state.tunnels.read().await.contains_key(&q.username) };
    let db = state.db.clone();
    let known = db.user_exists(&q.username).await.unwrap_or(false);
    let enabled = db.is_user_enabled(&q.username).await.unwrap_or(false);
    let token_ok = db.verify_token(&q.username, &tok).await.unwrap_or(false);

    axum::Json(serde_json::json!({
      "username": q.username,
      "known": known,
      "enabled": enabled,
      "online": online,
      "token_ok": token_ok
    }))
    .into_response()
}

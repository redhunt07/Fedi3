/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Search endpoints and their cache.
use super::*;
use fedi3_protocol::search::SearchQuery;

#[derive(Clone)]
pub(super) struct SearchCache {
    pub(super) ttl_secs: u64,
    pub(super) max_entries: usize,
    pub(super) users: Arc<TokioRwLock<HashMap<String, (i64, serde_json::Value)>>>,
    pub(super) notes: Arc<TokioRwLock<HashMap<String, (i64, serde_json::Value)>>>,
}

impl SearchCache {
    pub(super) fn new(ttl_secs: u64, max_entries: usize) -> Self {
        Self {
            ttl_secs: ttl_secs.clamp(5, 300),
            max_entries: max_entries.clamp(64, 10_000),
            users: Arc::new(TokioRwLock::new(HashMap::new())),
            notes: Arc::new(TokioRwLock::new(HashMap::new())),
        }
    }

    pub(super) async fn get_users(&self, key: &str) -> Option<serde_json::Value> {
        let now = now_ms();
        let map = self.users.read().await;
        let (ts, value) = map.get(key)?.clone();
        if now.saturating_sub(ts) <= (self.ttl_secs as i64 * 1000) {
            Some(value)
        } else {
            None
        }
    }

    pub(super) async fn clear_notes(&self) {
        self.notes.write().await.clear();
    }

    pub(super) async fn set_users(&self, key: String, value: serde_json::Value) {
        let now = now_ms();
        let mut map = self.users.write().await;
        if map.len() >= self.max_entries {
            map.clear();
        }
        map.insert(key, (now, value));
    }

    pub(super) async fn get_notes(&self, key: &str) -> Option<serde_json::Value> {
        let now = now_ms();
        let map = self.notes.read().await;
        let (ts, value) = map.get(key)?.clone();
        if now.saturating_sub(ts) <= (self.ttl_secs as i64 * 1000) {
            Some(value)
        } else {
            None
        }
    }

    pub(super) async fn set_notes(&self, key: String, value: serde_json::Value) {
        let now = now_ms();
        let mut map = self.notes.write().await;
        if map.len() >= self.max_entries {
            map.clear();
        }
        map.insert(key, (now, value));
    }
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelaySearchQuery {
    pub(super) username: String,
    pub(super) q: Option<String>,
    pub(super) tag: Option<String>,
    pub(super) limit: Option<u32>,
    pub(super) cursor: Option<i64>,
    pub(super) since: Option<i64>,
}

pub(super) async fn relay_search_notes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RelaySearchQuery>,
) -> impl IntoResponse {
    let user = q.username.trim().to_string();
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let Some(tok) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };
    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else {
        db.verify_token(&user, &tok).await.unwrap_or(false)
    };
    drop(db);
    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }
    let limit = q.limit.unwrap_or(30).min(200);
    let query = q.q.unwrap_or_default();
    let tag = q.tag.unwrap_or_default();
    let cursor = q.cursor;
    let since = q.since;
    let cache_key = format!(
        "notes|u={}|q={}|tag={}|limit={}|cursor={:?}|since={:?}|total={:?}|backend={}",
        user,
        query.trim().to_lowercase(),
        tag.trim().to_lowercase(),
        limit,
        cursor,
        since,
        state.cfg.search_total_mode,
        state.cfg.search_backend
    );
    if let Some(cache) = state.search_cache.as_ref() {
        if let Some(mut cached) = cache.get_notes(&cache_key).await {
            filter_expired_stories(&mut cached);
            return axum::Json(cached).into_response();
        }
    }
    // A relay before 0.20.0 was asked for one hashtag apart from the text.
    let typed = if tag.trim().is_empty() {
        query.clone()
    } else {
        format!("{query} #{}", tag.trim().trim_start_matches('#'))
    };
    let wanted = SearchQuery::parse(&typed);
    if wanted.is_empty() {
        return axum::Json(serde_json::json!({ "total": 0, "items": [], "next": null }))
            .into_response();
    }
    let page = if let Some(search) = state.search.as_ref() {
        let words = wanted.terms.join(" ");
        let tag = wanted.tags.first().map_or("", String::as_str);
        match search.search_notes(&words, tag, limit, cursor, since).await {
            Ok(p) => p,
            Err(e) => {
                return (StatusCode::BAD_GATEWAY, format!("search error: {e}")).into_response()
            }
        }
    } else {
        let db = state.db.clone();
        match db
            .search_relay_notes(&wanted, limit, cursor, since, state.cfg.search_total_mode)
            .await
        {
            Ok(p) => p,
            Err(e) => return db_unavailable(&e),
        }
    };
    let now = now_ms();
    let mut items: Vec<serde_json::Value> = page
        .items
        .into_iter()
        .filter_map(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter(|note| !relay_story_expired(note) && wanted.matches(note, now))
        .collect();
    let deleted = note_visibility::tombstoned(
        &state,
        items.iter().filter_map(note_visibility::note_id).collect(),
    )
    .await;
    items.retain(|note| note_visibility::note_id(note).is_none_or(|id| !deleted.contains(&id)));
    let total = match state.cfg.search_total_mode {
        SearchTotalMode::Exact => page.total,
        SearchTotalMode::Approx => items.len() as u64,
        SearchTotalMode::None => 0,
    };
    let body = serde_json::json!({
      "total": total,
      "items": items,
      "next": page.next,
    });
    if let Some(cache) = state.search_cache.as_ref() {
        cache.set_notes(cache_key, body.clone()).await;
    }
    axum::Json(body).into_response()
}

pub(super) async fn relay_search_users(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RelaySearchQuery>,
) -> impl IntoResponse {
    let user = q.username.trim().to_string();
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let Some(tok) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };
    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else {
        db.verify_token(&user, &tok).await.unwrap_or(false)
    };
    drop(db);
    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }
    let limit = q.limit.unwrap_or(30).min(200);
    let query = q.q.unwrap_or_default();
    let cursor = q.cursor;
    let base_template = user_base_template(&state.cfg);
    let cache_key = format!(
        "users|u={}|q={}|limit={}|cursor={:?}|total={:?}|backend={}",
        user,
        query.trim().to_lowercase(),
        limit,
        cursor,
        state.cfg.search_total_mode,
        state.cfg.search_backend
    );
    if let Some(cache) = state.search_cache.as_ref() {
        if let Some(cached) = cache.get_users(&cache_key).await {
            return axum::Json(cached).into_response();
        }
    }
    let page = if let Some(search) = state.search.as_ref() {
        match search
            .search_users(&query, limit, cursor, &base_template)
            .await
        {
            Ok(p) => p,
            Err(e) => {
                return (StatusCode::BAD_GATEWAY, format!("search error: {e}")).into_response()
            }
        }
    } else {
        let db = state.db.clone();
        match db
            .search_relay_users(
                &query,
                limit,
                cursor,
                &base_template,
                state.cfg.search_total_mode,
            )
            .await
        {
            Ok(p) => p,
            Err(e) => return db_unavailable(&e),
        }
    };
    let items: Vec<serde_json::Value> = page
        .items
        .into_iter()
        .filter_map(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .collect();
    let total = match state.cfg.search_total_mode {
        SearchTotalMode::Exact => page.total,
        SearchTotalMode::Approx => items.len() as u64,
        SearchTotalMode::None => 0,
    };
    let body = serde_json::json!({
      "total": total,
      "items": items,
      "next": page.next,
    });
    if let Some(cache) = state.search_cache.as_ref() {
        cache.set_users(cache_key, body.clone()).await;
    }
    axum::Json(body).into_response()
}

pub(super) async fn relay_search_hashtags(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RelaySearchQuery>,
) -> impl IntoResponse {
    let user = q.username.trim().to_string();
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let Some(tok) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };
    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else {
        db.verify_token(&user, &tok).await.unwrap_or(false)
    };
    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }
    let limit = q.limit.unwrap_or(30).min(200);
    let query = q.q.unwrap_or_default();
    let rows = match db.search_relay_tags(&query, limit).await {
        Ok(v) => v,
        Err(e) => return db_unavailable(&e),
    };
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(name, count)| serde_json::json!({ "name": name, "count": count }))
        .collect();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelayCoverageQuery {
    pub(super) username: Option<String>,
}

pub(super) async fn relay_search_coverage(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RelayCoverageQuery>,
) -> impl IntoResponse {
    let Some(tok) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };
    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else if let Some(user) = q.username.as_deref() {
        db.verify_token(user, &tok).await.unwrap_or(false)
    } else {
        false
    };
    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }

    let total_users = db.count_users().await.unwrap_or(0);
    let coverage_window_ms: i64 = 24 * 3600 * 1000;
    let cutoff = now_ms().saturating_sub(coverage_window_ms);
    let indexed_users = db.count_outbox_indexed_since(cutoff).await.unwrap_or(0);
    let last_index_ms = db
        .relay_meta_get("search_index_last_ms")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.parse::<i64>().ok());
    let relay_sync_window_ms: i64 = 24 * 3600 * 1000;
    let relay_sync_cutoff = now_ms().saturating_sub(relay_sync_window_ms);
    let sync_rows = db.list_relay_sync_state().await.unwrap_or_default();
    let relays_total = sync_rows.len() as u64;
    let mut relays_synced = 0u64;
    let mut relays_last_sync_ms = None;
    for (_relay_url, last_ms) in sync_rows {
        if last_ms >= relay_sync_cutoff {
            relays_synced += 1;
        }
        if relays_last_sync_ms.map(|v| last_ms > v).unwrap_or(true) {
            relays_last_sync_ms = Some(last_ms);
        }
    }

    let mut user_state = None;
    if let Some(user) = q.username.as_deref() {
        if let Ok(Some((ms, ok))) = db.get_outbox_index_state(user).await {
            user_state = Some(serde_json::json!({
                "username": user,
                "last_index_ms": ms,
                "last_ok": ok
            }));
        }
    }

    axum::Json(serde_json::json!({
        "total_users": total_users,
        "indexed_users": indexed_users,
        "coverage_window_ms": coverage_window_ms,
        "last_index_ms": last_index_ms,
        "relays_total": relays_total,
        "relays_synced": relays_synced,
        "relay_sync_window_ms": relay_sync_window_ms,
        "relays_last_sync_ms": relays_last_sync_ms,
        "user": user_state
    }))
    .into_response()
}

pub(super) async fn relay_reindex(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !is_authorized_admin(&state.cfg, &headers) {
        return (StatusCode::UNAUTHORIZED, "admin token required").into_response();
    }
    start_reindex(&state);
    (StatusCode::ACCEPTED, "reindex started").into_response()
}

pub(super) fn start_reindex(state: &AppState) {
    let st = state.clone();
    // An administrator asks for this when the index looks wrong: trust nothing.
    st.outbox_reads.clear();
    tokio::spawn(async move {
        if let Err(e) = outbox_index::run_once(&st).await {
            error!("manual reindex failed: {e:#}");
        }
    });
}

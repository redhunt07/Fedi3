/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Search of posts, people and hashtags, on this device and on the relay.
use super::*;
use fedi3_protocol::search::SearchQuery;

/// Posts of the whole network: those stored on this device and those the relay knows,
/// which exchanges the public posts with the other relays. Both are read newest first and
/// merged here, so a page never skips a post that only one of the two has.
pub(super) async fn search_notes(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = query_text(query, "q").unwrap_or_default();
    let tag = query_text(query, "tag").unwrap_or_default();
    let tag = tag.trim().trim_start_matches('#');
    if q.trim().is_empty() && tag.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing query");
    }
    let typed = if tag.is_empty() {
        q.clone()
    } else {
        format!("{q} #{tag}")
    };
    let wanted = SearchQuery::parse(&typed);
    let source = query_text(query, "source").unwrap_or_else(|| "all".to_string());
    let consistency = query_text(query, "consistency").unwrap_or_else(|| "full".to_string());
    let limit = query_number::<u32>(query, "limit").unwrap_or(30).min(100);
    let cursor = query_number::<i64>(query, "cursor");

    let source = normalize_search_source(&source);
    let consistency = normalize_search_consistency(&consistency);
    let now = now_ms();
    // Each post with the time it is sorted by.
    let mut found = Vec::<(i64, serde_json::Value)>::new();
    let mut total = 0u64;
    // Below the newest of the sources' cursors a source may hold posts not read yet.
    let mut complete_from = None::<i64>;
    let mut more = |next: Option<String>| {
        complete_from = complete_from.max(next.and_then(|next| next.parse().ok()));
    };
    let shown = |note: &serde_json::Value| {
        note["type"].as_str().is_some_and(is_post_type) && !visual_story_expired(note)
    };

    let address = q.trim();
    if source != "relay"
        && cursor.is_none()
        && (address.starts_with("https://") || address.starts_with("http://"))
    {
        let post = find_post(state, address).await.filter(|post| shown(post));
        if let Some(mut activity) = post.as_ref().and_then(activity_from_note) {
            set_search_source(&mut activity, "local");
            total = 1;
            found.push((now, activity));
        }
    }

    if source != "relay" {
        let page = match state.social.search_posts(&wanted, limit, cursor) {
            Ok(p) => p,
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        };
        total = total.saturating_add(page.total);
        more(page.next);
        for post in page.items {
            let note = serde_json::from_slice::<serde_json::Value>(&post.object_json).ok();
            let activity = note
                .filter(|note| shown(note))
                .as_ref()
                .and_then(activity_from_note);
            if let Some(mut activity) = activity {
                set_search_source(&mut activity, "local");
                found.push((post.sort_ms, activity));
            }
        }
    }

    let mut network = "off";
    if source != "local" && !wanted.is_empty() {
        if consistency == "full" {
            if let Err(resp) = require_relay_search_coverage(state).await {
                return resp;
            }
        }
        match relay_search_notes(state, &typed, &wanted, limit, cursor).await {
            Ok(Some(page)) => {
                network = "ok";
                total = total.saturating_add(page.total);
                more(page.next);
                let mut sort_ms = now;
                for note in page.items {
                    // The relay is not believed: a post that is not public or was not
                    // asked for is not shown.
                    if !shown(&note) || !wanted.matches(&note, now) {
                        continue;
                    }
                    sort_ms = fedi3_protocol::search::published_ms(&note, now).unwrap_or(sort_ms);
                    if let Some(mut activity) = activity_from_note(&note) {
                        set_search_source(&mut activity, "relay");
                        found.push((sort_ms, activity));
                    }
                }
            }
            Ok(None) => {}
            Err(e) => {
                network = "unavailable";
                tracing::debug!("relay search failed: {e:#}");
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    found.retain(|(sort_ms, activity)| {
        complete_from.is_none_or(|from| *sort_ms >= from)
            && note_id_from_activity(activity).is_none_or(|id| seen.insert(id))
    });
    found.sort_by_key(|(sort_ms, _)| std::cmp::Reverse(*sort_ms));
    let hidden = crate::moderation::Hidden::load(state);
    let mut cache = std::collections::HashMap::new();
    let items: Vec<serde_json::Value> = found
        .into_iter()
        .map(|(_, activity)| activity)
        .filter(|activity| !hidden.activity(activity))
        .map(|mut activity| {
            hydrate_activity(state, &mut activity, &mut cache);
            activity
        })
        .collect();
    axum::Json(serde_json::json!({
      "total": total,
      "items": items,
      "next": complete_from.map(|from| from.to_string()),
      "network": network,
    }))
    .into_response()
}

/// What to ask the relay, which compares names and addresses: for `@nick@ser` the name
/// `nick`, and `ser` is how the server of the results must begin.
fn name_and_server(typed: &str) -> (String, String) {
    let typed = typed.trim().trim_start_matches('@');
    match typed.split_once('@') {
        Some((name, host)) if !name.is_empty() => (name.to_string(), host.trim().to_lowercase()),
        _ => (typed.to_string(), String::new()),
    }
}

fn on_server(actor: &serde_json::Value, host: &str) -> bool {
    host.is_empty()
        || actor["id"]
            .as_str()
            .and_then(fedi3_protocol::search::author_of)
            .and_then(|author| author.host)
            .is_some_and(|server| server.starts_with(host))
}

pub(super) async fn search_users(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = query_text(query, "q").unwrap_or_default();
    if q.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing query");
    }
    let source = query_text(query, "source").unwrap_or_else(|| "all".to_string());
    let consistency = query_text(query, "consistency").unwrap_or_else(|| "full".to_string());
    let limit = query_number::<u32>(query, "limit").unwrap_or(30).min(100);
    let cursor = query_number::<i64>(query, "cursor");

    let source = normalize_search_source(&source);
    let consistency = normalize_search_consistency(&consistency);
    let mut items = Vec::<serde_json::Value>::new();
    let mut total = 0u64;
    let mut next = None;
    let mut seen = std::collections::HashSet::new();

    if source != "relay" && cursor.is_none() {
        let people = match state.social.search_known_people(&q, limit) {
            Ok(people) => people,
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        };
        for person in people {
            let mut v = person.actor;
            set_search_source(&mut v, "local");
            if !person.relation.is_empty() {
                v["fedi3Relation"] = person.relation.into();
            }
            if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
                if seen.insert(id.to_string()) {
                    items.push(v);
                }
            }
        }
        total = items.len() as u64;
    }

    if source != "relay" {
        let page = match state.social.search_actors_by_text(&q, limit, cursor) {
            Ok(p) => p,
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        };
        total = total.saturating_add(page.total);
        if next.is_none() {
            next = page.next.clone();
        }
        for it in page.items {
            let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&it.object_json) else {
                continue;
            };
            if !is_actor_value(&v) {
                continue;
            }
            set_search_source(&mut v, "local");
            if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
                if seen.insert(id.to_string()) {
                    items.push(v);
                }
            } else {
                items.push(v);
            }
        }
    }

    if source != "local" {
        if consistency == "full" {
            if let Err(resp) = require_relay_search_coverage(state).await {
                return resp;
            }
        }
        let (name, host) = name_and_server(&q);
        if let Ok(Some(relay_page)) = relay_search_users(state, &name, limit, cursor).await {
            total = total.saturating_add(relay_page.total);
            if next.is_none() {
                next = relay_page.next.clone();
            }
            for mut v in relay_page.items {
                if !is_actor_value(&v) || !on_server(&v, &host) {
                    continue;
                }
                set_search_source(&mut v, "relay");
                if let Some(id) = v.get("id").and_then(|i| i.as_str()) {
                    if seen.insert(id.to_string()) {
                        items.push(v);
                    }
                } else {
                    items.push(v);
                }
            }
        }
    }

    axum::Json(serde_json::json!({
      "total": total,
      "items": items,
      "next": next,
    }))
    .into_response()
}

pub(super) async fn trending_hashtags(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query_number::<u32>(query, "limit").unwrap_or(10).min(50);
    match state.social.list_trending_hashtags(limit) {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .into_iter()
                .map(|(name, count)| {
                    let clean = name.trim().trim_start_matches('#').to_string();
                    serde_json::json!({"name": clean, "count": count})
                })
                .collect();
            axum::Json(serde_json::json!({"items": items})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn search_hashtags(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = query_text(query, "q").unwrap_or_default();
    let source = query_text(query, "source").unwrap_or_else(|| "all".to_string());
    let consistency = query_text(query, "consistency").unwrap_or_else(|| "full".to_string());
    let limit = query_number::<u32>(query, "limit").unwrap_or(30).min(100);

    let source = normalize_search_source(&source);
    let consistency = normalize_search_consistency(&consistency);
    let mut counts: std::collections::HashMap<String, u64> = std::collections::HashMap::new();

    if source != "relay" {
        if let Ok(rows) = state.social.search_hashtags(&q, limit) {
            for (name, count) in rows {
                let cleaned = name.trim().trim_start_matches('#').to_string();
                if cleaned.is_empty() {
                    continue;
                }
                let entry = counts.entry(cleaned).or_default();
                *entry = entry.saturating_add(count);
            }
        }
    }
    let mut relay_ready = true;
    if source != "local" {
        if consistency == "full" {
            if require_relay_search_coverage(state).await.is_err() {
                relay_ready = false;
            }
        }
        if relay_ready {
            if let Ok(Some(rows)) = relay_search_hashtags(state, &q, limit).await {
                for (name, count) in rows {
                    let cleaned = name.trim().trim_start_matches('#').to_string();
                    if cleaned.is_empty() {
                        continue;
                    }
                    let entry = counts.entry(cleaned).or_default();
                    *entry = entry.saturating_add(count);
                }
            }
        }
    }

    let mut items: Vec<serde_json::Value> = counts
        .into_iter()
        .map(|(name, count)| serde_json::json!({"name": name, "count": count}))
        .collect();
    items.sort_by(|a, b| {
        b.get("count")
            .and_then(|v| v.as_u64())
            .cmp(&a.get("count").and_then(|v| v.as_u64()))
    });
    if items.len() > limit as usize {
        items.truncate(limit as usize);
    }
    axum::Json(serde_json::json!({
      "items": items,
      "partial": !relay_ready,
      "relay_ready": relay_ready,
    }))
    .into_response()
}

pub(super) fn set_search_source(v: &mut serde_json::Value, source: &str) {
    if let Some(obj) = v.as_object_mut() {
        obj.insert(
            "fedi3SearchSource".to_string(),
            serde_json::Value::String(source.to_string()),
        );
    }
}

pub(super) fn normalize_search_source(input: &str) -> String {
    match input.trim().to_lowercase().as_str() {
        "local" => "local".to_string(),
        "relay" => "relay".to_string(),
        _ => "all".to_string(),
    }
}

pub(super) fn normalize_search_consistency(input: &str) -> String {
    match input.trim().to_lowercase().as_str() {
        "best" => "best".to_string(),
        _ => "full".to_string(),
    }
}

pub(super) async fn require_relay_search_coverage(state: &ApState) -> Result<(), Response<Body>> {
    let coverage = relay_search_coverage(state).await.map_err(|e| {
        simple(
            StatusCode::BAD_GATEWAY,
            &format!("relay coverage failed: {e}"),
        )
    })?;
    let total_users = coverage
        .get("total_users")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let indexed_users = coverage
        .get("indexed_users")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let coverage_window_ms = coverage
        .get("coverage_window_ms")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let last_index_ms = coverage
        .get("last_index_ms")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let relays_total = coverage
        .get("relays_total")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let relays_synced = coverage
        .get("relays_synced")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let relay_sync_window_ms = coverage
        .get("relay_sync_window_ms")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let relays_last_sync_ms = coverage
        .get("relays_last_sync_ms")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let now = now_ms();

    if search_coverage_sufficient(
        total_users,
        indexed_users,
        last_index_ms,
        coverage_window_ms,
        relays_total,
        relays_synced,
        relays_last_sync_ms,
        relay_sync_window_ms,
        now,
    ) {
        Ok(())
    } else {
        Err(simple(
            StatusCode::SERVICE_UNAVAILABLE,
            "search coverage incomplete (relay index or relay sync not ready)",
        ))
    }
}

/// Decides whether the relay search index/sync coverage is fresh enough to serve
/// search results instead of a 503.
///
/// An empty relay set (no peer relays configured, e.g. a standalone relay) has
/// nothing to sync: its missing sync timestamp must not be treated as stale.
#[allow(clippy::too_many_arguments)]
pub(super) fn search_coverage_sufficient(
    total_users: u64,
    indexed_users: u64,
    last_index_ms: i64,
    coverage_window_ms: i64,
    relays_total: u64,
    relays_synced: u64,
    relays_last_sync_ms: i64,
    relay_sync_window_ms: i64,
    now: i64,
) -> bool {
    let index_ok = indexed_users >= total_users;
    let index_fresh = coverage_window_ms <= 0
        || total_users == 0
        || (last_index_ms > 0 && now.saturating_sub(last_index_ms) <= coverage_window_ms);
    let relays_ok = relays_total == 0 || relays_synced >= relays_total;
    let relays_fresh = relays_total == 0
        || relay_sync_window_ms <= 0
        || (relays_last_sync_ms > 0
            && now.saturating_sub(relays_last_sync_ms) <= relay_sync_window_ms);
    index_ok && index_fresh && relays_ok && relays_fresh
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelaySearchNotesResponse {
    pub(super) total: Option<u64>,
    pub(super) next: Option<String>,
    pub(super) items: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelayUpdateReq {
    pub(super) add: Option<Vec<RelayItemInput>>,
    pub(super) remove: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelayItemInput {
    #[serde(alias = "relay_url", alias = "base")]
    pub(super) relay_base_url: String,
    #[serde(alias = "relay_ws", alias = "ws")]
    pub(super) relay_ws_url: Option<String>,
}

/// Asks the relay of this account, which is the only one that learns what was searched.
/// `Ok(None)` when the account has no relay.
pub(super) async fn relay_search_notes(
    state: &ApState,
    typed: &str,
    wanted: &SearchQuery,
    limit: u32,
    cursor: Option<i64>,
) -> Result<Option<crate::social_db::CollectionPage<serde_json::Value>>, anyhow::Error> {
    let base = state
        .cfg
        .relay_base_url
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let Some(base) = base else { return Ok(None) };
    let token = state
        .cfg
        .relay_token
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if token.is_empty() {
        return Ok(None);
    }
    let url = format!("{}/_fedi3/relay/search/notes", base.trim_end_matches('/'));
    // Relays before 0.20.0 know only a text or one hashtag: a search of one hashtag is
    // sent in the way they understand too.
    let only_tag = SearchQuery {
        tags: wanted.tags.clone(),
        ..Default::default()
    };
    let (q, tag) = if wanted.tags.len() == 1 && *wanted == only_tag {
        ("", wanted.tags[0].as_str())
    } else {
        (typed, "")
    };
    let mut params = vec![
        ("username".to_string(), state.cfg.username.clone()),
        ("q".to_string(), q.to_string()),
        ("tag".to_string(), tag.to_string()),
        ("limit".to_string(), limit.to_string()),
    ];
    if let Some(cur) = cursor {
        params.push(("cursor".to_string(), cur.to_string()));
    }
    let resp = send_with_retry_metrics(
        || {
            state
                .http
                .get(&url)
                .query(&params)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
        },
        2,
        &state.net,
    )
    .await?;
    if !resp.status().is_success() {
        anyhow::bail!("relay search answered {}", resp.status());
    }
    let data = resp.json::<RelaySearchNotesResponse>().await?;
    let items = data.items.unwrap_or_default();
    let total = data.total.unwrap_or(items.len() as u64);
    Ok(Some(crate::social_db::CollectionPage {
        total,
        items,
        next: data.next,
    }))
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelaySearchUsersResponse {
    pub(super) total: Option<u64>,
    pub(super) next: Option<String>,
    pub(super) items: Option<Vec<serde_json::Value>>,
}

pub(super) async fn relay_search_users(
    state: &ApState,
    q: &str,
    limit: u32,
    cursor: Option<i64>,
) -> Result<Option<crate::social_db::CollectionPage<serde_json::Value>>, anyhow::Error> {
    let base = state
        .cfg
        .relay_base_url
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let Some(base) = base else { return Ok(None) };
    let token = state
        .cfg
        .relay_token
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if token.is_empty() {
        return Ok(None);
    }
    let url = format!("{}/_fedi3/relay/search/users", base.trim_end_matches('/'));
    let mut params = vec![
        ("username".to_string(), state.cfg.username.clone()),
        ("q".to_string(), q.to_string()),
        ("limit".to_string(), limit.to_string()),
    ];
    if let Some(cur) = cursor {
        params.push(("cursor".to_string(), cur.to_string()));
    }
    let resp = send_with_retry_metrics(
        || {
            state
                .http
                .get(&url)
                .query(&params)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
        },
        3,
        &state.net,
    )
    .await?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let data = resp
        .json::<RelaySearchUsersResponse>()
        .await
        .unwrap_or(RelaySearchUsersResponse {
            total: Some(0),
            next: None,
            items: Some(Vec::new()),
        });
    let items = data.items.unwrap_or_default();
    let total = data.total.unwrap_or(items.len() as u64);
    Ok(Some(crate::social_db::CollectionPage {
        total,
        items,
        next: data.next,
    }))
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelaySearchTagsResponse {
    pub(super) items: Option<Vec<RelayTagItem>>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct RelayTagItem {
    pub(super) name: String,
    pub(super) count: u64,
}

pub(super) async fn relay_search_hashtags(
    state: &ApState,
    q: &str,
    limit: u32,
) -> Result<Option<Vec<(String, u64)>>, anyhow::Error> {
    let base = state
        .cfg
        .relay_base_url
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let Some(base) = base else { return Ok(None) };
    let token = state
        .cfg
        .relay_token
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if token.is_empty() {
        return Ok(None);
    }
    let url = format!(
        "{}/_fedi3/relay/search/hashtags",
        base.trim_end_matches('/')
    );
    let resp = send_with_retry_metrics(
        || {
            state
                .http
                .get(&url)
                .query(&[
                    ("username", state.cfg.username.as_str()),
                    ("q", q),
                    ("limit", &limit.to_string()),
                ])
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
        },
        3,
        &state.net,
    )
    .await?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let data = resp
        .json::<RelaySearchTagsResponse>()
        .await
        .unwrap_or(RelaySearchTagsResponse { items: None });
    let items = data.items.unwrap_or_default();
    Ok(Some(items.into_iter().map(|i| (i.name, i.count)).collect()))
}

pub(super) async fn relay_search_coverage(state: &ApState) -> anyhow::Result<serde_json::Value> {
    let Some(base) = state
        .cfg
        .relay_base_url
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return Err(anyhow::anyhow!("missing relay_base_url"));
    };
    let token = state
        .cfg
        .relay_token
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if token.is_empty() {
        return Err(anyhow::anyhow!("missing relay_token"));
    }
    let url = format!(
        "{}/_fedi3/relay/search/coverage",
        base.trim_end_matches('/')
    );
    let resp = send_with_retry_metrics(
        || {
            state
                .http
                .get(&url)
                .query(&[("username", state.cfg.username.as_str())])
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
        },
        3,
        &state.net,
    )
    .await?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow::anyhow!("relay coverage http {status}: {body}"));
    }
    let value = resp.json::<serde_json::Value>().await?;
    Ok(value)
}

#[cfg(test)]
mod people_tests {
    use super::{name_and_server, on_server};

    #[test]
    fn a_part_of_the_address_is_split_for_the_relay() {
        for (typed, name, host) in [
            ("nick", "nick", ""),
            ("@nick", "nick", ""),
            (" nick@", "nick", ""),
            ("@nick@Ser", "nick", "ser"),
            ("Mario Rossi", "Mario Rossi", ""),
        ] {
            assert_eq!(name_and_server(typed), (name.into(), host.into()));
        }
        let actor = serde_json::json!({"id": "https://server.example/users/nick"});
        assert!(on_server(&actor, "") && on_server(&actor, "ser"));
        assert!(!on_server(&actor, "other"));
    }
}

#[cfg(test)]
mod search_coverage_tests {
    use super::search_coverage_sufficient;

    const DAY: i64 = 24 * 3600 * 1000;
    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn standalone_relay_with_no_peer_relays_is_covered() {
        // One user indexed recently; zero configured peer relays.
        assert!(search_coverage_sufficient(
            1,
            1,
            NOW - 1000,
            DAY,
            0,
            0,
            0,
            DAY,
            NOW
        ));
    }

    #[test]
    fn empty_relay_index_is_vacuously_covered() {
        // No users at all: nothing to index, nothing to sync.
        assert!(search_coverage_sufficient(0, 0, 0, DAY, 0, 0, 0, DAY, NOW));
    }

    #[test]
    fn stale_index_is_rejected() {
        assert!(!search_coverage_sufficient(
            1,
            1,
            NOW - 2 * DAY,
            DAY,
            0,
            0,
            0,
            DAY,
            NOW
        ));
    }

    #[test]
    fn partial_index_is_rejected() {
        assert!(!search_coverage_sufficient(
            3,
            1,
            NOW - 1000,
            DAY,
            0,
            0,
            0,
            DAY,
            NOW
        ));
    }

    #[test]
    fn configured_relays_must_all_be_synced_and_fresh() {
        assert!(search_coverage_sufficient(
            1,
            1,
            NOW - 1000,
            DAY,
            2,
            2,
            NOW - 1000,
            DAY,
            NOW
        ));
        assert!(!search_coverage_sufficient(
            1,
            1,
            NOW - 1000,
            DAY,
            2,
            1,
            NOW - 1000,
            DAY,
            NOW
        ));
        assert!(!search_coverage_sufficient(
            1,
            1,
            NOW - 1000,
            DAY,
            2,
            2,
            NOW - 2 * DAY,
            DAY,
            NOW
        ));
    }
}

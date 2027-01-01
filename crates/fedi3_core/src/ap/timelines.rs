/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Timelines and the posts of a profile.
use super::*;

pub(super) async fn global_ingest(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if !state.internal_token.is_empty() {
        let token = parts
            .headers
            .get("X-Fedi3-Internal")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !bool::from(subtle::ConstantTimeEq::ct_eq(
            token.as_bytes(),
            state.internal_token.as_bytes(),
        )) {
            return simple(StatusCode::FORBIDDEN, "forbidden");
        }
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if bytes.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "empty body");
    }
    if let Some(ip) = client_ip_from_request(&parts) {
        if let Err(resp) =
            inbox_rate_limit(state, &format!("ingest:{ip}"), bytes.len() as u64).await
        {
            state.net.rate_limit_hit();
            let _ = state.social.insert_audit_event(
                "rate_limit",
                None,
                None,
                None,
                false,
                Some("429"),
                Some("global_ingest ip"),
            );
            return resp;
        }
    }

    let activity: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if !is_public_activity(&activity) {
        return simple(StatusCode::ACCEPTED, "ignored (not public)");
    }

    let ty = activity.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match ty {
        "Create" => {
            let obj = activity.get("object");
            let obj_ty = obj
                .and_then(|v| v.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !is_post_type(obj_ty) {
                return simple(StatusCode::ACCEPTED, "ignored (object type)");
            }
        }
        "Announce" | "Delete" => {}
        _ => return simple(StatusCode::ACCEPTED, "ignored (type)"),
    }

    let activity_id = activity.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let actor_id = activity.get("actor").and_then(|v| v.as_str());
    let Some(actor_id) = actor_id else {
        return simple(StatusCode::ACCEPTED, "ignored (missing actor)");
    };
    // H-07/H-16: validate the origin of actor and ids before storing, so a peer cannot
    // "occupy" an id belonging to another server.
    if !(actor_id.starts_with("http://") || actor_id.starts_with("https://")) {
        return simple(StatusCode::ACCEPTED, "ignored (invalid actor)");
    }
    if !activity_id.is_empty() && !object_origin_matches(actor_id, activity_id) {
        return simple(StatusCode::ACCEPTED, "ignored (activity id origin)");
    }
    if let Some(obj_id) = extract_object_id(&activity) {
        if !object_origin_matches(actor_id, &obj_id) {
            return simple(StatusCode::ACCEPTED, "ignored (object id origin)");
        }
    }

    if let Err(reason) = signed_by_author(state, &activity, actor_id).await {
        debug!(actor = %actor_id, "gossip dropped: {reason}");
        return simple(StatusCode::ACCEPTED, reason);
    }

    // The author took a post back: who had it only by gossip gets no other word of
    // it. Its address is on the server of the author, checked above, and the author
    // signed the request. Accounts of one relay share a server, so the post must
    // also be under the address of the account: nobody takes away the post of another.
    if ty == "Delete" {
        let Some(object_id) = extract_object_id(&activity) else {
            return simple(StatusCode::ACCEPTED, "ignored (missing object)");
        };
        let own = format!("{}/", actor_id.trim_end_matches('/'));
        if !object_id.starts_with(&own) {
            return simple(StatusCode::ACCEPTED, "ignored (object of another author)");
        }
        let _ = state.social.mark_object_deleted(&object_id);
        let _ = state
            .social
            .remove_create_update_activities_for_object(&object_id);
        let _ = state.ui_events.send(UiEvent::new(
            "timeline",
            Some("Delete".to_string()),
            Some(object_id),
        ));
        return simple(StatusCode::ACCEPTED, "ok");
    }

    // Basic per-actor rate limiting (best-effort) to prevent a single peer from dominating.
    let now = now_ms();
    let since = now.saturating_sub(60_000);
    if let Ok((count, bytes_sum)) = state.social.global_feed_actor_stats_since(actor_id, since) {
        if count >= state.global_ingest.max_items_per_actor_per_min as u64
            || bytes_sum >= state.global_ingest.max_bytes_per_actor_per_min
        {
            return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
        }
    }
    let id = if activity_id.is_empty() {
        // best-effort stable id: sha256 of payload
        let mut hasher = sha2::Sha256::new();
        use sha2::Digest as _;
        hasher.update(&bytes);
        format!("urn:fedi3:global:{}", hex::encode(hasher.finalize()))
    } else {
        activity_id.to_string()
    };

    let _ = state.social.remove_network_copy(&activity);
    if let Err(e) = state
        .social
        .insert_global_feed_item(&id, Some(actor_id), bytes)
    {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    simple(StatusCode::ACCEPTED, "ok")
}

/// Keys of accounts not seen before that gossip may make this device look up in a
/// minute: whoever floods the topic with invented authors must not turn every
/// device into a client of the servers it names.
const GOSSIP_KEY_LOOKUPS_PER_MIN: u32 = 30;

/// Whether the account named as `actor_id` signed `activity` (see `post_proof`).
///
/// Gossip comes from whoever forwards it, so nothing in the activity proves who wrote
/// it. A post without a signature, as clients up to 0.12.16 send, is dropped here and
/// arrives from the relay of its author instead (`network_feed`).
async fn signed_by_author(
    state: &ApState,
    activity: &serde_json::Value,
    actor_id: &str,
) -> Result<(), &'static str> {
    // A post inside the activity carries the name of its author too.
    for author in ["/object/attributedTo", "/object/object/attributedTo"] {
        if let Some(author) = activity.pointer(author) {
            if !author.as_str().is_some_and(|a| same_actor(a, actor_id)) {
                return Err("ignored (object of another author)");
            }
        }
    }
    let Some(proof) = crate::post_proof::read(activity) else {
        return Err("ignored (unsigned)");
    };
    let key_owner = proof.key_id.split('#').next().unwrap_or("");
    if !same_actor(key_owner, actor_id) {
        return Err("ignored (signed by another account)");
    }
    let lookup_allowed = || async {
        rate_limit_with(
            state,
            "gossip:key-lookups",
            0,
            GOSSIP_KEY_LOOKUPS_PER_MIN,
            u64::MAX,
        )
        .await
        .is_ok()
    };
    if !state.key_resolver.is_cached(&proof.key_id).await && !lookup_allowed().await {
        return Err("ignored (too many unknown authors)");
    }
    let Ok(key) = state
        .key_resolver
        .resolve_actor_summary_for_key_id(&proof.key_id)
        .await
    else {
        return Err("ignored (author key not found)");
    };
    if !same_actor(&key.actor_url, actor_id) {
        return Err("ignored (signed by another account)");
    }
    if crate::post_proof::verify(
        activity,
        &proof,
        &key.public_key_pem,
        key.pq_signing_key.as_deref(),
    ) {
        return Ok(());
    }
    // The account may have a new key since it was last read.
    if lookup_allowed().await && state.key_resolver.forget_stale(&proof.key_id).await {
        if let Ok(fresh) = state
            .key_resolver
            .resolve_actor_summary_for_key_id(&proof.key_id)
            .await
        {
            if same_actor(&fresh.actor_url, actor_id)
                && crate::post_proof::verify(
                    activity,
                    &proof,
                    &fresh.public_key_pem,
                    fresh.pq_signing_key.as_deref(),
                )
            {
                return Ok(());
            }
        }
    }
    Err("ignored (bad signature)")
}

/// Filters and hydrates raw feed rows for a timeline response:
/// - drops activities whose object has been tombstoned (deleted posts must not
///   come back after a refresh, even if a peer replays an old Create);
/// - keeps only one Create row per object (edits/replays must not duplicate), and one
///   boost of it: the newest, which names the other accounts that boosted it
///   (`fedi3BoostedBy`);
/// - replaces embedded objects with the latest stored version so edits are shown.
pub(super) fn timeline_values(state: &ApState, raw_items: Vec<Vec<u8>>) -> Vec<serde_json::Value> {
    let mut parsed = Vec::new();
    let mut object_ids = Vec::new();
    for bytes in raw_items {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if let Some(id) = activity_object_ref_id(&v) {
            object_ids.push(id);
        }
        parsed.push(v);
    }
    let deleted = state
        .social
        .list_deleted_object_ids(&object_ids)
        .unwrap_or_default();
    let mut seen_create_objects = std::collections::HashSet::new();
    // Per boosted post: where its boost is in `out`, and who boosted it.
    let mut boosts: HashMap<String, (usize, Vec<String>)> = HashMap::new();
    let mut cache: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    let hidden = crate::moderation::Hidden::load(state);
    let mut out = Vec::new();
    for mut v in parsed {
        let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
        // Timeline entries are only Create/Announce; Update/Delete are applied
        // to the existing rows and must not occupy a slot in the response.
        if ty != "Create" && ty != "Announce" {
            continue;
        }
        let boost = ty == "Announce";
        let obj_id = activity_object_ref_id(&v);
        if let Some(id) = obj_id.as_deref() {
            if deleted.contains(id) {
                continue;
            }
            if ty == "Create" && !seen_create_objects.insert(id.to_string()) {
                continue;
            }
            if boost {
                if let Some((_, actors)) = boosts.get_mut(id) {
                    // The global and federated feeds can hold the same boost.
                    let actor = activity_actor(&v).unwrap_or("").to_string();
                    if !hidden.activity(&v) && !actors.contains(&actor) {
                        actors.push(actor);
                    }
                    continue;
                }
            }
        }
        // Only this core says why a post is where it is.
        if let Some(activity) = v.as_object_mut() {
            activity.remove("fedi3Rank");
        }
        hydrate_activity(state, &mut v, &mut cache);
        if v.get("object").is_some_and(visual_story_expired) || hidden.activity(&v) {
            continue;
        }
        if let (true, Some(id)) = (boost, obj_id) {
            let actor = activity_actor(&v).unwrap_or("").to_string();
            boosts.insert(id, (out.len(), vec![actor]));
        }
        out.push(v);
    }
    for (at, actors) in boosts.into_values() {
        if actors.len() > 1 {
            out[at]["fedi3BoostedBy"] = serde_json::json!(actors[1..]);
        }
    }
    out
}

/// Entries of the text timelines. Stories, reels and lives have their own
/// feeds and stay out, also when somebody boosts them.
pub(super) fn post_values(state: &ApState, raw_items: Vec<Vec<u8>>) -> Vec<serde_json::Value> {
    let mut items = timeline_values(state, raw_items);
    items.retain(|activity| !is_visual_post(activity));
    items
}

pub(super) fn is_visual_post(activity: &serde_json::Value) -> bool {
    activity
        .pointer("/object/fedi3MediaKind")
        .or_else(|| activity.pointer("/object/object/fedi3MediaKind"))
        .is_some()
}

pub(super) async fn global_timeline(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    if let Some(page) = ranked_page(state, query, Feed::Global).await {
        return page;
    }
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");

    let page = match state.social.list_global_feed(limit, cursor) {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let total = page.total;
    let next = page.next;
    let raw: Vec<Vec<u8>> = page.items.into_iter().map(|it| it.activity_json).collect();
    let items = post_values(state, raw);
    axum::Json(serde_json::json!({
      "total": total,
      "items": items,
      "next": next,
    }))
    .into_response()
}

pub(super) async fn discover_timeline(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    if let Some(page) = ranked_page(state, query, Feed::Discover).await {
        return page;
    }
    let limit = query_number::<u32>(query, "limit")
        .unwrap_or(50)
        .clamp(1, 200);
    let cursor_value = query_text(query, "cursor");
    let cursor = if let Some(value) = cursor_value.as_deref() {
        let Some((ms, id)) = value.split_once(':') else {
            return simple(StatusCode::BAD_REQUEST, "invalid discovery cursor");
        };
        let Ok(ms) = ms.parse::<i64>() else {
            return simple(StatusCode::BAD_REQUEST, "invalid discovery cursor");
        };
        if id.is_empty() {
            return simple(StatusCode::BAD_REQUEST, "invalid discovery cursor");
        }
        Some((ms, id))
    } else {
        None
    };
    let page = match state.social.list_discover_feed(limit, cursor) {
        Ok(page) => page,
        Err(error) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {error}")),
    };
    let raw = page
        .items
        .into_iter()
        .map(|item| item.activity_json)
        .collect();
    axum::Json(serde_json::json!({
        "total": page.total,
        "items": post_values(state, raw),
        "next": page.next,
    }))
    .into_response()
}

pub(super) async fn timeline_federated(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    if let Some(page) = ranked_page(state, query, Feed::Federated).await {
        return page;
    }
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");

    let page = match state.social.list_federated_feed(limit, cursor) {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let total = page.total;
    let next = page.next;
    let raw: Vec<Vec<u8>> = page.items.into_iter().map(|it| it.activity_json).collect();
    let items = post_values(state, raw);
    axum::Json(serde_json::json!({
      "total": total,
      "items": items,
      "next": next,
    }))
    .into_response()
}

pub(super) async fn timeline_home(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    if let Some(page) = ranked_page(state, query, Feed::Home).await {
        return page;
    }
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");

    let page = match state.social.list_home_feed(limit, cursor) {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let total = page.total;
    let next = page.next;
    let raw: Vec<Vec<u8>> = page.items.into_iter().map(|it| it.activity_json).collect();
    let items = post_values(state, raw);
    axum::Json(serde_json::json!({
      "total": total,
      "items": items,
      "next": next,
    }))
    .into_response()
}

pub(super) async fn timeline_unified(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    if let Some(page) = ranked_page(state, query, Feed::Unified).await {
        return page;
    }
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");

    let page = match state.social.list_unified_feed(limit, cursor) {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let total = page.total;
    let next = page.next;
    let raw: Vec<Vec<u8>> = page.items.into_iter().map(|it| it.activity_json).collect();
    let items = post_values(state, raw);
    axum::Json(serde_json::json!({
      "total": total,
      "items": items,
      "next": next,
    }))
    .into_response()
}

pub(super) async fn note_replies_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let note_id = query_text(query, "note").unwrap_or_default();
    if note_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing note");
    }
    // `quotes=1`: the posts that quote this one, listed like its replies.
    let quotes = query_text(query, "quotes").as_deref() == Some("1");
    let listed = if quotes {
        interaction::quotes_key(&note_id)
    } else {
        note_id.clone()
    };
    let limit = query_number::<u32>(query, "limit").unwrap_or(20).min(100);
    let cursor = query_number::<i64>(query, "cursor");
    // The reader opened the conversation: the replies that never reached this device are
    // read from the servers of the conversation.
    let fetched = if !quotes && query_text(query, "net").as_deref() == Some("1") {
        thread_replies::fetch_remote_replies(state, &note_id).await
    } else {
        thread_replies::Outcome::default()
    };

    let page = match state.social.list_note_replies(&listed, limit, cursor) {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let mut items = Vec::<serde_json::Value>::new();
    let mut cache: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    let hidden = crate::moderation::Hidden::load(state);
    let mut seen = std::collections::HashSet::new();
    for it in page.items {
        if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&it.activity_json) {
            hydrate_activity(state, &mut v, &mut cache);
            // A comment that came through its community: shown as written by its author,
            // and only if its own server says that it answers this post.
            if !quotes && v.get("type").and_then(|t| t.as_str()) == Some("Announce") {
                let comment = &v["object"];
                if comment.get("inReplyTo").and_then(|r| r.as_str()) != Some(note_id.trim()) {
                    continue;
                }
                let Some(create) = activity_from_note(comment) else {
                    continue;
                };
                v = create;
            }
            if activity_object_ref_id(&v).is_some_and(|id| {
                state.social.is_object_deleted(&id).unwrap_or(false) || !seen.insert(id)
            }) {
                continue;
            }
            if !hidden.activity(&v) {
                items.push(v);
            }
        }
    }
    axum::Json(serde_json::json!({
      "total": page.total,
      "items": items,
      "next": page.next,
      "fetched": fetched.fetched,
      "missing": fetched.missing,
    }))
    .into_response()
}

/// Posts that the app read from the outbox of a profile, completed with what this device
/// knows about them as the timelines are: replies listed here, reactions, the post
/// answered or quoted, the vote of this account. Same number and order as given.
pub(super) async fn profile_hydrate(state: &ApState, req: Request<Body>) -> Response<Body> {
    const MAX_ITEMS: usize = 100;
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 4 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let mut items = match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(serde_json::Value::Object(mut input)) => match input.remove("items") {
            Some(serde_json::Value::Array(items)) if items.len() <= MAX_ITEMS => items,
            _ => return simple(StatusCode::BAD_REQUEST, "invalid items"),
        },
        _ => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let mut cache = std::collections::HashMap::new();
    for item in items.iter_mut().filter(|item| item.is_object()) {
        hydrate_activity(state, item, &mut cache);
    }
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

pub(super) async fn profile_activities(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query: std::collections::HashMap<_, _> = parts
        .uri
        .query()
        .unwrap_or("")
        .split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k, url_decode(v)))
        .collect();
    let actor = query.get("actor").map(String::as_str).unwrap_or("").trim();
    if actor.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "actor required");
    }
    let offset = query
        .get("cursor")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    let own = actor.trim_end_matches('/') == canonical_actor_url(&state.cfg).trim_end_matches('/')
        || actor.trim_end_matches('/')
            == format!(
                "{}/users/{}",
                state.cfg.public_base_url.trim_end_matches('/'),
                state.cfg.username
            );
    let raw = match state.social.list_actor_activities(actor, own, offset, 200) {
        Ok(items) => items,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let next = if raw.len() == 200 {
        Some(offset.saturating_add(200).to_string())
    } else {
        None
    };
    let mut items = timeline_values(state, raw);
    if own {
        for item in &mut items {
            normalize_activity_actor(item, actor);
        }
    }
    axum::Json(serde_json::json!({"items": items, "next": next})).into_response()
}

pub(super) async fn suggested_actors(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query_number::<u32>(query, "limit").unwrap_or(6).min(20);
    let mut exclude = state
        .social
        .list_following_accepted_ids(500)
        .unwrap_or_default();
    exclude.push(canonical_actor_url(&state.cfg));
    exclude.extend(
        state
            .social
            .list_blocked_actors(1000, 0)
            .unwrap_or_default(),
    );
    exclude.extend(state.social.list_muted_actors().unwrap_or_default());
    match state.social.list_suggested_actor_ids(&exclude, limit) {
        Ok(ids) => axum::Json(serde_json::json!({"items": ids})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

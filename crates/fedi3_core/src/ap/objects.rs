/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reading, fetching and storing of ActivityPub objects.
use super::*;

pub(super) fn hydrate_activity(
    state: &ApState,
    activity: &mut Value,
    cache: &mut std::collections::HashMap<String, Value>,
) {
    // Attach lightweight aggregated reaction stats (Like/Announce/EmojiReact) for UI.
    // This is served from the local DB and avoids per-note UI requests.
    if !activity.get("fedi3ReactionCounts").is_some() {
        let obj_id = match activity.get("object") {
            Some(Value::String(url)) => {
                let u = url.trim();
                if u.is_empty() {
                    None
                } else {
                    Some(u.to_string())
                }
            }
            Some(v) => {
                // Support both `Create{object: Note}` and wrapper forms `Create{object: {object: Note}}`.
                v.get("id")
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        v.get("object")
                            .and_then(|o| o.get("id"))
                            .and_then(|v| v.as_str())
                    })
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            }
            None => None,
        };
        if let Some(obj_id) = obj_id {
            if let Ok(rows) = state.social.list_reaction_counts(&obj_id, 12) {
                if !rows.is_empty() {
                    let mut out = Vec::<serde_json::Value>::new();
                    for (ty, content, count) in rows {
                        out.push(serde_json::json!({
                          "type": ty,
                          "content": content,
                          "count": count,
                        }));
                    }
                    activity.as_object_mut().map(|m| {
                        m.insert(
                            "fedi3ReactionCounts".to_string(),
                            serde_json::Value::Array(out),
                        )
                    });
                }
            }
        }
    }

    // Prefer the latest stored version of the object. This is what makes an edit
    // visible after a timeline/profile refresh even when the feed row still holds
    // the original Create activity.
    let latest_obj_id = activity_object_ref_id(activity);
    let latest = latest_obj_id.as_ref().and_then(|id| {
        if state.social.is_object_deleted(id).unwrap_or(false) {
            return None;
        }
        if let Some(v) = cache.get(id) {
            return Some(v.clone());
        }
        let bytes = state.social.get_object_json(id).ok().flatten()?;
        let v = serde_json::from_slice::<Value>(&bytes).ok()?;
        cache.insert(id.clone(), v.clone());
        Some(v)
    });

    let Some(obj) = activity.get_mut("object") else {
        return;
    };

    // 1) Replace `object: "<url>"` with the latest object json if available.
    if let Value::String(url) = obj {
        let url = url.trim();
        if url.starts_with("http://") || url.starts_with("https://") {
            if let Some(v) = latest {
                *obj = v;
            } else if let Some(v) = cache.get(url).cloned() {
                *obj = v;
            } else if let Ok(Some(bytes)) = state.social.get_object_json(url) {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    cache.insert(url.to_string(), v.clone());
                    *obj = v;
                }
            }
        }
        show_own_votes(state, obj);
        return;
    }

    // 2) If `object` is embedded, replace it (or the wrapped inner Note) with the
    // latest version, then attach best-effort context previews (reply/quote).
    if let Some(latest) = latest {
        let target_id = latest_obj_id.as_deref().unwrap_or("");
        let whole_match = match obj {
            Value::Object(m) => m.get("id").and_then(|v| v.as_str()) == Some(target_id),
            _ => false,
        };
        if whole_match {
            *obj = latest;
        } else if let Value::Object(m) = obj {
            if let Some(inner) = m.get_mut("object") {
                if inner.is_object() {
                    *inner = latest;
                }
            }
        }
    }
    if let Some(obj) = activity.get_mut("object") {
        show_own_votes(state, obj);
    }
    let Some(obj_map) = activity.get_mut("object").and_then(|o| o.as_object_mut()) else {
        return;
    };
    // Who the author lets reply and quote, when not everybody.
    let post = Value::Object(std::mem::take(obj_map));
    let limits = for_app(state, &post);
    if let Value::Object(post) = post {
        *obj_map = post;
    }
    if let Some(limits) = limits {
        obj_map.insert("fedi3Interaction".to_string(), limits);
    }
    // How many people watched it, when it is a reel.
    if obj_map.get("fedi3MediaKind").is_some() {
        let mut post = Value::Object(std::mem::take(obj_map));
        show_views(state, &mut post);
        if let Value::Object(post) = post {
            *obj_map = post;
        }
    }
    // How many replies are listed here, so that the app offers them only when there are.
    let replies = obj_map
        .get("id")
        .and_then(Value::as_str)
        .and_then(|id| state.social.note_reply_count(id).ok())
        .unwrap_or(0);
    if replies > 0 {
        obj_map.insert("fedi3ReplyCount".to_string(), replies.into());
    }
    // The same for the posts that quote it. Only those that reached this device.
    let quotes = obj_map
        .get("id")
        .and_then(Value::as_str)
        .and_then(|id| {
            state
                .social
                .note_reply_count(&interaction::quotes_key(id))
                .ok()
        })
        .unwrap_or(0);
    if quotes > 0 {
        obj_map.insert("fedi3QuoteCount".to_string(), quotes.into());
    }
    hydrate_link_field(state, cache, obj_map, "inReplyTo", "fedi3InReplyToObject");
    hydrate_link_field(state, cache, obj_map, "quoteUrl", "fedi3QuoteObject");
    hydrate_link_field(state, cache, obj_map, "quoteUri", "fedi3QuoteObject");
    hydrate_link_field(state, cache, obj_map, "quote", "fedi3QuoteObject");
}

pub(super) fn hydrate_link_field(
    state: &ApState,
    cache: &mut std::collections::HashMap<String, Value>,
    obj_map: &mut serde_json::Map<String, Value>,
    field: &str,
    out_field: &str,
) {
    if obj_map.contains_key(out_field) {
        return;
    }
    let Some(Value::String(url)) = obj_map.get(field) else {
        return;
    };
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    if let Some(v) = cache.get(url).cloned() {
        obj_map.insert(out_field.to_string(), v);
        return;
    }
    if let Ok(Some(bytes)) = state.social.get_object_json(url) {
        if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
            cache.insert(url.to_string(), v.clone());
            obj_map.insert(out_field.to_string(), v);
        }
    }
}

pub(super) async fn resolve_activity_ref(
    state: &ApState,
    id_or_url: &str,
) -> Option<serde_json::Value> {
    let s = id_or_url.trim();
    if s.is_empty() {
        return None;
    }
    // Our own activity, such as the Follow that an Accept answers.
    if let Ok(Some(bytes)) = state.social.get_outbox(s) {
        return serde_json::from_slice(&bytes).ok();
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        let _ = fetch_and_store_object(state, s).await;
        if let Ok(Some(bytes)) = state.social.get_object_json(s) {
            return serde_json::from_slice(&bytes).ok();
        }
        return None;
    }
    // Fallback: maybe we stored it as a generic object.
    if let Ok(Some(bytes)) = state.social.get_object_json(s) {
        return serde_json::from_slice(&bytes).ok();
    }
    None
}

pub(super) fn extract_actor(activity: &serde_json::Value) -> Option<String> {
    // activity.actor may be string or object; fallback to activity.object.attributedTo.
    if let Some(a) = activity.get("actor") {
        if let Some(s) = a.as_str() {
            return Some(s.to_string());
        }
        if let Some(id) = a.get("id").and_then(|v| v.as_str()) {
            return Some(id.to_string());
        }
    }
    let obj = activity.get("object")?;
    if let Some(at) = obj.get("attributedTo") {
        if let Some(s) = at.as_str() {
            return Some(s.to_string());
        }
        if let Some(id) = at.get("id").and_then(|v| v.as_str()) {
            return Some(id.to_string());
        }
        if let Some(arr) = at.as_array() {
            for item in arr {
                if let Some(s) = item.as_str() {
                    return Some(s.to_string());
                }
                if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                    return Some(id.to_string());
                }
            }
        }
    }
    None
}

pub(super) fn extract_object_id(activity: &serde_json::Value) -> Option<String> {
    let obj = activity.get("object")?;
    match obj {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Object(map) => map
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        serde_json::Value::Array(arr) => arr.iter().find_map(|it| match it {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Object(map) => map
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            _ => None,
        }),
        _ => None,
    }
}

pub(super) fn extract_object_or_tombstone(
    activity: &serde_json::Value,
) -> Option<(String, Vec<u8>, bool)> {
    let obj = activity.get("object")?;
    match obj {
        serde_json::Value::Object(map) => {
            let id = map.get("id")?.as_str()?.to_string();
            let ty = map.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let is_tombstone = ty == "Tombstone";
            let bytes = serde_json::to_vec(obj).ok()?;
            Some((id, bytes, is_tombstone))
        }
        _ => None,
    }
}

/// Object id referenced by an activity, also handling the
/// `Create{object:{object:Note}}` wrapper form used by some relays.
pub(crate) fn activity_object_ref_id(activity: &serde_json::Value) -> Option<String> {
    fn id_from(v: &serde_json::Value) -> Option<String> {
        match v {
            serde_json::Value::String(s) => {
                let s = s.trim();
                if s.is_empty() {
                    None
                } else {
                    Some(s.to_string())
                }
            }
            serde_json::Value::Object(map) => map
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string()),
            _ => None,
        }
    }

    let obj = activity.get("object")?;
    match obj {
        serde_json::Value::Array(arr) => arr.iter().find_map(id_from),
        serde_json::Value::Object(map) => {
            id_from(obj).or_else(|| map.get("object").and_then(id_from))
        }
        _ => id_from(obj),
    }
}

/// Extracts the actual Note/Article from an activity, unwrapping the
/// `object: {object: Note}` form used by some relays.
pub(super) fn extract_object_deep(activity: &serde_json::Value) -> Option<(String, Vec<u8>)> {
    let obj = activity.get("object")?;
    let serde_json::Value::Object(map) = obj else {
        return None;
    };
    if let Some(inner) = map.get("object") {
        if let serde_json::Value::Object(inner_map) = inner {
            if let Some(id) = inner_map
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let bytes = serde_json::to_vec(inner).ok()?;
                return Some((id.to_string(), bytes));
            }
        }
    }
    let id = map
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let bytes = serde_json::to_vec(obj).ok()?;
    Some((id.to_string(), bytes))
}

/// Applies Create/Update/Delete semantics to every local representation of an
/// object. Called by the inbox, legacy sync, P2P sync, device sync and the local
/// outbox so that edits and deletions cannot reappear on a timeline refresh.
/// Fills fields missing from a partial Update with the previously stored object.
pub(super) fn merge_partial_update(
    social: &SocialDb,
    object_id: &str,
    update_json: &[u8],
) -> Vec<u8> {
    let Ok(Some(existing)) = social.get_object_json(object_id) else {
        return update_json.to_vec();
    };
    let Ok(existing_v) = serde_json::from_slice::<serde_json::Value>(&existing) else {
        return update_json.to_vec();
    };
    let Ok(mut update_v) = serde_json::from_slice::<serde_json::Value>(update_json) else {
        return update_json.to_vec();
    };
    let (Some(existing_map), Some(update_map)) = (existing_v.as_object(), update_v.as_object_mut())
    else {
        return update_json.to_vec();
    };
    for (k, v) in existing_map {
        if k == "id" || k == "type" || k == "content" || k == "updated" {
            continue;
        }
        update_map.entry(k.clone()).or_insert_with(|| v.clone());
    }
    serde_json::to_vec(&update_v).unwrap_or_else(|_| update_json.to_vec())
}

pub(crate) async fn apply_activity_object_semantics(
    state: &ApState,
    activity: &serde_json::Value,
) -> anyhow::Result<()> {
    let ty = activity.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match ty {
        "Create" | "Update" => {
            if let Some((obj_id, obj_json)) = extract_object_deep(activity) {
                let actor = activity
                    .get("actor")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                // A partial Update (some implementations only send changed fields)
                // must not erase published date, attachments or tags.
                let merged = if ty == "Update" {
                    merge_partial_update(&state.social, &obj_id, &obj_json)
                } else {
                    obj_json.clone()
                };
                let _ = state
                    .social
                    .upsert_object_with_actor(&obj_id, actor, merged.clone());
                // Keep every stored Create/Update activity in sync with the new
                // object content: timeline, profile/outbox and cached feeds.
                let _ = state
                    .social
                    .rewrite_activity_objects_for_object(&obj_id, &merged);
            } else if let Some(obj_id) = extract_object_id(activity) {
                let _ = fetch_and_store_object(state, &obj_id).await;
            }
        }
        "Delete" => {
            let obj_id = extract_object_id(activity)
                .or_else(|| extract_object_or_tombstone(activity).map(|(id, _, _)| id));
            let Some(obj_id) = obj_id else {
                return Ok(());
            };
            let obj_id = obj_id.trim().to_string();
            if obj_id.is_empty() {
                return Ok(());
            }
            let actor = activity
                .get("actor")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some((oid, tombstone_json, is_tombstone)) = extract_object_or_tombstone(activity)
            {
                if is_tombstone {
                    let _ = state
                        .social
                        .upsert_object_with_actor(&oid, actor, tombstone_json);
                    let _ = state.social.mark_object_deleted(&oid);
                } else {
                    let _ = state.social.mark_object_deleted(&oid);
                }
            } else {
                let _ = state.social.mark_object_deleted(&obj_id);
            }
            // Delete is terminal: drop the Create/Update rows so a refresh cannot
            // show the post again. The Delete activity itself is preserved for
            // P2P/device outbox synchronization.
            let _ = state
                .social
                .remove_create_update_activities_for_object(&obj_id);
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn actor_from_object_url(object_url: &str) -> Option<String> {
    let uri: Uri = object_url.parse().ok()?;
    let scheme = uri.scheme_str()?;
    let authority = uri.authority()?;
    let base = format!("{scheme}://{authority}");
    let path = uri.path();
    let marker = "/users/";
    let idx = path.find(marker)?;
    let rest = &path[idx + marker.len()..];
    let mut parts = rest.split('/');
    let username = parts.next()?.trim();
    if username.is_empty() {
        return None;
    }
    if parts.next()? != "objects" {
        return None;
    }
    Some(format!("{base}/users/{username}"))
}

pub(super) async fn fetch_object_from_peer(
    state: &ApState,
    object_url: &str,
) -> anyhow::Result<(bool, Option<Vec<u8>>)> {
    let Some(actor) = actor_from_object_url(object_url) else {
        return Ok((false, None));
    };
    let info = match state.delivery.resolve_actor_info(&actor).await {
        Ok(v) => v,
        Err(_) => return Ok((false, None)),
    };
    let Some(peer_id) = info.p2p_peer_id else {
        return Ok((false, None));
    };
    if !info.p2p_peer_addrs.is_empty() {
        let _ = state
            .delivery
            .p2p_add_peer_addrs(&peer_id, info.p2p_peer_addrs)
            .await;
    }

    let query = format!("?url={}", urlencoding::encode(object_url));
    let mut headers = HeaderMap::new();
    headers.insert(
        "Accept",
        "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\""
            .parse()?,
    );
    headers.insert("Host", "localhost".parse()?);
    // Signed, so that the peer can show what was addressed to this account.
    sign_request_rsa_sha256(
        &state.private_key_pem,
        &format!("{}#main-key", canonical_actor_url(&state.cfg)),
        &Method::GET,
        &format!("http://localhost/_fedi3/object{query}").parse()?,
        &mut headers,
        &[],
        &["(request-target)", "host", "date"],
    )?;
    let req = RelayHttpRequest {
        id: format!("obj-{}", now_ms()),
        method: "GET".to_string(),
        path: "/_fedi3/object".to_string(),
        query,
        headers: headers
            .iter()
            .filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.to_string())))
            .collect(),
        body_b64: "".to_string(),
    };
    let resp = match state.delivery.p2p_request(&peer_id, req).await {
        Ok(v) => v,
        Err(_) => return Ok((true, None)),
    };
    if !(200..300).contains(&resp.status) {
        return Ok((true, None));
    }
    let bytes = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
    if bytes.is_empty() {
        return Ok((true, None));
    }
    Ok((true, Some(bytes)))
}

pub(crate) async fn fetch_and_store_object(
    state: &ApState,
    object_url: &str,
) -> anyhow::Result<()> {
    // Avoid fetching local objects.
    if object_url.contains("/users/")
        && object_url.contains(state.cfg.public_base_url.trim_end_matches('/'))
    {
        return Ok(());
    }
    fetch_remote_object(state, object_url).await
}

/// Asks for an ActivityPub object, signed as this account. The outer error is an address
/// that must not be contacted, the inner one a server that does not answer.
pub(super) async fn request_object(
    state: &ApState,
    object_url: &str,
) -> anyhow::Result<anyhow::Result<reqwest::Response>> {
    crate::net_policy::check_url_allowed(object_url).await?;
    let uri: Uri = object_url.parse()?;
    let key_id = format!(
        "{}/users/{}#main-key",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let mut headers = HeaderMap::new();
    headers.insert(
        "Accept",
        "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\""
            .parse()
            .expect("static header"),
    );
    // Authorized fetch (best-effort): sign the GET.
    let _ = sign_request_rsa_sha256(
        &state.private_key_pem,
        &key_id,
        &Method::GET,
        &uri,
        &mut headers,
        &[],
        &["(request-target)", "host", "date"],
    );
    Ok(crate::net_policy::get_checked(object_url, headers).await)
}

/// Why a post cannot be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MissingPost {
    /// Its server answers that there is no such post for this account: it was deleted, or
    /// it is only for other people.
    Hidden,
    /// Its server did not answer, or not with a post.
    Unanswered,
}

/// The post at an address somebody typed: its id, or its web page when the server answers
/// there too. Nothing is tried again later, because most addresses are not posts.
pub(super) async fn find_post(state: &ApState, url: &str) -> Option<Value> {
    look_up_post(state, url).await.ok()
}

/// Like [`find_post`], and says why there is no post to show.
pub(super) async fn look_up_post(state: &ApState, url: &str) -> Result<Value, MissingPost> {
    use MissingPost::{Hidden, Unanswered};
    let stored = |id: &str| {
        let bytes = state.social.get_object_json(id).ok().flatten()?;
        serde_json::from_slice::<Value>(&bytes).ok()
    };
    let mut post = stored(url);
    if post.is_none() && state.post_delivery_mode != PostDeliveryMode::P2pOnly {
        let mut address = url.to_string();
        // A server can show the post of another one, which alone can say what is in it.
        for _ in 0..2 {
            let response = match request_object(state, &address).await {
                Ok(Ok(response)) => response,
                _ => return Err(Unanswered),
            };
            match response.status().as_u16() {
                200..=299 => {}
                401 | 403 | 404 | 410 => return Err(Hidden),
                _ => return Err(Unanswered),
            }
            let bytes =
                crate::net_policy::read_capped(response, crate::net_policy::MAX_OBJECT_DOC_BYTES)
                    .await
                    .map_err(|_| Unanswered)?;
            let mut object: Value = serde_json::from_slice(&bytes).map_err(|_| Unanswered)?;
            normalize_object(&mut object);
            let id = object["id"].as_str().ok_or(Unanswered)?.to_string();
            match object["type"].as_str() {
                Some("Tombstone") => return Err(Hidden),
                Some(ty) if is_post_type(ty) => {}
                _ => return Err(Unanswered),
            }
            if same_origin(&address, &id) {
                if stored(&id).is_none() {
                    let _ = state.social.upsert_object_with_actor(
                        &id,
                        object_author(&object),
                        object.to_string().into_bytes(),
                    );
                }
                post = Some(object);
                break;
            }
            address = id;
        }
    }
    let post = post.ok_or(Unanswered)?;
    let shown = post["type"].as_str().is_some_and(is_post_type)
        && post["id"]
            .as_str()
            .is_some_and(|id| !state.social.is_object_deleted(id).unwrap_or(false));
    if shown {
        Ok(post)
    } else {
        Err(Hidden)
    }
}

/// Like [`fetch_and_store_object`], also for the posts of the other accounts on our relay.
pub(super) async fn fetch_remote_object(state: &ApState, object_url: &str) -> anyhow::Result<()> {
    let own = format!(
        "{}/users/{}/",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    if object_url.starts_with(&own) {
        return Ok(());
    }

    let (p2p_attempted, mut bytes) = fetch_object_from_peer(state, object_url).await?;
    if bytes.is_none() {
        if state.post_delivery_mode == PostDeliveryMode::P2pOnly {
            enqueue_object_fetch(state, object_url, "p2p-only: object not available")?;
            return Ok(());
        }
        if p2p_attempted && state.p2p_relay_fallback.as_secs() > 0 {
            sleep(state.p2p_relay_fallback).await;
        }
        let resp = match request_object(state, object_url).await? {
            Ok(response) => response,
            Err(error) => {
                enqueue_object_fetch(state, object_url, &error.to_string())?;
                return Ok(());
            }
        };

        // Lemmy answers so for a deleted post.
        if resp.status() == StatusCode::GONE && same_origin(object_url, resp.url().as_str()) {
            let _ = state.social.mark_object_deleted(object_url);
            return Ok(());
        }
        if !resp.status().is_success() {
            enqueue_object_fetch(state, object_url, &format!("http {}", resp.status()))?;
            return Ok(());
        }
        bytes = match crate::net_policy::read_capped(resp, crate::net_policy::MAX_OBJECT_DOC_BYTES)
            .await
        {
            Ok(b) => Some(b),
            Err(e) => {
                enqueue_object_fetch(state, object_url, &format!("{e:#}"))?;
                return Ok(());
            }
        };
    }

    let Some(bytes) = bytes else {
        enqueue_object_fetch(state, object_url, "empty response")?;
        return Ok(());
    };
    anyhow::ensure!(
        bytes.len() <= crate::net_policy::MAX_OBJECT_DOC_BYTES,
        "object document too large"
    );
    let mut v: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => {
            enqueue_object_fetch(state, object_url, &format!("bad json: {e}"))?;
            return Ok(());
        }
    };
    normalize_object(&mut v);
    let bytes = serde_json::to_vec(&v)?;
    let id = v.get("id").and_then(|vv| vv.as_str()).unwrap_or(object_url);
    anyhow::ensure!(
        same_origin(object_url, id),
        "fetched object identity origin mismatch"
    );
    let ty = v.get("type").and_then(|vv| vv.as_str()).unwrap_or("");
    let actor_opt = object_author(&v);

    if ty == "Tombstone" {
        let _ = state
            .social
            .upsert_object_with_actor(id, actor_opt, bytes.to_vec());
        let _ = state.social.mark_object_deleted(id);
        return Ok(());
    }

    let _ = state
        .social
        .upsert_object_with_actor(id, actor_opt, bytes.to_vec());
    Ok(())
}

pub(super) fn enqueue_object_fetch(
    state: &ApState,
    object_url: &str,
    err: &str,
) -> anyhow::Result<()> {
    let next = now_ms().saturating_add(10_000);
    state
        .social
        .enqueue_object_fetch(object_url, next, Some(err))?;
    state.object_fetch.notify();
    Ok(())
}

/// Objects shown as posts. Videos of PeerTube, tracks of Funkwhale, threads of Lemmy and
/// events of Mobilizon arrive as they are, not as notes.
pub(super) fn is_post_type(ty: &str) -> bool {
    matches!(
        ty,
        "Note" | "Article" | "Question" | "Page" | "Video" | "Audio" | "Image" | "Event"
    )
}

pub(super) fn is_actor_value(v: &serde_json::Value) -> bool {
    v["type"]
        .as_str()
        .is_some_and(|ty| crate::social_db::ACTOR_TYPES.contains(&ty))
}

/// Id of the activity made here for a note that came without its own.
pub(crate) fn note_activity_id(note_id: &str) -> String {
    format!("{note_id}#search")
}

pub(super) fn activity_from_note(note: &serde_json::Value) -> Option<serde_json::Value> {
    let id = note.get("id").and_then(|v| v.as_str()).unwrap_or_default();
    if id.trim().is_empty() {
        return None;
    }
    let actor = object_author(note).unwrap_or_default();
    Some(serde_json::json!({
        "id": note_activity_id(id),
        "type": "Create",
        "actor": actor,
        "object": note.clone(),
    }))
}

pub(super) fn note_id_from_activity(v: &serde_json::Value) -> Option<String> {
    v.get("object")
        .and_then(|o| o.get("id"))
        .and_then(|id| id.as_str())
        .map(|s| s.to_string())
}

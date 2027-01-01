/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The outbox: publishing and delivery of activities.
use super::*;

pub(super) fn normalize_activity_actor(activity: &mut serde_json::Value, actor: &str) {
    if activity.get("actor").and_then(|v| v.as_str()) != Some(actor) {
        activity["actor"] = serde_json::Value::String(actor.to_string());
    }
    if let Some(obj) = activity.get_mut("object") {
        if obj.is_object() {
            obj["attributedTo"] = serde_json::Value::String(actor.to_string());
        }
    }
}

pub(super) async fn outbox_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = verify_signature_if_present(state, &parts).await {
        return resp;
    }
    // H-39: a signed requester that is a follower may see followers-only items.
    let requester = signature_requester_actor(state, &parts.headers).await;
    let requester_is_follower = requester
        .as_deref()
        .map(|actor| state.social.is_follower(actor).unwrap_or(false))
        .unwrap_or(false);
    let req = Request::from_parts(parts, body);
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let col = format!("{base}/users/{}/outbox", state.cfg.username);
    let query = req.uri().query().unwrap_or("");
    let is_page = query.contains("page=");
    let cursor = query_param(query, "cursor").map(str::to_string);

    if !is_page {
        let total = state
            .social
            .list_profile_outbox_visible(0, None, requester.as_deref(), requester_is_follower)
            .map(|p| p.total)
            .unwrap_or(0);
        let body = OrderedCollection {
            context: "https://www.w3.org/ns/activitystreams".to_string(),
            id: col.clone(),
            ty: "OrderedCollection".to_string(),
            totalItems: total,
            first: format!("{col}?page=true"),
        };
        return json_activity(StatusCode::OK, accept, &body);
    }

    let limit = 20;
    let page = match state.social.list_profile_outbox_visible(
        limit,
        cursor.clone(),
        requester.as_deref(),
        requester_is_follower,
    ) {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    // Apply the same deleted/edited filtering used by the timelines, then expose
    // only posts (Create/Announce) as the AP outbox: Update/Delete are applied in
    // place and must not show up as extra profile entries.
    let mut items = timeline_values(state, page.items);
    items.retain(|v| {
        matches!(
            v.get("type").and_then(|t| t.as_str()),
            Some("Create") | Some("Announce")
        )
    });
    // Migrated outboxes can still contain activities authored by the previous
    // actor URL. The outbox belongs to the current actor, so rewrite the
    // authorship fields before serving it to classic instances.
    let local_actor = format!("{base}/users/{}", state.cfg.username);
    for item in &mut items {
        normalize_activity_actor(item, &local_actor);
        hide_own_votes(item);
    }

    let next = page
        .next
        .as_ref()
        .map(|c| format!("{col}?page=true&cursor={c}"));
    let id = if let Some(c) = cursor.as_deref() {
        format!("{col}?page=true&cursor={c}")
    } else {
        format!("{col}?page=true")
    };
    let body = OrderedCollectionPage {
        context: context(),
        id,
        ty: "OrderedCollectionPage".to_string(),
        partOf: col,
        orderedItems: items,
        next,
    };
    not_modified_if_same(req.headers(), json_activity(StatusCode::OK, accept, &body)).await
}

/// Adds an `ETag` computed from the answer, and drops the body when the caller
/// already has it. The relay reads the outbox again every few minutes, so this
/// saves a phone from sending the same posts each time.
pub(super) async fn not_modified_if_same(
    request: &HeaderMap,
    resp: Response<Body>,
) -> Response<Body> {
    use sha2::Digest as _;
    let (mut parts, body) = resp.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return simple(StatusCode::INTERNAL_SERVER_ERROR, "invalid body");
    };
    // Weak, because the relay rewrites the authors of the answer it forwards.
    let etag = format!("W/\"{}\"", hex::encode(sha2::Sha256::digest(&bytes)));
    let same = request
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|v| v.trim() == etag);
    parts
        .headers
        .insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
    if same {
        parts.status = StatusCode::NOT_MODIFIED;
        parts.headers.remove(header::CONTENT_TYPE);
        return Response::from_parts(parts, Body::empty());
    }
    Response::from_parts(parts, Body::from(bytes))
}

pub(super) async fn outbox_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();

    // SEC-03/P0-08: the outbox is reachable from the relay tunnel and P2P, so a POST must be
    // either the local UI (internal token) or a valid HTTP Signature.
    let internal = is_internal(state, &parts.headers);
    if !internal {
        let has_signature = parts
            .headers
            .get("Signature")
            .or_else(|| parts.headers.get("signature"))
            .is_some();
        if !has_signature {
            state.net.auth_failure();
            let _ = state.social.insert_audit_event(
                "outbox",
                None,
                None,
                None,
                false,
                Some("401"),
                Some("missing internal token or signature"),
            );
            return simple(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        if let Err(resp) = verify_signature_if_present(state, &parts).await {
            return resp;
        }
        // For a POST the body must be covered by the signature too.
        let sig_header = parts
            .headers
            .get("Signature")
            .or_else(|| parts.headers.get("signature"))
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        match parse_signature_header(sig_header) {
            Ok(sig) if sig.headers.iter().any(|h| h == "digest") => {}
            _ => return simple(StatusCode::UNAUTHORIZED, "signed headers missing digest"),
        }
    }

    let body_bytes = match axum::body::to_bytes(body, 2 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if !internal {
        if let Err(e) = verify_digest(&parts.headers, &body_bytes, true) {
            return simple(StatusCode::UNAUTHORIZED, &format!("digest invalid: {e}"));
        }
    }

    let activity: serde_json::Value = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    publish_activity(state, activity).await
}

/// Publishes an activity of the account: stores it, shows it in the feeds and
/// queues its delivery. The caller has checked who asks. Answers `202` when
/// the activity was accepted.
pub(crate) async fn publish_activity(
    state: &ApState,
    mut activity: serde_json::Value,
) -> Response<Body> {
    // Basic guard: the actor must be us. With an identity anchor the canonical actor is the
    // anchor URL, while the relay URL is still accepted as an alias and normalized below so
    // that the stored/delivered activity always matches the signing key.
    let expected_actor = canonical_actor_url(&state.cfg);
    let relay_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let local_followers = format!(
        "{}/users/{}/followers",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    if let Some(actor) = activity.get("actor").and_then(|v| v.as_str()) {
        if actor != expected_actor && actor != relay_actor {
            return simple(StatusCode::FORBIDDEN, "actor mismatch");
        }
        if actor != expected_actor {
            if let serde_json::Value::Object(map) = &mut activity {
                map.insert(
                    "actor".to_string(),
                    serde_json::Value::String(expected_actor.clone()),
                );
            }
        }
    } else {
        if let serde_json::Value::Object(map) = &mut activity {
            map.insert(
                "actor".to_string(),
                serde_json::Value::String(expected_actor.clone()),
            );
        }
    }

    // Legacy servers (notably Mastodon) silently drop activities without an AS2 context.
    if activity.get("@context").is_none() {
        if let serde_json::Value::Object(map) = &mut activity {
            map.insert(
                "@context".to_string(),
                serde_json::Value::String("https://www.w3.org/ns/activitystreams".to_string()),
            );
        }
    }

    // For public posts, ensure Followers is present so legacy delivery works as expected.
    if is_public_activity(&activity) && !activity_has_recipient(&activity, &local_followers) {
        activity_add_cc(&mut activity, &local_followers);
    }

    let activity_id = activity
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| state.social.new_activity_id(&expected_actor));

    if let serde_json::Value::Object(map) = &mut activity {
        map.insert(
            "id".to_string(),
            serde_json::Value::String(activity_id.clone()),
        );
    }

    if matches!(activity["type"].as_str(), Some("Create" | "Update")) {
        add_mentions(state, &mut activity).await;
        add_community(state, &mut activity);
    }
    let activity_to = activity.get("to").cloned();
    let activity_cc = activity.get("cc").cloned();

    let activity_type = activity
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let public = is_public_activity(&activity);
    // If posting a Create(Note/Article) with embedded object, ensure the object has a stable local dereferenceable id.
    if activity_type == "Create" {
        if let Some(obj) = activity.get_mut("object") {
            if let serde_json::Value::Object(obj_map) = obj {
                let obj_id = obj_map
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .filter(|s| s.contains(&format!("/users/{}/objects/", state.cfg.username)));
                let object_id = obj_id.unwrap_or_else(|| {
                    let base = state.cfg.public_base_url.trim_end_matches('/');
                    let suffix = short_hash(&activity_id);
                    format!("{base}/users/{}/objects/{suffix}", state.cfg.username)
                });
                obj_map.insert(
                    "id".to_string(),
                    serde_json::Value::String(object_id.clone()),
                );
                match obj_map.get("attributedTo").and_then(|v| v.as_str()) {
                    Some(v) if v == relay_actor => {
                        obj_map.insert(
                            "attributedTo".to_string(),
                            serde_json::Value::String(expected_actor.clone()),
                        );
                    }
                    Some(_) => {}
                    None => {
                        obj_map.insert(
                            "attributedTo".to_string(),
                            serde_json::Value::String(expected_actor.clone()),
                        );
                    }
                }

                // Legacy servers frequently dereference the object id later; propagate audience to the object
                // so visibility remains correct even out-of-context of the Create activity.
                if !obj_map.contains_key("to") {
                    if let Some(v) = activity_to.as_ref() {
                        obj_map.insert("to".to_string(), v.clone());
                    }
                }
                if !obj_map.contains_key("cc") {
                    if let Some(v) = activity_cc.as_ref() {
                        obj_map.insert("cc".to_string(), v.clone());
                    }
                }
                if !obj_map.contains_key("published") {
                    if let Some(p) = ms_to_rfc3339(now_ms()) {
                        obj_map.insert("published".to_string(), serde_json::Value::String(p));
                    }
                }

                normalize_note_for_compat(
                    &state.cfg,
                    obj_map,
                    activity_to.as_ref(),
                    activity_cc.as_ref(),
                );

                // If the UI references uploaded media by id, expand to ActivityStreams attachments.
                expand_media_attachments(state, obj_map);

                if let Err((status, message)) = prepare_own_post(state, obj_map, public) {
                    return simple(status, message);
                }

                // The announcement of a live that is not running here could
                // never be retracted.
                if obj_map.get("fedi3MediaKind").and_then(|v| v.as_str()) == Some("live") {
                    let live_id = obj_map.get("fedi3LiveId").and_then(|v| v.as_str());
                    if let Some(live_id) = live_id.map(str::to_string) {
                        if !state.live.is_hosting(&live_id).await {
                            return simple(StatusCode::CONFLICT, "the live is not running");
                        }
                    }
                }

                if let Err((status, message)) = prepare_visual_post(
                    obj_map,
                    now_ms(),
                    cfg!(any(target_os = "android", target_os = "ios")),
                ) {
                    return simple(status, message);
                }
                if let Err(message) = crate::polls::prepare(obj_map, now_ms()) {
                    return simple(StatusCode::BAD_REQUEST, message);
                }

                if let Ok(obj_bytes) =
                    serde_json::to_vec(&serde_json::Value::Object(obj_map.clone()))
                {
                    let _ = state.social.upsert_object_with_actor(
                        &object_id,
                        Some(&expected_actor),
                        obj_bytes,
                    );
                }
            }
        }
    } else if activity_type == "Update" {
        let Some(obj) = activity.get_mut("object") else {
            return simple(StatusCode::BAD_REQUEST, "missing object");
        };
        let Some(obj_map) = obj.as_object_mut() else {
            return simple(StatusCode::BAD_REQUEST, "invalid object");
        };
        let obj_id = obj_map
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_default();
        if obj_id.is_empty() {
            return simple(StatusCode::BAD_REQUEST, "missing object id");
        }
        let local_prefix = format!("/users/{}/objects/", state.cfg.username);
        if !obj_id.contains(&local_prefix) {
            return simple(StatusCode::FORBIDDEN, "not owner");
        }
        // Visual kind and expiry are immutable after creation.
        obj_map.remove("fedi3MediaKind");
        // The options and the end of a poll are immutable too: votes were cast on them.
        for key in ["oneOf", "anyOf", "endTime", "closed", "votersCount"] {
            obj_map.remove(key);
        }
        // Preserve fields omitted by a partial Update (published, attachments,
        // tags, ...) so an edit does not erase the post metadata or its media.
        if let Ok(Some(existing)) = state.social.get_object_json(&obj_id) {
            if let Ok(existing_v) = serde_json::from_slice::<serde_json::Value>(&existing) {
                if let Some(existing_map) = existing_v.as_object() {
                    if existing_map.get("type").and_then(Value::as_str) == Some("Question") {
                        obj_map.insert("type".into(), "Question".into());
                    }
                    if existing_map.contains_key("fedi3MediaKind") {
                        obj_map.remove("expiresAt");
                        obj_map.remove("published");
                    }
                    for (k, v) in existing_map {
                        // `source` is the text before the edit.
                        if matches!(k.as_str(), "id" | "type" | "content" | "updated" | "source") {
                            continue;
                        }
                        let kept = match v {
                            // Those of the new text are added below.
                            serde_json::Value::Array(tags) if k == "tag" => tags
                                .iter()
                                .filter(|tag| tag["type"] != "Hashtag")
                                .cloned()
                                .collect(),
                            _ => v.clone(),
                        };
                        // The tags of the new text are already there.
                        if let (Some(tags), "tag") = (
                            obj_map.get_mut("tag").and_then(Value::as_array_mut),
                            k.as_str(),
                        ) {
                            for tag in kept.as_array().into_iter().flatten() {
                                if !tags.iter().any(|new| new["name"] == tag["name"]) {
                                    tags.push(tag.clone());
                                }
                            }
                            continue;
                        }
                        obj_map.entry(k.clone()).or_insert(kept);
                    }
                }
            }
        }
        if let Some(attributed) = obj_map.get("attributedTo").and_then(|v| v.as_str()) {
            if attributed != expected_actor {
                return simple(StatusCode::FORBIDDEN, "not owner");
            }
        } else {
            obj_map.insert(
                "attributedTo".to_string(),
                serde_json::Value::String(expected_actor.clone()),
            );
        }
        if !obj_map.contains_key("updated") {
            if let Some(p) = ms_to_rfc3339(now_ms()) {
                obj_map.insert("updated".to_string(), serde_json::Value::String(p));
            }
        }
        if !obj_map.contains_key("to") {
            if let Some(v) = activity_to.as_ref() {
                obj_map.insert("to".to_string(), v.clone());
            }
        }
        if !obj_map.contains_key("cc") {
            if let Some(v) = activity_cc.as_ref() {
                obj_map.insert("cc".to_string(), v.clone());
            }
        }
        normalize_note_for_compat(
            &state.cfg,
            obj_map,
            activity_to.as_ref(),
            activity_cc.as_ref(),
        );
        expand_media_attachments(state, obj_map);
        if let Ok(obj_bytes) = serde_json::to_vec(&serde_json::Value::Object(obj_map.clone())) {
            let _ =
                state
                    .social
                    .upsert_object_with_actor(&obj_id, Some(&expected_actor), obj_bytes);
        }
    } else if activity_type == "Delete" {
        let obj_id = extract_object_id(&activity).unwrap_or_default();
        if obj_id.is_empty() {
            return simple(StatusCode::BAD_REQUEST, "missing object");
        }
        let local_prefix = format!("/users/{}/objects/", state.cfg.username);
        if !obj_id.contains(&local_prefix) {
            return simple(StatusCode::FORBIDDEN, "not owner");
        }
        if let Some((oid, tombstone_json, is_tombstone)) = extract_object_or_tombstone(&activity) {
            if is_tombstone {
                let _ = state.social.upsert_object_with_actor(
                    &oid,
                    Some(&expected_actor),
                    tombstone_json,
                );
                let _ = state.social.mark_object_deleted(&oid);
            } else {
                let _ = state.social.mark_object_deleted(&oid);
            }
        } else {
            let _ = state.social.mark_object_deleted(&obj_id);
        }
    }

    if activity_type == "Undo" {
        name_undone_activity(state, &mut activity, &expected_actor);
    }
    add_context(&mut activity);

    // Encode once: i server legacy si aspettano Activity JSON in inbox.
    let activity_bytes = match serde_json::to_vec(&activity) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "unable to encode activity"),
    };

    if let Err(e) = state
        .social
        .store_outbox(&activity_id, activity_bytes.clone())
    {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }

    // Keep the outbox/feeds/object cache consistent for local edits and deletions.
    // Without this the old Create row survives and reappears on profile/timeline refresh.
    let _ = apply_activity_object_semantics(state, &activity).await;

    // Mirror local Like/Announce/EmojiReact and handle Undo for immediate UI counts.
    if let Some(ty) = activity.get("type").and_then(|v| v.as_str()) {
        let actor = expected_actor.as_str();
        if ty == "Like" || ty == "Announce" || ty == "EmojiReact" {
            if let Some(obj_id) = extract_object_id(&activity) {
                let content = activity
                    .get("content")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let _ = state.social.upsert_reaction_with_content(
                    &activity_id,
                    ty,
                    actor,
                    &obj_id,
                    content,
                );
            }
        } else if ty == "Undo" {
            // Undo { object: { id?, type: Like|Announce|EmojiReact, object: <id>, content? } }
            let inner = activity.get("object");
            if let Some(obj) = inner {
                let inner_ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if inner_ty == "Like" || inner_ty == "Announce" || inner_ty == "EmojiReact" {
                    let object_id = obj
                        .get("object")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    if !object_id.is_empty() {
                        let content = obj
                            .get("content")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let rid = obj
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .or_else(|| {
                                state
                                    .social
                                    .find_reaction_id(actor, inner_ty, object_id, content)
                                    .ok()
                                    .flatten()
                            });
                        if let Some(rid) = rid {
                            let _ = state.social.undeclare_reaction(&rid);
                            let _ = state.social.remove_reaction(&rid);
                        }
                    }
                }
            }
        }
    }

    // Add our own public posts to the federated feed (what our "instance" has seen).
    // Only Create/Announce are timeline entries; Update/Delete are applied in place
    // by `apply_activity_object_semantics`.
    let is_timeline_item = matches!(
        activity.get("type").and_then(|v| v.as_str()),
        Some("Create") | Some("Announce")
    );
    if is_timeline_item && is_public_activity(&activity) {
        let already_present = if activity.get("type").and_then(|v| v.as_str()) == Some("Create") {
            activity_object_ref_id(&activity)
                .map(|obj_id| {
                    state
                        .social
                        .feed_has_create_for_object(&obj_id)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        } else {
            false
        };
        if !already_present {
            let _ = state.social.insert_federated_feed_item(
                &activity_id,
                Some(&expected_actor),
                activity_bytes.clone(),
            );
        }

        // Also add to the DHT/global feed locally so a single peer sees its own public notes even
        // before any gossip round-trips.
        let _ = state.social.insert_global_feed_item(
            &activity_id,
            Some(&expected_actor),
            activity_bytes.clone(),
        );
    }

    let ty = activity
        .get("type")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let _ = state
        .ui_events
        .send(UiEvent::new("timeline", ty, Some(activity_id.clone())));

    // Index replies for UI: if this Create Note is a reply (inReplyTo), link it to the parent note id.
    if activity.get("type").and_then(|v| v.as_str()) == Some("Create") {
        if let Some(obj) = activity.get("object").and_then(|v| v.as_object()) {
            interaction::index_quote(state, &activity["object"], &activity_id);
            if obj.get("type").and_then(|v| v.as_str()) == Some("Note") {
                if let Some(in_reply_to) = obj.get("inReplyTo").and_then(|v| v.as_str()) {
                    let in_reply_to = in_reply_to.trim();
                    if !in_reply_to.is_empty() {
                        let _ = state
                            .social
                            .upsert_note_reply(in_reply_to, &activity_id, now_ms());
                    }
                }
            }
        }
    }

    if activity_type == "Create" {
        poll_published(state, &activity["object"]);
    }

    // The author of a quoted post is told too, and asked for the approval that some
    // servers want before they show a quote.
    let quoted = quoted_author(state, &activity).await;
    let pending =
        match enqueue_for_audience(state, &activity, &local_followers, quoted.as_slice()).await {
            Ok(pending) => pending,
            Err(resp) => return resp,
        };
    if let Some(author) = &quoted {
        request_quote(state, &activity, author).await;
    }

    // Global timeline gossip (best-effort): publish only Public activities.
    // Gossip passes through other devices: the signature of the account is what
    // tells the receivers that the post is ours.
    if is_public_activity(&activity) {
        let mut signed = activity.clone();
        let key_id = format!("{}#main-key", canonical_actor_url(&state.cfg));
        let proof = crate::chat::own_keys(state).and_then(|keys| {
            crate::post_proof::sign(&mut signed, &state.private_key_pem, &keys, &key_id)
        });
        match proof {
            Ok(()) => {
                let _ = state
                    .delivery
                    .publish_gossip(
                        "/fedi3/global/1",
                        serde_json::to_vec(&signed).unwrap_or_default(),
                    )
                    .await;
            }
            Err(e) => warn!("public post not sent by gossip: {e:#}"),
        }
    }

    // Mastodon commonly returns 202 while processing an outbox activity.
    simple(
        StatusCode::ACCEPTED,
        &format!("accepted (pending={pending})"),
    )
}

/// Queues `activity` for everybody it is addressed to, and for `also`, with retry and
/// backoff. `local_followers` stands for each follower of the account.
pub(super) async fn enqueue_for_audience(
    state: &ApState,
    activity: &Value,
    local_followers: &str,
    also: &[String],
) -> Result<u64, Response<Body>> {
    let mut recipients = extract_recipients(activity);
    if recipients.is_empty() {
        return Err(simple(
            StatusCode::BAD_REQUEST,
            "missing recipients (to/cc)",
        ));
    }
    recipients.extend(also.iter().cloned());
    recipients.retain(|r| !is_blocked_actor(state, r));
    recipients.sort();
    recipients.dedup();

    let sent_bytes = serde_json::to_vec(&for_delivery(activity)).unwrap_or_default();
    let mut pending = 0u64;
    let has_followers = recipients.iter().any(|r| r == local_followers);
    if has_followers {
        recipients.retain(|r| r != local_followers);
        let base_recipients = recipients.clone();

        let mut cursor: Option<String> = None;
        let mut delivered_batches = 0u64;
        loop {
            let page = match state.social.list_followers(1000, cursor) {
                Ok(p) => p,
                Err(e) => return Err(simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"))),
            };
            if page.items.is_empty() {
                break;
            }

            let mut batch = base_recipients.clone();
            batch.extend(
                page.items
                    .into_iter()
                    .filter(|r| !is_blocked_actor(state, r)),
            );
            batch.sort();
            batch.dedup();
            if !batch.is_empty() {
                delivered_batches = delivered_batches.saturating_add(1);
                pending = pending.saturating_add(
                    match state
                        .queue
                        .enqueue_activity(sent_bytes.clone(), batch)
                        .await
                    {
                        Ok(v) => v,
                        Err(e) => {
                            return Err(simple(
                                StatusCode::BAD_GATEWAY,
                                &format!("enqueue failed: {e}"),
                            ))
                        }
                    },
                );
            }

            cursor = page.next;
            if cursor.is_none() {
                break;
            }
        }
        // A user with no followers still has explicit `to`/`cc` recipients (e.g. a mention).
        // The follower fan-out loop above never enqueues those when the follower page is empty,
        // so deliver them directly here.
        if delivered_batches == 0 && !base_recipients.is_empty() {
            pending = pending.saturating_add(
                match state
                    .queue
                    .enqueue_activity(sent_bytes.clone(), base_recipients)
                    .await
                {
                    Ok(v) => v,
                    Err(e) => {
                        return Err(simple(
                            StatusCode::BAD_GATEWAY,
                            &format!("enqueue failed: {e}"),
                        ))
                    }
                },
            );
        }
    } else {
        if !recipients.is_empty() {
            pending = match state.queue.enqueue_activity(sent_bytes, recipients).await {
                Ok(v) => v,
                Err(e) => {
                    return Err(simple(
                        StatusCode::BAD_GATEWAY,
                        &format!("enqueue failed: {e}"),
                    ))
                }
            };
        }
    }
    Ok(pending)
}

/// Lemmy refuses an `Undo` that does not say the id of what it undoes, and others find the
/// reaction only by it. The app knows just the post.
fn name_undone_activity(state: &ApState, activity: &mut Value, me: &str) {
    let Some(inner) = activity.get_mut("object").filter(|v| v.is_object()) else {
        return;
    };
    let text = |key: &str| inner.get(key).and_then(Value::as_str).unwrap_or("").trim();
    if !text("id").is_empty() {
        return;
    }
    let content = Some(text("content")).filter(|c| !c.is_empty());
    let id = match text("type") {
        ty @ ("Like" | "Announce" | "EmojiReact") => {
            state
                .social
                .find_reaction_id(me, ty, text("object"), content)
        }
        "Follow" => state.social.find_sent_follow(text("object")),
        _ => return,
    };
    if let Ok(Some(id)) = id {
        inner["id"] = id.into();
    }
}

pub(super) fn activity_has_recipient(activity: &serde_json::Value, target: &str) -> bool {
    fn has(v: &serde_json::Value, target: &str) -> bool {
        match v {
            serde_json::Value::String(s) => s == target,
            serde_json::Value::Array(arr) => arr.iter().any(|it| has(it, target)),
            _ => false,
        }
    }
    activity.get("to").map(|v| has(v, target)).unwrap_or(false)
        || activity.get("cc").map(|v| has(v, target)).unwrap_or(false)
}

pub(super) fn activity_add_cc(activity: &mut serde_json::Value, target: &str) {
    let Some(map) = activity.as_object_mut() else {
        return;
    };
    match map.get_mut("cc") {
        Some(serde_json::Value::Array(arr)) => {
            arr.push(serde_json::Value::String(target.to_string()))
        }
        Some(serde_json::Value::String(only)) => {
            let both = serde_json::json!([only, target]);
            map.insert("cc".to_string(), both);
        }
        _ => {
            map.insert(
                "cc".to_string(),
                serde_json::Value::Array(vec![serde_json::Value::String(target.to_string())]),
            );
        }
    }
}

/// Longest caption published with a media file, in characters. It is what
/// Mastodon accepts for its own media descriptions.
pub(super) const MEDIA_CAPTION_MAX_CHARS: usize = 1500;

/// Expands the media ids of a note to ActivityStreams attachments, in order.
///
/// `attachment` items may be a media id (`"<id>"`), a media id with a caption
/// (`{"fedi3MediaId": "<id>", "name": "<caption>"}`), a URL or a complete
/// attachment. `fedi3Media: ["<id>", ...]` is accepted too. The caption is
/// published as `name`, which the other platforms read as the description.
pub(super) fn expand_media_attachments(
    state: &ApState,
    obj_map: &mut serde_json::Map<String, serde_json::Value>,
) {
    let mut out: Vec<serde_json::Value> = Vec::new();
    if let Some(serde_json::Value::Array(arr)) = obj_map.get("attachment") {
        for it in arr {
            match it {
                serde_json::Value::String(s) => {
                    let s = s.trim();
                    if s.starts_with("http://") || s.starts_with("https://") {
                        // Keep explicit URLs as-is (string form).
                        out.push(serde_json::Value::String(s.to_string()));
                    } else {
                        out.extend(media_attachment(state, s, None));
                    }
                }
                serde_json::Value::Object(map) => match map.get("fedi3MediaId") {
                    Some(id) => out.extend(media_attachment(
                        state,
                        id.as_str().unwrap_or(""),
                        map.get("name").and_then(|v| v.as_str()),
                    )),
                    None => out.push(it.clone()),
                },
                _ => {}
            }
        }
    }
    if let Some(serde_json::Value::Array(arr)) = obj_map.remove("fedi3Media") {
        for id in arr.iter().filter_map(|v| v.as_str()) {
            out.extend(media_attachment(state, id, None));
        }
    }

    if !out.is_empty() {
        obj_map.insert("attachment".to_string(), serde_json::Value::Array(out));
    }
}

/// ActivityStreams attachment of an uploaded media, `None` when unknown.
pub(super) fn media_attachment(
    state: &ApState,
    id: &str,
    caption: Option<&str>,
) -> Option<serde_json::Value> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    let item = state.social.get_media(id).ok().flatten()?;
    let media_type = item.media_type.to_ascii_lowercase();
    let ty = if media_type.starts_with("image/") {
        "Image"
    } else if media_type.starts_with("video/") {
        "Video"
    } else if media_type.starts_with("audio/") {
        "Audio"
    } else {
        "Document"
    };

    let mut doc = serde_json::Map::new();
    doc.insert("type".to_string(), ty.into());
    doc.insert("mediaType".to_string(), item.media_type.into());
    doc.insert("url".to_string(), item.url.into());
    let caption = caption.map(str::trim).unwrap_or("");
    if !caption.is_empty() {
        let caption: String = caption.chars().take(MEDIA_CAPTION_MAX_CHARS).collect();
        doc.insert("name".to_string(), caption.into());
    }
    if let Some(bh) = item.blurhash.filter(|s| !s.trim().is_empty()) {
        doc.insert("blurhash".to_string(), bh.into());
    }
    if let Some(w) = item.width.filter(|v| *v > 0) {
        doc.insert("width".to_string(), w.into());
    }
    if let Some(h) = item.height.filter(|v| *v > 0) {
        doc.insert("height".to_string(), h.into());
    }
    Some(serde_json::Value::Object(doc))
}

pub(super) fn normalize_note_for_compat(
    cfg: &ApConfig,
    obj_map: &mut serde_json::Map<String, serde_json::Value>,
    activity_to: Option<&serde_json::Value>,
    activity_cc: Option<&serde_json::Value>,
) {
    let content = obj_map
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if !content.is_empty() {
        let is_html = looks_like_html(&content);
        if !is_html {
            if !obj_map.contains_key("source") {
                obj_map.insert(
                    "source".to_string(),
                    serde_json::json!({
                        "content": content,
                        "mediaType": "text/plain"
                    }),
                );
            }
            let html = format!("<p>{}</p>", html_escape_with_breaks(&content));
            obj_map.insert("content".to_string(), serde_json::Value::String(html));
        }
    }

    let mut tags = Vec::<serde_json::Value>::new();
    if let Some(existing) = obj_map.get("tag") {
        match existing {
            serde_json::Value::Array(arr) => tags.extend(arr.iter().cloned()),
            v => tags.push(v.clone()),
        }
    }

    let mut existing_names = std::collections::HashSet::<String>::new();
    for t in &tags {
        if let Some(name) = t.get("name").and_then(|v| v.as_str()) {
            existing_names.insert(name.to_string());
        }
    }

    let text_for_tags = obj_map
        .get("source")
        .and_then(|v| v.get("content"))
        .and_then(|v| v.as_str())
        .unwrap_or(&content);
    for tag in hashtags_in(text_for_tags) {
        let name = format!("#{tag}");
        if existing_names.insert(name.clone()) {
            let href = format!(
                "{}/tags/{}",
                cfg.public_base_url.trim_end_matches('/'),
                urlencoding::encode(&tag)
            );
            tags.push(serde_json::json!({
                "type": "Hashtag",
                "name": name,
                "href": href,
            }));
        }
    }

    for actor in collect_recipient_actors(activity_to, activity_cc) {
        // Already named, as the author writes it, by a handle in the text.
        if tags.iter().any(|tag| tag["href"] == actor.as_str()) {
            continue;
        }
        if let Some(name) = actor_mention_name(&actor) {
            if existing_names.insert(name.clone()) {
                tags.push(serde_json::json!({
                    "type": "Mention",
                    "name": name,
                    "href": actor,
                }));
            }
        }
    }

    if !tags.is_empty() {
        obj_map.insert("tag".to_string(), serde_json::Value::Array(tags));
    }
}

pub(super) fn looks_like_html(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    t.contains('<') && t.contains('>')
}

pub(super) fn html_escape_with_breaks(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push_str("<br>"),
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn collect_recipient_actors(
    to: Option<&serde_json::Value>,
    cc: Option<&serde_json::Value>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut add = |v: &serde_json::Value| {
        if let Some(s) = v.as_str() {
            if s.contains("activitystreams#Public") {
                return;
            }
            if s.ends_with("/followers") {
                return;
            }
            if s.starts_with("http://") || s.starts_with("https://") {
                out.push(s.to_string());
            }
        }
    };
    if let Some(v) = to {
        match v {
            serde_json::Value::Array(arr) => arr.iter().for_each(&mut add),
            _ => add(v),
        }
    }
    if let Some(v) = cc {
        match v {
            serde_json::Value::Array(arr) => arr.iter().for_each(&mut add),
            _ => add(v),
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The name of a mention. Servers find who is mentioned by its address, which is not always
/// `/users/<name>`: Lemmy has `/u/` and `/c/`, PeerTube `/accounts/`, Friendica `/profile/`,
/// Misskey an id. Without the mention nobody there would be notified.
pub(super) fn actor_mention_name(actor: &str) -> Option<String> {
    let uri = actor.parse::<Uri>().ok()?;
    let host = uri.host()?.trim();
    if host.is_empty() {
        return None;
    }
    let mut parts = uri.path().split('/').filter(|part| !part.is_empty());
    let user = match parts.clone().position(|part| part == "users") {
        Some(at) => parts.nth(at + 1),
        None => parts.next_back(),
    };
    // WordPress: `https://blog.example/?author=1`.
    let user = user.unwrap_or(host).trim_start_matches('@');
    Some(format!("@{user}@{host}"))
}

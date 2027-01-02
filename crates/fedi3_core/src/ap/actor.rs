/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The actor document and its collections.
use super::*;

#[derive(Serialize)]
#[allow(non_snake_case)]
pub(super) struct PublicKey {
    pub(super) id: String,
    pub(super) owner: String,
    pub(super) publicKeyPem: String,
}

#[derive(Serialize)]
pub(super) struct ActorEndpoints {
    #[serde(rename = "sharedInbox")]
    pub(super) shared_inbox: String,
    #[serde(rename = "fedi3PeerId", skip_serializing_if = "Option::is_none")]
    pub(super) fedi3_peer_id: Option<String>,
    #[serde(rename = "fedi3PeerAddrs", skip_serializing_if = "Vec::is_empty")]
    pub(super) fedi3_peer_addrs: Vec<String>,
    #[serde(rename = "fedi3ChatBundle", skip_serializing_if = "Option::is_none")]
    pub(super) fedi3_chat_bundle: Option<chat::ChatBundle>,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
pub(super) struct Actor {
    #[serde(rename = "@context")]
    pub(super) context: Value,
    pub(super) id: String,
    #[serde(rename = "type")]
    pub(super) ty: String,
    pub(super) preferredUsername: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) published: Option<String>,
    #[serde(
        rename = "manuallyApprovesFollowers",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) manually_approves_followers: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) attachment: Vec<ActorField>,
    #[serde(rename = "alsoKnownAs", skip_serializing_if = "Vec::is_empty")]
    pub(super) also_known_as: Vec<String>,
    pub(super) followers: String,
    pub(super) following: String,
    pub(super) inbox: String,
    pub(super) outbox: String,
    pub(super) endpoints: ActorEndpoints,
    pub(super) publicKey: PublicKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) icon: Option<ActorImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) image: Option<ActorImage>,
    /// Picture behind the profile page, as Sharkey and Akkoma write it.
    #[serde(rename = "backgroundUrl", skip_serializing_if = "Option::is_none")]
    pub(super) background: Option<ActorImage>,
    /// What only Fedi3 shows: the style, and the pinned posts for when this device is off.
    #[serde(rename = "fedi3Profile", skip_serializing_if = "Option::is_none")]
    pub(super) fedi3_profile: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) discoverable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) indexable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) featured: Option<String>,
    #[serde(rename = "featuredTags", skip_serializing_if = "Option::is_none")]
    pub(super) featured_tags: Option<String>,
    #[serde(rename = "fedi3ChatBundle", skip_serializing_if = "Option::is_none")]
    pub(super) fedi3_chat_bundle: Option<chat::ChatBundle>,
}

#[derive(Serialize)]
pub(super) struct ActorField {
    #[serde(rename = "type")]
    pub(super) ty: String,
    pub(super) name: String,
    pub(super) value: String,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
pub(super) struct ActorImage {
    #[serde(rename = "type")]
    pub(super) ty: String,
    pub(super) mediaType: String,
    pub(super) url: String,
}

pub(super) async fn profile_refresh_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match send_profile_update(state).await {
        Ok(pending) => simple(StatusCode::OK, &format!("ok (pending={pending})")),
        Err(e) => {
            warn!("profile update failed: {e:#}");
            simple(StatusCode::BAD_GATEWAY, &format!("update failed: {e:#}"))
        }
    }
}

pub(super) async fn send_profile_update(state: &ApState) -> anyhow::Result<u64> {
    // The identity the followers know: the anchor when there is one.
    let actor_id = canonical_actor_url(&state.cfg);
    let actor = published_actor(state);
    let activity_id = state.social.new_activity_id(&actor_id);
    let update = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": activity_id,
        "type": "Update",
        "actor": actor_id,
        "object": actor,
    });

    let mut targets = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = state.social.list_followers(500, cursor)?;
        targets.extend(page.items.into_iter().filter(|v| !v.trim().is_empty()));
        let next = page.next;
        if next.is_none() {
            break;
        }
        cursor = next;
    }

    targets.sort();
    targets.dedup();

    if targets.is_empty() {
        return Ok(0);
    }
    let bytes = serde_json::to_vec(&update).context("encode update activity")?;
    let pending = state.queue.enqueue_activity(bytes, targets).await?;
    Ok(pending)
}

fn actor_image(url: &Option<String>, media_type: &Option<String>) -> Option<ActorImage> {
    let url = url.as_deref().filter(|s| !s.trim().is_empty())?;
    Some(ActorImage {
        ty: "Image".to_string(),
        mediaType: media_type
            .clone()
            .unwrap_or_else(|| "image/png".to_string()),
        url: url.to_string(),
    })
}

pub(super) fn build_local_actor(cfg: &ApConfig) -> Actor {
    let base = cfg.public_base_url.trim_end_matches('/');
    // Transport resources (inbox/outbox/collections) must be dereferenceable by remote
    // servers, so they always live on the relay base. Only the canonical actor identity can
    // be moved to a separate anchor (a cheap static host), which decouples the identity from
    // the relay operator.
    let transport = format!("{base}/users/{}", cfg.username);
    let anchor_base = cfg
        .anchor_actor_url
        .as_deref()
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty());
    let id = match anchor_base {
        Some(anchor) => format!("{anchor}/users/{}", cfg.username),
        None => transport.clone(),
    };
    let inbox = format!("{transport}/inbox");
    let outbox = format!("{transport}/outbox");
    let followers = format!("{transport}/followers");
    let following = format!("{transport}/following");
    // A shared inbox is only useful when the receiving instance can expand collection
    // recipients (e.g. `.../followers`). The relay has no follow graph, so its shared inbox
    // rejects followers-only deliveries with "no local recipients". Advertising the user's own
    // inbox keeps every delivery correct: the relay routes by path to the right tunnel.
    let shared_inbox = format!("{transport}/inbox");
    let key_id = format!("{id}#main-key");

    let icon = actor_image(&cfg.icon_url, &cfg.icon_media_type);
    let image = actor_image(&cfg.image_url, &cfg.image_media_type);
    let background = actor_image(&cfg.background_url, &cfg.background_media_type);

    Actor {
        context: context(),
        id: id.clone(),
        ty: "Person".to_string(),
        preferredUsername: cfg.username.clone(),
        name: cfg
            .display_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Some(cfg.username.clone())),
        url: Some(id.clone()),
        summary: cfg.summary.clone().or_else(|| Some(String::new())),
        published: cfg.published_ms.and_then(ms_to_rfc3339),
        manually_approves_followers: Some(cfg.manually_approves_followers),
        attachment: cfg
            .profile_fields
            .iter()
            .map(|f| ActorField {
                ty: "PropertyValue".to_string(),
                name: f.name.trim().to_string(),
                value: f.value.trim().to_string(),
            })
            .filter(|f| !f.name.is_empty() && !f.value.is_empty())
            .collect(),
        also_known_as: {
            let mut aliases = cfg.also_known_as.clone();
            if id != transport {
                aliases.push(transport.clone());
            }
            aliases
        },
        followers,
        following,
        inbox,
        outbox,
        endpoints: ActorEndpoints {
            shared_inbox,
            fedi3_peer_id: cfg.p2p_peer_id.clone(),
            fedi3_peer_addrs: cfg.p2p_peer_addrs.clone(),
            fedi3_chat_bundle: None,
        },
        publicKey: PublicKey {
            id: key_id,
            owner: id.clone(),
            publicKeyPem: cfg.public_key_pem.clone(),
        },
        icon,
        image,
        background,
        fedi3_profile: (!cfg.profile_style.is_empty())
            .then(|| serde_json::json!({ "style": cfg.profile_style })),
        discoverable: Some(true),
        indexable: Some(true),
        featured: Some(format!("{transport}/collections/featured")),
        featured_tags: Some(format!("{transport}/collections/featuredTags")),
        fedi3_chat_bundle: None,
    }
}

fn published_actor(state: &ApState) -> Actor {
    let mut actor = build_local_actor(&state.cfg);
    actor.fedi3_chat_bundle = chat::build_chat_bundle(state).ok();
    actor.endpoints.fedi3_chat_bundle = actor.fedi3_chat_bundle.clone();
    let pinned: Vec<Value> = pinned_posts(state)
        .into_iter()
        .map(|mut post| post["id"].take())
        .collect();
    if !pinned.is_empty() {
        actor
            .fedi3_profile
            .get_or_insert_with(|| serde_json::json!({}))["pinned"] = pinned.into();
    }
    actor
}

/// As many as Mastodon shows.
const MAX_PINNED: usize = 5;

/// A post of this account that everybody can read.
fn own_public_post(state: &ApState, id: &str) -> Option<Value> {
    if state.social.is_object_deleted(id).unwrap_or(true) {
        return None;
    }
    let bytes = state.social.get_object_json(id).ok().flatten()?;
    let post: Value = serde_json::from_slice(&bytes).ok()?;
    let own = post["attributedTo"].as_str()? == canonical_actor_url(&state.cfg);
    (own && is_post_type(post["type"].as_str()?) && crate::delivery::is_public_activity(&post))
        .then_some(post)
}

/// The posts at the top of the profile, the last pinned first. One that was deleted, or
/// is no longer public, is not among them.
fn pinned_posts(state: &ApState) -> Vec<Value> {
    pinned_ids(state)
        .iter()
        .filter_map(|id| own_public_post(state, id))
        .collect()
}

fn pinned_ids(state: &ApState) -> Vec<String> {
    let extras = state.social.profile_extras().unwrap_or_default();
    extras
        .get("pinned")
        .and_then(|ids| serde_json::from_str(ids).ok())
        .unwrap_or_default()
}

fn pinned_answer(state: &ApState) -> Response<Body> {
    let ids: Vec<Value> = pinned_posts(state)
        .into_iter()
        .map(|mut post| post["id"].take())
        .collect();
    axum::Json(serde_json::json!({ "ids": ids, "max": MAX_PINNED })).into_response()
}

/// `GET /_fedi3/profile/pinned`: the addresses of the pinned posts.
pub(super) async fn profile_pinned_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    pinned_answer(state)
}

#[derive(serde::Deserialize)]
struct PinRequest {
    id: String,
    pinned: bool,
}

/// `POST /_fedi3/profile/pinned`: puts a post at the top of the profile, or takes it away.
pub(super) async fn profile_pinned_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: PinRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let mut ids: Vec<String> = pinned_posts(state)
        .iter()
        .filter_map(|post| post["id"].as_str().map(str::to_string))
        .filter(|id| *id != request.id)
        .collect();
    if request.pinned {
        if own_public_post(state, &request.id).is_none() {
            return simple(StatusCode::BAD_REQUEST, "not a public post of this account");
        }
        if ids.len() >= MAX_PINNED {
            return simple(StatusCode::CONFLICT, "too many pinned posts");
        }
        ids.insert(0, request.id);
    }
    let stored = serde_json::to_string(&ids).unwrap_or_default();
    if let Err(e) = state.social.set_profile_extra("pinned", &stored) {
        warn!("pin post: {e:#}");
        return simple(StatusCode::INTERNAL_SERVER_ERROR, "post not pinned");
    }
    // The other servers read the pinned posts again with the profile.
    if let Err(e) = send_profile_update(state).await {
        warn!("profile update failed: {e:#}");
    }
    pinned_answer(state)
}

/// The pinned posts as the other servers read them, all in one page.
pub(super) async fn featured_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = verify_signature_if_present(state, &parts).await {
        return resp;
    }
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let id = format!("{base}/users/{}/collections/featured", state.cfg.username);
    let posts = pinned_posts(state);
    let mut body = serde_json::json!({
        "@context": context(),
        "id": id,
        "type": "OrderedCollection",
        "totalItems": posts.len(),
        "orderedItems": posts,
    });
    if parts.uri.query().is_some_and(|q| q.contains("page=")) {
        body["id"] = format!("{id}?page=true").into();
        body["type"] = "OrderedCollectionPage".into();
        body["partOf"] = id.into();
    }
    json_activity(StatusCode::OK, accept, &body)
}

pub(super) async fn actor_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = verify_signature_if_present(state, &parts).await {
        return resp;
    }

    let actor = published_actor(state);

    json_activity(StatusCode::OK, accept, &actor)
}

pub(super) fn ms_to_rfc3339(ms: i64) -> Option<String> {
    let secs = ms.checked_div(1000)?;
    let nanos = (ms.rem_euclid(1000) * 1_000_000) as u32;
    let dt = time::OffsetDateTime::from_unix_timestamp(secs).ok()?
        + time::Duration::nanoseconds(nanos as i64);
    dt.format(&time::format_description::well_known::Rfc3339)
        .ok()
}

#[derive(Serialize)]
#[allow(non_snake_case)]
pub(super) struct OrderedCollection {
    #[serde(rename = "@context")]
    pub(super) context: String,
    pub(super) id: String,
    #[serde(rename = "type")]
    pub(super) ty: String,
    pub(super) totalItems: u64,
    pub(super) first: String,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
pub(super) struct OrderedCollectionPage<T> {
    #[serde(rename = "@context")]
    pub(super) context: Value,
    pub(super) id: String,
    #[serde(rename = "type")]
    pub(super) ty: String,
    pub(super) partOf: String,
    pub(super) orderedItems: Vec<T>,
    pub(super) next: Option<String>,
}

pub(super) async fn followers_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    collection_get_string(state, req, accept, "followers").await
}

pub(super) async fn following_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    collection_get_string(state, req, accept, "following").await
}

pub(super) async fn collection_get_string(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
    kind: &str,
) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = verify_signature_if_present(state, &parts).await {
        return resp;
    }
    let req = Request::from_parts(parts, body);
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let col = format!("{base}/users/{}/{}", state.cfg.username, kind);
    let query = req.uri().query().unwrap_or("");
    let is_page = query.contains("page=");
    // Some client/server implementations send Mastodon-like paging params.
    let cursor = ["cursor", "max_id", "since_id", "min_id"]
        .iter()
        .find_map(|name| query_text(query, name));

    if !is_page {
        // Top-level OrderedCollection
        let total = match kind {
            "followers" => state.social.list_followers(0, None).map(|p| p.total),
            "following" => state.social.list_following(0, None).map(|p| p.total),
            _ => Ok(0),
        };
        let total_items = total.unwrap_or(0);
        let body = OrderedCollection {
            context: "https://www.w3.org/ns/activitystreams".to_string(),
            id: col.clone(),
            ty: "OrderedCollection".to_string(),
            totalItems: total_items,
            first: format!("{col}?page=true"),
        };
        return json_activity(StatusCode::OK, accept, &body);
    }

    let limit = 20;
    let page = match kind {
        "followers" => state.social.list_followers(limit, cursor.clone()),
        "following" => state.social.list_following(limit, cursor.clone()),
        _ => Ok(crate::social_db::CollectionPage {
            total: 0,
            items: vec![],
            next: None,
        }),
    };
    let page = match page {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let next = page.next.as_ref().map(|c| page_link(&col, c));
    let id = if let Some(c) = cursor.as_deref() {
        page_link(&col, c)
    } else {
        format!("{col}?page=true")
    };
    let body = OrderedCollectionPage {
        context: context(),
        id,
        ty: "OrderedCollectionPage".to_string(),
        partOf: col,
        orderedItems: page.items,
        next,
    };
    json_activity(StatusCode::OK, accept, &body)
}

pub(super) async fn empty_collection_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
    kind: &str,
) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = verify_signature_if_present(state, &parts).await {
        return resp;
    }
    let req = Request::from_parts(parts, body);
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let col = format!("{base}/users/{}/collections/{kind}", state.cfg.username);
    let query = req.uri().query().unwrap_or("");
    let is_page = query.contains("page=");

    if !is_page {
        let body = OrderedCollection {
            context: "https://www.w3.org/ns/activitystreams".to_string(),
            id: col.clone(),
            ty: "OrderedCollection".to_string(),
            totalItems: 0,
            first: format!("{col}?page=true"),
        };
        return json_activity(StatusCode::OK, accept, &body);
    }

    let id = format!("{col}?page=true");
    let body = OrderedCollectionPage::<serde_json::Value> {
        context: context(),
        id,
        ty: "OrderedCollectionPage".to_string(),
        partOf: col,
        orderedItems: Vec::new(),
        next: None,
    };
    json_activity(StatusCode::OK, accept, &body)
}

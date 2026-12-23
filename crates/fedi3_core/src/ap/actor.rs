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
    pub(super) context: Vec<String>,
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
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let actor_id = format!("{base}/users/{}", state.cfg.username);
    let mut actor = build_local_actor(&state.cfg);
    actor.fedi3_chat_bundle = chat::build_chat_bundle(state).ok();
    actor.endpoints.fedi3_chat_bundle = actor.fedi3_chat_bundle.clone();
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

    let icon = cfg
        .icon_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|url| ActorImage {
            ty: "Image".to_string(),
            mediaType: cfg
                .icon_media_type
                .clone()
                .unwrap_or_else(|| "image/png".to_string()),
            url: url.to_string(),
        });
    let image = cfg
        .image_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|url| ActorImage {
            ty: "Image".to_string(),
            mediaType: cfg
                .image_media_type
                .clone()
                .unwrap_or_else(|| "image/png".to_string()),
            url: url.to_string(),
        });

    Actor {
        context: vec![
            "https://www.w3.org/ns/activitystreams".to_string(),
            "https://w3id.org/security/v1".to_string(),
            "http://joinmastodon.org/ns#".to_string(),
        ],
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
        published: cfg.published_ms.and_then(|ms| ms_to_rfc3339(ms)),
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
        discoverable: Some(true),
        indexable: Some(true),
        featured: Some(format!("{transport}/collections/featured")),
        featured_tags: Some(format!("{transport}/collections/featuredTags")),
        fedi3_chat_bundle: None,
    }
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

    let mut actor = build_local_actor(&state.cfg);
    actor.fedi3_chat_bundle = chat::build_chat_bundle(state).ok();
    actor.endpoints.fedi3_chat_bundle = actor.fedi3_chat_bundle.clone();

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
    pub(super) context: String,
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
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| v.to_string())
        .or_else(|| {
            // Some client/server implementations send Mastodon-like paging params.
            query
                .split('&')
                .find(|p| {
                    p.starts_with("max_id=")
                        || p.starts_with("since_id=")
                        || p.starts_with("min_id=")
                })
                .and_then(|p| p.split_once('='))
                .map(|(_, v)| v.to_string())
        });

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
        context: "https://www.w3.org/ns/activitystreams".to_string(),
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
        context: "https://www.w3.org/ns/activitystreams".to_string(),
        id,
        ty: "OrderedCollectionPage".to_string(),
        partOf: col,
        orderedItems: Vec::new(),
        next: None,
    };
    json_activity(StatusCode::OK, accept, &body)
}

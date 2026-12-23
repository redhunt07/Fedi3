use rusqlite::OptionalExtension;
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use anyhow::Context;
use axum::{
    body::Body,
    http::{header, HeaderValue, Request, Response, StatusCode},
    response::IntoResponse,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::RelayHttpRequest;
use http::{HeaderMap, Method, Uri};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::Mutex;

use crate::chat;
use crate::delivery::{extract_recipients, is_public_activity, Delivery};
use crate::delivery_queue::{DeliveryQueue, PostDeliveryMode};
use crate::http_retry::send_with_retry_metrics;
use crate::http_sig::{
    build_signing_string, parse_signature_header, require_min_signed_headers,
    sign_request_rsa_sha256, verify_date, verify_digest, verify_signature_rsa_sha256, KeyResolver,
};
use crate::media_backend as media_store;
use crate::net_metrics::NetMetrics;
use crate::object_fetch::ObjectFetchWorker;
use crate::social_db::{FollowingStatus, SocialDb};
use crate::ui_events::UiEvent;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::stream::unfold;
use serde_json::Value;
use std::convert::Infallible;
use tokio::sync::broadcast;
use tokio::time::sleep;
use tracing::{debug, warn};

#[derive(Clone)]
pub struct ApConfig {
    pub username: String,
    pub domain: String,
    pub public_base_url: String,
    /// Canonical identity anchor (e.g. `https://alice.example`) when it differs from the relay
    /// transport base. The actor `id`/`url`/key id live on the anchor; inbox/outbox/collections
    /// stay on the relay so every dynamic resource remains dereferenceable.
    pub anchor_actor_url: Option<String>,
    pub relay_base_url: Option<String>,
    pub relay_token: Option<String>,
    pub public_key_pem: String,
    pub also_known_as: Vec<String>,
    pub p2p_peer_id: Option<String>,
    pub p2p_peer_addrs: Vec<String>,
    pub display_name: Option<String>,
    pub summary: Option<String>,
    pub icon_url: Option<String>,
    pub icon_media_type: Option<String>,
    pub image_url: Option<String>,
    pub image_media_type: Option<String>,
    pub profile_fields: Vec<ProfileField>,
    pub manually_approves_followers: bool,
    pub published_ms: Option<i64>,
    /// Block inbound/outbound interactions with these domains (exact or suffix, e.g. `example.com` or `*.example.com`).
    pub blocked_domains: Vec<String>,
    /// Block inbound/outbound interactions with these actors (exact actor id URL).
    pub blocked_actors: Vec<String>,
    /// Mailbox cache TTL for P2P store-and-forward (seconds).
    pub p2p_cache_ttl_secs: u64,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ProfileField {
    pub name: String,
    pub value: String,
}

#[derive(Clone)]
pub struct ApState {
    /// What the account is doing on this and on its other devices.
    pub devices: Arc<crate::device_activity::DeviceActivities>,
    /// Wakes the worker that tells the other devices what was watched here.
    pub stories_seen: Arc<tokio::sync::Notify>,
    pub cfg: ApConfig,
    pub private_key_pem: String,
    pub key_resolver: Arc<KeyResolver>,
    pub delivery: Arc<Delivery>,
    pub queue: Arc<DeliveryQueue>,
    pub social: Arc<SocialDb>,
    pub http: reqwest::Client,
    pub object_fetch: ObjectFetchWorker,
    pub max_date_skew: Duration,
    pub data_dir: std::path::PathBuf,
    pub media_cfg: media_store::MediaConfig,
    pub media_backend: std::sync::Arc<dyn media_store::MediaBackend>,
    pub net: Arc<NetMetrics>,
    pub ui_events: broadcast::Sender<UiEvent>,
    /// Token (best-effort) to prevent exposure of internal endpoints if the embedded server is reachable.
    pub internal_token: String,
    pub global_ingest: GlobalIngestPolicy,
    pub post_delivery_mode: PostDeliveryMode,
    pub p2p_relay_fallback: Duration,
    pub inbox_limits: InboxRateLimits,
    pub inbox_limiter: Arc<Mutex<HashMap<String, RateState>>>,
    /// Maximum accepted request body size (bytes), shared with the axum body limit.
    pub max_body_bytes: usize,
    /// Conference signalling and SFU host (`p2p.conference_enable`).
    pub conference: Arc<crate::conference::ConferenceManager>,
    /// Live broadcasts: the one this account hosts and the one it watches.
    pub live: Arc<crate::live::LiveManager>,
    /// Video message that the app of this computer is recording.
    pub notes: Arc<crate::note_record::NoteRecorder>,
}

#[derive(Clone, Debug)]
pub struct GlobalIngestPolicy {
    pub max_items_per_actor_per_min: u32,
    pub max_bytes_per_actor_per_min: u64,
}

#[derive(Clone, Debug)]
pub struct InboxRateLimits {
    pub max_reqs_per_min: u32,
    pub max_bytes_per_min: u64,
    /// Persistent quota window (best-effort), applied after signature validation.
    pub max_reqs_per_day: u32,
    pub max_bytes_per_day: u64,
}

#[derive(Debug, Default)]
pub struct RateState {
    window_start_ms: i64,
    reqs: u32,
    bytes: u64,
}

#[derive(Serialize)]
struct Webfinger {
    subject: String,
    links: Vec<WebfingerLink>,
}

#[derive(Serialize)]
struct WebfingerLink {
    rel: String,
    #[serde(rename = "type")]
    ty: String,
    href: String,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct PublicKey {
    id: String,
    owner: String,
    publicKeyPem: String,
}

#[derive(Serialize)]
struct ActorEndpoints {
    #[serde(rename = "sharedInbox")]
    shared_inbox: String,
    #[serde(rename = "fedi3PeerId", skip_serializing_if = "Option::is_none")]
    fedi3_peer_id: Option<String>,
    #[serde(rename = "fedi3PeerAddrs", skip_serializing_if = "Vec::is_empty")]
    fedi3_peer_addrs: Vec<String>,
    #[serde(rename = "fedi3ChatBundle", skip_serializing_if = "Option::is_none")]
    fedi3_chat_bundle: Option<chat::ChatBundle>,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct Actor {
    #[serde(rename = "@context")]
    context: Vec<String>,
    id: String,
    #[serde(rename = "type")]
    ty: String,
    preferredUsername: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    published: Option<String>,
    #[serde(
        rename = "manuallyApprovesFollowers",
        skip_serializing_if = "Option::is_none"
    )]
    manually_approves_followers: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attachment: Vec<ActorField>,
    #[serde(rename = "alsoKnownAs", skip_serializing_if = "Vec::is_empty")]
    also_known_as: Vec<String>,
    followers: String,
    following: String,
    inbox: String,
    outbox: String,
    endpoints: ActorEndpoints,
    publicKey: PublicKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<ActorImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<ActorImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    discoverable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    indexable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    featured: Option<String>,
    #[serde(rename = "featuredTags", skip_serializing_if = "Option::is_none")]
    featured_tags: Option<String>,
    #[serde(rename = "fedi3ChatBundle", skip_serializing_if = "Option::is_none")]
    fedi3_chat_bundle: Option<chat::ChatBundle>,
}

#[derive(Serialize)]
struct ActorField {
    #[serde(rename = "type")]
    ty: String,
    name: String,
    value: String,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct ActorImage {
    #[serde(rename = "type")]
    ty: String,
    mediaType: String,
    url: String,
}

pub async fn handle_request(state: &ApState, mut req: Request<Body>) -> Response<Body> {
    let cors_origin = if req.headers().contains_key(http::header::ORIGIN) {
        crate::client_auth::allowed_origin(&state.social, req.headers())
    } else {
        None
    };
    if req.method() == Method::OPTIONS {
        if let Some(resp) = client_api_preflight(state, &req, cors_origin.as_deref()) {
            return add_security_headers(resp);
        }
    }
    let cors_route =
        crate::client_auth::client_route(req.method(), req.uri().path(), &state.cfg.username)
            .is_some();
    let resp = match client_token_gate(state, &mut req) {
        Ok(()) => route_request(state, req).await,
        Err(resp) => add_security_headers(resp),
    };
    match cors_origin {
        Some(origin) if cors_route => add_cors_headers(resp, &origin),
        _ => resp,
    }
}

/// Request extension set when a valid client token authenticated the request.
#[derive(Clone, Debug)]
pub(crate) struct ClientSession(pub crate::client_auth::TokenInfo);

const CORS_ALLOW_METHODS: &str = "GET, HEAD, POST, OPTIONS";
// Deliberately excludes `X-Fedi3-Internal`: a web page must never use the internal token.
const CORS_ALLOW_HEADERS: &str = "Authorization, Content-Type, Accept, Last-Event-ID";
const CORS_EXPOSE_HEADERS: &str = "WWW-Authenticate, Retry-After, X-Request-Id";

fn add_cors_headers(mut resp: Response<Body>, origin: &str) -> Response<Body> {
    let Ok(origin) = HeaderValue::from_str(origin) else {
        return resp;
    };
    let h = resp.headers_mut();
    h.insert(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    h.append(http::header::VARY, HeaderValue::from_static("Origin"));
    h.insert(
        http::header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static(CORS_EXPOSE_HEADERS),
    );
    resp
}

/// Answer a CORS preflight on the client API. Returns `None` when the request is not a
/// preflight (no `Origin` or no `Access-Control-Request-Method`), so it is routed normally.
fn client_api_preflight(
    state: &ApState,
    req: &Request<Body>,
    allowed_origin: Option<&str>,
) -> Option<Response<Body>> {
    req.headers().get(http::header::ORIGIN)?;
    let requested = req
        .headers()
        .get(http::header::ACCESS_CONTROL_REQUEST_METHOD)?
        .to_str()
        .ok()
        .and_then(|m| Method::from_bytes(m.trim().as_bytes()).ok());
    let route_ok = requested.as_ref().is_some_and(|m| {
        crate::client_auth::client_route(m, req.uri().path(), &state.cfg.username).is_some()
    });
    // A header list that is not valid UTF-8 is refused, not ignored.
    let headers_ok = req
        .headers()
        .get(http::header::ACCESS_CONTROL_REQUEST_HEADERS)
        .is_none_or(|v| {
            v.to_str().is_ok_and(|v| {
                v.split(',')
                    .map(str::trim)
                    .filter(|h| !h.is_empty())
                    .all(|h| {
                        CORS_ALLOW_HEADERS
                            .split(", ")
                            .any(|a| a.eq_ignore_ascii_case(h))
                    })
            })
        });
    let Some(origin) = allowed_origin.filter(|_| route_ok && headers_ok) else {
        return Some(simple(StatusCode::FORBIDDEN, "CORS preflight refused"));
    };
    let mut resp = Response::new(Body::empty());
    *resp.status_mut() = StatusCode::NO_CONTENT;
    let h = resp.headers_mut();
    h.insert(
        http::header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static(CORS_ALLOW_METHODS),
    );
    h.insert(
        http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(CORS_ALLOW_HEADERS),
    );
    h.insert(
        http::header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("600"),
    );
    h.append(
        http::header::VARY,
        HeaderValue::from_static("Access-Control-Request-Method, Access-Control-Request-Headers"),
    );
    Some(add_cors_headers(resp, origin))
}

fn bearer_error(status: StatusCode, error: &str, description: &str) -> Response<Body> {
    let mut resp = axum::Json(serde_json::json!({
        "error": error,
        "error_description": description,
    }))
    .into_response();
    *resp.status_mut() = status;
    let challenge =
        format!("Bearer realm=\"fedi3\", error=\"{error}\", error_description=\"{description}\"");
    if let Ok(v) = HeaderValue::from_str(&challenge) {
        resp.headers_mut().insert(http::header::WWW_AUTHENTICATE, v);
    }
    resp
}

/// A client token travels in clear text unless the hop to the core is protected. Accept it
/// from loopback, through the relay tunnel (TLS to the relay), over P2P transports (no TCP
/// peer address: encrypted by the transport) or behind a TLS proxy that sets
/// `X-Forwarded-Proto: https`. This guards against misconfiguration, not against an attacker.
fn client_token_transport_ok(req: &Request<Body>) -> bool {
    if req
        .extensions()
        .get::<AuthenticatedRelayForward>()
        .is_some()
    {
        return true;
    }
    let Some(axum::extract::ConnectInfo(peer)) = req
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
    else {
        return true;
    };
    if peer.ip().is_loopback() {
        return true;
    }
    req.headers()
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .next_back()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("https")
        })
}

/// Authenticate `Authorization: Bearer f3c_…` client tokens and map them onto the internal
/// authorization used by the handlers, restricted to the client API allowlist and the
/// token's scopes. Requests without a client token pass through unchanged.
fn client_token_gate(
    state: &ApState,
    req: &mut Request<Body>,
) -> std::result::Result<(), Response<Body>> {
    use crate::client_auth::{self, ClientRoute};
    let Some(token) = client_auth::bearer_client_token(req.headers()).map(str::to_owned) else {
        return Ok(());
    };
    let path = req.uri().path().to_string();
    let route = client_auth::client_route(req.method(), &path, &state.cfg.username);
    let audit = |ok: bool, status: &str, detail: &str| {
        let _ = state.social.insert_audit_event(
            "client_auth",
            None,
            None,
            None,
            ok,
            Some(status),
            Some(detail),
        );
    };
    if !client_token_transport_ok(req) {
        audit(false, "403", "client token over plain HTTP");
        return Err(bearer_error(
            StatusCode::FORBIDDEN,
            "invalid_request",
            "client tokens require HTTPS",
        ));
    }
    let info = match client_auth::authenticate(&state.social, &token) {
        Ok(Ok(info)) => info,
        Ok(Err(e)) => {
            state.net.auth_failure();
            audit(false, "401", e.description());
            return Err(bearer_error(
                StatusCode::UNAUTHORIZED,
                "invalid_token",
                e.description(),
            ));
        }
        Err(e) => {
            warn!("client token lookup failed: {e:#}");
            return Err(simple(
                StatusCode::SERVICE_UNAVAILABLE,
                "token store unavailable",
            ));
        }
    };
    match route {
        None if path.starts_with("/_fedi3/") => {
            audit(
                false,
                "403",
                &format!("internal-only endpoint, token {}", info.id),
            );
            return Err(bearer_error(
                StatusCode::FORBIDDEN,
                "insufficient_scope",
                "endpoint not available to client tokens",
            ));
        }
        // Public routes: the token grants nothing there, serve them as anonymous.
        None => {
            req.headers_mut().remove(http::header::AUTHORIZATION);
            req.headers_mut().remove("X-Fedi3-Internal");
            return Ok(());
        }
        Some(ClientRoute::Scoped(scope)) if !info.has_scope(scope) => {
            return Err(bearer_error(
                StatusCode::FORBIDDEN,
                "insufficient_scope",
                "token lacks the write scope",
            ));
        }
        Some(ClientRoute::Scoped(_)) => {
            let Ok(v) = HeaderValue::from_str(&state.internal_token) else {
                return Err(simple(StatusCode::INTERNAL_SERVER_ERROR, "internal token"));
            };
            req.headers_mut().insert("X-Fedi3-Internal", v);
        }
        Some(ClientRoute::AnyToken) => {
            req.headers_mut().remove("X-Fedi3-Internal");
        }
    }
    req.headers_mut().remove(http::header::AUTHORIZATION);
    req.extensions_mut().insert(ClientSession(info));
    Ok(())
}

async fn route_request(state: &ApState, req: Request<Body>) -> Response<Body> {
    let mut effective = state.clone();
    effective.cfg = crate::account_sync::effective_config(state);
    let state = &effective;
    let path = req.uri().path().to_string();
    let accept = accept_activity(req.headers());
    let resp = match (req.method().as_str(), path.as_str()) {
        ("GET", "/healthz") => simple(StatusCode::OK, "ok"),
        ("GET", "/readyz") => readyz_get(state),
        // NodeInfo/host-meta (compat).
        ("GET", "/.well-known/nodeinfo") => nodeinfo_links(&state.cfg),
        ("GET", "/nodeinfo/2.0") => nodeinfo_2_0(&state.cfg),
        ("GET", "/.well-known/host-meta") => host_meta(&state.cfg),
        ("GET", "/.well-known/host-meta.json") => host_meta_json(&state.cfg),
        ("GET", "/.well-known/links") => well_known_links(&state.cfg),
        ("GET", "/.well-known/webfinger") => webfinger(&state.cfg, req),
        ("GET", p) if p == format!("/users/{}", state.cfg.username) => {
            actor_get(state, req, accept).await
        }
        ("GET", p) if p.starts_with(&format!("/users/{}/objects/", state.cfg.username)) => {
            object_deref_get(state, req).await
        }
        ("GET", p) if p == format!("/users/{}/followers", state.cfg.username) => {
            followers_get(state, req, accept).await
        }
        ("GET", p) if p == format!("/users/{}/following", state.cfg.username) => {
            following_get(state, req, accept).await
        }
        ("GET", p) if p == format!("/users/{}/outbox", state.cfg.username) => {
            outbox_get(state, req, accept).await
        }
        ("POST", p) if p == format!("/users/{}/outbox", state.cfg.username) => {
            outbox_post(state, req).await
        }
        ("POST", p) if p == format!("/users/{}/media", state.cfg.username) => {
            media_upload(state, req).await
        }
        ("POST", p)
            if p.starts_with(&format!("/users/{}/media/", state.cfg.username))
                && p.ends_with("/poster") =>
        {
            media_poster(state, req).await
        }
        ("GET", p) if p.starts_with(&format!("/users/{}/media/", state.cfg.username)) => {
            media_get(state, req).await
        }
        ("GET", p) if p == format!("/users/{}/collections/featured", state.cfg.username) => {
            empty_collection_get(state, req, accept, "featured").await
        }
        ("GET", p) if p == format!("/users/{}/collections/featuredTags", state.cfg.username) => {
            empty_collection_get(state, req, accept, "featuredTags").await
        }
        ("GET", "/.fedi3/media") => media_p2p_get(state, req).await,
        // Internal UI endpoint: fetch an object already stored in the cache/database.
        // Esempio: `GET /_fedi3/object?url=<urlencoded>`
        ("GET", "/_fedi3/object") => object_get(state, req).await,
        // Anchor documents (static identity decoupled from the relay transport).
        ("GET", "/_fedi3/anchor") => anchor_get(state),
        // Ciphertext envelope flushed from the relay spool: decrypted here, never by the relay.
        ("POST", "/_fedi3/spool/envelope") => spool_envelope_post(state, req).await,
        ("GET", "/_fedi3/blocks") => blocks_list(state, req).await,
        ("POST", "/_fedi3/blocks") => moderation_post(state, req).await,
        ("GET", "/_fedi3/mutes") => mutes_list(state, req),
        ("POST", "/_fedi3/mutes") => moderation_post(state, req).await,
        ("POST", "/_fedi3/report") => moderation_post(state, req).await,
        ("GET", "/_fedi3/audit/recent") => audit_recent(state, req).await,
        // Internal relay/telemetry endpoint: expose minimal peer information.
        ("GET", "/_fedi3/hello") => hello_get(state).await,
        ("GET", "/_fedi3/relays") => relays_list_get(state, req).await,
        ("POST", "/_fedi3/relays") => relays_update_post(state, req).await,
        ("POST", "/_fedi3/relays/refresh") => relays_refresh_post(state, req).await,
        ("POST", "/_fedi3/profile/refresh") => profile_refresh_post(state, req).await,
        ("GET", "/.fedi3/relays") => relays_public_get(state).await,
        // Migration helper (internal).
        ("GET", "/_fedi3/migration/status") => migration_status(state, req).await,
        ("POST", "/_fedi3/migration/legacy_aliases") => {
            migration_legacy_aliases_set(state, req).await
        }
        // UI timelines (internal).
        ("GET", "/_fedi3/timeline/stories") => timeline_visual(state, req, "story").await,
        ("GET", "/_fedi3/timeline/reels") => timeline_visual(state, req, "reel").await,
        ("GET", "/_fedi3/timeline/lives") => timeline_visual(state, req, "live").await,
        ("GET", "/_fedi3/timeline/home") => timeline_home(state, req).await,
        ("GET", "/_fedi3/timeline/unified") => timeline_unified(state, req).await,
        ("GET", "/_fedi3/timeline/federated") => timeline_federated(state, req).await,
        ("GET", "/_fedi3/timeline/dht") => global_timeline(state, req).await,
        ("GET", "/_fedi3/timeline/discover") => discover_timeline(state, req).await,
        ("GET", "/_fedi3/note/replies") => note_replies_get(state, req).await,
        ("GET", "/_fedi3/search/notes") => search_notes(state, req).await,
        ("GET", "/_fedi3/search/users") => search_users(state, req).await,
        ("GET", "/_fedi3/search/hashtags") => search_hashtags(state, req).await,
        ("GET", "/_fedi3/trending/hashtags") => trending_hashtags(state, req).await,
        ("GET", "/_fedi3/profile/activities") => profile_activities(state, req).await,
        ("GET", "/_fedi3/suggested/actors") => suggested_actors(state, req).await,
        ("GET", "/_fedi3/chat/bundle") => chat_bundle_get(state, req).await,
        ("POST", "/_fedi3/chat/inbox") => chat_inbox_post(state, req).await,
        // Identity package export (internal): used by QR pairing and manual login.
        ("POST", "/_fedi3/account/proof") => {
            if req
                .extensions()
                .get::<AuthenticatedRelayForward>()
                .is_none()
            {
                return simple(StatusCode::FORBIDDEN, "tunnel only");
            }
            let bytes = match axum::body::to_bytes(req.into_body(), 4096).await {
                Ok(b) => b,
                Err(_) => return simple(StatusCode::BAD_REQUEST, "challenge"),
            };
            let challenge: Value = match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                Err(_) => return simple(StatusCode::BAD_REQUEST, "challenge"),
            };
            let mut proof = fedi3_protocol::account_sync::TunnelProof {
                actor: canonical_actor_url(&state.cfg),
                user: state.cfg.username.clone(),
                nonce: challenge["nonce"].as_str().unwrap_or("").to_string(),
                timestamp: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
                public_key_pem: state.cfg.public_key_pem.clone(),
                signature_b64: None,
            };
            proof.signature_b64 = crate::http_sig::sign_bytes_rsa_sha256(
                &state.private_key_pem,
                &proof.signing_bytes().unwrap_or_default(),
            )
            .ok()
            .map(|s| B64.encode(s));
            axum::Json(proof).into_response()
        }
        ("GET", "/_fedi3/account/profile") => {
            if let Err(resp) = require_internal(state, req.headers()) {
                return resp;
            }
            let base = state
                .cfg
                .relay_base_url
                .as_deref()
                .unwrap_or("")
                .trim_end_matches('/');
            let key = format!(
                "account_relay_cursor:{}",
                fedi3_protocol::receipts::sha256(base.as_bytes())
            );
            let cursor = state
                .social
                .get_local_meta(&key)
                .ok()
                .flatten()
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            axum::Json(serde_json::json!({"profile":crate::account_sync::current_profile(&state.social).ok().flatten(),"cursor":cursor,"last_ok":state.social.get_local_meta("account_sync_last_ok").ok().flatten(),"error":state.social.get_local_meta("account_sync_error").ok().flatten()})).into_response()
        }
        ("GET", "/_fedi3/identity/export") => identity_export_get(state, req).await,
        ("POST", "/_fedi3/identity/recovery") => identity_recovery_post(state, req).await,
        // Chat snapshot (internal): recent history carried by the pairing package.
        ("GET", "/_fedi3/chat/snapshot") => chat_snapshot_get(state, req).await,
        ("POST", "/_fedi3/chat/snapshot") => chat_snapshot_post(state, req).await,
        // H-44: locked-account Follow requests (internal UI endpoints).
        ("GET", "/_fedi3/follow_requests") => follow_requests_list(state, req).await,
        ("POST", p) if p.starts_with("/_fedi3/follow_requests/") && p.ends_with("/approve") => {
            follow_request_approve(state, req).await
        }
        ("POST", p) if p.starts_with("/_fedi3/follow_requests/") && p.ends_with("/reject") => {
            follow_request_reject(state, req).await
        }
        ("GET", "/_fedi3/chat/threads") => chat_threads_get(state, req).await,
        ("GET", p) if p.starts_with("/_fedi3/chat/threads/") => {
            chat_thread_messages_get(state, req).await
        }
        ("POST", "/_fedi3/chat/send") => chat_send_post(state, req).await,
        ("POST", "/_fedi3/chat/thread/create") => chat_thread_create_post(state, req).await,
        ("POST", "/_fedi3/chat/react") => chat_react_post(state, req).await,
        ("POST", "/_fedi3/chat/reactions") => chat_reactions_post(state, req).await,
        ("POST", "/_fedi3/chat/edit") => chat_edit_post(state, req).await,
        ("POST", "/_fedi3/chat/delete") => chat_delete_post(state, req).await,
        ("POST", "/_fedi3/chat/seen") => chat_seen_post(state, req).await,
        ("POST", "/_fedi3/chat/status") => chat_status_post(state, req).await,
        ("GET", "/_fedi3/presence") => presence_get(state, req).await,
        ("POST", "/_fedi3/presence") => presence_post(state, req).await,
        ("GET", "/_fedi3/chat/thread/members") => chat_thread_members_get(state, req).await,
        ("POST", "/_fedi3/chat/thread/update") => chat_thread_update_post(state, req).await,
        ("POST", "/_fedi3/chat/thread/delete") => chat_thread_delete_post(state, req).await,
        ("POST", "/_fedi3/chat/thread/leave") => chat_thread_leave_post(state, req).await,
        ("POST", "/_fedi3/chat/thread/members") => chat_thread_members_post(state, req).await,
        ("GET", "/_fedi3/chat/search") => chat_search_all_get(state, req).await,
        ("POST", "/_fedi3/chat/media") => chat_media_upload(state, req).await,
        ("GET", p) if p.starts_with("/_fedi3/chat/media/") => chat_media_get(state, req).await,
        ("GET", "/_fedi3/chat/contact_keys") => chat_contact_keys_get(state, req).await,
        ("POST", "/_fedi3/chat/contact_keys") => chat_contact_keys_post(state, req).await,
        ("POST", "/_fedi3/chat/call/signal") => chat_call_signal_post(state, req).await,
        ("GET", "/_fedi3/chat/call/signals") => chat_call_signals_get(state, req).await,
        ("POST", "/_fedi3/chat/video-note/start") => video_note_start_post(state, req).await,
        ("POST", "/_fedi3/chat/video-note/answer") => video_note_answer_post(state, req).await,
        ("POST", "/_fedi3/chat/video-note/finish") => video_note_finish_post(state, req).await,
        ("POST", "/_fedi3/chat/video-note/cancel") => video_note_cancel_post(state, req).await,
        ("GET", "/_fedi3/conference/state") => conference_state_get(state, req).await,
        ("GET", "/_fedi3/conference/poll") => conference_poll_get(state, req).await,
        ("POST", "/_fedi3/conference/start") => conference_start_post(state, req).await,
        ("POST", "/_fedi3/conference/join") => conference_join_post(state, req).await,
        ("POST", "/_fedi3/conference/answer") => conference_answer_post(state, req).await,
        ("POST", "/_fedi3/conference/candidate") => conference_candidate_post(state, req).await,
        ("POST", "/_fedi3/conference/leave") => conference_leave_post(state, req).await,
        ("GET", "/_fedi3/devices/activity") => device_activity_get(state, req).await,
        ("POST", "/_fedi3/devices/activity") => device_activity_post(state, req).await,
        ("GET", "/_fedi3/stories/seen") => stories_seen_get(state, req).await,
        ("POST", "/_fedi3/stories/seen") => stories_seen_post(state, req).await,
        ("POST", "/_fedi3/live/start") => live_start_post(state, req).await,
        ("POST", "/_fedi3/live/stop") => live_stop_post(state, req).await,
        ("POST", "/_fedi3/live/watch") => live_watch_post(state, req).await,
        ("POST", "/_fedi3/live/leave") => live_leave_post(state, req).await,
        ("POST", "/_fedi3/live/answer") => live_answer_post(state, req).await,
        ("POST", "/_fedi3/live/candidate") => live_candidate_post(state, req).await,
        ("POST", "/_fedi3/live/send") => live_send_post(state, req).await,
        ("POST", "/_fedi3/live/poll") => live_poll_post(state, req).await,
        ("POST", "/_fedi3/live/layout") => live_layout_post(state, req).await,
        ("POST", "/_fedi3/live/replay") => live_replay_post(state, req).await,
        ("POST", "/_fedi3/live/replay/part") => live_replay_part_post(state, req).await,
        ("POST", "/_fedi3/live/replay/discard") => live_replay_discard_post(state, req).await,
        ("GET", "/_fedi3/chat/thread/search") => chat_thread_search_get(state, req).await,
        ("GET", "/_fedi3/chat/thread/pin") => chat_thread_pin_get(state, req).await,
        ("POST", "/_fedi3/chat/thread/pin") => chat_thread_pin_post(state, req).await,
        ("POST", "/_fedi3/chat/thread/join") => chat_thread_join_post(state, req).await,
        ("GET", "/_fedi3/reactions") => reactions_get(state, req).await,
        ("GET", "/_fedi3/reactions/me") => reactions_me_get(state, req).await,
        ("GET", "/_fedi3/reactions/actors") => reactions_actors_get(state, req).await,
        ("GET", "/_fedi3/notifications") => notifications_get(state, req).await,
        ("POST", "/_fedi3/notifications/claim") => {
            if let Err(resp) = require_internal(state, req.headers()) {
                return resp;
            }
            match crate::notifications::claim(&state.social) {
                Ok(items) => axum::Json(serde_json::json!({"items":items})).into_response(),
                Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("notification claim: {e}")),
            }
        }
        ("POST", "/_fedi3/account/refresh") => {
            if let Err(resp) = require_internal(state, req.headers()) {
                return resp;
            }
            state.social.account_notify.notify_one();
            simple(StatusCode::ACCEPTED, "scheduled")
        }
        ("POST", "/_fedi3/sync/legacy") => legacy_sync_trigger(state, req).await,
        // Remote access: client tokens and CORS allowlist (management needs the internal token).
        ("GET", "/_fedi3/client/session") => client_session_get(state, req),
        ("POST", "/_fedi3/client/session/revoke") => client_session_revoke(state, req),
        ("GET", "/_fedi3/client/tokens") => client_tokens_list(state, req),
        ("POST", "/_fedi3/client/tokens") => client_tokens_create(state, req).await,
        ("POST", p) if p.starts_with("/_fedi3/client/tokens/") => client_token_action(state, req),
        ("GET", "/_fedi3/client/cors") => client_cors_get(state, req),
        ("POST", "/_fedi3/client/cors") => client_cors_post(state, req).await,
        // Global timeline (P2P gossip) endpoints.
        ("POST", "/_fedi3/global/ingest") => global_ingest(state, req).await,
        ("GET", "/_fedi3/global/timeline") => global_timeline(state, req).await,
        // P2P discovery (internal).
        ("GET", "/_fedi3/p2p/resolve") => p2p_resolve(state, req).await,
        ("GET", "/_fedi3/p2p/resolve_did") => p2p_resolve_did(state, req).await,
        ("POST", "/_fedi3/p2p/follow") => p2p_follow(state, req).await,
        ("POST", "/_fedi3/social/follow") => p2p_follow(state, req).await,
        ("POST", "/_fedi3/p2p/unfollow") => social_unfollow(state, req).await,
        ("POST", "/_fedi3/social/unfollow") => social_unfollow(state, req).await,
        ("GET", "/_fedi3/social/status") => social_follow_status_get(state, req).await,
        ("GET", "/_fedi3/net/metrics") => net_metrics_get(state, req).await,
        ("GET", "/_fedi3/net/metrics.prom") => net_metrics_prom(state, req).await,
        ("GET", "/_fedi3/health") => core_health(state, req).await,
        ("POST", "/_fedi3/power") => power_set(state, req).await,
        ("GET", "/_fedi3/stream") => ui_stream_get(state, req).await,
        // P2P sync endpoints (peer-to-peer, public-only).
        ("GET", "/.fedi3/sync/outbox") => p2p_sync_outbox(state, req).await,
        // Delivery receipts (peer-to-peer, requires HTTP Signature).
        ("POST", "/.fedi3/receipt") => receipt_post(state, req).await,
        // Device sync endpoints (peer-to-peer, requires shared identity key).
        ("GET", "/.fedi3/device/account") => {
            let (parts, body) = req.into_parts();
            let bytes = match axum::body::to_bytes(body, 1024).await {
                Ok(b) => b,
                Err(_) => return simple(StatusCode::BAD_REQUEST, "body"),
            };
            if let Err(resp) = verify_device_signature(state, &parts, &bytes) {
                return resp;
            }
            let offset = parts
                .uri
                .query()
                .unwrap_or("")
                .split('&')
                .find_map(|s| s.strip_prefix("offset="))
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(0);
            let notifications = parts
                .uri
                .query()
                .unwrap_or("")
                .split('&')
                .any(|q| q == "notifications=1");
            let key_id = parts
                .uri
                .query()
                .unwrap_or("")
                .split('&')
                .find_map(|s| s.strip_prefix("pq="));
            match crate::account_sync::peer_page(state, offset, notifications, key_id) {
                Ok(page) => axum::Json(page).into_response(),
                Err(_) => simple(StatusCode::SERVICE_UNAVAILABLE, "account state unavailable"),
            }
        }
        ("GET", crate::chat_history::PATH) => {
            let (parts, _body) = req.into_parts();
            if let Err(resp) = verify_device_signature(state, &parts, &[]) {
                return resp;
            }
            let after = parts
                .uri
                .query()
                .unwrap_or("")
                .split('&')
                .find_map(|s| s.strip_prefix("after="))
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            match crate::chat_history::page(state, after) {
                Ok(page) => axum::Json(page).into_response(),
                Err(_) => simple(StatusCode::SERVICE_UNAVAILABLE, "chat history unavailable"),
            }
        }
        ("GET", "/.fedi3/device/outbox") => device_outbox(state, req).await,
        ("GET", "/.fedi3/device/inbox") => device_inbox(state, req).await,
        ("GET", "/inbox") => simple(StatusCode::METHOD_NOT_ALLOWED, "method not allowed"),
        ("POST", "/inbox") => inbox(state, req).await,
        ("GET", p) if p == format!("/users/{}/inbox", state.cfg.username) => {
            simple(StatusCode::METHOD_NOT_ALLOWED, "method not allowed")
        }
        ("POST", p) if p == format!("/users/{}/inbox", state.cfg.username) => {
            inbox(state, req).await
        }
        _ => simple(StatusCode::NOT_FOUND, "not found"),
    };
    add_security_headers(resp)
}

fn no_store(mut resp: Response<Body>) -> Response<Body> {
    resp.headers_mut().insert(
        http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp
}

fn json_error(status: StatusCode, msg: &str) -> Response<Body> {
    let mut resp = axum::Json(serde_json::json!({ "error": msg })).into_response();
    *resp.status_mut() = status;
    resp
}

fn client_session_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let actor = canonical_actor_url(&state.cfg);
    if let Some(ClientSession(info)) = req.extensions().get::<ClientSession>() {
        return no_store(
            axum::Json(serde_json::json!({
                "auth": "client_token",
                "actor": actor,
                "username": state.cfg.username,
                "token": info,
            }))
            .into_response(),
        );
    }
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    no_store(
        axum::Json(serde_json::json!({
            "auth": "internal",
            "actor": actor,
            "username": state.cfg.username,
            "token": null,
        }))
        .into_response(),
    )
}

/// Logout: a client revokes the token it is using.
fn client_session_revoke(state: &ApState, req: Request<Body>) -> Response<Body> {
    let Some(ClientSession(info)) = req.extensions().get::<ClientSession>() else {
        return bearer_error(
            StatusCode::UNAUTHORIZED,
            "invalid_token",
            "client token required",
        );
    };
    match crate::client_auth::revoke_token(&state.social, &info.id) {
        Ok(Some(info)) => {
            let _ = state.social.insert_audit_event(
                "client_token",
                None,
                None,
                None,
                true,
                Some("revoked"),
                Some(&format!("self-revoke {}", info.id)),
            );
            no_store(axum::Json(info).into_response())
        }
        Ok(None) => json_error(StatusCode::NOT_FOUND, "token not found"),
        Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
    }
}

fn client_tokens_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match crate::client_auth::list_tokens(&state.social) {
        Ok(items) => no_store(axum::Json(serde_json::json!({ "items": items })).into_response()),
        Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
    }
}

async fn client_tokens_create(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Ok(bytes) = axum::body::to_bytes(body, 4096).await else {
        return json_error(StatusCode::BAD_REQUEST, "invalid body");
    };
    let request: crate::client_auth::CreateTokenRequest = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => return json_error(StatusCode::BAD_REQUEST, &format!("invalid json: {e}")),
    };
    match crate::client_auth::create_token(&state.social, request) {
        Ok(issued) => {
            let _ = state.social.insert_audit_event(
                "client_token",
                None,
                None,
                None,
                true,
                Some("created"),
                Some(&format!("{} ({})", issued.info.id, issued.info.name)),
            );
            let mut resp = no_store(axum::Json(issued).into_response());
            *resp.status_mut() = StatusCode::CREATED;
            resp
        }
        Err(e) => json_error(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

/// `POST /_fedi3/client/tokens/{id}/revoke` and `POST /_fedi3/client/tokens/{id}/rotate`.
fn client_token_action(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let rest = req
        .uri()
        .path()
        .trim_start_matches("/_fedi3/client/tokens/")
        .to_string();
    let Some((id, action)) = rest.split_once('/') else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    let audit = |status: &str| {
        let _ = state.social.insert_audit_event(
            "client_token",
            None,
            None,
            None,
            true,
            Some(status),
            Some(id),
        );
    };
    match action {
        "revoke" => match crate::client_auth::revoke_token(&state.social, id) {
            Ok(Some(info)) => {
                audit("revoked");
                no_store(axum::Json(info).into_response())
            }
            Ok(None) => json_error(StatusCode::NOT_FOUND, "token not found"),
            Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
        },
        "rotate" => match crate::client_auth::rotate_token(&state.social, id) {
            Ok(Some(issued)) => {
                audit("rotated");
                no_store(axum::Json(issued).into_response())
            }
            Ok(None) => json_error(StatusCode::NOT_FOUND, "token not found"),
            Err(e) => json_error(StatusCode::CONFLICT, &e.to_string()),
        },
        _ => simple(StatusCode::NOT_FOUND, "not found"),
    }
}

fn client_cors_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match crate::client_auth::cors_origins(&state.social) {
        Ok(origins) => axum::Json(serde_json::json!({ "origins": origins })).into_response(),
        Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
    }
}

async fn client_cors_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    #[derive(serde::Deserialize)]
    struct Body_ {
        origins: Vec<String>,
    }
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Ok(bytes) = axum::body::to_bytes(body, 16 * 1024).await else {
        return json_error(StatusCode::BAD_REQUEST, "invalid body");
    };
    let parsed: Body_ = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => return json_error(StatusCode::BAD_REQUEST, &format!("invalid json: {e}")),
    };
    match crate::client_auth::set_cors_origins(&state.social, &parsed.origins) {
        Ok(origins) => axum::Json(serde_json::json!({ "origins": origins })).into_response(),
        Err(e) => json_error(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

fn readyz_get(state: &ApState) -> Response<Body> {
    if state.social.health_check().is_ok() {
        simple(StatusCode::OK, "ready")
    } else {
        simple(StatusCode::SERVICE_UNAVAILABLE, "db not ready")
    }
}

fn add_security_headers(mut resp: Response<Body>) -> Response<Body> {
    let headers = resp.headers_mut();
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
    resp
}

async fn legacy_sync_trigger(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let pages = query
        .split('&')
        .find(|p| p.starts_with("pages="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(6)
        .clamp(1, 40);
    let items_per_actor = query
        .split('&')
        .find(|p| p.starts_with("items="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(200)
        .clamp(20, 2000);

    let st = state.clone();
    tokio::spawn(async move {
        let _ = crate::legacy_sync::run_legacy_sync_now(&st, pages, items_per_actor).await;
    });

    simple(StatusCode::ACCEPTED, "ok")
}

async fn object_deref_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = verify_signature_if_present(state, &parts).await {
        return resp;
    }

    let path = parts.uri.path().to_string();
    let prefix = format!("/users/{}/objects/", state.cfg.username);
    let Some(suffix) = path.strip_prefix(&prefix) else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    if suffix.is_empty() || suffix.contains("..") || suffix.contains('/') || suffix.contains('\\') {
        return simple(StatusCode::BAD_REQUEST, "invalid object id");
    }

    let base = state.cfg.public_base_url.trim_end_matches('/');
    let object_url = format!("{base}{prefix}{suffix}");

    object_response(state, &parts.headers, &object_url)
}

/// Recipients named by an object.
fn object_audience(object: &Value) -> Vec<&str> {
    ["to", "cc", "audience"]
        .iter()
        .filter_map(|key| object.get(*key))
        .flat_map(|value| match value {
            Value::Array(items) => items.iter().filter_map(Value::as_str).collect(),
            other => other.as_str().into_iter().collect::<Vec<_>>(),
        })
        .collect()
}

/// Who may read a stored object. The store also holds what this account received, so an
/// address is not a permission. `requester` must come from a verified signature.
fn object_visible_to(state: &ApState, object: &Value, requester: Option<&str>) -> bool {
    let audience = object_audience(object);
    if audience
        .iter()
        .any(|v| v.contains("activitystreams#Public") || matches!(*v, "as:Public" | "Public"))
    {
        return true;
    }
    let author = object
        .get("attributedTo")
        .or_else(|| object.get("actor"))
        .and_then(|v| v.as_str().or_else(|| v.get("id").and_then(Value::as_str)))
        .unwrap_or("");
    let accounts = [local_actor(state), canonical_actor_url(&state.cfg)];
    let own = accounts.iter().any(|account| account == author);
    // The outbox shows own posts without an audience as public.
    if own && audience.is_empty() {
        return true;
    }
    let Some(requester) = requester else {
        return false;
    };
    requester == author
        || accounts.iter().any(|account| account == requester)
        || audience.contains(&requester)
        || (own
            && accounts
                .iter()
                .any(|account| audience.contains(&format!("{account}/followers").as_str()))
            && state.social.is_follower(requester).unwrap_or(false))
}

/// Serves a stored object. The caller has already verified the signature, if any.
/// A private object answers like a missing one, so its existence is not revealed.
fn object_response(state: &ApState, headers: &HeaderMap, object_url: &str) -> Response<Body> {
    let bytes = match state.social.get_object_json(object_url) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let object = serde_json::from_slice::<Value>(&bytes).ok();
    if !is_internal(state, headers) {
        let requester = signature_requester_actor(headers);
        if !object
            .as_ref()
            .is_some_and(|object| object_visible_to(state, object, requester.as_deref()))
        {
            return simple(StatusCode::NOT_FOUND, "not found");
        }
        match state.social.is_object_deleted(object_url) {
            Ok(false) => {}
            Ok(true) => return simple(StatusCode::GONE, "deleted"),
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        }
    }
    if object.as_ref().is_some_and(visual_story_expired) {
        return simple(StatusCode::GONE, "story expired");
    }
    // Prefer ActivityPub content-type.
    (
        StatusCode::OK,
        [("Content-Type", "application/activity+json; charset=utf-8")],
        bytes,
    )
        .into_response()
}

/// Header added by the core when rebuilding a spooled request: it extends the accepted
/// Date skew by the time the request spent in the relay spool. It is not part of the
/// signature, so a sender may also use it deliberately (capped at seven days).
const SPOOL_SKEW_HEADER: &str = "x-fedi3-spooled-skew-secs";
const MAX_SPOOL_SKEW_SECS: u64 = 7 * 24 * 3600;

fn effective_max_date_skew(state: &ApState, headers: &HeaderMap) -> Duration {
    let extra = headers
        .get(SPOOL_SKEW_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
        .min(MAX_SPOOL_SKEW_SECS);
    state.max_date_skew + Duration::from_secs(extra)
}

async fn verify_signature_if_present(
    state: &ApState,
    parts: &http::request::Parts,
) -> Result<(), Response<Body>> {
    // For GET requests, Signature is optional in the wild.
    let Some(sig_header) = parts
        .headers
        .get("Signature")
        .or_else(|| parts.headers.get("signature"))
        .and_then(|v| v.to_str().ok())
    else {
        return Ok(());
    };

    if let Err(e) = verify_date(
        &parts.headers,
        effective_max_date_skew(state, &parts.headers),
    ) {
        return Err(simple(
            StatusCode::UNAUTHORIZED,
            &format!("date invalid: {e}"),
        ));
    }

    let sig = match parse_signature_header(sig_header) {
        Ok(v) => v,
        Err(e) => {
            return Err(simple(
                StatusCode::UNAUTHORIZED,
                &format!("bad Signature: {e}"),
            ))
        }
    };
    // For GET-like requests the body is absent, so Digest is not required; the path, host and
    // date must still be covered by the signature.
    for required in ["(request-target)", "host", "date"] {
        if !sig.headers.iter().any(|h| h == required) {
            return Err(simple(
                StatusCode::UNAUTHORIZED,
                &format!("bad signed headers: missing {required}"),
            ));
        }
    }
    let signing_string =
        match build_signing_string(&parts.method, &parts.uri, &parts.headers, &sig.headers) {
            Ok(s) => s,
            Err(e) => {
                return Err(simple(
                    StatusCode::UNAUTHORIZED,
                    &format!("bad signed headers: {e}"),
                ))
            }
        };
    let summary = match state
        .key_resolver
        .resolve_actor_summary_for_key_id(&sig.key_id)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            return Err(simple(
                StatusCode::UNAUTHORIZED,
                &format!("key resolve failed: {e}"),
            ))
        }
    };
    if let Err(e) =
        verify_signature_rsa_sha256(&summary.public_key_pem, &signing_string, &sig.signature)
    {
        return Err(simple(
            StatusCode::UNAUTHORIZED,
            &format!("signature invalid: {e}"),
        ));
    }
    Ok(())
}

/// H-39: best-effort requester actor from a (already verified) HTTP Signature keyId.
fn signature_requester_actor(headers: &HeaderMap) -> Option<String> {
    let raw = headers
        .get("Signature")
        .or_else(|| headers.get("signature"))
        .and_then(|v| v.to_str().ok())?;
    let params = parse_signature_header(raw).ok()?;
    let key_id = params.key_id.trim();
    let actor = key_id
        .split('#')
        .next()
        .unwrap_or(key_id)
        .trim_end_matches('/');
    if actor.starts_with("http://") || actor.starts_with("https://") {
        Some(actor.to_string())
    } else {
        None
    }
}

fn nodeinfo_links(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let body = serde_json::json!({
      "links": [{
        "rel": "http://nodeinfo.diaspora.software/ns/schema/2.0",
        "href": format!("{base}/nodeinfo/2.0")
      }]
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

fn nodeinfo_2_0(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let body = serde_json::json!({
      "version": "2.0",
      "software": { "name": "fedi3", "version": env!("CARGO_PKG_VERSION") },
      "protocols": ["activitypub"],
      "services": { "inbound": [], "outbound": [] },
      "openRegistrations": false,
      "usage": { "users": { "total": 1 } },
      "metadata": {
        "nodeName": "Fedi3",
        "actor": format!("{base}/users/{}", cfg.username),
      }
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

fn host_meta(cfg: &ApConfig) -> Response<Body> {
    // Minimal host-meta for LRDD/WebFinger discovery.
    let base = cfg.public_base_url.trim_end_matches('/');
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<XRD xmlns="http://docs.oasis-open.org/ns/xri/xrd-1.0">
  <Link rel="lrdd" type="application/jrd+json" template="{base}/.well-known/webfinger?resource={{uri}}"/>
</XRD>"#
    );
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/xrd+xml; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        xml,
    )
        .into_response()
}

fn host_meta_json(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let body = serde_json::json!({
      "links": [{
        "rel": "lrdd",
        "type": "application/jrd+json",
        "template": format!("{base}/.well-known/webfinger?resource={{uri}}")
      }]
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

fn well_known_links(cfg: &ApConfig) -> Response<Body> {
    let base = cfg.public_base_url.trim_end_matches('/');
    let actor = format!("{base}/users/{}", cfg.username);
    let body = serde_json::json!({
      "links": [
        {
          "rel": "lrdd",
          "type": "application/jrd+json",
          "template": format!("{base}/.well-known/webfinger?resource={{uri}}")
        },
        {
          "rel": "self",
          "type": "application/activity+json",
          "href": actor
        },
        {
          "rel": "http://nodeinfo.diaspora.software/ns/schema/2.0",
          "href": format!("{base}/nodeinfo/2.0")
        }
      ]
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

/// A validated upload: what is stored, and what the codec learned about an image.
struct PreparedUpload {
    bytes: Vec<u8>,
    filename: String,
    content_type: Option<String>,
    image: Option<fedi3_media::ImageOutput>,
}

/// Reads an upload of the local app and applies the limits and the media codec.
async fn prepare_upload(
    state: &ApState,
    req: Request<Body>,
) -> std::result::Result<PreparedUpload, Response<Body>> {
    let (parts, body) = req.into_parts();
    require_internal(state, &parts.headers)?;
    // H-05: reject before buffering when the client declares an oversized body. The streamed
    // `to_bytes` cap below still protects against a missing or lying Content-Length.
    if let Some(declared) = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        if declared > state.max_body_bytes as u64 {
            return Err(simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large"));
        }
    }
    let bytes = match axum::body::to_bytes(body, state.max_body_bytes).await {
        Ok(b) => b.to_vec(),
        Err(_) => return Err(simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large")),
    };
    if bytes.is_empty() {
        return Err(simple(StatusCode::BAD_REQUEST, "empty body"));
    }
    if let Some(ip) = client_ip_from_request(&parts) {
        let limits = state.inbox_limits.clone();
        if let Err(resp) = rate_limit_with(
            state,
            &format!("media:ip:{ip}"),
            bytes.len() as u64,
            limits.max_reqs_per_min,
            limits.max_bytes_per_min.saturating_mul(32),
        )
        .await
        {
            state.net.rate_limit_hit();
            let _ = state.social.insert_audit_event(
                "rate_limit",
                None,
                None,
                None,
                false,
                Some("429"),
                Some("media_upload ip"),
            );
            return Err(resp);
        }
    }

    let filename = parts
        .headers
        .get("X-Filename")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("upload.bin")
        .to_string();
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let effective_media_type = content_type.clone().unwrap_or_else(|| {
        mime_guess::from_path(&filename)
            .first()
            .map(|m| m.to_string())
            .unwrap_or_else(|| "application/octet-stream".to_string())
    });

    // H-05 + media codec: every image is validated, decoded with bounded limits and
    // re-encoded only when that saves space: without degrading the media, or at the
    // standard quality when the app asks for it. Audio and
    // video are kept as they are (they are already compressed by the capture stack),
    // so the codec policy never introduces generation loss. Every file loses its GPS
    // position and other private metadata.
    let sniffed = fedi3_media::sniff(&bytes, Some(&effective_media_type));
    let mut image_output: Option<fedi3_media::ImageOutput> = None;
    if sniffed.kind == fedi3_media::MediaKind::Image && !fedi3_media::is_bmff_image(&bytes) {
        let payload = bytes.clone();
        let standard = parts
            .headers
            .get("X-Fedi3-Quality")
            .is_some_and(|v| v == "standard");
        let opts = if standard {
            fedi3_media::ImageOptions::standard()
        } else {
            fedi3_media::ImageOptions::default()
        };
        match tokio::task::spawn_blocking(move || fedi3_media::encode_image(&payload, None, &opts))
            .await
        {
            Ok(Ok(encoded)) => image_output = Some(encoded),
            Ok(Err(e)) => {
                return Err(simple(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    &format!("image codec failed: {e}"),
                ))
            }
            Err(e) => {
                return Err(simple(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("image codec task failed: {e}"),
                ))
            }
        }
    }

    let (upload_bytes, upload_filename, upload_content_type) = match image_output.as_ref() {
        Some(encoded) => {
            let stem = std::path::Path::new(&filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("upload");
            (
                encoded.bytes.clone(),
                format!("{stem}.{}", encoded.ext),
                Some(encoded.mime.clone()),
            )
        }
        None => (
            fedi3_media::strip_private_metadata(bytes),
            filename.clone(),
            content_type.clone(),
        ),
    };

    Ok(PreparedUpload {
        bytes: upload_bytes,
        filename: upload_filename,
        content_type: upload_content_type,
        image: image_output,
    })
}

/// Stores a file on the relay, or in the configured backend when that is not possible.
async fn store_upload(
    state: &ApState,
    filename: &str,
    content_type: Option<&str>,
    bytes: &[u8],
) -> anyhow::Result<crate::media_backend::MediaSaved> {
    if should_mirror_to_relay(state) {
        match relay_upload_and_cache(state, filename, content_type, bytes).await {
            Ok(saved) => return Ok(saved),
            Err(e) => warn!("relay mirror failed: {e:#}"),
        }
    }
    state
        .media_backend
        .save_upload(
            &state.cfg.username,
            &state.cfg.public_base_url,
            filename,
            content_type,
            bytes,
        )
        .await
}

async fn media_upload(state: &ApState, req: Request<Body>) -> Response<Body> {
    let upload = match prepare_upload(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let saved = match store_upload(
        state,
        &upload.filename,
        upload.content_type.as_deref(),
        &upload.bytes,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e:#}")),
    };
    let image_output = upload.image;

    // The derived preview lives next to the local copy and is served with
    // `?thumb=1` by the media route. Backends without a local copy (WebDAV)
    // simply fall back to the original media URL.
    if let (Some(encoded), Some(local_name)) = (image_output.as_ref(), saved.local_name.as_deref())
    {
        if let Some(thumb) = encoded.thumb.as_ref() {
            let thumb_name = fedi3_media::thumbnail_key(local_name);
            if media_store::is_valid_media_id(&thumb_name) {
                let dir = media_store::media_dir(&state.data_dir);
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = std::fs::write(dir.join(&thumb_name), &thumb.bytes) {
                    warn!("failed to persist media preview {thumb_name}: {e}");
                }
            }
        }
    }

    let mut response = saved.response.clone();
    if let Some(encoded) = image_output.as_ref() {
        response.width = Some(encoded.width);
        response.height = Some(encoded.height);
        response.blurhash = encoded.blurhash.clone();
    }

    let me = canonical_actor_url(&state.cfg);
    let _ = state.social.upsert_media(
        &response.id,
        &response.url,
        &response.media_type,
        response.size as i64,
        saved.local_name.as_deref(),
        Some(&me),
        response.width.map(|v| v as i64),
        response.height.map(|v| v as i64),
        response.blurhash.as_deref(),
    );

    let body = serde_json::to_string(&response).unwrap_or_else(|_| "{}".to_string());
    (
        StatusCode::CREATED,
        [("Content-Type", "application/json; charset=utf-8")],
        body,
    )
        .into_response()
}

/// `POST /_fedi3/chat/media`: like a normal upload, but the file and its preview are
/// encrypted before they are stored. The returned addresses carry the keys.
async fn chat_media_upload(state: &ApState, req: Request<Body>) -> Response<Body> {
    // The first frame of a video becomes the preview of that video: one small image.
    let poster = req.uri().query() == Some("poster=1");
    let mut upload = match prepare_upload(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if poster {
        let bytes = upload.bytes;
        let small = tokio::task::spawn_blocking(move || fedi3_media::normalize_poster(&bytes));
        let Ok(Ok(small)) = small.await else {
            return simple(StatusCode::UNSUPPORTED_MEDIA_TYPE, "poster is not an image");
        };
        upload.content_type = Some(poster_mime(&small).to_string());
        upload.bytes = small;
        upload.image = None;
    }
    let media_type = upload.content_type.clone().unwrap_or_else(|| {
        mime_guess::from_path(&upload.filename)
            .first_or_octet_stream()
            .to_string()
    });
    let file = match store_encrypted(state, &upload.bytes).await {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e:#}")),
    };
    let image = upload.image.as_ref();
    let mut thumb = None;
    if let Some(preview) = image.and_then(|i| i.thumb.as_ref()) {
        // Without a preview the app shows the file itself.
        match store_encrypted(state, &preview.bytes).await {
            Ok((_, reference)) => thumb = Some(reference),
            Err(e) => warn!("chat preview upload failed: {e:#}"),
        }
    }
    (
        StatusCode::CREATED,
        axum::Json(serde_json::json!({
            "id": file.0,
            "url": file.1,
            "mediaType": media_type,
            "size": upload.bytes.len(),
            "width": image.map(|i| i.width),
            "height": image.map(|i| i.height),
            "blurhash": image.and_then(|i| i.blurhash.clone()),
            "thumb": thumb,
        })),
    )
        .into_response()
}

/// Returns the id of the stored file and its address with the key.
async fn store_encrypted(state: &ApState, plain: &[u8]) -> anyhow::Result<(String, String)> {
    let sealed = crate::chat_media::Sealed::new(plain)?;
    // Neither the name nor the type of the file is the relay's business.
    let kind = "application/octet-stream";
    let saved = store_upload(state, "file.bin", Some(kind), &sealed.bytes).await?;
    let stored = &saved.response;
    let reference = sealed.reference(&stored.url)?;
    state.social.upsert_media(
        &stored.id,
        &stored.url,
        kind,
        sealed.bytes.len() as i64,
        saved.local_name.as_deref(),
        Some(&canonical_actor_url(&state.cfg)),
        None,
        None,
        None,
    )?;
    Ok((stored.id.clone(), reference))
}

/// `GET /_fedi3/chat/media/{name}`: decrypts a chat file for the app. `name` only helps
/// players that look at the extension.
async fn chat_media_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let query = req.uri().query().unwrap_or("");
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| url_decode(value))
            .unwrap_or_default()
    };
    let (src, media_type, thumb) = (param("src"), param("type"), param("preview"));
    if !crate::chat_media::address_signature_matches(
        &state.internal_token,
        &src,
        &media_type,
        &thumb,
        &param("sig"),
    ) {
        if let Err(resp) = require_internal(state, req.headers()) {
            return resp;
        }
    }
    let preview = wants_thumbnail(Some(query));
    if preview && thumb.is_empty() {
        return simple(StatusCode::NOT_FOUND, "no preview");
    }
    let source = match crate::chat_media::Source::parse(if preview { &thumb } else { &src }) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_REQUEST, &e.to_string()),
    };
    let stored = match load_encrypted(state, &source).await {
        Ok(v) => v,
        Err(e) => {
            debug!("chat file unavailable: {e:#}");
            return simple(StatusCode::NOT_FOUND, "file unavailable");
        }
    };
    let plain = match tokio::task::spawn_blocking(move || source.open(&stored)).await {
        Ok(Ok(v)) => v,
        _ => return simple(StatusCode::BAD_GATEWAY, "file cannot be decrypted"),
    };
    let mime = if preview {
        fedi3_media::thumbnail_mime(&plain)
    } else {
        crate::chat_media::served_type(&media_type)
    }
    .to_string();
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok());
    let mut resp = media_bytes_response(range, plain, mime);
    let headers = resp.headers_mut();
    for (name, value) in [
        ("X-Content-Type-Options", "nosniff"),
        ("Content-Security-Policy", "sandbox; default-src 'none'"),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
    ] {
        headers.insert(name, http::HeaderValue::from_static(value));
    }
    resp
}

/// Finds the encrypted bytes on this device, on the relay or on the author's device.
async fn load_encrypted(
    state: &ApState,
    source: &crate::chat_media::Source,
) -> anyhow::Result<Vec<u8>> {
    let cache_id = source.cache_id();
    let owner = source.owner();
    let own_id = owner
        .filter(|(actor, _)| {
            // An identity anchor keeps the actor on another host than the relay.
            let relay = state.cfg.relay_base_url.as_deref().unwrap_or("");
            *actor == local_actor(state)
                || *actor == canonical_actor_url(&state.cfg)
                || *actor
                    == format!(
                        "{}/users/{}",
                        relay.trim().trim_end_matches('/'),
                        state.cfg.username
                    )
        })
        .map(|(_, id)| id);
    for id in own_id.into_iter().chain([cache_id.as_str()]) {
        if let Some(item) = state.social.get_media(id)? {
            if let Ok((bytes, _)) =
                media_store::load_cached_media(&state.data_dir, id, item.local_name.as_deref())
            {
                return Ok(bytes);
            }
        }
    }

    let mut found = None;
    if state.post_delivery_mode != PostDeliveryMode::P2pOnly {
        match crate::net_policy::get_checked_media(&source.url).await {
            Ok(resp) if resp.status().is_success() => {
                found = Some(
                    crate::net_policy::read_capped(resp, crate::net_policy::MAX_MEDIA_BYTES)
                        .await?,
                );
            }
            Ok(resp) => debug!(status=%resp.status(), "chat file not on the relay"),
            Err(e) => debug!("chat file download failed: {e:#}"),
        }
    }
    if let (None, Some((actor, id))) = (&found, owner) {
        let item = crate::social_db::MediaItem {
            id: id.to_string(),
            url: source.url.clone(),
            media_type: "application/octet-stream".into(),
            size: 0,
            created_at_ms: now_ms(),
            local_name: None,
            actor_id: Some(actor.to_string()),
            last_access_ms: now_ms(),
            width: None,
            height: None,
            blurhash: None,
        };
        found = fetch_media_from_peer(state, &item, own_id.is_some())
            .await?
            .map(|(bytes, _)| bytes);
    }
    let bytes = found.context("not found")?;
    anyhow::ensure!(
        bytes.len() <= crate::net_policy::MAX_MEDIA_BYTES,
        "file too large"
    );
    // Only what really is the file is kept, and it is kept encrypted.
    source.open(&bytes)?;
    let dir = media_store::media_dir(&state.data_dir);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(&cache_id), &bytes)?;
    state.social.upsert_media(
        &cache_id,
        &source.url,
        "application/octet-stream",
        bytes.len() as i64,
        Some(&cache_id),
        Some(&canonical_actor_url(&state.cfg)),
        None,
        None,
        None,
    )?;
    Ok(bytes)
}

/// `GET /_fedi3/chat/contact_keys`: keys of the members of `thread_id`, or of `actor`.
async fn chat_contact_keys_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let query = req.uri().query().unwrap_or("");
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| url_decode(value))
            .filter(|value| !value.trim().is_empty())
    };
    let keys = if let Some(actor) = param("actor") {
        let lookup = state.key_resolver.resolve_actor_summary_for_key_id(&actor);
        // A contact never written to has no entry yet; a known one works offline too.
        match tokio::time::timeout(Duration::from_secs(10), lookup).await {
            Ok(Ok(summary)) => {
                crate::contact_keys::observe(state, &actor, &summary.public_key_pem).map(Some)
            }
            _ => state.social.get_contact_key(&actor),
        }
        .map(|key| key.into_iter().collect::<Vec<_>>())
    } else if let Some(thread_id) = param("thread_id") {
        state.social.list_chat_members(&thread_id).and_then(|m| {
            m.iter()
                .filter(|(actor, _)| !chat::is_local_actor(state, actor))
                .filter_map(|(actor, _)| state.social.get_contact_key(actor).transpose())
                .collect()
        })
    } else {
        return simple(StatusCode::BAD_REQUEST, "missing actor or thread_id");
    };
    let items = keys.and_then(|keys| {
        keys.iter()
            .map(|key| crate::contact_keys::describe(state, key))
            .collect::<anyhow::Result<Vec<_>>>()
    });
    match items {
        Ok(items) => axum::Json(serde_json::json!({ "items": items })).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("key error: {e}")),
    }
}

#[derive(serde::Deserialize)]
struct ContactKeyReq {
    actor: String,
    fingerprint: String,
    action: crate::contact_keys::Decision,
}

/// `POST /_fedi3/chat/contact_keys`: verifies or accepts the key the user has just seen.
async fn chat_contact_keys_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ContactKeyReq = match live_json_body(state, req, 8 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.social.get_contact_key(&input.actor) {
        Ok(Some(key)) if key.fingerprint == input.fingerprint => {}
        Ok(_) => return simple(StatusCode::CONFLICT, "the key changed again"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
    match crate::contact_keys::decide(state, &input.actor, &input.fingerprint, input.action).await {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn media_poster(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let path = parts.uri.path().to_string();
    let prefix = format!("/users/{}/media/", state.cfg.username);
    let Some(rest) = path.strip_prefix(&prefix) else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    let Some(id) = rest.strip_suffix("/poster") else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    if !media_store::is_valid_media_id(id) {
        return simple(StatusCode::BAD_REQUEST, "invalid media id");
    }
    if let Some(declared) = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        if declared > state.max_body_bytes as u64 {
            return simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large");
        }
    }
    let bytes = match axum::body::to_bytes(body, state.max_body_bytes).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large"),
    };
    if bytes.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "empty poster");
    }
    let bytes =
        match tokio::task::spawn_blocking(move || fedi3_media::normalize_poster(&bytes)).await {
            Ok(Ok(poster)) => poster,
            _ => return simple(StatusCode::UNSUPPORTED_MEDIA_TYPE, "poster is not an image"),
        };
    let thumb_name = fedi3_media::thumbnail_key(id);
    if !media_store::is_valid_media_id(&thumb_name) {
        return simple(StatusCode::BAD_REQUEST, "invalid preview id");
    }
    let dir = media_store::media_dir(&state.data_dir);
    let _ = std::fs::create_dir_all(&dir);
    if let Err(e) = std::fs::write(dir.join(&thumb_name), &bytes) {
        return simple(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("store preview failed: {e}"),
        );
    }

    // A relay-backed core keeps the local preview for its own `?thumb=1`
    // route and forwards the poster to the relay that stores the original.
    let relay_base = state.cfg.relay_base_url.as_deref().unwrap_or("").trim();
    let relay_token = state.cfg.relay_token.as_deref().unwrap_or("").trim();
    if state.post_delivery_mode != PostDeliveryMode::P2pOnly
        && !relay_base.is_empty()
        && !relay_token.is_empty()
    {
        let url = format!(
            "{}/users/{}/media/{id}/poster",
            relay_base.trim_end_matches('/'),
            state.cfg.username
        );
        let mime = poster_mime(&bytes);
        match state
            .http
            .post(url)
            .header("Authorization", format!("Bearer {relay_token}"))
            .header(header::CONTENT_TYPE, mime)
            .body(bytes.clone())
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {}
            Ok(resp) => warn!("relay poster upload failed: {}", resp.status()),
            Err(e) => warn!("relay poster upload failed: {e:#}"),
        }
    }

    (
        StatusCode::CREATED,
        [("Content-Type", "application/json; charset=utf-8")],
        serde_json::json!({"id": id, "thumb": true}).to_string(),
    )
        .into_response()
}

fn poster_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

fn should_mirror_to_relay(state: &ApState) -> bool {
    if state.post_delivery_mode == PostDeliveryMode::P2pOnly {
        return false;
    }
    let backend = state
        .media_cfg
        .backend
        .as_deref()
        .unwrap_or("local")
        .to_ascii_lowercase();
    if backend == "relay" {
        return false;
    }
    let base = state.cfg.relay_base_url.as_deref().unwrap_or("").trim();
    let token = state.cfg.relay_token.as_deref().unwrap_or("").trim();
    !base.is_empty() && !token.is_empty()
}

async fn relay_upload_and_cache(
    state: &ApState,
    filename: &str,
    content_type: Option<&str>,
    bytes: &[u8],
) -> anyhow::Result<crate::media_backend::MediaSaved> {
    let relay_base = state.cfg.relay_base_url.as_deref().unwrap_or("").trim();
    let token = state.cfg.relay_token.as_deref().unwrap_or("").trim();
    if relay_base.is_empty() || token.is_empty() {
        anyhow::bail!("missing relay_base_url or relay_token");
    }
    let media_type = content_type
        .map(|s| s.to_string())
        .or_else(|| {
            mime_guess::from_path(filename)
                .first()
                .map(|m| m.to_string())
        })
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let url = format!(
        "{}/users/{}/media",
        relay_base.trim_end_matches('/'),
        state.cfg.username
    );
    let resp = state
        .http
        .post(url)
        .header("Authorization", format!("Bearer {}", token))
        .header("X-Filename", filename)
        .header(header::CONTENT_TYPE, &media_type)
        .timeout(crate::net_policy::transfer_timeout(bytes.len()))
        .body(bytes.to_vec())
        .send()
        .await
        .context("relay upload request failed")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        anyhow::bail!("relay upload failed: {} {}", status, text);
    }
    let mut response = resp
        .json::<crate::media_backend::MediaUploadResponse>()
        .await
        .context("relay upload json")?;
    if response.media_type.trim().is_empty() {
        response.media_type = media_type.clone();
    }
    let dir = media_store::media_dir(&state.data_dir);
    std::fs::create_dir_all(&dir).ok();
    let stored_name = response.id.clone();
    if !media_store::is_valid_media_id(&stored_name) {
        anyhow::bail!("relay returned an invalid media id: {stored_name}");
    }
    let path = dir.join(&stored_name);
    let _ = std::fs::write(&path, bytes);
    Ok(crate::media_backend::MediaSaved {
        response,
        local_name: Some(stored_name),
    })
}

fn wants_thumbnail(query: Option<&str>) -> bool {
    query
        .map(|q| {
            q.split('&').any(|pair| {
                let mut it = pair.splitn(2, '=');
                let key = it.next().unwrap_or("");
                let value = it.next().unwrap_or("");
                key == "thumb" && (value == "1" || value.eq_ignore_ascii_case("true"))
            })
        })
        .unwrap_or(false)
}

async fn media_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let path = req.uri().path().to_string();
    let prefix = format!("/users/{}/media/", state.cfg.username);
    let Some(stored_name) = path.strip_prefix(&prefix) else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    if !media_store::is_valid_media_id(stored_name) {
        return simple(StatusCode::BAD_REQUEST, "invalid media id");
    }
    // Audio/video players seek with byte ranges; without them some players
    // refuse to play at all ("the server does not support seeking").
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    // Feed and chat tiles request the derived preview instead of the full
    // original. A missing preview (remote media, WebDAV backend) falls through
    // to the normal media path.
    let local_client = is_local_client(&req);
    if wants_thumbnail(req.uri().query()) {
        let thumb_name = fedi3_media::thumbnail_key(stored_name);
        if media_store::is_valid_media_id(&thumb_name) {
            if let Ok((thumb_bytes, _)) = media_store::load_media(&state.data_dir, &thumb_name) {
                return (
                    StatusCode::OK,
                    [
                        ("Content-Type", fedi3_media::thumbnail_mime(&thumb_bytes)),
                        ("Cache-Control", "public, max-age=31536000, immutable"),
                    ],
                    thumb_bytes,
                )
                    .into_response();
            }
            // Media uploaded by another device of this account: the preview
            // was made there, and the relay has a copy.
            if let Some(url) = own_media_relay_url(state, &req, stored_name) {
                if let Some(bytes) = fetch_and_cache_thumbnail(state, &url, &thumb_name).await {
                    return (
                        StatusCode::OK,
                        [
                            ("Content-Type", fedi3_media::thumbnail_mime(&bytes)),
                            ("Cache-Control", "public, max-age=31536000, immutable"),
                        ],
                        bytes,
                    )
                        .into_response();
                }
            }
        }
        // A preview request must not stream the full video: clients fall back
        // to the original URL when the preview is genuinely absent.
        return simple(StatusCode::NOT_FOUND, "no preview");
    }

    if let Ok(Some(item)) = state.social.get_media(stored_name) {
        if let Ok((bytes, mime)) =
            media_store::load_cached_media(&state.data_dir, stored_name, item.local_name.as_deref())
        {
            return media_bytes_response(range.as_deref(), bytes, mime);
        }
        if let Ok(Some((bytes, mime))) = fetch_and_cache_media(state, &item, local_client).await {
            return media_bytes_response(range.as_deref(), bytes, mime);
        }
        if state.post_delivery_mode == PostDeliveryMode::P2pOnly {
            return simple(StatusCode::NOT_FOUND, "not found");
        }
        if crate::net_policy::check_url_allowed(&item.url)
            .await
            .is_err()
        {
            return simple(StatusCode::BAD_GATEWAY, "media URL is not allowed");
        }
        return (
            StatusCode::FOUND,
            [("Location", item.url)],
            Vec::<u8>::new(),
        )
            .into_response();
    }

    match media_store::load_media(&state.data_dir, stored_name) {
        Ok((bytes, mime)) => media_bytes_response(range.as_deref(), bytes, mime),
        Err(_) => {
            // Another device may have uploaded this account's attachment before this
            // core had a media row. Only a local client may restore it from the relay:
            // tunnel/P2P requests must not recurse through the public media route.
            if let Some(url) = own_media_relay_url(state, &req, stored_name) {
                let item = crate::social_db::MediaItem {
                    id: stored_name.into(),
                    url,
                    media_type: "application/octet-stream".into(),
                    size: 0,
                    created_at_ms: now_ms(),
                    local_name: None,
                    actor_id: Some(canonical_actor_url(&state.cfg)),
                    last_access_ms: now_ms(),
                    width: None,
                    height: None,
                    blurhash: None,
                };
                if let Ok(Some((bytes, mime))) = fetch_and_cache_media(state, &item, true).await {
                    return media_bytes_response(range.as_deref(), bytes, mime);
                }
            }
            simple(StatusCode::NOT_FOUND, "not found")
        }
    }
}

/// True for the app on this device; false for requests forwarded by the relay
/// tunnel or a P2P peer, which must not travel back to where they came from.
fn is_local_client(req: &Request<Body>) -> bool {
    req.extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .is_some_and(|peer| peer.0.ip().is_loopback())
        && req
            .extensions()
            .get::<AuthenticatedRelayForward>()
            .is_none()
}

/// Relay URL of this account's media, when the local app asks for it and the
/// relay may be used.
fn own_media_relay_url(state: &ApState, req: &Request<Body>, stored_name: &str) -> Option<String> {
    if !is_local_client(req) || state.post_delivery_mode == PostDeliveryMode::P2pOnly {
        return None;
    }
    let url = format!(
        "{}/users/{}/media/{stored_name}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok());
    let same_server = url
        .parse::<Uri>()
        .ok()
        .is_some_and(|target| target.authority().map(|a| a.as_str()) == host);
    (!same_server).then_some(url)
}

/// Largest preview accepted from the relay.
const MAX_THUMBNAIL_BYTES: usize = 2 * 1024 * 1024;

async fn fetch_and_cache_thumbnail(
    state: &ApState,
    media_url: &str,
    thumb_name: &str,
) -> Option<Vec<u8>> {
    let resp = crate::net_policy::get_checked(&format!("{media_url}?thumb=1"), HeaderMap::new())
        .await
        .ok()?;
    // A relay without previews may answer with the original instead.
    let is_image = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|mime| mime.starts_with("image/"));
    if !resp.status().is_success() || !is_image {
        return None;
    }
    let bytes = crate::net_policy::read_capped(resp, MAX_THUMBNAIL_BYTES)
        .await
        .ok()
        .filter(|bytes| !bytes.is_empty())?;
    let dir = media_store::media_dir(&state.data_dir);
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(thumb_name), &bytes);
    Some(bytes)
}

/// Parses a single `bytes=` range against a body of `len` bytes. Returns
/// `None` when the header is absent, malformed or asks for several ranges
/// (the whole body is served then), and `Some(Err(()))` when unsatisfiable.
fn parse_byte_range(range: Option<&str>, len: usize) -> Option<Result<(usize, usize), ()>> {
    let spec = range?.trim().strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let (first, last) = spec.split_once('-')?;
    let (first, last) = (first.trim(), last.trim());
    if len == 0 {
        return Some(Err(()));
    }
    if first.is_empty() {
        let suffix: usize = last.parse().ok()?;
        if suffix == 0 {
            return Some(Err(()));
        }
        return Some(Ok((len.saturating_sub(suffix), len - 1)));
    }
    let start: usize = first.parse().ok()?;
    let end: usize = if last.is_empty() {
        len - 1
    } else {
        last.parse::<usize>().ok()?.min(len - 1)
    };
    if start >= len || start > end {
        return Some(Err(()));
    }
    Some(Ok((start, end)))
}

/// Serves media bytes, honouring a single byte range.
fn media_bytes_response(range: Option<&str>, bytes: Vec<u8>, mime: String) -> Response<Body> {
    let len = bytes.len();
    match parse_byte_range(range, len) {
        Some(Ok((start, end))) => (
            StatusCode::PARTIAL_CONTENT,
            [
                (header::CONTENT_TYPE, mime),
                (header::ACCEPT_RANGES, "bytes".to_string()),
                (header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}")),
            ],
            bytes[start..=end].to_vec(),
        )
            .into_response(),
        Some(Err(())) => (
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{len}"))],
            Vec::<u8>::new(),
        )
            .into_response(),
        None => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, mime),
                (header::ACCEPT_RANGES, "bytes".to_string()),
            ],
            bytes,
        )
            .into_response(),
    }
}

#[cfg(test)]
mod media_range_tests {
    use super::parse_byte_range;

    #[test]
    fn parses_single_ranges() {
        assert_eq!(parse_byte_range(None, 10), None);
        assert_eq!(parse_byte_range(Some("bytes=0-3"), 10), Some(Ok((0, 3))));
        assert_eq!(parse_byte_range(Some("bytes=4-"), 10), Some(Ok((4, 9))));
        assert_eq!(parse_byte_range(Some("bytes=-3"), 10), Some(Ok((7, 9))));
        assert_eq!(parse_byte_range(Some("bytes=5-100"), 10), Some(Ok((5, 9))));
        assert_eq!(parse_byte_range(Some("bytes=-30"), 10), Some(Ok((0, 9))));
    }

    #[test]
    fn rejects_unsatisfiable_and_ignores_unsupported() {
        assert_eq!(parse_byte_range(Some("bytes=10-"), 10), Some(Err(())));
        assert_eq!(parse_byte_range(Some("bytes=6-2"), 10), Some(Err(())));
        assert_eq!(parse_byte_range(Some("bytes=0-1,4-5"), 10), None);
        assert_eq!(parse_byte_range(Some("items=0-1"), 10), None);
        assert_eq!(parse_byte_range(Some("bytes=a-b"), 10), None);
    }
}

async fn fetch_and_cache_media(
    state: &ApState,
    item: &crate::social_db::MediaItem,
    local_client: bool,
) -> Result<Option<(Vec<u8>, String)>, anyhow::Error> {
    let url = item.url.trim();
    if url.is_empty() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    let mut mime = item.media_type.clone();
    let mut ok = false;
    // The account's own media was uploaded to the relay by whichever device
    // published it, and that device is often a phone that is asleep: waiting
    // for it first left the picture blank for many seconds.
    let own = item.actor_id.as_deref().is_some_and(|actor| {
        actor == canonical_actor_url(&state.cfg) || actor == local_actor(state)
    });
    let relay_first = own && local_client;

    if !relay_first {
        if let Ok(Some((b, m))) = fetch_media_from_peer(state, item, own).await {
            bytes = b;
            mime = m;
            ok = true;
        }
    }

    // A forwarded request for our own media comes from that same relay.
    if !ok && state.post_delivery_mode != PostDeliveryMode::P2pOnly && (local_client || !own) {
        if !relay_first && state.p2p_relay_fallback.as_secs() > 0 {
            sleep(state.p2p_relay_fallback).await;
        }
        if let Ok(resp) = crate::net_policy::get_checked_media(url).await {
            let status = resp.status();
            let headers = resp.headers().clone();
            if status.is_success() {
                bytes = crate::net_policy::read_capped(resp, crate::net_policy::MAX_MEDIA_BYTES)
                    .await?;
                if !bytes.is_empty() {
                    mime = headers
                        .get(header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| item.media_type.clone());
                    ok = true;
                }
            }
        }
    }

    if !ok && relay_first {
        if let Ok(Some((b, m))) = fetch_media_from_peer(state, item, own).await {
            bytes = b;
            mime = m;
            ok = true;
        }
    }

    if !ok || bytes.is_empty() {
        return Ok(None);
    }
    anyhow::ensure!(
        bytes.len() <= crate::net_policy::MAX_MEDIA_BYTES,
        "media too large"
    );
    let dir = media_store::media_dir(&state.data_dir);
    std::fs::create_dir_all(&dir).ok();
    let stored_name = item.id.clone();
    if !media_store::is_valid_media_id(&stored_name) {
        return Ok(Some((bytes, mime)));
    }
    let path = dir.join(&stored_name);
    if std::fs::write(&path, &bytes).is_ok() {
        let me = canonical_actor_url(&state.cfg);
        let _ = state.social.upsert_media(
            &item.id,
            &item.url,
            &mime,
            bytes.len() as i64,
            Some(&stored_name),
            Some(&me),
            item.width,
            item.height,
            item.blurhash.as_deref(),
        );
    }
    Ok(Some((bytes, mime)))
}

async fn media_p2p_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let query = req.uri().query().unwrap_or("");
    let media_id = query
        .split('&')
        .find(|p| p.starts_with("id="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if !media_store::is_valid_media_id(&media_id) {
        return simple(StatusCode::BAD_REQUEST, "invalid media id");
    }
    if let Ok(Some(item)) = state.social.get_media(&media_id) {
        if let Some(local) = item.local_name.clone() {
            if let Ok((bytes, mime)) = media_store::load_media(&state.data_dir, &local) {
                return (StatusCode::OK, [("Content-Type", mime)], bytes).into_response();
            }
        }
    }
    simple(StatusCode::NOT_FOUND, "not found")
}

/// P2P peers of the account's other devices, with their addresses registered.
async fn own_device_peers(state: &ApState) -> Vec<String> {
    let Some(did) = state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
    else {
        return Vec::new();
    };
    let lookup = state.delivery.p2p_resolve_did(did);
    let Ok(Ok(Some(record))) = tokio::time::timeout(Duration::from_secs(2), lookup).await else {
        return Vec::new();
    };
    let me = state.cfg.p2p_peer_id.as_deref().unwrap_or("");
    let mut peers = Vec::new();
    for peer in record.peers {
        if peer.peer_id == me || peer.peer_id.trim().is_empty() || peers.contains(&peer.peer_id) {
            continue;
        }
        let _ = state
            .delivery
            .p2p_add_peer_addrs(&peer.peer_id, peer.addrs)
            .await;
        peers.push(peer.peer_id);
    }
    peers
}

/// Asks the author's device for a media file; for the account's own media
/// (`own`) every other linked device is asked.
async fn fetch_media_from_peer(
    state: &ApState,
    item: &crate::social_db::MediaItem,
    own: bool,
) -> Result<Option<(Vec<u8>, String)>, anyhow::Error> {
    if own {
        for peer_id in own_device_peers(state).await {
            if let Some(found) = request_media_from_peer(state, item, &peer_id).await {
                return Ok(Some(found));
            }
        }
        return Ok(None);
    }
    let actor = item.actor_id.as_deref().unwrap_or("").trim();
    if actor.is_empty() {
        return Ok(None);
    }
    let info = match state.delivery.resolve_actor_info(actor).await {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    let Some(peer_id) = info.p2p_peer_id else {
        return Ok(None);
    };
    if !info.p2p_peer_addrs.is_empty() {
        let _ = state
            .delivery
            .p2p_add_peer_addrs(&peer_id, info.p2p_peer_addrs)
            .await;
    }
    Ok(request_media_from_peer(state, item, &peer_id).await)
}

async fn request_media_from_peer(
    state: &ApState,
    item: &crate::social_db::MediaItem,
    peer_id: &str,
) -> Option<(Vec<u8>, String)> {
    let query = format!("?id={}", urlencoding::encode(&item.id));
    let req = RelayHttpRequest {
        id: format!("media-{}", now_ms()),
        method: "GET".to_string(),
        path: "/.fedi3/media".to_string(),
        query,
        headers: vec![("accept".to_string(), "*/*".to_string())],
        body_b64: "".to_string(),
    };
    let resp = state.delivery.p2p_request(peer_id, req).await.ok()?;
    if !(200..300).contains(&resp.status) {
        return None;
    }
    let bytes = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
    if bytes.is_empty() {
        return None;
    }
    let mut mime = item.media_type.clone();
    for (k, v) in resp.headers {
        if k.to_ascii_lowercase() == "content-type" && !v.trim().is_empty() {
            mime = v;
            break;
        }
    }
    Some((bytes, mime))
}

/// Object cache for the app, and for peers that ask over P2P.
async fn object_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    let object_url = parts
        .uri
        .query()
        .unwrap_or("")
        .split('&')
        .find(|p| p.starts_with("url="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();

    if object_url.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing url");
    }
    if !is_internal(state, &parts.headers) {
        if let Err(resp) = verify_signature_if_present(state, &parts).await {
            return resp;
        }
    }
    object_response(state, &parts.headers, &object_url)
}

async fn hello_get(state: &ApState) -> Response<Body> {
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let actor_id = format!("{base}/users/{}", state.cfg.username);
    let did = state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
        .cloned();
    let body = serde_json::json!({
      "username": state.cfg.username,
      "actor": actor_id,
      "core_version": env!("CARGO_PKG_VERSION"),
      "did": did,
      "p2p": {
        "peer_id": state.cfg.p2p_peer_id,
        "addrs": state.cfg.p2p_peer_addrs,
      }
    });
    (
        StatusCode::OK,
        [("Content-Type", "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

async fn relays_list_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("limit="))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200);
    let items = state.social.list_relay_entries(limit).unwrap_or_default();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

async fn relays_public_get(state: &ApState) -> Response<Body> {
    let items = state.social.list_relay_entries(200).unwrap_or_default();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

async fn relays_update_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: RelayUpdateReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if let Some(add) = input.add {
        for item in add {
            let _ = state.social.upsert_relay_entry(
                &item.relay_base_url,
                item.relay_ws_url.as_deref(),
                "manual",
            );
        }
    }
    if let Some(remove) = input.remove {
        for base in remove {
            let _ = state.social.remove_relay_entry(&base);
        }
    }
    simple(StatusCode::OK, "ok")
}

async fn relays_refresh_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let _ = crate::relay_sync::sync_once(state).await;
    simple(StatusCode::OK, "ok")
}

/// Internal: switches the background polling profile. The Flutter client uses
/// the FFI call on mobile; this endpoint keeps the same control available to
/// desktop builds and to integration tests.
async fn power_set(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let raw = parts
        .uri
        .query()
        .unwrap_or_default()
        .split('&')
        .find_map(|kv| kv.strip_prefix("mode="))
        .unwrap_or_default();
    let Some(mode) = crate::power::parse_mode(raw) else {
        return simple(
            StatusCode::BAD_REQUEST,
            "mode must be foreground, background or doze",
        );
    };
    crate::power::set_mode(mode);
    simple(StatusCode::OK, "ok")
}

async fn profile_refresh_post(state: &ApState, req: Request<Body>) -> Response<Body> {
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

async fn send_profile_update(state: &ApState) -> anyhow::Result<u64> {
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

async fn global_ingest(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if !state.internal_token.is_empty() {
        let token = parts
            .headers
            .get("X-Fedi3-Internal")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if token != state.internal_token {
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
            // Keep it simple for now: only accept Create of Note/Article.
            let obj = activity.get("object");
            let obj_ty = obj
                .and_then(|v| v.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if obj_ty != "Note" && obj_ty != "Article" {
                return simple(StatusCode::ACCEPTED, "ignored (object type)");
            }
        }
        "Announce" => {}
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
    if let Some(obj_id) = activity_object_id(&activity) {
        if !object_origin_matches(actor_id, &obj_id) {
            return simple(StatusCode::ACCEPTED, "ignored (object id origin)");
        }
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

    if let Err(e) = state
        .social
        .insert_global_feed_item(&id, Some(actor_id), bytes)
    {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    simple(StatusCode::ACCEPTED, "ok")
}

fn is_internal(state: &ApState, headers: &HeaderMap) -> bool {
    if state.internal_token.is_empty() {
        return false;
    }
    headers
        .get("X-Fedi3-Internal")
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            use subtle::ConstantTimeEq;
            bool::from(v.as_bytes().ct_eq(state.internal_token.as_bytes()))
        })
        .unwrap_or(false)
}

async fn net_metrics_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let queue_stats = state.queue.stats().await.ok();
    let db_ok = state.social.health_check().is_ok();
    let mut snapshot = state.net.snapshot_json();
    if let Value::Object(map) = &mut snapshot {
        if let Some(stats) = queue_stats {
            map.insert(
                "queue".to_string(),
                serde_json::json!({
                    "pending": stats.pending,
                    "delivered": stats.delivered,
                    "dead": stats.dead
                }),
            );
        }
        map.insert("db".to_string(), serde_json::json!({ "ok": db_ok }));
        map.insert(
            "p2p_config".to_string(),
            serde_json::json!({
                "peer_id": state.cfg.p2p_peer_id,
                "peer_addrs": state.cfg.p2p_peer_addrs,
            }),
        );
        if let Some(Value::Object(relay)) = map.get_mut("relay") {
            relay.insert(
                "base_url".to_string(),
                serde_json::json!(state.cfg.relay_base_url),
            );
        } else {
            map.insert(
                "relay".to_string(),
                serde_json::json!({
                    "base_url": state.cfg.relay_base_url,
                }),
            );
        }
    }
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        snapshot.to_string(),
    )
        .into_response()
}

async fn net_metrics_prom(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let queue_stats = state.queue.stats().await.ok();
    let db_ok = state.social.health_check().is_ok();
    let net = &state.net;
    let mut out = String::new();
    out.push_str("# TYPE fedi3_core_relay_connected gauge\n");
    out.push_str(&format!(
        "fedi3_core_relay_connected {}\n",
        if net.relay_connected.load(Ordering::Relaxed) {
            1
        } else {
            0
        }
    ));
    out.push_str("# TYPE fedi3_core_relay_rx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_relay_rx_bytes {}\n",
        net.relay_rx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_relay_tx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_relay_tx_bytes {}\n",
        net.relay_tx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_relay_rtt_ms gauge\n");
    out.push_str(&format!(
        "fedi3_core_relay_rtt_ms {}\n",
        net.relay_rtt_ema_ms.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_enabled gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_enabled {}\n",
        if net.p2p_enabled.load(Ordering::Relaxed) {
            1
        } else {
            0
        }
    ));
    out.push_str("# TYPE fedi3_core_p2p_connected_peers gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_connected_peers {}\n",
        net.p2p_connected_peers.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_active_peers gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_active_peers {}\n",
        net.p2p_active_peers.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_rx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_p2p_rx_bytes {}\n",
        net.p2p_rx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_tx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_p2p_tx_bytes {}\n",
        net.p2p_tx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_p2p_rtt_ms gauge\n");
    out.push_str(&format!(
        "fedi3_core_p2p_rtt_ms {}\n",
        net.p2p_rtt_ema_ms.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_webrtc_active_peers gauge\n");
    out.push_str(&format!(
        "fedi3_core_webrtc_active_peers {}\n",
        net.webrtc_active_peers.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_webrtc_rx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_webrtc_rx_bytes {}\n",
        net.webrtc_rx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_webrtc_tx_bytes counter\n");
    out.push_str(&format!(
        "fedi3_core_webrtc_tx_bytes {}\n",
        net.webrtc_tx_bytes.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_http_timeouts counter\n");
    out.push_str(&format!(
        "fedi3_core_http_timeouts {}\n",
        net.http_timeouts.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_http_errors counter\n");
    out.push_str(&format!(
        "fedi3_core_http_errors {}\n",
        net.http_errors.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_auth_failures counter\n");
    out.push_str(&format!(
        "fedi3_core_auth_failures {}\n",
        net.auth_failures.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_rate_limit_hits counter\n");
    out.push_str(&format!(
        "fedi3_core_rate_limit_hits {}\n",
        net.rate_limit_hits.load(Ordering::Relaxed)
    ));
    if let Some(stats) = queue_stats {
        out.push_str("# TYPE fedi3_core_queue_pending gauge\n");
        out.push_str(&format!("fedi3_core_queue_pending {}\n", stats.pending));
        out.push_str("# TYPE fedi3_core_queue_delivered counter\n");
        out.push_str(&format!("fedi3_core_queue_delivered {}\n", stats.delivered));
        out.push_str("# TYPE fedi3_core_queue_dead counter\n");
        out.push_str(&format!("fedi3_core_queue_dead {}\n", stats.dead));
    }
    out.push_str("# TYPE fedi3_core_chat_direct_total counter\n");
    out.push_str(&format!(
        "fedi3_core_chat_direct_total {}\n",
        net.chat_direct_total.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_chat_relay_total counter\n");
    out.push_str(&format!(
        "fedi3_core_chat_relay_total {}\n",
        net.chat_relay_total.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_chat_queued_total counter\n");
    out.push_str(&format!(
        "fedi3_core_chat_queued_total {}\n",
        net.chat_queued_total.load(Ordering::Relaxed)
    ));
    out.push_str("# TYPE fedi3_core_db_ok gauge\n");
    out.push_str(&format!("fedi3_core_db_ok {}\n", if db_ok { 1 } else { 0 }));
    (
        StatusCode::OK,
        [
            ("Content-Type", "text/plain; version=0.0.4"),
            ("Cache-Control", "no-store"),
        ],
        out,
    )
        .into_response()
}

async fn core_health(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let db_ok = state.social.health_check().is_ok();
    let queue_stats = state.queue.stats().await.ok();
    let net = &state.net;
    let body = serde_json::json!({
        "ok": db_ok,
        "db": { "ok": db_ok },
        "queue": queue_stats.map(|s| serde_json::json!({
            "pending": s.pending,
            "delivered": s.delivered,
            "dead": s.dead,
        })),
        "relay": {
            "connected": net.relay_connected.load(Ordering::Relaxed),
            "rtt_ms": net.relay_rtt_ema_ms.load(Ordering::Relaxed),
        },
        "p2p": {
            "enabled": net.p2p_enabled.load(Ordering::Relaxed),
            "connected_peers": net.p2p_connected_peers.load(Ordering::Relaxed),
        },
        "webrtc": {
            "sessions": net.webrtc_sessions.load(Ordering::Relaxed),
        }
    });
    (
        StatusCode::OK,
        [
            ("Content-Type", "application/json; charset=utf-8"),
            ("Cache-Control", "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

async fn blocks_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(100)
        .min(1000);
    let offset = query
        .split('&')
        .find(|p| p.starts_with("offset="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(0);
    crate::moderation::list_blocks(state, limit, offset)
}

#[derive(serde::Serialize)]
struct AuditEventResp {
    id: i64,
    kind: String,
    created_at_ms: i64,
    actor_id: Option<String>,
    key_id: Option<String>,
    activity_id: Option<String>,
    ok: bool,
    status: Option<String>,
    detail: Option<String>,
}

async fn audit_recent(state: &ApState, req: Request<Body>) -> Response<Body> {
    let parts = req.into_parts().0;
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::FORBIDDEN, "forbidden");
    }

    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(200)
        .min(500);

    let rows = match state.social.list_audit_events(limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let out = rows
        .into_iter()
        .map(|e| AuditEventResp {
            id: e.id,
            kind: e.kind,
            created_at_ms: e.created_at_ms,
            actor_id: e.actor_id,
            key_id: e.key_id,
            activity_id: e.activity_id,
            ok: e.ok,
            status: e.status,
            detail: e.detail,
        })
        .collect::<Vec<_>>();

    axum::Json(serde_json::json!({ "events": out })).into_response()
}

fn mutes_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    if !is_internal(state, req.headers()) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    crate::moderation::list_mutes(state)
}

/// Block, mute and report: the same guard and body limit, then the module.
async fn moderation_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if !is_internal(state, &parts.headers) {
        return simple(StatusCode::UNAUTHORIZED, "internal token required");
    }
    let Ok(body) = axum::body::to_bytes(body, 64 * 1024).await else {
        return simple(StatusCode::BAD_REQUEST, "invalid body");
    };
    match parts.uri.path() {
        "/_fedi3/mutes" => crate::moderation::update_mute(state, &body),
        "/_fedi3/report" => crate::moderation::report(state, &body).await,
        _ => crate::moderation::update_block(state, &body).await,
    }
}

#[derive(Debug, serde::Serialize)]
struct MigrationStatusResp {
    actor: String,
    key_id: String,
    did: Option<String>,
    domain: String,
    public_base_url: String,
    followers_count: u64,
    legacy_followers_count: u64,
    also_known_as: Vec<String>,
    legacy_aliases: Vec<String>,
    relay_migration: RelayMigrationStatus,
    legacy_guides: serde_json::Value,
}

#[derive(Debug, serde::Serialize)]
struct RelayMigrationStatus {
    has_previous_actor_alias: bool,
    note: String,
}

async fn migration_status(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let base = state.cfg.public_base_url.trim_end_matches('/').to_string();
    let actor = format!("{base}/users/{}", state.cfg.username);
    let key_id = format!("{actor}#main-key");
    let did = fedi3_did(state);
    let followers_count = state.social.count_followers().unwrap_or(0);
    let legacy_followers_count = state
        .social
        .count_legacy_followers()
        .unwrap_or(followers_count);

    let also_known_as = state.cfg.also_known_as.clone();
    let legacy_aliases = also_known_as
        .iter()
        .filter(|v| v.starts_with("http://") || v.starts_with("https://"))
        .filter(|v| !v.contains(&base))
        .cloned()
        .collect::<Vec<_>>();

    let has_previous_actor_alias = also_known_as
        .iter()
        .any(|v| v.contains("/users/") && v != &actor);
    let relay_note = if legacy_followers_count > 0 && !has_previous_actor_alias {
        "Hai follower legacy: per cambiare relay usa migrazione (Move + alsoKnownAs) e mantieni il vecchio relay attivo per un po' (movedTo/redirect).".to_string()
    } else {
        "Ok".to_string()
    };

    // Generic, UI-friendly guides for common legacy implementations.
    // We cannot force a uniform UX across servers, so we provide the canonical data and steps.
    let legacy_guides = serde_json::json!({
      "common": {
        "new_account_actor": actor,
        "new_account_acct": format!("acct:{}@{}", state.cfg.username, state.cfg.domain),
        "alias_on_new": "Assicurati che il nuovo account Fedi3 esponga l'account legacy in alsoKnownAs (config `legacy_aliases`).",
        "move_on_old": "Sul vecchio account legacy avvia la procedura di 'spostamento/migrazione' verso il nuovo account (se supportata) o pubblica un post fissato con link al nuovo account."
      },
      "mastodon": {
        "notes": [
          "Mastodon usa l'ActivityPub Move per trasferire follower (quando l'istanza lo consente).",
          "Se l'istanza ha 'authorized fetch', potrebbe richiedere che il nuovo actor sia raggiungibile e firmi i fetch."
        ],
        "inputs": {
          "new_actor_url": actor,
          "new_handle": format!("{}@{}", state.cfg.username, state.cfg.domain)
        }
      },
      "pleroma_akkoma": {
        "notes": [
          "Pleroma/Akkoma supportano migrazione in modo simile (Move + aliases), ma UI e policy variano per istanza.",
          "Se non supportato, usa redirect/alias e annuncio pubblico."
        ],
        "inputs": {
          "new_actor_url": actor,
          "new_handle": format!("{}@{}", state.cfg.username, state.cfg.domain)
        }
      },
      "misskey": {
        "notes": [
          "Misskey e fork non sono uniformi sulla migrazione follower; in molte installazioni il flusso è diverso da Mastodon.",
          "Fedi3 resta compatibile ActivityPub: in assenza di migrazione follower automatica, usa alias + annuncio + (opzionale) follow-back automation."
        ],
        "inputs": {
          "new_actor_url": actor,
          "new_handle": format!("{}@{}", state.cfg.username, state.cfg.domain)
        }
      }
    });

    axum::Json(MigrationStatusResp {
        actor,
        key_id,
        did,
        domain: state.cfg.domain.clone(),
        public_base_url: base,
        followers_count,
        legacy_followers_count,
        also_known_as,
        legacy_aliases,
        relay_migration: RelayMigrationStatus {
            has_previous_actor_alias,
            note: relay_note,
        },
        legacy_guides,
    })
    .into_response()
}

#[derive(Debug, serde::Deserialize)]
struct LegacyAliasesSetReq {
    aliases: Vec<String>,
}

async fn migration_legacy_aliases_set(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let mut input: LegacyAliasesSetReq = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };

    // Normalize + validate.
    input.aliases.retain(|s| {
        let s = s.trim();
        !s.is_empty() && (s.starts_with("http://") || s.starts_with("https://"))
    });
    input.aliases = input
        .aliases
        .into_iter()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| s.len() <= 2048)
        .collect();
    input.aliases.sort();
    input.aliases.dedup();
    if input.aliases.len() > 10 {
        input.aliases.truncate(10);
    }

    let json = match serde_json::to_string(&input.aliases) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "encode failed"),
    };
    if let Err(e) = state.social.set_local_meta("legacy_aliases_json", &json) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }

    // Note: the embedded server config is immutable at runtime; restart is required to affect actor JSON.
    axum::Json(serde_json::json!({
      "ok": true,
      "aliases": input.aliases,
      "restart_required": true
    }))
    .into_response()
}

async fn p2p_resolve(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let query = parts.uri.query().unwrap_or("");
    let peer_id = query
        .split('&')
        .find(|p| p.starts_with("peer_id="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if peer_id.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing peer_id");
    }

    match state.delivery.p2p_resolve_peer(&peer_id).await {
        Ok(Some(rec)) => axum::Json(rec).into_response(),
        Ok(None) => simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
    }
}

async fn p2p_resolve_did(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let query = parts.uri.query().unwrap_or("");
    let did = query
        .split('&')
        .find(|p| p.starts_with("did="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if did.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing did");
    }

    match state.delivery.p2p_resolve_did(&did).await {
        Ok(Some(rec)) => axum::Json(rec).into_response(),
        Ok(None) => simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
    }
}

#[derive(Debug, serde::Deserialize)]
struct P2pFollowReq {
    peer_id: Option<String>,
    actor: Option<String>,
}

async fn p2p_follow(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let bytes = match axum::body::to_bytes(body, 32 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let follow: P2pFollowReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };

    let target_actor = if let Some(peer_id) = follow
        .peer_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match state.delivery.p2p_resolve_peer(peer_id).await {
            Ok(Some(rec)) => rec.actor,
            Ok(None) => return simple(StatusCode::NOT_FOUND, "peer not found"),
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
        }
    } else if let Some(actor) = follow
        .actor
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        actor.to_string()
    } else {
        return simple(StatusCode::BAD_REQUEST, "missing peer_id or actor");
    };
    let target_actor = target_actor.trim_end_matches('/').to_string();

    let me = canonical_actor_url(&state.cfg);
    let id = state.social.new_activity_id(&me);
    let activity = serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": id,
      "type": "Follow",
      "actor": me,
      "object": &target_actor,
      "to": [&target_actor],
    });

    let bytes = match serde_json::to_vec(&activity) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "encode failed"),
    };
    let act_id = activity.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if !act_id.is_empty() {
        let _ = state.social.store_outbox(act_id, bytes.clone());
    }
    if let Some(obj) = activity.get("object").and_then(|v| v.as_str()) {
        let obj = obj.trim_end_matches('/');
        let _ = state.social.set_following(obj, FollowingStatus::Pending);
        match state
            .queue
            .enqueue_activity(bytes, vec![obj.to_string()])
            .await
        {
            Ok(pending) => {
                axum::Json(serde_json::json!({"ok": true, "pending": pending, "target": obj}))
                    .into_response()
            }
            Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("enqueue failed: {e}")),
        }
    } else {
        simple(StatusCode::BAD_REQUEST, "missing object")
    }
}

fn require_internal(
    state: &ApState,
    headers: &http::HeaderMap,
) -> std::result::Result<(), Response<Body>> {
    if !is_internal(state, headers) {
        state.net.auth_failure();
        let _ = state.social.insert_audit_event(
            "internal_auth",
            None,
            None,
            None,
            false,
            Some("403"),
            Some("invalid internal token"),
        );
        return Err(simple(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok(())
}

/// H-44: extract the percent-encoded actor URL from `/_fedi3/follow_requests/<actor>/{approve|reject}`.
fn follow_request_actor_from_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/_fedi3/follow_requests/")?;
    let rest = rest
        .strip_suffix("/approve")
        .or_else(|| rest.strip_suffix("/reject"))?;
    let decoded = urlencoding::decode(rest)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| rest.to_string());
    let actor = decoded.trim().trim_end_matches('/').to_string();
    if actor.is_empty() {
        None
    } else {
        Some(actor)
    }
}

/// H-44: list pending Follow requests for a locked account.
///
/// Response JSON: `[{"actor": "<actor id>", "created_at_ms": <i64>, "state": "pending",
/// "follow_activity": <stored Follow activity or null>}]`
async fn follow_requests_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match state.social.list_follow_requests() {
        Ok(requests) => {
            let items = requests
                .into_iter()
                .map(|r| {
                    let follow_activity = r
                        .activity_json
                        .as_deref()
                        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok());
                    serde_json::json!({
                        "actor": r.actor_id,
                        "created_at_ms": r.created_at_ms,
                        "state": r.state,
                        "follow_activity": follow_activity,
                    })
                })
                .collect::<Vec<_>>();
            axum::Json(items).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

/// H-44: approve a pending Follow: add the follower and send the Accept.
pub(crate) async fn approve_follow_request(
    state: &ApState,
    actor: &str,
) -> anyhow::Result<serde_json::Value> {
    let actor = actor.trim().trim_end_matches('/');
    let request = state
        .social
        .get_follow_request(actor)?
        .ok_or_else(|| anyhow::anyhow!("no pending follow request for {actor}"))?;
    let follow = request
        .activity_json
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
        .unwrap_or_else(|| {
            let me = canonical_actor_url(&state.cfg);
            serde_json::json!({"type": "Follow", "actor": actor, "object": me})
        });

    state.social.add_follower(actor)?;
    state.social.remove_follow_request(actor)?;

    let me = canonical_actor_url(&state.cfg);
    let accept_id = state.social.new_activity_id(&me);
    let accept = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": accept_id,
        "type": "Accept",
        "actor": me,
        "object": follow,
        "to": [actor],
    });
    let bytes = serde_json::to_vec(&accept)?;
    if let Some(id) = accept.get("id").and_then(|v| v.as_str()) {
        let _ = state.social.store_outbox(id, bytes.clone());
    }
    if let Err(e) = state
        .queue
        .enqueue_activity(bytes, vec![actor.to_string()])
        .await
    {
        warn!(actor=%actor, "follow accept enqueue failed: {e}");
    }
    let _ = state.ui_events.send(UiEvent::new(
        "timeline",
        Some("Accept".to_string()),
        accept
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    ));
    Ok(accept)
}

/// H-44: reject a pending Follow: drop the request and send a Reject.
pub(crate) async fn reject_follow_request(
    state: &ApState,
    actor: &str,
) -> anyhow::Result<serde_json::Value> {
    let actor = actor.trim().trim_end_matches('/');
    let request = state
        .social
        .get_follow_request(actor)?
        .ok_or_else(|| anyhow::anyhow!("no pending follow request for {actor}"))?;
    let follow = request
        .activity_json
        .as_deref()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
        .unwrap_or_else(|| {
            let me = canonical_actor_url(&state.cfg);
            serde_json::json!({"type": "Follow", "actor": actor, "object": me})
        });

    state.social.remove_follow_request(actor)?;

    let me = canonical_actor_url(&state.cfg);
    let reject_id = state.social.new_activity_id(&me);
    let reject = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": reject_id,
        "type": "Reject",
        "actor": me,
        "object": follow,
        "to": [actor],
    });
    let bytes = serde_json::to_vec(&reject)?;
    if let Some(id) = reject.get("id").and_then(|v| v.as_str()) {
        let _ = state.social.store_outbox(id, bytes.clone());
    }
    if let Err(e) = state
        .queue
        .enqueue_activity(bytes, vec![actor.to_string()])
        .await
    {
        warn!(actor=%actor, "follow reject enqueue failed: {e}");
    }
    let _ = state.ui_events.send(UiEvent::new(
        "timeline",
        Some("Reject".to_string()),
        reject
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    ));
    Ok(reject)
}

async fn follow_request_approve(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Some(actor) = follow_request_actor_from_path(parts.uri.path()) else {
        return simple(StatusCode::BAD_REQUEST, "missing actor");
    };
    match approve_follow_request(state, &actor).await {
        Ok(accept) => axum::Json(serde_json::json!({
            "ok": true,
            "actor": actor,
            "accepted": true,
            "accept": accept,
        }))
        .into_response(),
        Err(e) => simple(StatusCode::NOT_FOUND, &format!("{e}")),
    }
}

async fn follow_request_reject(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Some(actor) = follow_request_actor_from_path(parts.uri.path()) else {
        return simple(StatusCode::BAD_REQUEST, "missing actor");
    };
    match reject_follow_request(state, &actor).await {
        Ok(reject) => axum::Json(serde_json::json!({
            "ok": true,
            "actor": actor,
            "rejected": true,
            "reject": reject,
        }))
        .into_response(),
        Err(e) => simple(StatusCode::NOT_FOUND, &format!("{e}")),
    }
}

async fn p2p_sync_outbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let since = query
        .split('&')
        .find(|p| p.starts_with("since="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .unwrap_or(0);

    let (rows, latest_ms) = match state.social.list_outbox_since(since, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut items = Vec::<serde_json::Value>::new();
    for bytes in rows {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if is_public_activity(&v) {
                items.push(v);
            }
        }
    }

    axum::Json(serde_json::json!({
      "items": items,
      "latest_ms": latest_ms,
    }))
    .into_response()
}

fn fedi3_did(state: &ApState) -> Option<String> {
    state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
        .cloned()
}

fn verify_device_signature(
    state: &ApState,
    parts: &http::request::Parts,
    body: &[u8],
) -> std::result::Result<(), Response<Body>> {
    let sig = parts
        .headers
        .get("Signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if sig.is_empty() {
        return Err(simple(StatusCode::UNAUTHORIZED, "missing Signature header"));
    }

    if let Err(e) = verify_digest(&parts.headers, body, true) {
        return Err(simple(
            StatusCode::UNAUTHORIZED,
            &format!("bad Digest: {e}"),
        ));
    }
    if let Err(e) = verify_date(&parts.headers, Duration::from_secs(300)) {
        return Err(simple(StatusCode::UNAUTHORIZED, &format!("bad Date: {e}")));
    }

    let params = match parse_signature_header(sig) {
        Ok(v) => v,
        Err(e) => {
            return Err(simple(
                StatusCode::UNAUTHORIZED,
                &format!("bad Signature: {e}"),
            ))
        }
    };
    if let Err(error) = require_min_signed_headers(&params.headers) {
        return Err(simple(StatusCode::UNAUTHORIZED, &error.to_string()));
    }
    let signing =
        match build_signing_string(&parts.method, &parts.uri, &parts.headers, &params.headers) {
            Ok(v) => v,
            Err(e) => {
                return Err(simple(
                    StatusCode::UNAUTHORIZED,
                    &format!("bad signing string: {e}"),
                ))
            }
        };
    if let Err(e) =
        verify_signature_rsa_sha256(&state.cfg.public_key_pem, &signing, &params.signature)
    {
        return Err(simple(
            StatusCode::UNAUTHORIZED,
            &format!("signature verify failed: {e}"),
        ));
    }
    Ok(())
}

#[derive(Debug, serde::Serialize)]
struct DeviceOutboxItem {
    id: String,
    created_at_ms: i64,
    activity: serde_json::Value,
}

#[derive(Debug, serde::Serialize)]
struct DeviceOutboxResp {
    did: Option<String>,
    items: Vec<DeviceOutboxItem>,
    latest_ms: i64,
}

async fn device_outbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if let Err(resp) = verify_device_signature(state, &parts, &body_bytes) {
        return resp;
    }

    let want_did = parts
        .headers
        .get("X-Fedi3-Did")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let my_did = fedi3_did(state);
    if let (Some(w), Some(m)) = (want_did.as_deref(), my_did.as_deref()) {
        if w != m {
            return simple(StatusCode::FORBIDDEN, "did mismatch");
        }
    }

    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let since = query
        .split('&')
        .find(|p| p.starts_with("since="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .unwrap_or(0);

    let (rows, latest_ms) = match state.social.list_outbox_since_with_ts(since, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut items = Vec::<DeviceOutboxItem>::new();
    for (bytes, created_at_ms) in rows {
        let Ok(activity) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(id) = activity
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        items.push(DeviceOutboxItem {
            id: id.to_string(),
            created_at_ms,
            activity,
        });
    }

    axum::Json(DeviceOutboxResp {
        did: my_did,
        items,
        latest_ms,
    })
    .into_response()
}

#[derive(Debug, serde::Serialize)]
struct DeviceInboxItem {
    id: String,
    created_at_ms: i64,
    activity: serde_json::Value,
}

#[derive(Debug, serde::Serialize)]
struct DeviceInboxResp {
    did: Option<String>,
    items: Vec<DeviceInboxItem>,
    latest_ms: i64,
}

async fn device_inbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if let Err(resp) = verify_device_signature(state, &parts, &body_bytes) {
        return resp;
    }

    let want_did = parts
        .headers
        .get("X-Fedi3-Did")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let my_did = fedi3_did(state);
    if let (Some(w), Some(m)) = (want_did.as_deref(), my_did.as_deref()) {
        if w != m {
            return simple(StatusCode::FORBIDDEN, "did mismatch");
        }
    }

    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let since = query
        .split('&')
        .find(|p| p.starts_with("since="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .unwrap_or(0);

    let (rows, latest_ms) = match state.social.list_inbox_since_with_ts(since, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut items = Vec::<DeviceInboxItem>::new();
    for (bytes, created_at_ms) in rows {
        let Ok(activity) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(id) = activity
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        items.push(DeviceInboxItem {
            id: id.to_string(),
            created_at_ms,
            activity,
        });
    }

    axum::Json(DeviceInboxResp {
        did: my_did,
        items,
        latest_ms,
    })
    .into_response()
}

/// Filters and hydrates raw feed rows for a timeline response:
/// - drops activities whose object has been tombstoned (deleted posts must not
///   come back after a refresh, even if a peer replays an old Create);
/// - keeps only one Create row per object (edits/replays must not duplicate);
/// - replaces embedded objects with the latest stored version so edits are shown.
fn timeline_values(state: &ApState, raw_items: Vec<Vec<u8>>) -> Vec<serde_json::Value> {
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
        let obj_id = activity_object_ref_id(&v);
        if let Some(id) = obj_id.as_deref() {
            if deleted.contains(id) {
                continue;
            }
            if ty == "Create" && !seen_create_objects.insert(id.to_string()) {
                continue;
            }
        }
        hydrate_activity(state, &mut v, &mut cache);
        if v.get("object").is_some_and(visual_story_expired) || hidden.activity(&v) {
            continue;
        }
        out.push(v);
    }
    out
}

/// Entries of the text timelines. Stories, reels and lives have their own
/// feeds and stay out, also when somebody boosts them.
fn post_values(state: &ApState, raw_items: Vec<Vec<u8>>) -> Vec<serde_json::Value> {
    let mut items = timeline_values(state, raw_items);
    items.retain(|activity| !is_visual_post(activity));
    items
}

fn is_visual_post(activity: &serde_json::Value) -> bool {
    activity
        .pointer("/object/fedi3MediaKind")
        .or_else(|| activity.pointer("/object/object/fedi3MediaKind"))
        .is_some()
}

async fn global_timeline(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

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

async fn discover_timeline(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find_map(|part| part.strip_prefix("limit="))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(50)
        .clamp(1, 200);
    let cursor_value = query
        .split('&')
        .find_map(|part| part.strip_prefix("cursor="))
        .map(url_decode);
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

/// Validate visual publication after uploaded media IDs have been expanded.
/// Desktop receives the same object format but cannot publish it locally.
fn prepare_visual_post(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    now: i64,
    mobile: bool,
) -> Result<(), (StatusCode, &'static str)> {
    let Some(kind) = obj.get("fedi3MediaKind") else {
        return Ok(());
    };
    if kind.as_str() == Some("live") {
        return prepare_live_post(obj, now);
    }
    // Desktop publishes stories only to keep the recording of its own live.
    if !mobile && !obj.contains_key("fedi3LiveReplay") {
        return Err((StatusCode::FORBIDDEN, "visual publishing is mobile only"));
    }
    let kind = kind.as_str().unwrap_or("").to_owned();
    if !matches!(kind.as_str(), "story" | "reel")
        || obj.get("type").and_then(|v| v.as_str()) != Some("Note")
    {
        return Err((StatusCode::BAD_REQUEST, "invalid visual media kind"));
    }
    let valid = obj
        .get("attachment")
        .and_then(|v| v.as_array())
        .is_some_and(|files| {
            files.len() == 1
                && files[0]
                    .get("url")
                    .and_then(|v| v.as_str())
                    .is_some_and(|url| url.starts_with("https://") || url.starts_with("http://"))
                && files[0]
                    .get("mediaType")
                    .and_then(|v| v.as_str())
                    .is_some_and(|mime| {
                        mime.starts_with("video/")
                            || (kind == "story" && mime.starts_with("image/"))
                    })
        });
    if !valid {
        return Err((StatusCode::BAD_REQUEST, "invalid visual attachment"));
    }
    if let Some(published) = ms_to_rfc3339(now) {
        obj.insert("published".into(), serde_json::Value::String(published));
    }
    obj.remove("expiresAt");
    if kind == "story" {
        if let Some(expires) = ms_to_rfc3339(now + 86_400_000) {
            obj.insert("expiresAt".into(), serde_json::Value::String(expires));
        }
    }
    Ok(())
}

/// Live announcements: a Note without media that names the live id. Desktop
/// can broadcast too (webcam), and the announcement expires on its own in case
/// the broadcaster disappears without deleting it.
fn prepare_live_post(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    now: i64,
) -> Result<(), (StatusCode, &'static str)> {
    let live_id_ok = obj
        .get("fedi3LiveId")
        .and_then(|v| v.as_str())
        .is_some_and(|id| id.starts_with("urn:fedi3:live:") && id.len() <= 128);
    if !live_id_ok || obj.get("type").and_then(|v| v.as_str()) != Some("Note") {
        return Err((StatusCode::BAD_REQUEST, "invalid live announcement"));
    }
    if obj
        .get("attachment")
        .and_then(|v| v.as_array())
        .is_some_and(|files| !files.is_empty())
    {
        return Err((StatusCode::BAD_REQUEST, "invalid live announcement"));
    }
    obj.remove("attachment");
    if let Some(published) = ms_to_rfc3339(now) {
        obj.insert("published".into(), serde_json::Value::String(published));
    }
    if let Some(expires) = ms_to_rfc3339(now + LIVE_ANNOUNCEMENT_TTL_MS) {
        obj.insert("expiresAt".into(), serde_json::Value::String(expires));
    }
    Ok(())
}

/// A live announcement disappears from the tray after this long.
const LIVE_ANNOUNCEMENT_TTL_MS: i64 = 4 * 3_600_000;

#[test]
fn live_announcement_policy() {
    let mut live = serde_json::json!({"type":"Note","fedi3MediaKind":"live",
        "fedi3LiveId":"urn:fedi3:live:abc"});
    let obj = live.as_object_mut().unwrap();
    prepare_visual_post(obj, 1_700_000_000_000, false).unwrap();
    assert_eq!(
        obj["expiresAt"],
        ms_to_rfc3339(1_700_000_000_000 + LIVE_ANNOUNCEMENT_TTL_MS).unwrap()
    );
    assert!(!visual_story_expired(&serde_json::json!({
        "fedi3MediaKind":"live","expiresAt":"2999-01-01T00:00:00Z"
    })));
    assert!(visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"live"})
    ));
    let mut bad = serde_json::json!({"type":"Note","fedi3MediaKind":"live",
        "fedi3LiveId":"https://evil.example/x"});
    assert!(prepare_visual_post(bad.as_object_mut().unwrap(), 0, true).is_err());
}

#[test]
fn visual_creation_policy_is_enforced_in_core() {
    let mut story = serde_json::json!({"type":"Note","fedi3MediaKind":"story",
        "expiresAt":"2999-01-01T00:00:00Z",
        "attachment":[{"mediaType":"image/jpeg","url":"https://example.test/photo.jpg"}]});
    let obj = story.as_object_mut().unwrap();
    assert_eq!(
        prepare_visual_post(obj, 1_700_000_000_000, false)
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    prepare_visual_post(obj, 1_700_000_000_000, true).unwrap();
    assert_eq!(obj["expiresAt"], ms_to_rfc3339(1_700_086_400_000).unwrap());
    obj.insert("fedi3MediaKind".into(), serde_json::json!("reel"));
    assert_eq!(
        prepare_visual_post(obj, 1_700_000_000_000, true)
            .unwrap_err()
            .0,
        StatusCode::BAD_REQUEST
    );
    obj["attachment"][0]["mediaType"] = serde_json::json!("video/mp4");
    prepare_visual_post(obj, 1_700_000_000_000, true).unwrap();
    assert!(!obj.contains_key("expiresAt"));
}

fn visual_story_expired(object: &serde_json::Value) -> bool {
    if !matches!(
        object.get("fedi3MediaKind").and_then(|v| v.as_str()),
        Some("story" | "live")
    ) {
        return false;
    }
    let expires = object
        .get("expiresAt")
        .and_then(|v| v.as_str())
        .and_then(|v| {
            time::OffsetDateTime::parse(v, &time::format_description::well_known::Rfc3339).ok()
        });
    expires.is_none_or(|v| v <= time::OffsetDateTime::now_utc())
}

#[test]
fn visual_story_requires_a_future_expiry() {
    assert!(visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"story"})
    ));
    assert!(visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"story","expiresAt":"2000-01-01T00:00:00Z"})
    ));
    assert!(!visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"story","expiresAt":"2999-01-01T00:00:00Z"})
    ));
    assert!(!visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"reel"})
    ));
}

/// Live id of an announcement made by this account.
fn own_live_id(state: &ApState, activity: &Value) -> Option<String> {
    let actor = activity.get("actor").and_then(Value::as_str)?;
    if actor != canonical_actor_url(&state.cfg) && actor != local_actor(state) {
        return None;
    }
    activity["object"]["fedi3LiveId"]
        .as_str()
        .map(str::to_string)
}

/// Deletes this account's announcement of `live_id`, for its followers and
/// its other devices too.
pub(crate) async fn retract_live_announcement(state: &ApState, live_id: &str) {
    let Ok(page) = state.social.list_visual_feed("live", 100, None) else {
        return;
    };
    for item in page.items {
        let Ok(create) = serde_json::from_slice::<Value>(&item.activity_json) else {
            continue;
        };
        if own_live_id(state, &create).as_deref() != Some(live_id) {
            continue;
        }
        let object = &create["object"];
        let audience = |key: &str| create.get(key).or_else(|| object.get(key)).cloned();
        let mut delete = serde_json::json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "type": "Delete",
            "object": {
                "id": object["id"],
                "type": "Tombstone",
                "formerType": "Note",
                "deleted": ms_to_rfc3339(now_ms()),
            },
        });
        for key in ["to", "cc"] {
            if let Some(value) = audience(key) {
                delete[key] = value;
            }
        }
        let request = Request::builder()
            .method("POST")
            .uri(format!("/users/{}/outbox", state.cfg.username))
            .header("X-Fedi3-Internal", state.internal_token.as_str())
            .header(header::CONTENT_TYPE, "application/activity+json")
            .body(Body::from(delete.to_string()));
        let Ok(request) = request else { continue };
        let status = outbox_post(state, request).await.status();
        if !status.is_success() {
            tracing::warn!(live = %live_id, %status, "live announcement not removed");
        }
    }
}

async fn timeline_visual(state: &ApState, req: Request<Body>, kind: &str) -> Response<Body> {
    let (parts, _) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find_map(|p| p.strip_prefix("limit="))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(30)
        .clamp(1, 100);
    let cursor_value = query
        .split('&')
        .find_map(|p| p.strip_prefix("cursor="))
        .map(url_decode);
    let cursor = if let Some(value) = cursor_value.as_deref() {
        let Some((ms, id)) = value.split_once(':') else {
            return simple(StatusCode::BAD_REQUEST, "invalid visual cursor");
        };
        let Ok(ms) = ms.parse::<i64>() else {
            return simple(StatusCode::BAD_REQUEST, "invalid visual cursor");
        };
        Some((ms, id))
    } else {
        None
    };
    let page = match state.social.list_visual_feed(kind, limit, cursor) {
        Ok(page) => page,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let mut items: Vec<_> = timeline_values(
        state,
        page.items
            .into_iter()
            .map(|item| item.activity_json)
            .collect(),
    )
    .into_iter()
    .filter(|activity| {
        activity.get("object").is_some_and(|obj| {
            obj.get("fedi3MediaKind").and_then(|v| v.as_str()) == Some(kind)
                && !visual_story_expired(obj)
        })
    })
    .collect();
    if kind == "live" {
        // The account's own live is shown while one of its devices reports it
        // running. An announcement whose broadcaster vanished is only hidden:
        // the device that made it retracts it when it is back.
        let hosting = state.live.hosting_id().await;
        items.retain_mut(|activity| {
            let Some(live_id) = own_live_id(state, activity) else {
                return true;
            };
            let here = hosting.as_deref() == Some(live_id.as_str());
            activity["object"]["fedi3LiveHere"] = here.into();
            here || state.devices.remote_live(&live_id)
        });
    }
    axum::Json(serde_json::json!({"items": items, "next": page.next})).into_response()
}

async fn timeline_federated(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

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

async fn timeline_home(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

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

async fn timeline_unified(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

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

async fn note_replies_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let note_id = query
        .split('&')
        .find(|p| p.starts_with("note="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if note_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing note");
    }
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(20)
        .min(100);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

    let page = match state.social.list_note_replies(&note_id, limit, cursor) {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let mut items = Vec::<serde_json::Value>::new();
    let mut cache: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    let hidden = crate::moderation::Hidden::load(state);
    for it in page.items {
        if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&it.activity_json) {
            hydrate_activity(state, &mut v, &mut cache);
            if !hidden.activity(&v) {
                items.push(v);
            }
        }
    }
    axum::Json(serde_json::json!({
      "total": page.total,
      "items": items,
      "next": page.next,
    }))
    .into_response()
}

async fn search_notes(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = query
        .split('&')
        .find(|p| p.starts_with("q="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    let tag = query
        .split('&')
        .find(|p| p.starts_with("tag="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if q.trim().is_empty() && tag.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing query");
    }
    let source = query
        .split('&')
        .find(|p| p.starts_with("source="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_else(|| "all".to_string());
    let consistency = query
        .split('&')
        .find(|p| p.starts_with("consistency="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_else(|| "full".to_string());
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(30)
        .min(100);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

    let source = normalize_search_source(&source);
    let consistency = normalize_search_consistency(&consistency);
    let mut items = Vec::<serde_json::Value>::new();
    let mut cache: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    let mut total = 0u64;
    let mut next = None;
    let mut seen = std::collections::HashSet::new();

    if source != "relay" {
        let page = if tag.trim().is_empty() {
            match state.social.search_notes_by_text(&q, limit, cursor) {
                Ok(p) => p,
                Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
            }
        } else {
            match state.social.search_notes_by_tag(&tag, limit, cursor) {
                Ok(p) => p,
                Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
            }
        };
        total = total.saturating_add(page.total);
        if next.is_none() {
            next = page.next.clone();
        }
        for it in page.items {
            let Ok(note_value) = serde_json::from_slice::<serde_json::Value>(&it.object_json)
            else {
                continue;
            };
            if note_value.get("type").and_then(|t| t.as_str()) != Some("Note")
                || visual_story_expired(&note_value)
            {
                continue;
            }
            let Some(activity) = activity_from_note(&note_value) else {
                continue;
            };
            let mut hydrated = activity;
            hydrate_activity(state, &mut hydrated, &mut cache);
            set_search_source(&mut hydrated, "local");
            if let Some(note_id) = note_id_from_activity(&hydrated) {
                if seen.insert(note_id.to_string()) {
                    items.push(hydrated);
                }
            } else {
                items.push(hydrated);
            }
        }
    }

    if source != "local" {
        if consistency == "full" {
            if let Err(resp) = require_relay_search_coverage(state).await {
                return resp;
            }
        }
        if let Ok(Some(relay_page)) = relay_search_notes(state, &q, &tag, limit, cursor).await {
            total = total.saturating_add(relay_page.total);
            if next.is_none() {
                next = relay_page.next.clone();
            }
            for note_value in relay_page.items {
                if note_value.get("type").and_then(|t| t.as_str()) != Some("Note")
                    || visual_story_expired(&note_value)
                {
                    continue;
                }
                let Some(activity) = activity_from_note(&note_value) else {
                    continue;
                };
                let mut hydrated = activity;
                hydrate_activity(state, &mut hydrated, &mut cache);
                set_search_source(&mut hydrated, "relay");
                if let Some(note_id) = note_id_from_activity(&hydrated) {
                    if seen.insert(note_id.to_string()) {
                        items.push(hydrated);
                    }
                } else {
                    items.push(hydrated);
                }
            }
        }
    }

    let hidden = crate::moderation::Hidden::load(state);
    items.retain(|activity| !hidden.activity(activity));
    axum::Json(serde_json::json!({
      "total": total,
      "items": items,
      "next": next,
    }))
    .into_response()
}

async fn search_users(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = query
        .split('&')
        .find(|p| p.starts_with("q="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if q.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing query");
    }
    let source = query
        .split('&')
        .find(|p| p.starts_with("source="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_else(|| "all".to_string());
    let consistency = query
        .split('&')
        .find(|p| p.starts_with("consistency="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_else(|| "full".to_string());
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(30)
        .min(100);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

    let source = normalize_search_source(&source);
    let consistency = normalize_search_consistency(&consistency);
    let mut items = Vec::<serde_json::Value>::new();
    let mut total = 0u64;
    let mut next = None;
    let mut seen = std::collections::HashSet::new();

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
        if let Ok(Some(relay_page)) = relay_search_users(state, &q, limit, cursor).await {
            total = total.saturating_add(relay_page.total);
            if next.is_none() {
                next = relay_page.next.clone();
            }
            for mut v in relay_page.items {
                if !is_actor_value(&v) {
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

async fn profile_activities(state: &ApState, req: Request<Body>) -> Response<Body> {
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

async fn suggested_actors(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(6)
        .min(20);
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

async fn trending_hashtags(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(10)
        .min(50);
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

async fn search_hashtags(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = query
        .split('&')
        .find(|p| p.starts_with("q="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    let source = query
        .split('&')
        .find(|p| p.starts_with("source="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_else(|| "all".to_string());
    let consistency = query
        .split('&')
        .find(|p| p.starts_with("consistency="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_else(|| "full".to_string());
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(30)
        .min(100);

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

#[derive(Debug, serde::Deserialize)]
struct ChatSendReq {
    client_message_id: Option<String>,
    thread_id: Option<String>,
    recipients: Vec<String>,
    text: String,
    reply_to: Option<String>,
    title: Option<String>,
    attachments: Option<Vec<chat::ChatAttachment>>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatEditReq {
    message_id: String,
    text: String,
}

#[derive(Debug, serde::Deserialize)]
struct ChatDeleteReq {
    message_id: String,
}

#[derive(Debug, serde::Deserialize)]
struct ChatSeenReq {
    thread_id: String,
    message_id: String,
}

#[derive(Debug, serde::Deserialize)]
struct ChatStatusReq {
    message_ids: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
#[allow(dead_code)]
struct ChatTypingReq {
    thread_id: String,
}

#[derive(Debug, serde::Deserialize)]
struct PresenceReq {
    status: String,
    /// Answer only after the contacts were told: the app is about to stop the core.
    #[serde(default)]
    wait: bool,
}

#[derive(Debug, serde::Deserialize)]
struct ChatReactReq {
    message_id: String,
    reaction: String,
    remove: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatReactionsReq {
    message_ids: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatThreadCreateReq {
    title: Option<String>,
    recipients: Vec<String>,
    kind: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatThreadUpdateReq {
    thread_id: String,
    title: String,
}

#[derive(Debug, serde::Deserialize)]
struct ChatThreadMembersReq {
    thread_id: String,
    add: Option<Vec<String>>,
    remove: Option<Vec<String>>,
    roles: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatThreadDeleteReq {
    thread_id: String,
}

#[derive(Debug, serde::Deserialize)]
struct ChatThreadPinReq {
    thread_id: String,
    message_id: String,
    pinned: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatCallSignalReq {
    thread_id: String,
    call_id: String,
    action: String,
    to: Option<String>,
    data: Option<serde_json::Value>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatThreadJoinReq {
    thread_id: String,
    title: Option<String>,
}

async fn chat_bundle_get(state: &ApState, _req: Request<Body>) -> Response<Body> {
    match chat::build_chat_bundle(state) {
        Ok(bundle) => (
            StatusCode::OK,
            [("Content-Type", "application/json; charset=utf-8")],
            serde_json::to_string(&bundle).unwrap_or_else(|_| "{}".to_string()),
        )
            .into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("chat bundle error: {e}")),
    }
}

async fn identity_export_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    // A fresh profile must export a usable chat identity too: ensure_chat_keys creates
    // the Kyber768 identity (and keeps prekey generation harmless for older peers).
    if let Err(e) = chat::ensure_chat_keys(state) {
        return simple(StatusCode::BAD_GATEWAY, &format!("chat key error: {e}"));
    }
    let chat_keys = match state.social.get_chat_identity_key() {
        Ok(Some(keys)) => keys,
        Ok(None) => return simple(StatusCode::BAD_GATEWAY, "missing chat identity key"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    axum::Json(serde_json::json!({
        "public_key_pem": state.cfg.public_key_pem,
        "private_key_pem": state.private_key_pem,
        "chat_identity_public_b64": chat_keys.0,
        "chat_identity_secret_b64": chat_keys.1,
        "chat_keys_rejected": crate::account_sync::chat_keys_rejected(&state.social),
        "recovery_version": recovery_version(&state.social),
    }))
    .into_response()
}

const RECOVERY_VERSION_META: &str = "identity_recovery_version";

/// Version of the recovery key the user has seen. A package published again, for example
/// on another relay, must stay readable with the key that was saved.
fn recovery_version(db: &SocialDb) -> u64 {
    db.get_local_meta(RECOVERY_VERSION_META)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2)
}

async fn identity_recovery_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let version = match axum::body::to_bytes(body, 1024).await {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| v["version"].as_u64()),
        Err(_) => None,
    };
    let Some(version @ 2..=3) = version else {
        return simple(StatusCode::BAD_REQUEST, "invalid version");
    };
    match state
        .social
        .set_local_meta(RECOVERY_VERSION_META, &version.to_string())
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn chat_snapshot_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match chat::export_chat_snapshot(state) {
        Ok(snapshot) => axum::Json(snapshot).into_response(),
        Err(e) => simple(
            StatusCode::BAD_GATEWAY,
            &format!("chat snapshot error: {e}"),
        ),
    }
}

async fn chat_snapshot_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    // Bound memory: the body is read with an explicit cap and parsed into structs whose
    // fields are all defaulted, so missing fields are tolerated and unknown ones ignored.
    let bytes = match axum::body::to_bytes(body, chat::CHAT_SNAPSHOT_MAX_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let snapshot: chat::ChatSnapshot = match serde_json::from_slice(&bytes) {
        Ok(snapshot) => snapshot,
        Err(e) => return simple(StatusCode::BAD_REQUEST, &format!("invalid snapshot: {e}")),
    };
    match chat::import_chat_snapshot(state, &snapshot) {
        Ok(()) => simple(StatusCode::OK, "ok"),
        Err(e) => simple(
            StatusCode::BAD_GATEWAY,
            &format!("chat snapshot import failed: {e}"),
        ),
    }
}

async fn chat_inbox_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (_parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let env: chat::ChatEnvelope = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid envelope"),
    };
    let payload = match chat::decrypt_envelope(state, &env).await {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_REQUEST, &format!("decrypt failed: {e}")),
    };
    if is_blocked_actor(state, &env.sender_actor) {
        // Same answer as always: the sender must not learn about the block.
        return simple(StatusCode::OK, "ok");
    }
    if payload.op == "typing" {
        let ty = format!("typing:{}", env.sender_actor);
        let _ = state
            .ui_events
            .send(UiEvent::new("chat", Some(ty), Some(env.thread_id.clone())));
        return simple(StatusCode::OK, "ok");
    }
    if payload.op == "presence" {
        // A mailbox can deliver it long after it was true. Clocks may differ a little.
        if now_ms().saturating_sub(env.created_at_ms) > 5 * 60 * 1000 {
            return simple(StatusCode::OK, "ok");
        }
        let status = payload
            .status
            .as_deref()
            .unwrap_or("online")
            .trim()
            .to_lowercase();
        let status = if matches!(status.as_str(), "online" | "busy" | "afk" | "offline") {
            status
        } else {
            "online".to_string()
        };
        if let Err(e) =
            state
                .social
                .upsert_actor_presence(&env.sender_actor, &env.sender_device, &status)
        {
            return simple(StatusCode::BAD_GATEWAY, &format!("presence db error: {e}"));
        }
        let _ = state.ui_events.send(UiEvent::new(
            "presence",
            Some(status),
            Some(env.sender_actor.clone()),
        ));
        return simple(StatusCode::OK, "ok");
    }
    if let Err(e) = chat::store_incoming_payload(state, &env, &payload).await {
        return simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e}"));
    }

    if chat::is_ephemeral(&payload) {
        // Nothing was stored in a thread: open chats have nothing to reload.
        return simple(StatusCode::OK, "ok");
    }

    if payload.op == "message" {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("message".to_string()),
            Some(env.thread_id.clone()),
        ));
        // Storage succeeded: acknowledge it now. Receipt delivery must not
        // delay the response or depend on the sender finishing its request.
        let state = state.clone();
        let env = env.clone();
        tokio::spawn(async move {
            if let Err(e) = send_chat_receipt(&state, &env, "delivered").await {
                warn!(error=%e, "chat delivery receipt failed");
            }
        });
    } else if payload.op == "react" {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("react".to_string()),
            Some(env.thread_id.clone()),
        ));
    } else if payload.op == "call" {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("call".to_string()),
            Some(env.thread_id.clone()),
        ));
    } else if payload.op == "system" {
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("system".to_string()),
            Some(env.thread_id.clone()),
        ));
    } else if payload.op == "receipt" {
        // A receipt only changes message status. Wake the sender's open thread
        // so its ticks refresh immediately instead of waiting for a reload.
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("receipt".to_string()),
            Some(env.thread_id.clone()),
        ));
    }

    simple(StatusCode::OK, "ok")
}

async fn chat_threads_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());
    match chat::list_threads(state, limit, cursor) {
        Ok(page) => {
            let self_actor = format!(
                "{}/users/{}",
                state.cfg.public_base_url.trim_end_matches('/'),
                state.cfg.username
            );
            let mut items = Vec::new();
            for thread in page.items {
                let members = state
                    .social
                    .list_chat_members(&thread.thread_id)
                    .unwrap_or_default();
                let peers: Vec<String> = members
                    .iter()
                    .filter(|(actor, _)| actor != &self_actor)
                    .map(|(actor, _)| {
                        actor
                            .trim_end_matches('/')
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .trim_start_matches('@')
                            .to_string()
                    })
                    .filter(|v| !v.is_empty())
                    .collect();
                let peer_actors: Vec<String> = members
                    .iter()
                    .filter(|(actor, _)| actor != &self_actor)
                    .map(|(actor, _)| actor.trim_end_matches('/').to_string())
                    .filter(|v| !v.is_empty())
                    .collect();
                let mut value = serde_json::to_value(&thread).unwrap_or_default();
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("peer_usernames".to_string(), serde_json::json!(peers));
                    obj.insert("peer_actors".to_string(), serde_json::json!(peer_actors));
                }
                items.push(value);
            }
            axum::Json(serde_json::json!({
                "total": page.total,
                "items": items,
                "next": page.next,
            }))
            .into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn chat_thread_messages_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let path = parts.uri.path();
    let thread_id_raw = path.strip_prefix("/_fedi3/chat/threads/").unwrap_or("");
    let thread_id = url_decode(thread_id_raw);
    if thread_id.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());
    match chat::list_messages(state, &thread_id, limit, cursor) {
        Ok(page) => axum::Json(serde_json::json!({
            "total": page.total,
            "items": page.items,
            "next": page.next,
        }))
        .into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn chat_send_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatSendReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.client_message_id.as_ref().is_some_and(|id| {
        id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }) {
        return simple(StatusCode::BAD_REQUEST, "invalid client message id");
    }
    let has_attachments = input
        .attachments
        .as_ref()
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    if input.text.trim().is_empty() && !has_attachments {
        return simple(StatusCode::BAD_REQUEST, "empty text");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let mut members = if let Some(id) = input.thread_id.as_deref() {
        state
            .social
            .list_chat_members(id)
            .unwrap_or_default()
            .into_iter()
            .map(|(actor, _role)| actor)
            .collect::<Vec<_>>()
    } else {
        input.recipients.clone()
    };
    if members.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing recipients");
    }
    if !members.contains(&self_actor) {
        members.push(self_actor.clone());
    }
    members.sort();
    members.dedup();

    let request_id = input
        .client_message_id
        .as_ref()
        .map(|id| fedi3_protocol::receipts::sha256(format!("{self_actor}:{id}").as_bytes()));
    let (thread_id, kind) = if let Some(id) = input.thread_id.as_deref() {
        (id.to_string(), "group".to_string())
    } else if members.len() == 2 {
        (chat_dm_thread_id(&members), "dm".to_string())
    } else {
        (
            format!(
                "urn:fedi3:chat:{}",
                request_id.clone().unwrap_or_else(chat::random_id)
            ),
            "group".to_string(),
        )
    };

    if input.thread_id.is_none() {
        let _ = state
            .social
            .create_chat_thread(&thread_id, &kind, input.title.as_deref());
        for actor in &members {
            let role = if actor == &self_actor {
                "owner"
            } else {
                "member"
            };
            let _ = state.social.upsert_chat_member(&thread_id, actor, role);
        }
    }

    let message_id = format!(
        "urn:fedi3:chat:msg:{}",
        request_id.unwrap_or_else(chat::random_id)
    );
    let payload = chat::ChatPayload {
        op: "message".to_string(),
        text: Some(input.text.clone()),
        reply_to: input.reply_to.clone(),
        message_id: None,
        status: None,
        thread_id: Some(thread_id.clone()),
        attachments: input.attachments.clone(),
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };

    let msg = crate::social_db::ChatMessage {
        message_id: message_id.clone(),
        thread_id: thread_id.clone(),
        sender_actor: self_actor.clone(),
        sender_device: state
            .social
            .get_local_meta("chat_device_id")
            .unwrap_or(None)
            .unwrap_or_default(),
        created_at_ms: now_ms(),
        edited_at_ms: None,
        deleted: false,
        body_json: serde_json::to_string(&payload).unwrap_or_default(),
    };
    if let Err(error) = state.social.accept_outgoing_chat(&msg, &members) {
        warn!(%error, "chat acceptance failed");
        return simple(
            StatusCode::CONFLICT,
            "message could not be accepted; retry with the same request id",
        );
    }
    let recipients = members.iter().filter(|actor| **actor != self_actor).count();
    // Preserve immediate delivery counts for fast peers, but never wait for a
    // slow remote server beyond this local acknowledgement budget.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let sent = loop {
        let sent = state
            .social
            .list_chat_message_statuses(std::slice::from_ref(&message_id))
            .unwrap_or_default()
            .iter()
            .filter(|(_, actor, status, _)| {
                actor != &self_actor && matches!(status.as_str(), "sent" | "delivered" | "read")
            })
            .count();
        if sent >= recipients || tokio::time::Instant::now() >= deadline {
            break sent;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let queued = recipients.saturating_sub(sent);

    axum::Json(serde_json::json!({
        "ok": true,
        "accepted": true,
        "thread_id": thread_id,
        "message_id": message_id,
        "sent": sent,
        "queued": queued
    }))
    .into_response()
}

#[derive(Default)]
struct ChatDispatch {
    sent: u32,
    queued: u32,
    /// First delivery failure, surfaced to the client so the UI can explain it.
    last_error: Option<String>,
}

async fn send_chat_payload_to_members(
    state: &ApState,
    thread_id: &str,
    payload: &chat::ChatPayload,
    envelope_message_id: &str,
) -> u32 {
    let outcome =
        dispatch_chat_payload_to_members(state, thread_id, payload, envelope_message_id).await;
    outcome.sent.saturating_add(outcome.queued)
}

/// Retry queued chat payloads while the core runs, so a peer that was offline
/// still receives the message once it reconnects.
pub fn start_chat_retry_worker(
    state: ApState,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // Chat and call signaling are latency-sensitive: a queued envelope
        // must be retried within seconds while the client is visible. A
        // backgrounded client can retry less often; the queue is persistent.
        loop {
            tokio::select! {
                _ = crate::power::sleep(5, 15, 30) => {
                    if *shutdown.borrow() {
                        break;
                    }
                    retry_pending_chat(&state).await;
                }
                _ = state.social.chat_notify.notified() => {
                    if *shutdown.borrow() { break; }
                    retry_pending_chat(&state).await;
                }
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() { break; }
                }
            }
        }
    })
}

async fn retry_pending_chat(state: &ApState) {
    let now = now_ms();
    let Ok(due) = state.social.due_chat_deliveries(now, 40) else {
        return;
    };
    for row in due {
        let Ok(payload) = serde_json::from_slice::<chat::ChatPayload>(&row.payload_json) else {
            let _ = state.social.finish_chat_delivery(row.id);
            continue;
        };
        // A message that waits for the user to accept a new key is not given up on.
        let held = crate::contact_keys::is_held(&state.social, &row.actor_id);
        // Give up on envelopes older than a day: the recipient may be gone.
        if (!held && now.saturating_sub(row.created_at_ms) > 24 * 60 * 60 * 1000)
            || (payload.op == "call" && now.saturating_sub(row.created_at_ms) > 60_000)
        {
            let _ = state.social.finish_chat_delivery(row.id);
            continue;
        }
        if held {
            let _ = state
                .social
                .reschedule_chat_delivery(row.id, row.attempts, now + 60_000);
            continue;
        }
        let self_actor = canonical_actor_url(&state.cfg);
        if row.actor_id == self_actor {
            if chat::self_sync_chat_payload(state, &row.thread_id, &payload, &row.message_id).await
            {
                let _ = state.social.finish_chat_delivery(row.id);
            } else {
                let attempts = row.attempts.saturating_add(1);
                let _ = state.social.reschedule_chat_delivery(
                    row.id,
                    attempts,
                    now_ms() + retry_backoff_ms(attempts),
                );
            }
            continue;
        }
        let mut delivered = false;
        if let Ok(peers) = resolve_actor_peers(state, &row.actor_id).await {
            let peers = if peers.is_empty() {
                vec![String::new()]
            } else {
                peers
            };
            for peer_id in peers {
                let Ok(Some(bundle)) = fetch_chat_bundle(state, &peer_id, &row.actor_id).await
                else {
                    continue;
                };
                if chat::verify_bundle(state, &bundle).await.is_err() {
                    continue;
                }
                let Ok(env) = chat::encrypt_payload_for_bundle(
                    state,
                    &bundle,
                    &row.thread_id,
                    &row.message_id,
                    &payload,
                ) else {
                    continue;
                };
                match chat::send_envelope_to_peer(state, &peer_id, &row.actor_id, &env).await {
                    Ok(chat::ChatSendOutcome::Sent) => {
                        delivered = true;
                    }
                    Ok(chat::ChatSendOutcome::Queued) => {
                        delivered = true;
                    }
                    Ok(chat::ChatSendOutcome::RelayAccepted) => {
                        delivered = true;
                    }
                    Err(e) => {
                        debug!(peer=%peer_id, actor=%row.actor_id, error=%e, "chat retry failed");
                        continue;
                    }
                }
                let _ =
                    state
                        .social
                        .upsert_chat_message_status(&row.message_id, &row.actor_id, "sent");
                break;
            }
        }
        if delivered {
            let _ = state.social.finish_chat_delivery(row.id);
        } else {
            let attempts = row.attempts.saturating_add(1);
            if attempts >= 40 {
                let _ = state.social.finish_chat_delivery(row.id);
            } else {
                let delay = retry_backoff_ms(attempts);
                let _ = state
                    .social
                    .reschedule_chat_delivery(row.id, attempts, now + delay);
            }
        }
    }
}

fn retry_backoff_ms(attempts: u32) -> i64 {
    // Chat should reach a peer that just reconnected promptly, so the backoff
    // starts at five seconds and tops out at one minute instead of growing to
    // half an hour.
    let exp = 2i64.saturating_pow(attempts.min(4));
    (5_000i64 * exp).min(60 * 1000)
}

/// Remember a payload for a member we could not reach. The retry worker resolves
/// the peer, fetches its bundle and encrypts the envelope when the recipient is
/// back online, so chat messages survive an offline peer instead of being lost.
fn queue_chat_retry(
    state: &ApState,
    thread_id: &str,
    actor: &str,
    message_id: &str,
    payload: &chat::ChatPayload,
) {
    let Ok(bytes) = serde_json::to_vec(payload) else {
        return;
    };
    let _ =
        state
            .social
            .enqueue_chat_delivery(thread_id, actor, message_id, &bytes, now_ms() + 20_000);
}

async fn dispatch_chat_payload_to_members(
    state: &ApState,
    thread_id: &str,
    payload: &chat::ChatPayload,
    envelope_message_id: &str,
) -> ChatDispatch {
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let members = state
        .social
        .list_chat_members(thread_id)
        .unwrap_or_default();
    let mut outcome = ChatDispatch::default();
    // One self-sync copy per dispatched payload (never per recipient): the account's other
    // clients receive the same envelope through the relay spool.
    chat::self_sync_chat_payload(state, thread_id, payload, envelope_message_id).await;
    for (actor, _role) in members {
        // Actor URLs are stored with inconsistent trailing slashes across
        // federation paths; compare them normalized or call signals silently
        // skip their only target.
        let actor_key = actor.trim_end_matches('/');
        if actor_key == self_actor.trim_end_matches('/') {
            continue;
        }
        if payload.op == "call"
            && payload.targets.as_ref().is_some_and(|targets| {
                !targets
                    .iter()
                    .any(|target| target.trim_end_matches('/') == actor_key)
            })
        {
            continue;
        }
        let peers = match resolve_actor_peers(state, &actor).await {
            Ok(peers) => peers,
            Err(e) => {
                warn!(actor=%actor, error=%e, "chat peer resolution failed");
                outcome.last_error = Some(format!("{actor}: {e}"));
                queue_chat_retry(state, thread_id, &actor, envelope_message_id, payload);
                outcome.queued = outcome.queued.saturating_add(1);
                continue;
            }
        };
        {
            for peer_id in peers {
                let bundle = match fetch_chat_bundle(state, &peer_id, &actor).await {
                    Ok(Some(bundle)) => bundle,
                    Ok(None) => {
                        outcome.last_error =
                            Some(format!("{actor}: chat bundle missing for peer {peer_id}"));
                        queue_chat_retry(state, thread_id, &actor, envelope_message_id, payload);
                        outcome.queued = outcome.queued.saturating_add(1);
                        continue;
                    }
                    Err(e) => {
                        outcome.last_error = Some(format!("{actor}: chat bundle failed: {e}"));
                        queue_chat_retry(state, thread_id, &actor, envelope_message_id, payload);
                        outcome.queued = outcome.queued.saturating_add(1);
                        continue;
                    }
                };
                {
                    if chat::verify_bundle(state, &bundle).await.is_err() {
                        outcome.last_error =
                            Some(format!("{actor}: chat bundle signature invalid"));
                        queue_chat_retry(state, thread_id, &actor, envelope_message_id, payload);
                        outcome.queued = outcome.queued.saturating_add(1);
                        continue;
                    }
                    if let Ok(env) = chat::encrypt_payload_for_bundle(
                        state,
                        &bundle,
                        thread_id,
                        envelope_message_id,
                        payload,
                    ) {
                        match chat::send_envelope_to_peer(state, &peer_id, &actor, &env).await {
                            Ok(chat::ChatSendOutcome::Sent) => {
                                let _ = state.social.upsert_chat_message_status(
                                    envelope_message_id,
                                    &actor,
                                    "sent",
                                );
                                outcome.sent = outcome.sent.saturating_add(1);
                            }
                            Ok(chat::ChatSendOutcome::Queued) => {
                                let _ = state.social.upsert_chat_message_status(
                                    envelope_message_id,
                                    &actor,
                                    "queued",
                                );
                                outcome.queued = outcome.queued.saturating_add(1);
                            }
                            Ok(chat::ChatSendOutcome::RelayAccepted) => {
                                let _ = state.social.upsert_chat_message_status(
                                    envelope_message_id,
                                    &actor,
                                    "sent",
                                );
                                outcome.sent = outcome.sent.saturating_add(1);
                            }
                            Err(e) => {
                                warn!(peer=%peer_id, error=%e, "chat member delivery failed");
                                outcome.last_error = Some(format!("{actor}: delivery failed: {e}"));
                                queue_chat_retry(
                                    state,
                                    thread_id,
                                    &actor,
                                    envelope_message_id,
                                    payload,
                                );
                                outcome.queued = outcome.queued.saturating_add(1);
                            }
                        }
                    }
                }
            }
        }
    }
    outcome
}

async fn chat_react_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatReactReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let message_id = input.message_id.trim();
    let reaction = input.reaction.trim();
    if message_id.is_empty() || reaction.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let remove = input.remove.unwrap_or(false);
    if remove {
        let _ = state
            .social
            .remove_chat_reaction(message_id, &self_actor, reaction);
    } else {
        let _ = state
            .social
            .add_chat_reaction(message_id, &self_actor, reaction);
    }
    let Some(thread_id) = state
        .social
        .get_chat_message_thread_id(message_id)
        .unwrap_or(None)
    else {
        return simple(StatusCode::OK, "ok");
    };
    let members = state
        .social
        .list_chat_members(&thread_id)
        .unwrap_or_default();
    let member_ids = members.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    let payload = chat::ChatPayload {
        op: "react".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(message_id.to_string()),
        status: None,
        thread_id: Some(thread_id.clone()),
        attachments: None,
        action: Some(if remove {
            "remove".to_string()
        } else {
            "add".to_string()
        }),
        targets: None,
        members: None,
        title: None,
        reaction: Some(reaction.to_string()),
    };
    // One self-sync copy for the account's linked clients, before the recipient loop.
    chat::self_sync_chat_payload(state, &thread_id, &payload, &chat::random_id()).await;
    let mut sent = 0u32;
    for actor in member_ids {
        if actor == self_actor {
            continue;
        }
        if let Ok(peers) = resolve_actor_peers(state, &actor).await {
            for peer_id in peers {
                if let Ok(Some(bundle)) = fetch_chat_bundle(state, &peer_id, &actor).await {
                    if chat::verify_bundle(state, &bundle).await.is_err() {
                        continue;
                    }
                    if let Ok(env) = chat::encrypt_payload_for_bundle(
                        state,
                        &bundle,
                        &thread_id,
                        &chat::random_id(),
                        &payload,
                    ) {
                        if matches!(
                            chat::send_envelope_to_peer(state, &peer_id, &actor, &env).await,
                            Ok(_)
                        ) {
                            sent = sent.saturating_add(1);
                        }
                    }
                }
            }
        }
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("react".to_string()),
        Some(thread_id),
    ));
    axum::Json(serde_json::json!({ "ok": true, "sent": sent })).into_response()
}

async fn chat_reactions_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 128 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatReactionsReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_ids.is_empty() {
        return axum::Json(serde_json::json!({ "items": [] })).into_response();
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let rows = match state
        .social
        .list_chat_reactions(&input.message_ids, &self_actor)
    {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_GATEWAY, "list reactions failed"),
    };
    let mut map: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
    for (message_id, reaction, count, me) in rows {
        map.entry(message_id)
            .or_default()
            .push(serde_json::json!({ "reaction": reaction, "count": count, "me": me }));
    }
    let items = map
        .into_iter()
        .map(|(message_id, reactions)| serde_json::json!({ "message_id": message_id, "reactions": reactions }))
        .collect::<Vec<_>>();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

pub fn chat_dm_thread_id(members: &[String]) -> String {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    for (idx, member) in members.iter().enumerate() {
        if idx > 0 {
            hasher.update(b"|");
        }
        hasher.update(member.as_bytes());
    }
    let hash = hasher.finalize();
    let mut out = String::with_capacity(hash.len() * 2);
    for b in hash {
        out.push_str(&format!("{b:02x}"));
    }
    format!("urn:fedi3:chat:dm:{out}")
}

async fn chat_edit_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatEditReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_id.trim().is_empty() || input.text.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let meta = match state.social.get_chat_message_meta(&input.message_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let Some((sender, deleted)) = meta else {
        return simple(StatusCode::NOT_FOUND, "message not found");
    };
    if sender != self_actor {
        return simple(StatusCode::FORBIDDEN, "not owner");
    }
    if deleted {
        return simple(StatusCode::CONFLICT, "message deleted");
    }
    let payload = chat::ChatPayload {
        op: "edit".to_string(),
        text: Some(input.text.clone()),
        reply_to: None,
        message_id: Some(input.message_id.clone()),
        status: None,
        thread_id: None,
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };
    let _ = state.social.update_chat_message_edit(
        &input.message_id,
        &serde_json::to_string(&payload).unwrap_or_default(),
    );
    if let Ok(Some(thread_id)) = state.social.get_chat_message_thread_id(&input.message_id) {
        let env_id = chat::random_id();
        let _sent = send_chat_payload_to_members(state, &thread_id, &payload, &env_id).await;
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("edit".to_string()),
            Some(thread_id),
        ));
    }
    simple(StatusCode::OK, "ok")
}

async fn chat_delete_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatDeleteReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing message_id");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let meta = match state.social.get_chat_message_meta(&input.message_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let Some((sender, deleted)) = meta else {
        return simple(StatusCode::NOT_FOUND, "message not found");
    };
    if sender != self_actor {
        return simple(StatusCode::FORBIDDEN, "not owner");
    }
    if deleted {
        return simple(StatusCode::CONFLICT, "message deleted");
    }
    // Delete-for-everyone stays available after the message was read: the
    // recipients already render it, and the delete payload removes it there.
    let _ = state.social.mark_chat_message_deleted(&input.message_id);
    if let Ok(Some(thread_id)) = state.social.get_chat_message_thread_id(&input.message_id) {
        let payload = chat::ChatPayload {
            op: "delete".to_string(),
            text: None,
            reply_to: None,
            message_id: Some(input.message_id.clone()),
            status: None,
            thread_id: Some(thread_id.clone()),
            attachments: None,
            action: None,
            targets: None,
            members: None,
            title: None,
            reaction: None,
        };
        let env_id = chat::random_id();
        let _sent = send_chat_payload_to_members(state, &thread_id, &payload, &env_id).await;
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("delete".to_string()),
            Some(thread_id),
        ));
    }
    simple(StatusCode::OK, "ok")
}

async fn chat_seen_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatSeenReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() || input.message_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let members = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let payload = chat::ChatPayload {
        op: "receipt".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(input.message_id.clone()),
        status: Some("seen".to_string()),
        thread_id: Some(input.thread_id.clone()),
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };
    // Remember locally that this account has read the thread up to here, so
    // the state survives a reopen without waiting for the network.
    let _ = state
        .social
        .mark_chat_seen_through(&input.thread_id, &input.message_id, &self_actor);
    // Delivery resolves peers and bundles for every member and can take
    // seconds: the open chat must not wait for it.
    let state = state.clone();
    tokio::spawn(async move {
        let state = &state;
        // One self-sync copy for the account's linked clients, before the recipient loop.
        chat::self_sync_chat_payload(state, &input.thread_id, &payload, &input.message_id).await;
        for (actor, _role) in members {
            if actor == self_actor {
                continue;
            }
            if let Ok(peers) = resolve_actor_peers(state, &actor).await {
                for peer_id in peers {
                    if let Ok(Some(bundle)) = fetch_chat_bundle(state, &peer_id, &actor).await {
                        if chat::verify_bundle(state, &bundle).await.is_err() {
                            continue;
                        }
                        if let Ok(env) = chat::encrypt_payload_for_bundle(
                            state,
                            &bundle,
                            &input.thread_id,
                            &input.message_id,
                            &payload,
                        ) {
                            let _ =
                                chat::send_envelope_to_peer(state, &peer_id, &actor, &env).await;
                        }
                    }
                }
            }
        }
    });
    simple(StatusCode::OK, "ok")
}

async fn chat_status_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatStatusReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.message_ids.is_empty() {
        return axum::Json(serde_json::json!({"items": []})).into_response();
    }
    let statuses = match state.social.list_chat_message_statuses(&input.message_ids) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let mut items = Vec::new();
    for (message_id, actor_id, status, updated_at_ms) in statuses {
        items.push(serde_json::json!({
            "message_id": message_id,
            "actor_id": actor_id,
            "status": status,
            "updated_at_ms": updated_at_ms,
        }));
    }
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

async fn presence_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let rows = match state.social.list_actor_presence() {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let mut items = Vec::new();
    for (actor_id, status, updated_at_ms) in rows {
        items.push(serde_json::json!({
            "actor_id": actor_id,
            "status": status,
            "updated_at_ms": updated_at_ms,
        }));
    }
    axum::Json(serde_json::json!({
        "self_actor": self_actor,
        // A live or a call on another device of the account.
        "self_busy_elsewhere": !state.devices.remote().is_empty(),
        "items": items,
    }))
    .into_response()
}

/// Longest time a closing app waits for its contacts to learn it.
const PRESENCE_GOODBYE_LIMIT: Duration = Duration::from_secs(3);

async fn presence_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: PresenceReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let status = input.status.trim().to_lowercase();
    if !matches!(status.as_str(), "online" | "busy" | "afk" | "offline") {
        return simple(StatusCode::BAD_REQUEST, "invalid presence status");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    if let Err(e) = state.social.upsert_actor_presence(&self_actor, "", &status) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let st = state.clone();
    let actor = self_actor.clone();
    let status_for_broadcast = status.clone();
    let broadcast = tokio::spawn(async move {
        let _ = broadcast_presence(&st, &actor, &status_for_broadcast).await;
    });
    if input.wait {
        let _ = tokio::time::timeout(PRESENCE_GOODBYE_LIMIT, broadcast).await;
    }
    axum::Json(serde_json::json!({
        "actor_id": self_actor,
        "status": status,
    }))
    .into_response()
}

async fn broadcast_presence(state: &ApState, self_actor: &str, status: &str) -> anyhow::Result<()> {
    let threads = state.social.list_chat_threads(200, None)?;
    let mut peers: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    let mut seen_actors = std::collections::HashSet::new();
    for thread in threads.items {
        let members = state.social.list_chat_members(&thread.thread_id)?;
        for (actor, _role) in members {
            if actor == self_actor || !seen_actors.insert(actor.clone()) {
                continue;
            }
            let Ok(actor_peers) = resolve_actor_peers(state, &actor).await else {
                continue;
            };
            if actor_peers.is_empty() {
                continue;
            }
            peers.insert(actor, actor_peers);
        }
    }
    // Together, so that one unreachable contact does not delay the others.
    use futures_util::StreamExt as _;
    futures_util::stream::iter(peers.into_iter().flat_map(|(actor, actor_peers)| {
        actor_peers
            .into_iter()
            .map(move |peer_id| (actor.clone(), peer_id))
    }))
    .for_each_concurrent(8, |(actor, peer_id)| async move {
        send_presence(state, &peer_id, &actor, status).await;
    })
    .await;
    Ok(())
}

async fn send_presence(state: &ApState, peer_id: &str, actor: &str, status: &str) {
    let Ok(Some(bundle)) = fetch_chat_bundle(state, peer_id, actor).await else {
        return;
    };
    if chat::verify_bundle(state, &bundle).await.is_err() {
        return;
    }
    let message_id = chat::random_id();
    let payload = chat::ChatPayload {
        op: "presence".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(message_id.clone()),
        status: Some(status.to_string()),
        thread_id: None,
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };
    let thread_hint = format!("presence:{actor}");
    let Ok(env) =
        chat::encrypt_payload_for_bundle(state, &bundle, &thread_hint, &message_id, &payload)
    else {
        return;
    };
    let _ = chat::send_envelope_to_peer(state, peer_id, actor, &env).await;
}

async fn chat_thread_create_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadCreateReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    let recipients: Vec<String> = input
        .recipients
        .into_iter()
        .map(|a| a.trim().trim_end_matches('/').to_string())
        .filter(|a| !a.is_empty())
        .collect();
    if recipients.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing recipients");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let mut members = recipients;
    if !members.contains(&self_actor) {
        members.push(self_actor.clone());
    }
    members.sort();
    members.dedup();
    let requested_group = input
        .kind
        .as_deref()
        .map(|k| k.trim().eq_ignore_ascii_case("group"))
        .unwrap_or(false);
    let kind = if requested_group || members.len() > 2 {
        "group"
    } else {
        "dm"
    };
    let thread_id = if kind == "dm" {
        chat_dm_thread_id(&members)
    } else {
        format!("urn:fedi3:chat:{}", chat::random_id())
    };
    let title = input
        .title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    if let Err(e) = state
        .social
        .create_chat_thread(&thread_id, kind, title.as_deref())
    {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    for actor in &members {
        let role = if actor == &self_actor {
            "owner"
        } else {
            "member"
        };
        let _ = state.social.upsert_chat_member(&thread_id, actor, role);
    }
    // A group only exists locally until it is announced: without this system
    // payload the other members reject the first message as an unknown thread.
    if kind == "group" {
        let payload = chat::ChatPayload {
            op: "system".to_string(),
            text: Some("Group created".to_string()),
            reply_to: None,
            message_id: None,
            status: None,
            thread_id: Some(thread_id.clone()),
            attachments: None,
            action: Some("create_group".to_string()),
            targets: None,
            members: Some(members.clone()),
            title: title.clone(),
            reaction: None,
        };
        let env_id = chat::random_id();
        // The creator sees the same notice the members receive.
        let msg = crate::social_db::ChatMessage {
            message_id: env_id.clone(),
            thread_id: thread_id.clone(),
            sender_actor: self_actor.clone(),
            sender_device: state
                .social
                .get_local_meta("chat_device_id")
                .unwrap_or(None)
                .unwrap_or_default(),
            created_at_ms: now_ms(),
            edited_at_ms: None,
            deleted: false,
            body_json: serde_json::to_string(&payload).unwrap_or_default(),
        };
        let _ = state.social.insert_chat_message(&msg);
        let _ = state.social.touch_chat_thread(&thread_id);
        let _ = send_chat_payload_to_members(state, &thread_id, &payload, &env_id).await;
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(thread_id.clone()),
    ));
    axum::Json(serde_json::json!({
      "thread_id": thread_id,
      "kind": kind,
      "title": title,
    }))
    .into_response()
}

async fn chat_thread_members_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let thread_id = query
        .split('&')
        .find(|p| p.starts_with("thread_id="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let members = match state.social.list_chat_members(&thread_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let items = members
        .into_iter()
        .map(|(actor, role)| serde_json::json!({"actor_id": actor, "role": role}))
        .collect::<Vec<_>>();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

async fn chat_call_signal_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatCallSignalReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty()
        || input.call_id.trim().is_empty()
        || input.action.trim().is_empty()
    {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let self_actor = local_actor(state);
    let members = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    if !members
        .iter()
        .any(|(a, _)| a.trim_end_matches('/') == self_actor)
    {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    let data = serde_json::json!({
        "call_id": input.call_id,
        "action": input.action,
        "to": input.to,
        "data": input.data,
    });
    let payload = chat::ChatPayload {
        op: "call".to_string(),
        text: Some(serde_json::to_string(&data).unwrap_or_default()),
        reply_to: None,
        message_id: Some(input.call_id.clone()),
        status: None,
        thread_id: Some(input.thread_id.clone()),
        attachments: None,
        action: Some(input.action.clone()),
        targets: input.to.clone().map(|t| vec![t]),
        members: None,
        title: None,
        reaction: None,
    };
    let envelope_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
    let outcome =
        dispatch_chat_payload_to_members(state, &input.thread_id, &payload, &envelope_id).await;
    if outcome.sent == 0 && outcome.queued == 0 {
        let reason = outcome.last_error.clone().unwrap_or_default();
        let body = if reason.is_empty() {
            "call signal could not be delivered".to_string()
        } else {
            format!("call signal could not be delivered: {reason}")
        };
        return simple(StatusCode::BAD_GATEWAY, &body);
    }
    axum::Json(serde_json::json!({"ok": true, "sent": outcome.sent, "queued": outcome.queued}))
        .into_response()
}

async fn chat_call_signals_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let thread_id = chat_query_value(query, "thread_id");
    let after_ms = chat_query_value(query, "after_ms")
        .parse::<i64>()
        .unwrap_or(0);
    let limit = chat_query_value(query, "limit")
        .parse::<u32>()
        .unwrap_or(100);
    let after_id = chat_query_value(query, "after_id")
        .parse::<i64>()
        .unwrap_or(0)
        .max(0);
    if thread_id.trim().is_empty() {
        return match state.social.list_global_chat_call_signals(
            &local_actor(state),
            after_id,
            after_ms,
            limit,
        ) {
            Ok(items) => axum::Json(serde_json::json!({"items": items})).into_response(),
            Err(_) => simple(StatusCode::BAD_GATEWAY, "call signal database unavailable"),
        };
    }
    let self_actor = local_actor(state);
    let members = state
        .social
        .list_chat_members(&thread_id)
        .unwrap_or_default();
    if !members
        .iter()
        .any(|(a, _)| a.trim_end_matches('/') == self_actor)
    {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    match state.social.list_chat_call_signals_after(
        &thread_id,
        &self_actor,
        after_id,
        after_ms,
        limit,
    ) {
        Ok(rows) => {
            let items = rows
                .into_iter()
                .map(
                    |(id, from_actor, to_actor, call_id, action, data_json, created_at_ms)| {
                        let data = serde_json::from_str::<serde_json::Value>(&data_json)
                            .unwrap_or_else(|_| serde_json::json!({}));
                        serde_json::json!({
                            "id": id,
                            "from_actor": from_actor,
                            "to_actor": to_actor,
                            "call_id": call_id,
                            "action": action,
                            "data": data,
                            "created_at_ms": created_at_ms,
                        })
                    },
                )
                .collect::<Vec<_>>();
            axum::Json(serde_json::json!({"items": items})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn chat_search_all_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let q = chat_query_value(query, "q");
    let limit = chat_query_value(query, "limit")
        .parse::<u32>()
        .unwrap_or(50);
    if q.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing q");
    }
    let self_actor = local_actor(state);
    match state
        .social
        .search_all_chat_messages(&self_actor, q.trim(), limit)
    {
        Ok(items) => {
            let items = items
                .into_iter()
                .map(|(m, kind, title)| {
                    let text = serde_json::from_str::<chat::ChatPayload>(&m.body_json)
                        .ok()
                        .and_then(|p| p.text)
                        .unwrap_or_default();
                    serde_json::json!({
                        "message_id": m.message_id,
                        "thread_id": m.thread_id,
                        "thread_kind": kind,
                        "thread_title": title,
                        "sender_actor": m.sender_actor,
                        "created_at_ms": m.created_at_ms,
                        "text": text,
                    })
                })
                .collect::<Vec<_>>();
            axum::Json(serde_json::json!({"items": items})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn chat_thread_search_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let thread_id = chat_query_value(query, "thread_id");
    let q = chat_query_value(query, "q");
    let limit = chat_query_value(query, "limit")
        .parse::<u32>()
        .unwrap_or(50);
    if thread_id.trim().is_empty() || q.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id or q");
    }
    let self_actor = local_actor(state);
    let members = state
        .social
        .list_chat_members(&thread_id)
        .unwrap_or_default();
    if !members
        .iter()
        .any(|(a, _)| a.trim_end_matches('/') == self_actor)
    {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    match state
        .social
        .search_chat_messages(&thread_id, q.trim(), limit)
    {
        Ok(items) => {
            let items = items
                .into_iter()
                .map(|m| {
                    serde_json::json!({
                        "message_id": m.message_id,
                        "thread_id": m.thread_id,
                        "sender_actor": m.sender_actor,
                        "sender_device": m.sender_device,
                        "created_at_ms": m.created_at_ms,
                        "edited_at_ms": m.edited_at_ms,
                        "deleted": m.deleted,
                        "body_json": m.body_json,
                    })
                })
                .collect::<Vec<_>>();
            axum::Json(serde_json::json!({"items": items})).into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn chat_thread_pin_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let thread_id = chat_query_value(parts.uri.query().unwrap_or(""), "thread_id");
    if thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    match state.social.get_chat_pin(&thread_id) {
        Ok(Some((message_id, pinned_by, pinned_at_ms))) => {
            let preview = state
                .social
                .get_chat_message_body(&message_id)
                .ok()
                .flatten()
                .and_then(|body| {
                    serde_json::from_str::<chat::ChatPayload>(&body)
                        .ok()
                        .and_then(|p| p.text)
                })
                .unwrap_or_default();
            axum::Json(serde_json::json!({
                "pin": {
                    "message_id": message_id,
                    "pinned_by": pinned_by,
                    "pinned_at_ms": pinned_at_ms,
                    "preview": preview,
                }
            }))
            .into_response()
        }
        Ok(None) => axum::Json(serde_json::json!({"pin": null})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn chat_thread_pin_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadPinReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() || input.message_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    let self_actor = local_actor(state);
    let members = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let Some((_, role)) = members
        .iter()
        .find(|(a, _)| a.trim_end_matches('/') == self_actor)
    else {
        return simple(StatusCode::FORBIDDEN, "not a member");
    };
    if role != "owner" && role != "admin" {
        return simple(StatusCode::FORBIDDEN, "owner or admin required");
    }
    match state.social.get_chat_message_thread_id(&input.message_id) {
        Ok(Some(tid)) if tid == input.thread_id => {}
        Ok(_) => return simple(StatusCode::BAD_REQUEST, "message not in thread"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
    let pinned = input.pinned.unwrap_or(true);
    if pinned {
        if let Err(e) = state
            .social
            .set_chat_pin(&input.thread_id, &input.message_id, &self_actor)
        {
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
    } else if let Err(e) = state.social.clear_chat_pin(&input.thread_id) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let action = if pinned { "pin" } else { "unpin" };
    let _ = send_chat_pin(state, &input.thread_id, &input.message_id, action).await;
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("pin".to_string()),
        Some(input.thread_id.clone()),
    ));
    axum::Json(serde_json::json!({"ok": true, "pinned": pinned})).into_response()
}

async fn chat_thread_join_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadJoinReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let self_actor = local_actor(state);
    let thread_id = input.thread_id.trim().to_string();
    let exists = state.social.chat_thread_exists(&thread_id).unwrap_or(false);
    if exists {
        let members = state
            .social
            .list_chat_members(&thread_id)
            .unwrap_or_default();
        let mut ids = members.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
        let already = ids.iter().any(|a| a.trim_end_matches('/') == self_actor);
        if !already {
            ids.push(self_actor.clone());
            let _ = state
                .social
                .upsert_chat_member(&thread_id, &self_actor, "member");
            let _ = send_chat_system(
                state,
                &thread_id,
                &ids,
                "add_member",
                Some(vec![self_actor.clone()]),
                None,
                Some("Joined the group".to_string()),
                Some(ids.clone()),
            )
            .await;
        }
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("thread".to_string()),
            Some(thread_id.clone()),
        ));
        axum::Json(serde_json::json!({
            "ok": true,
            "thread_id": thread_id,
            "created": false,
        }))
        .into_response()
    } else {
        let title = input.title.unwrap_or_else(|| "Gruppo".to_string());
        if let Err(e) = state
            .social
            .create_chat_thread(&thread_id, "group", Some(&title))
        {
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
        let _ = state
            .social
            .upsert_chat_member(&thread_id, &self_actor, "owner");
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("thread".to_string()),
            Some(thread_id.clone()),
        ));
        axum::Json(serde_json::json!({
            "ok": true,
            "thread_id": thread_id,
            "created": true,
        }))
        .into_response()
    }
}

fn chat_query_value(query: &str, key: &str) -> String {
    query
        .split('&')
        .find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            if k == key {
                Some(url_decode(v))
            } else {
                None
            }
        })
        .unwrap_or_default()
}

pub(crate) fn local_actor(state: &ApState) -> String {
    format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    )
    .trim_end_matches('/')
    .to_string()
}

async fn send_chat_pin(state: &ApState, thread_id: &str, message_id: &str, action: &str) -> u32 {
    let members = state
        .social
        .list_chat_members(thread_id)
        .unwrap_or_default()
        .into_iter()
        .map(|(a, _)| a)
        .collect::<Vec<_>>();
    if members.is_empty() {
        return 0;
    }
    let envelope_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
    let payload = chat::ChatPayload {
        op: "pin".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(message_id.to_string()),
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: Some(action.to_string()),
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };
    send_chat_payload_to_members(state, thread_id, &payload, &envelope_id).await
}

async fn chat_thread_update_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadUpdateReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() || input.title.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }

    let _ = state
        .social
        .update_chat_thread_title(&input.thread_id, Some(input.title.trim()));
    let members = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let member_ids = members.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    let text = format!("Renamed: {}", input.title.trim());
    let _ = send_chat_system(
        state,
        &input.thread_id,
        &member_ids,
        "rename",
        None,
        Some(input.title.trim().to_string()),
        Some(text),
        None,
    )
    .await;
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(input.thread_id.clone()),
    ));
    simple(StatusCode::OK, "ok")
}

async fn chat_thread_delete_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadDeleteReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let role = match state
        .social
        .get_chat_member_role(&input.thread_id, &self_actor)
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    if role.is_none() {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    let kind = match state.social.get_chat_thread_kind(&input.thread_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    // A group member who is not the owner cannot delete the thread for everyone;
    // deleting it from their chat list means leaving the group.
    if kind.as_deref() == Some("group") && role.as_deref() != Some("owner") {
        return leave_chat_thread_impl(state, &input.thread_id).await;
    }
    let payload = chat::ChatPayload {
        op: "system".to_string(),
        text: Some("Thread deleted".to_string()),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(input.thread_id.clone()),
        attachments: None,
        action: Some("delete_thread".to_string()),
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };
    let env_id = chat::random_id();
    let _sent = send_chat_payload_to_members(state, &input.thread_id, &payload, &env_id).await;
    if let Err(e) = state.social.delete_chat_thread(&input.thread_id) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(input.thread_id.clone()),
    ));
    simple(StatusCode::OK, "ok")
}

async fn chat_thread_leave_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadDeleteReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let role = match state
        .social
        .get_chat_member_role(&input.thread_id, &self_actor)
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    if role.is_none() {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    leave_chat_thread_impl(state, &input.thread_id).await
}

/// Remove the local user from a thread and notify the other members. For a
/// direct chat the peer receives a `delete_thread` signal; for a group the
/// remaining members receive `leave` and promote a new owner when needed.
async fn leave_chat_thread_impl(state: &ApState, thread_id: &str) -> Response<Body> {
    let kind = match state.social.get_chat_thread_kind(thread_id) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let is_group = kind.as_deref() == Some("group");
    let payload = chat::ChatPayload {
        op: "system".to_string(),
        text: Some(if is_group {
            "Left the group".to_string()
        } else {
            "Chat deleted".to_string()
        }),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: Some(if is_group {
            "leave".to_string()
        } else {
            "delete_thread".to_string()
        }),
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };
    let env_id = chat::random_id();
    let _sent = send_chat_payload_to_members(state, thread_id, &payload, &env_id).await;
    if let Err(e) = state.social.delete_chat_thread(thread_id) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some("thread".to_string()),
        Some(thread_id.to_string()),
    ));
    simple(StatusCode::OK, "ok")
}

async fn chat_thread_members_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ChatThreadMembersReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }

    let add = input.add.unwrap_or_default();
    let remove = input.remove.unwrap_or_default();
    let current = state
        .social
        .list_chat_members(&input.thread_id)
        .unwrap_or_default();
    let mut current_ids = current.into_iter().map(|(a, _)| a).collect::<Vec<_>>();
    current_ids.sort();
    current_ids.dedup();

    let mut new_members = current_ids.clone();
    for a in &add {
        if !new_members.contains(a) {
            new_members.push(a.clone());
        }
    }
    new_members.retain(|m| !remove.contains(m));

    let _ = state
        .social
        .set_chat_members(&input.thread_id, &new_members);

    let mut notify_targets = current_ids.clone();
    for a in &remove {
        if !notify_targets.contains(a) {
            notify_targets.push(a.clone());
        }
    }
    // A newly added member may not know the thread yet: the system message is
    // what creates it on their side, so it has to reach them too.
    for a in &add {
        if !notify_targets.contains(a) {
            notify_targets.push(a.clone());
        }
    }
    let thread_title = state
        .social
        .get_chat_thread_title(&input.thread_id)
        .ok()
        .flatten();
    let text = if !add.is_empty() {
        format!("Added: {}", add.join(", "))
    } else if !remove.is_empty() {
        format!("Removed: {}", remove.join(", "))
    } else {
        "Group updated".to_string()
    };
    let _ = send_chat_system(
        state,
        &input.thread_id,
        &notify_targets,
        if !add.is_empty() {
            "add_member"
        } else {
            "remove_member"
        },
        Some(if !add.is_empty() { add } else { remove }),
        thread_title,
        Some(text),
        Some(new_members),
    )
    .await;
    if let Some(roles) = input.roles {
        for (actor, role) in roles {
            let actor = actor.trim().trim_end_matches('/');
            let role = role.trim();
            if actor.is_empty() || role.is_empty() {
                continue;
            }
            let _ = state
                .social
                .upsert_chat_member(&input.thread_id, actor, role);
        }
    }
    simple(StatusCode::OK, "ok")
}

pub(crate) async fn send_chat_receipt(
    state: &ApState,
    env: &chat::ChatEnvelope,
    status: &str,
) -> anyhow::Result<()> {
    let payload = chat::ChatPayload {
        op: "receipt".to_string(),
        text: None,
        reply_to: None,
        message_id: Some(env.message_id.clone()),
        status: Some(status.to_string()),
        thread_id: Some(env.thread_id.clone()),
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
    };
    // Receipts are locally originated payloads: sync them so every linked client sees
    // the same message status. This stays best-effort and never fails the receipt itself.
    chat::self_sync_chat_payload(state, &env.thread_id, &payload, &env.message_id).await;
    let peer_id = env.sender_peer_id.trim();
    if peer_id.is_empty() {
        return Ok(());
    }
    let Some(bundle) = fetch_chat_bundle(state, peer_id, &env.sender_actor).await? else {
        return Ok(());
    };
    if chat::verify_bundle(state, &bundle).await.is_err() {
        return Ok(());
    }
    let receipt_env = chat::encrypt_payload_for_bundle(
        state,
        &bundle,
        &env.thread_id,
        &env.message_id,
        &payload,
    )?;
    chat::send_envelope_to_peer(state, peer_id, &env.sender_actor, &receipt_env)
        .await
        .map(|_| ())?;
    Ok(())
}

async fn send_chat_system(
    state: &ApState,
    thread_id: &str,
    members: &[String],
    action: &str,
    targets: Option<Vec<String>>,
    title: Option<String>,
    text: Option<String>,
    members_full: Option<Vec<String>>,
) -> anyhow::Result<u32> {
    if members.is_empty() {
        return Ok(0);
    }
    let self_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let mut all_members = members.to_vec();
    if !all_members.contains(&self_actor) {
        all_members.push(self_actor.clone());
    }
    let message_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
    let payload = chat::ChatPayload {
        op: "system".to_string(),
        text,
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: Some(action.to_string()),
        targets,
        members: members_full,
        title,
        reaction: None,
    };
    let msg = crate::social_db::ChatMessage {
        message_id: message_id.clone(),
        thread_id: thread_id.to_string(),
        sender_actor: self_actor.clone(),
        sender_device: state
            .social
            .get_local_meta("chat_device_id")
            .unwrap_or(None)
            .unwrap_or_default(),
        created_at_ms: now_ms(),
        edited_at_ms: None,
        deleted: false,
        body_json: serde_json::to_string(&payload).unwrap_or_default(),
    };
    let _ = state.social.insert_chat_message(&msg);
    let _ = state.social.touch_chat_thread(thread_id);

    // One self-sync copy for the account's linked clients, before the recipient loop.
    chat::self_sync_chat_payload(state, thread_id, &payload, &message_id).await;

    let mut sent = 0u32;
    for actor in all_members {
        if actor == self_actor {
            continue;
        }
        if let Ok(peers) = resolve_actor_peers(state, &actor).await {
            for peer_id in peers {
                if let Ok(Some(bundle)) = fetch_chat_bundle(state, &peer_id, &actor).await {
                    if chat::verify_bundle(state, &bundle).await.is_err() {
                        continue;
                    }
                    if let Ok(env) = chat::encrypt_payload_for_bundle(
                        state,
                        &bundle,
                        thread_id,
                        &message_id,
                        &payload,
                    ) {
                        match chat::send_envelope_to_peer(state, &peer_id, &actor, &env).await {
                            Ok(chat::ChatSendOutcome::Sent) => {
                                let _ = state.social.upsert_chat_message_status(
                                    &message_id,
                                    &actor,
                                    "sent",
                                );
                                sent = sent.saturating_add(1);
                            }
                            Ok(chat::ChatSendOutcome::RelayAccepted) => {
                                let _ = state.social.upsert_chat_message_status(
                                    &message_id,
                                    &actor,
                                    "sent",
                                );
                                sent = sent.saturating_add(1);
                            }
                            Ok(chat::ChatSendOutcome::Queued) => {
                                let _ = state.social.upsert_chat_message_status(
                                    &message_id,
                                    &actor,
                                    "queued",
                                );
                                sent = sent.saturating_add(1);
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
        }
    }
    Ok(sent)
}

async fn fetch_chat_bundle(
    state: &ApState,
    peer_id: &str,
    actor_url: &str,
) -> anyhow::Result<Option<chat::ChatBundle>> {
    // Discovery already fetched an origin-bound actor document. Its signed
    // bundle avoids another P2P timeout before every message and call signal.
    if let Ok(doc) = fetch_chat_actor(state, actor_url).await {
        if let Some(bundle) = doc
            .get("fedi3ChatBundle")
            .or_else(|| doc.get("endpoints").and_then(|e| e.get("fedi3ChatBundle")))
            .and_then(|v| serde_json::from_value::<chat::ChatBundle>(v.clone()).ok())
            .filter(|bundle| bundle.peer_id == peer_id && bundle.actor == actor_url)
        {
            return Ok(Some(bundle));
        }
    }
    let req = RelayHttpRequest {
        id: format!("chat-bundle-{}", chat::random_id()),
        method: "GET".to_string(),
        path: "/_fedi3/chat/bundle".to_string(),
        query: "".to_string(),
        headers: vec![("accept".to_string(), "application/json".to_string())],
        body_b64: "".to_string(),
    };
    let resp = state.delivery.p2p_request(peer_id, req).await.ok();
    if let Some(resp) = resp {
        if (200..300).contains(&resp.status) {
            let body = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
            if let Ok(bundle) = serde_json::from_slice::<chat::ChatBundle>(&body) {
                if bundle.peer_id == peer_id && bundle.actor == actor_url {
                    return Ok(Some(bundle));
                }
            }
        }
    }
    // HTTP fallback: the actor document carries the public chat bundle, so a
    // peer whose P2P circuit is temporarily unavailable can still be reached
    // through the relay.
    // The intended actor is already known. Requiring a DHT lookup here makes
    // the fallback fail precisely when discovery is unavailable.
    let doc = fetch_chat_actor(state, actor_url).await?;
    Ok(doc
        .get("fedi3ChatBundle")
        .or_else(|| doc.get("endpoints").and_then(|e| e.get("fedi3ChatBundle")))
        .and_then(|v| serde_json::from_value::<chat::ChatBundle>(v.clone()).ok())
        .filter(|bundle| bundle.peer_id == peer_id && bundle.actor == actor_url))
}

async fn fetch_chat_actor(state: &ApState, actor_url: &str) -> anyhow::Result<Value> {
    fetch_chat_actor_with(state, actor_url, false).await
}

async fn fetch_chat_actor_with(
    state: &ApState,
    actor_url: &str,
    force_refresh: bool,
) -> anyhow::Result<Value> {
    // Remember the actor-to-peer binding obtained from the actor's HTTP origin.
    // PEX alone never grants authority to claim somebody else's actor URL.
    let cached = state
        .social
        .cached_chat_actor(actor_url)
        .ok()
        .flatten()
        .and_then(|(bytes, fetched)| {
            serde_json::from_slice::<Value>(&bytes)
                .ok()
                .map(|doc| (doc, fetched))
        })
        .filter(|(doc, _)| doc.get("id").and_then(Value::as_str) == Some(actor_url));
    if !force_refresh {
        if let Some((doc, fetched)) = &cached {
            if now_ms() - fetched < 3600 * 1000 {
                return Ok(doc.clone());
            }
        }
    }
    crate::net_policy::check_url_allowed(actor_url).await?;
    let response = state
        .http
        .get(actor_url)
        .timeout(Duration::from_secs(10))
        .header("Accept", "application/activity+json")
        .send()
        .await;
    let resp = match response {
        Ok(resp) if resp.status().is_success() => resp,
        // A known peer can still be reached while its HTTP relay is down.
        Ok(resp) if resp.status().is_server_error() => {
            if let Some((doc, _)) = cached {
                return Ok(doc);
            }
            resp.error_for_status()?
        }
        // 4xx is a real answer from the origin, not an outage: do not mask it
        // with a cached document, which could belong to a deleted/moved actor.
        Ok(resp) => resp.error_for_status()?,
        Err(error) => {
            if let Some((doc, _)) = cached {
                return Ok(doc);
            }
            return Err(error.into());
        }
    };
    crate::net_policy::check_url_allowed(resp.url().as_str()).await?;
    let bytes =
        crate::net_policy::read_capped(resp, crate::net_policy::MAX_ACTOR_DOC_BYTES).await?;
    let doc: Value = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(
        doc.get("id").and_then(Value::as_str) == Some(actor_url),
        "chat actor identity mismatch"
    );
    let _ = state.social.cache_chat_actor(actor_url, &bytes);
    Ok(doc)
}

/// Peer id advertised by an actor document, either at the top level/endpoints
/// or inside the chat bundle (relay deployments may only publish the bundle).
fn chat_peer_id_from(actor_json: &Value) -> Option<&str> {
    let endpoints = actor_json.get("endpoints");
    actor_json
        .get("fedi3PeerId")
        .or_else(|| endpoints.and_then(|e| e.get("fedi3PeerId")))
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .or_else(|| {
            actor_json
                .get("fedi3ChatBundle")
                .or_else(|| endpoints.and_then(|e| e.get("fedi3ChatBundle")))
                .and_then(|b| b.get("peer_id"))
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
        })
}

async fn resolve_actor_peers(state: &ApState, actor_id: &str) -> anyhow::Result<Vec<String>> {
    let mut actor_json = fetch_chat_actor(state, actor_id).await?;
    // A cached document may predate the peer advertising its chat bundle (for
    // example right after P2P is enabled); refetch once when it yields no peer.
    if chat_peer_id_from(&actor_json).is_none() {
        actor_json = fetch_chat_actor_with(state, actor_id, true).await?;
    }
    let endpoints = actor_json.get("endpoints");
    let peer_id = chat_peer_id_from(&actor_json);
    let mut out = Vec::new();
    if let Some(peer_id) = peer_id {
        if peer_id.parse::<libp2p::PeerId>().is_ok() {
            // Actor documents advertise usable circuit addresses even when the
            // DHT is empty. Register them before any request or bundle fetch.
            let addrs = endpoints
                .and_then(|e| e.get("fedi3PeerAddrs"))
                .or_else(|| actor_json.get("fedi3PeerAddrs"))
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            // Address hints are best-effort: a peer without a live P2P runtime
            // can still be reached through the relay HTTP path.
            if let Err(e) = state.delivery.p2p_add_peer_addrs(peer_id, addrs).await {
                tracing::debug!(peer=%peer_id, "p2p add_peer_addrs failed: {e}");
            }
            out.push(peer_id.to_string());
        }
    }
    let did = actor_json
        .get("alsoKnownAs")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .find(|s| s.starts_with("did:fedi3:"))
        });
    if let Some(did) = did {
        if let Ok(Ok(Some(rec))) = tokio::time::timeout(
            Duration::from_millis(300),
            state.delivery.p2p_resolve_did(did),
        )
        .await
        {
            if rec.did == did && rec.actor == actor_id {
                for p in rec.peers {
                    if p.peer_id.parse::<libp2p::PeerId>().is_err() {
                        continue;
                    }
                    state
                        .delivery
                        .p2p_add_peer_addrs(&p.peer_id, p.addrs)
                        .await?;
                    if !out.contains(&p.peer_id) {
                        out.push(p.peer_id);
                    }
                }
            }
        }
    }
    Ok(out)
}

async fn social_unfollow(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let bytes = match axum::body::to_bytes(body, 32 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let follow: P2pFollowReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };

    let target_actor = if let Some(peer_id) = follow
        .peer_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match state.delivery.p2p_resolve_peer(peer_id).await {
            Ok(Some(rec)) => rec.actor,
            Ok(None) => return simple(StatusCode::NOT_FOUND, "peer not found"),
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("resolve failed: {e}")),
        }
    } else if let Some(actor) = follow
        .actor
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        actor.to_string()
    } else {
        return simple(StatusCode::BAD_REQUEST, "missing peer_id or actor");
    };
    let target_actor = target_actor.trim_end_matches('/').to_string();

    let base = state.cfg.public_base_url.trim_end_matches('/');
    let me = canonical_actor_url(&state.cfg);
    let undo_id = state.social.new_activity_id(&me);
    let activity = serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": undo_id,
      "type": "Undo",
      "actor": me,
      "object": {
        "type": "Follow",
        "actor": format!("{base}/users/{}", state.cfg.username),
        "object": &target_actor,
      },
      "to": [&target_actor],
    });

    let bytes = match serde_json::to_vec(&activity) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "encode failed"),
    };
    let act_id = activity.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if !act_id.is_empty() {
        let _ = state.social.store_outbox(act_id, bytes.clone());
    }

    let _ = state.social.remove_following(&target_actor);
    match state
        .queue
        .enqueue_activity(bytes, vec![target_actor.clone()])
        .await
    {
        Ok(pending) => {
            axum::Json(serde_json::json!({"ok": true, "pending": pending, "target": target_actor}))
                .into_response()
        }
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("enqueue failed: {e}")),
    }
}

async fn social_follow_status_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let actor = query
        .split('&')
        .find(|p| p.starts_with("actor="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default()
        .trim()
        .to_string();
    if actor.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing actor");
    }
    let actor = actor.trim_end_matches('/');

    let status = match state.social.get_following_status(actor) {
        Ok(Some(FollowingStatus::Pending)) => "pending",
        Ok(Some(FollowingStatus::Accepted)) => "accepted",
        _ => "none",
    };
    (
        StatusCode::OK,
        [("Content-Type", "application/json; charset=utf-8")],
        serde_json::json!({ "status": status }).to_string(),
    )
        .into_response()
}

/// Push the user's blocklist to the relay so moderation is enforced before the core.
/// Best-effort: a relay outage must never block local blocking.
pub async fn sync_blocks_to_relay(state: &ApState) {
    let (Some(base), Some(token)) = (
        state.cfg.relay_base_url.as_deref(),
        state.cfg.relay_token.as_deref(),
    ) else {
        return;
    };
    let mut blocked_actors = state
        .social
        .list_blocked_actors(1000, 0)
        .unwrap_or_default();
    for a in &state.cfg.blocked_actors {
        let a = a.trim();
        if !a.is_empty() && !blocked_actors.iter().any(|x| x == a) {
            blocked_actors.push(a.to_string());
        }
    }
    let mut blocked_domains = state.cfg.blocked_domains.clone();
    blocked_domains.extend(state.social.list_blocked_domains().unwrap_or_default());
    let body = serde_json::json!({
        "blocked_actors": blocked_actors,
        "blocked_domains": blocked_domains,
    });
    let url = format!(
        "{}/_fedi3/relay/user_blocks/{}",
        base.trim_end_matches('/'),
        state.cfg.username
    );
    let _ = state
        .http
        .put(url)
        .header("X-Fedi3-Relay-Token", token)
        .json(&body)
        .send()
        .await;
}

/// Canonical actor URL: the identity anchor when configured, otherwise the relay base.
pub fn canonical_actor_url(cfg: &ApConfig) -> String {
    match cfg
        .anchor_actor_url
        .as_deref()
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())
    {
        Some(anchor) => format!("{anchor}/users/{}", cfg.username),
        None => format!(
            "{}/users/{}",
            cfg.public_base_url.trim_end_matches('/'),
            cfg.username
        ),
    }
}

fn webfinger(cfg: &ApConfig, req: Request<Body>) -> Response<Body> {
    let resource = req
        .uri()
        .query()
        .and_then(|q| q.split('&').find(|p| p.starts_with("resource=")))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();

    let actor_url = canonical_actor_url(cfg);
    let canonical_domain = cfg
        .anchor_actor_url
        .as_deref()
        .and_then(|u| u.parse::<http::Uri>().ok())
        .and_then(|u| u.host().map(|h| h.to_string()))
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| cfg.domain.clone());
    let expected_acct = format!("acct:{}@{}", cfg.username, canonical_domain);

    if resource.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing resource");
    }

    // Respond only for our local user; tolerate `acct:` with different domain in dev,
    // but always require matching username.
    let mut ok = false;
    if resource == expected_acct {
        ok = true;
    } else if resource == actor_url {
        ok = true;
    } else if let Some(rest) = resource.strip_prefix("acct:") {
        if let Some((user, _domain)) = rest.split_once('@') {
            ok = user == cfg.username;
        }
    }
    if !ok {
        return simple(StatusCode::NOT_FOUND, "not found");
    }

    let body = Webfinger {
        subject: expected_acct,
        links: vec![
            WebfingerLink {
                rel: "self".to_string(),
                ty: "application/activity+json".to_string(),
                href: actor_url,
            },
            WebfingerLink {
                rel: "http://webfinger.net/rel/profile-page".to_string(),
                ty: "text/html".to_string(),
                href: format!(
                    "{}/users/{}",
                    cfg.public_base_url.trim_end_matches('/'),
                    cfg.username
                ),
            },
        ],
    };

    jrd(StatusCode::OK, &body)
}

/// Public anchor documents: the static actor + WebFinger pair a user can host on a cheap
/// static domain so that the identity does not belong to the relay operator.
pub fn anchor_documents(cfg: &ApConfig) -> (Value, Value) {
    let actor = serde_json::to_value(build_local_actor(cfg)).unwrap_or(Value::Null);
    let actor_url = canonical_actor_url(cfg);
    let domain = actor_url
        .parse::<http::Uri>()
        .ok()
        .and_then(|u| u.host().map(|h| h.to_string()))
        .unwrap_or_else(|| cfg.domain.clone());
    let webfinger = serde_json::json!({
        "subject": format!("acct:{}@{}", cfg.username, domain),
        "links": [{
            "rel": "self",
            "type": "application/activity+json",
            "href": actor_url
        }]
    });
    (actor, webfinger)
}

fn anchor_get(state: &ApState) -> Response<Body> {
    let (actor, webfinger) = anchor_documents(&state.cfg);
    let body = serde_json::json!({"actor": actor, "webfinger": webfinger});
    (
        StatusCode::OK,
        [("Content-Type", "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

#[derive(serde::Deserialize)]
struct SpoolEnvelope {
    method: String,
    path: String,
    #[serde(default)]
    query: String,
    headers: Vec<(String, String)>,
    body_b64: String,
    key_b64: String,
    nonce_b64: String,
    #[serde(default)]
    spooled_at_ms: Option<i64>,
}

async fn spool_envelope_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    spool_envelope_at_depth(state, req, 0).await
}

fn spool_envelope_at_depth<'a>(
    state: &'a ApState,
    req: Request<Body>,
    depth: u8,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Response<Body>> + Send + 'a>> {
    Box::pin(async move {
        if depth >= 4 {
            return simple(StatusCode::BAD_REQUEST, "spool envelope nesting limit");
        }
        let (_parts, body) = req.into_parts();
        let bytes = match axum::body::to_bytes(body, 4 * 1024 * 1024).await {
            Ok(b) => b,
            Err(_) => return simple(StatusCode::PAYLOAD_TOO_LARGE, "envelope too large"),
        };
        let env: SpoolEnvelope = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => return simple(StatusCode::BAD_REQUEST, &format!("bad envelope: {e}")),
        };
        let key = B64.decode(env.key_b64.as_bytes()).unwrap_or_default();
        let nonce = B64.decode(env.nonce_b64.as_bytes()).unwrap_or_default();
        let ciphertext = B64.decode(env.body_b64.as_bytes()).unwrap_or_default();
        let _private_key = match fedi3_protocol::crypto::rsa_private_key(&state.private_key_pem) {
            Ok(k) => k,
            Err(e) => {
                return simple(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("private key: {e}"),
                )
            }
        };
        let aes_key = match fedi3_protocol::crypto::rsa_oaep_decrypt(&state.private_key_pem, &key) {
            Ok(k) => k,
            Err(e) => {
                // Preserve a failed delivery; an unreadable envelope is never an acknowledgment.
                warn!("spool envelope key decrypt failed: {e}");
                return simple(StatusCode::UNPROCESSABLE_ENTITY, "undecryptable");
            }
        };
        let cipher = match Aes256Gcm::new_from_slice(&aes_key) {
            Ok(c) => c,
            Err(_) => return simple(StatusCode::INTERNAL_SERVER_ERROR, "bad AES key length"),
        };
        if nonce.len() != 12 {
            return simple(StatusCode::BAD_REQUEST, "bad nonce length");
        }
        let plaintext = match aes_gcm::aead::Aead::decrypt(
            &cipher,
            Nonce::from_slice(&nonce),
            ciphertext.as_ref(),
        ) {
            Ok(p) => p,
            Err(e) => {
                warn!("spool envelope AES decrypt failed: {e}");
                return simple(StatusCode::UNPROCESSABLE_ENTITY, "undecryptable");
            }
        };

        let method = match env.method.parse::<Method>() {
            Ok(Method::POST) => Method::POST,
            _ => return simple(StatusCode::BAD_REQUEST, "invalid spool method"),
        };
        // Dispatch to the original public inbox only. No internal authorization is granted.
        let destination = env.path.as_str();
        if destination != "/inbox"
            && destination != format!("/users/{}/inbox", state.cfg.username)
            && destination != "/_fedi3/chat/inbox"
            && destination != "/_fedi3/spool/envelope"
        {
            return simple(StatusCode::FORBIDDEN, "unsupported spool destination");
        }
        let uri = if env.query.is_empty() {
            env.path.clone()
        } else {
            format!("{}?{}", env.path, env.query)
        };
        let mut builder = Request::builder().method(method).uri(uri);
        for (k, v) in &env.headers {
            if k.eq_ignore_ascii_case(SPOOL_SKEW_HEADER) {
                continue;
            }
            if let (Ok(name), Ok(value)) = (
                http::header::HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(v),
            ) {
                builder = builder.header(name, value);
            }
        }
        let age_secs = env
            .spooled_at_ms
            .map(|ts| (now_ms() - ts).max(0) as u64 / 1000)
            .unwrap_or(0)
            .min(MAX_SPOOL_SKEW_SECS);
        builder = builder.header(SPOOL_SKEW_HEADER, age_secs.to_string());
        let request = match builder.body(Body::from(plaintext)) {
            Ok(r) => r,
            Err(e) => {
                return simple(
                    StatusCode::BAD_REQUEST,
                    &format!("bad envelope request: {e}"),
                )
            }
        };
        match destination {
            "/_fedi3/chat/inbox" => chat_inbox_post(state, request).await,
            "/_fedi3/spool/envelope" => spool_envelope_at_depth(state, request, depth + 1).await,
            _ => inbox(state, request).await,
        }
    })
}

fn build_local_actor(cfg: &ApConfig) -> Actor {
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

async fn actor_get(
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

fn ms_to_rfc3339(ms: i64) -> Option<String> {
    let secs = ms.checked_div(1000)?;
    let nanos = (ms.rem_euclid(1000) * 1_000_000) as u32;
    let dt = time::OffsetDateTime::from_unix_timestamp(secs).ok()?
        + time::Duration::nanoseconds(nanos as i64);
    dt.format(&time::format_description::well_known::Rfc3339)
        .ok()
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct OrderedCollection {
    #[serde(rename = "@context")]
    context: String,
    id: String,
    #[serde(rename = "type")]
    ty: String,
    totalItems: u64,
    first: String,
}

#[derive(Serialize)]
#[allow(non_snake_case)]
struct OrderedCollectionPage<T> {
    #[serde(rename = "@context")]
    context: String,
    id: String,
    #[serde(rename = "type")]
    ty: String,
    partOf: String,
    orderedItems: Vec<T>,
    next: Option<String>,
}

async fn followers_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    collection_get_string(state, req, accept, "followers").await
}

async fn following_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    collection_get_string(state, req, accept, "following").await
}

async fn collection_get_string(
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

async fn empty_collection_get(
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

fn normalize_activity_actor(activity: &mut serde_json::Value, actor: &str) {
    if activity.get("actor").and_then(|v| v.as_str()) != Some(actor) {
        activity["actor"] = serde_json::Value::String(actor.to_string());
    }
    if let Some(obj) = activity.get_mut("object") {
        if obj.is_object() {
            obj["attributedTo"] = serde_json::Value::String(actor.to_string());
        }
    }
}

async fn outbox_get(
    state: &ApState,
    req: Request<Body>,
    accept: Option<ActivityAccept>,
) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = verify_signature_if_present(state, &parts).await {
        return resp;
    }
    // H-39: a signed requester that is a follower may see followers-only items.
    let requester = signature_requester_actor(&parts.headers);
    let requester_is_follower = requester
        .as_deref()
        .map(|actor| state.social.is_follower(actor).unwrap_or(false))
        .unwrap_or(false);
    let req = Request::from_parts(parts, body);
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let col = format!("{base}/users/{}/outbox", state.cfg.username);
    let query = req.uri().query().unwrap_or("");
    let is_page = query.contains("page=");
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| v.to_string());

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
        context: "https://www.w3.org/ns/activitystreams".to_string(),
        id,
        ty: "OrderedCollectionPage".to_string(),
        partOf: col,
        orderedItems: items,
        next,
    };
    json_activity(StatusCode::OK, accept, &body)
}

async fn outbox_post(state: &ApState, req: Request<Body>) -> Response<Body> {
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

    let mut activity: serde_json::Value = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };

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

    let activity_to = activity.get("to").cloned();
    let activity_cc = activity.get("cc").cloned();

    let activity_type = activity.get("type").and_then(|v| v.as_str()).unwrap_or("");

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
        // Preserve fields omitted by a partial Update (published, attachments,
        // tags, ...) so an edit does not erase the post metadata or its media.
        if let Ok(Some(existing)) = state.social.get_object_json(&obj_id) {
            if let Ok(existing_v) = serde_json::from_slice::<serde_json::Value>(&existing) {
                if let Some(existing_map) = existing_v.as_object() {
                    if existing_map.contains_key("fedi3MediaKind") {
                        obj_map.remove("expiresAt");
                        obj_map.remove("published");
                    }
                    for (k, v) in existing_map {
                        if k == "id" || k == "type" || k == "content" || k == "updated" {
                            continue;
                        }
                        obj_map.entry(k.clone()).or_insert_with(|| v.clone());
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

    // Queue reliable delivery with retry and backoff.
    let mut recipients = extract_recipients(&activity);
    if recipients.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing recipients (to/cc)");
    }
    recipients.retain(|r| !is_blocked_actor(state, r));
    recipients.sort();
    recipients.dedup();

    let mut pending = 0u64;
    let has_followers = recipients.iter().any(|r| r == &local_followers);
    if has_followers {
        recipients.retain(|r| r != &local_followers);
        let base_recipients = recipients.clone();

        let mut cursor: Option<String> = None;
        let mut delivered_batches = 0u64;
        loop {
            let page = match state.social.list_followers(1000, cursor) {
                Ok(p) => p,
                Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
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
                        .enqueue_activity(activity_bytes.clone(), batch)
                        .await
                    {
                        Ok(v) => v,
                        Err(e) => {
                            return simple(StatusCode::BAD_GATEWAY, &format!("enqueue failed: {e}"))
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
                    .enqueue_activity(activity_bytes.clone(), base_recipients)
                    .await
                {
                    Ok(v) => v,
                    Err(e) => {
                        return simple(StatusCode::BAD_GATEWAY, &format!("enqueue failed: {e}"))
                    }
                },
            );
        }
    } else {
        if !recipients.is_empty() {
            pending = match state
                .queue
                .enqueue_activity(activity_bytes, recipients)
                .await
            {
                Ok(v) => v,
                Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("enqueue failed: {e}")),
            };
        }
    }

    // Global timeline gossip (best-effort): publish only Public activities.
    if is_public_activity(&activity) {
        let _ = state
            .delivery
            .publish_gossip(
                "/fedi3/global/1",
                serde_json::to_vec(&activity).unwrap_or_default(),
            )
            .await;
    }

    // Mastodon commonly returns 202 while processing an outbox activity.
    let _ = parts;
    simple(
        StatusCode::ACCEPTED,
        &format!("accepted (pending={pending})"),
    )
}

fn activity_has_recipient(activity: &serde_json::Value, target: &str) -> bool {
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

async fn ui_stream_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let filter_kind = parts
        .uri
        .query()
        .unwrap_or("")
        .split('&')
        .find(|p| p.starts_with("kind="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();

    let rx = state.ui_events.subscribe();
    let stream = unfold(rx, move |mut rx| {
        let filter_kind = filter_kind.clone();
        async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        if !filter_kind.is_empty() && ev.kind != filter_kind {
                            continue;
                        }
                        let data = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".to_string());
                        let evt = Event::default().event("fedi3").data(data);
                        return Some((Ok::<Event, Infallible>(evt), rx));
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return None,
                }
            }
        }
    });

    Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(crate::power::interval_secs(15, 30, 60)))
                .text("keepalive"),
        )
        .into_response()
}

fn activity_add_cc(activity: &mut serde_json::Value, target: &str) {
    let Some(map) = activity.as_object_mut() else {
        return;
    };
    match map.get_mut("cc") {
        Some(serde_json::Value::Array(arr)) => {
            arr.push(serde_json::Value::String(target.to_string()))
        }
        Some(serde_json::Value::String(_)) => {
            map.insert(
                "cc".to_string(),
                serde_json::Value::Array(vec![serde_json::Value::String(target.to_string())]),
            );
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
const MEDIA_CAPTION_MAX_CHARS: usize = 1500;

/// Expands the media ids of a note to ActivityStreams attachments, in order.
///
/// `attachment` items may be a media id (`"<id>"`), a media id with a caption
/// (`{"fedi3MediaId": "<id>", "name": "<caption>"}`), a URL or a complete
/// attachment. `fedi3Media: ["<id>", ...]` is accepted too. The caption is
/// published as `name`, which the other platforms read as the description.
fn expand_media_attachments(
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
fn media_attachment(state: &ApState, id: &str, caption: Option<&str>) -> Option<serde_json::Value> {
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

fn normalize_note_for_compat(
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
    for tag in extract_hashtags(text_for_tags) {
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

fn looks_like_html(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    t.contains('<') && t.contains('>')
}

fn html_escape_with_breaks(text: &str) -> String {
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

fn extract_hashtags(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = text.chars().peekable();
    while let Some(ch) = it.next() {
        if ch != '#' {
            continue;
        }
        let mut tag = String::new();
        while let Some(&c) = it.peek() {
            if c.is_alphanumeric() || c == '_' {
                tag.push(c);
                it.next();
            } else {
                break;
            }
        }
        if !tag.is_empty() && !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

fn collect_recipient_actors(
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

fn actor_mention_name(actor: &str) -> Option<String> {
    let uri = actor.parse::<Uri>().ok()?;
    let host = uri.host()?.trim();
    if host.is_empty() {
        return None;
    }
    let path = uri.path();
    let mut user = None;
    if let Some(rest) = path.strip_prefix("/users/") {
        user = rest.split('/').next().map(str::to_string);
    } else if let Some(rest) = path.strip_prefix("/@") {
        user = rest.split('/').next().map(str::to_string);
    }
    let user = user?;
    if user.is_empty() {
        return None;
    }
    Some(format!("@{user}@{host}"))
}

async fn inbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 2 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if let Some(ip) = client_ip_from_request(&parts) {
        if let Err(resp) =
            inbox_rate_limit(state, &format!("ip:{ip}"), body_bytes.len() as u64).await
        {
            state.net.rate_limit_hit();
            let _ = state.social.insert_audit_event(
                "rate_limit",
                None,
                None,
                None,
                false,
                Some("429"),
                Some("inbox ip"),
            );
            return resp;
        }
    }

    let receipt_activity_id =
        crate::delivery_queue::activity_id_from_bytes(&body_bytes).unwrap_or_default();

    // POSTs must carry a valid Digest and sign it: otherwise a MITM can rewrite the body/path.
    if let Err(e) = verify_digest(&parts.headers, &body_bytes, true) {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("digest invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("digest invalid: {e}"));
    }
    if let Err(e) = verify_date(
        &parts.headers,
        effective_max_date_skew(state, &parts.headers),
    ) {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("date invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("date invalid: {e}"));
    }

    let sig_header = parts
        .headers
        .get("Signature")
        .or_else(|| parts.headers.get("signature"))
        .and_then(|v| v.to_str().ok());

    let Some(sig_header) = sig_header else {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("missing Signature"),
        );
        return simple(StatusCode::UNAUTHORIZED, "missing Signature header");
    };

    let sig = match parse_signature_header(sig_header) {
        Ok(v) => v,
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                None,
                None,
                None,
                false,
                Some("401"),
                Some("bad Signature"),
            );
            return simple(StatusCode::UNAUTHORIZED, &format!("bad Signature: {e}"));
        }
    };
    if let Err(e) = require_min_signed_headers(&sig.headers) {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("signed headers incomplete"),
        );
        return simple(
            StatusCode::UNAUTHORIZED,
            &format!("bad signed headers: {e}"),
        );
    }

    // Temp blocks (best-effort anti-abuse) on keyId, before expensive key resolution.
    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_key_id(&sig.key_id))
    {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked keyId"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    // Basic per-sender rate limiting keyed by Signature.keyId (best-effort).
    if let Err(resp) = inbox_rate_limit(state, &sig.key_id, body_bytes.len() as u64).await {
        return resp;
    }

    let signing_string =
        match build_signing_string(&parts.method, &parts.uri, &parts.headers, &sig.headers) {
            Ok(s) => s,
            Err(e) => {
                return simple(
                    StatusCode::UNAUTHORIZED,
                    &format!("bad signed headers: {e}"),
                )
            }
        };

    let summary = match state
        .key_resolver
        .resolve_actor_summary_for_key_id(&sig.key_id)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            let _ = state
                .social
                .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
            let _ = state.social.insert_audit_event(
                "inbox",
                None,
                Some(&sig.key_id),
                None,
                false,
                Some("401"),
                Some("key resolve failed"),
            );
            return simple(
                StatusCode::UNAUTHORIZED,
                &format!("key resolve failed: {e}"),
            );
        }
    };
    let pem = summary.public_key_pem.clone();

    if let Err(e) = verify_signature_rsa_sha256(&pem, &signing_string, &sig.signature) {
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_actor(&summary.actor_url), 1);
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("401"),
            Some("signature invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("signature invalid: {e}"));
    }

    // Post-auth temp block on actor id.
    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_actor(&summary.actor_url))
    {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked actor"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    if is_blocked_actor(state, &summary.actor_url) {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("403"),
            Some("blocked"),
        );
        return simple(StatusCode::FORBIDDEN, "blocked");
    }

    // Secondary rate limiting on resolved actor url (post-auth).
    if let Err(resp) = inbox_rate_limit(
        state,
        &format!("actor:{}", summary.actor_url),
        body_bytes.len() as u64,
    )
    .await
    {
        return resp;
    }

    // Persistent quotas (best-effort) after authentication.
    let bytes = body_bytes.len() as u64;
    let key_quota = format!("day:key:{}", short_hash(&sig.key_id));
    if let Err(resp) = inbox_quota_limit(state, &key_quota, bytes) {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("quota keyId/day"),
        );
        return resp;
    }
    let actor_quota = format!("day:actor:{}", short_hash(&summary.actor_url));
    if let Err(resp) = inbox_quota_limit(state, &actor_quota, bytes) {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("quota actor/day"),
        );
        return resp;
    }
    if let Some(host) = host_from_url(&summary.actor_url) {
        let host_quota = format!("day:host:{}", short_hash(&host));
        if let Err(resp) = inbox_quota_limit(state, &host_quota, bytes) {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                None,
                false,
                Some("429"),
                Some("quota host/day"),
            );
            return resp;
        }
    }

    let _ = state
        .social
        .upsert_actor_meta(&summary.actor_url, summary.is_fedi3);

    // Minimal Follow / Accept / Undo processing for compatibility.
    let activity: serde_json::Value = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                None,
                false,
                Some("400"),
                Some("invalid json"),
            );
            return simple(StatusCode::BAD_REQUEST, "invalid activity json");
        }
    };
    // SEC-02/P0-07: the activity actor must be the actor whose key signed the request.
    if !actor_binding_matches(&activity, &summary.actor_url) {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("401"),
            Some("actor binding mismatch"),
        );
        return simple(StatusCode::UNAUTHORIZED, "actor binding mismatch");
    }

    let dedup_id = activity_dedup_id(&activity);
    match state.social.has_inbox_seen(&dedup_id) {
        Ok(true) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&dedup_id),
                true,
                Some("202"),
                Some("duplicate"),
            );
            return simple(StatusCode::ACCEPTED, "duplicate");
        }
        Ok(false) => {}
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&dedup_id),
                false,
                Some("502"),
                Some("db error"),
            );
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
    }

    if let Err(e) = process_inbox_activity(state, &activity).await {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            Some(&dedup_id),
            false,
            Some("502"),
            Some("processing error"),
        );
        return simple(StatusCode::BAD_GATEWAY, &format!("processing error: {e}"));
    }

    // H-37: register the dedup marker only after successful processing so retries work.
    match state.social.mark_inbox_seen(&dedup_id) {
        Ok(true) | Ok(false) => {}
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&dedup_id),
                false,
                Some("502"),
                Some("dedup error"),
            );
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
    }

    // Best-effort delivery receipt for Fedi3 peers: helps the sender's queue handle long offline periods.
    if summary.is_fedi3 && !receipt_activity_id.is_empty() {
        let _ = send_delivery_receipt_best_effort(
            state,
            &summary.actor_url,
            &summary.public_key_pem,
            &receipt_activity_id,
        )
        .await;
    }

    let _ = state.social.insert_audit_event(
        "inbox",
        Some(&summary.actor_url),
        Some(&sig.key_id),
        Some(&dedup_id),
        true,
        Some("202"),
        None,
    );
    simple(StatusCode::ACCEPTED, "accepted")
}

#[derive(Debug, serde::Deserialize)]
struct ReceiptReq {
    activity_id: String,
    /// Optional declared sender; when present it must match the signing actor.
    #[serde(default)]
    actor: Option<String>,
}

async fn receipt_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };

    if let Err(e) = verify_digest(&parts.headers, &body_bytes, true) {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("digest invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("digest invalid: {e}"));
    }
    if let Err(e) = verify_date(
        &parts.headers,
        effective_max_date_skew(state, &parts.headers),
    ) {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("date invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("date invalid: {e}"));
    }

    let sig_header = parts
        .headers
        .get("Signature")
        .or_else(|| parts.headers.get("signature"))
        .and_then(|v| v.to_str().ok());

    let Some(sig_header) = sig_header else {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("missing Signature"),
        );
        return simple(StatusCode::UNAUTHORIZED, "missing Signature header");
    };

    let sig = match parse_signature_header(sig_header) {
        Ok(v) => v,
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "receipt",
                None,
                None,
                None,
                false,
                Some("401"),
                Some("bad Signature"),
            );
            return simple(StatusCode::UNAUTHORIZED, &format!("bad Signature: {e}"));
        }
    };
    if let Err(e) = require_min_signed_headers(&sig.headers) {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("signed headers incomplete"),
        );
        return simple(
            StatusCode::UNAUTHORIZED,
            &format!("bad signed headers: {e}"),
        );
    }

    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_key_id(&sig.key_id))
    {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked keyId"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    let signing_string =
        match build_signing_string(&parts.method, &parts.uri, &parts.headers, &sig.headers) {
            Ok(s) => s,
            Err(e) => {
                return simple(
                    StatusCode::UNAUTHORIZED,
                    &format!("bad signed headers: {e}"),
                )
            }
        };

    let summary = match state
        .key_resolver
        .resolve_actor_summary_for_key_id(&sig.key_id)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            let _ = state
                .social
                .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
            let _ = state.social.insert_audit_event(
                "receipt",
                None,
                Some(&sig.key_id),
                None,
                false,
                Some("401"),
                Some("key resolve failed"),
            );
            return simple(
                StatusCode::UNAUTHORIZED,
                &format!("key resolve failed: {e}"),
            );
        }
    };

    if let Err(e) =
        verify_signature_rsa_sha256(&summary.public_key_pem, &signing_string, &sig.signature)
    {
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_actor(&summary.actor_url), 1);
        let _ = state.social.insert_audit_event(
            "receipt",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("401"),
            Some("signature invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("signature invalid: {e}"));
    }

    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_actor(&summary.actor_url))
    {
        let _ = state.social.insert_audit_event(
            "receipt",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked actor"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    let input: ReceiptReq = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.activity_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing activity_id");
    }
    if let Some(actor) = input.actor.as_deref() {
        if actor.trim_end_matches('/') != summary.actor_url.trim_end_matches('/') {
            let _ = state.social.insert_audit_event(
                "receipt",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&input.activity_id),
                false,
                Some("401"),
                Some("actor binding mismatch"),
            );
            return simple(StatusCode::UNAUTHORIZED, "actor binding mismatch");
        }
    }

    let updated = match state
        .queue
        .mark_delivered_by_receipt(&input.activity_id, &summary.actor_url)
        .await
    {
        Ok(n) => n,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let _ = state.social.insert_audit_event(
        "receipt",
        Some(&summary.actor_url),
        Some(&sig.key_id),
        Some(&input.activity_id),
        true,
        Some("200"),
        Some(&format!("updated={updated}")),
    );
    axum::Json(serde_json::json!({ "ok": true, "updated": updated })).into_response()
}

async fn send_delivery_receipt_best_effort(
    state: &ApState,
    sender_actor_url: &str,
    sender_public_key_pem: &str,
    activity_id: &str,
) -> anyhow::Result<()> {
    let sender_actor_url = sender_actor_url.trim();
    let activity_id = activity_id.trim();
    if sender_actor_url.is_empty() || activity_id.is_empty() {
        return Ok(());
    }

    let sender_uri: Uri = sender_actor_url.parse()?;
    let Some(scheme) = sender_uri.scheme_str() else {
        return Ok(());
    };
    let Some(auth) = sender_uri.authority() else {
        return Ok(());
    };
    let sender_base = format!("{scheme}://{auth}");
    let receipt_url = format!("{sender_base}/.fedi3/receipt");

    let me = canonical_actor_url(&state.cfg);
    let my_key_id = format!("{me}#main-key");

    let body = serde_json::json!({
        "activity_id": activity_id,
    });
    let body_bytes = serde_json::to_vec(&body).unwrap_or_default();

    // Prefer P2P/WebRTC when available; fall back to HTTPS.
    let actor_info = state
        .delivery
        .resolve_actor_info(sender_actor_url)
        .await
        .ok();
    if let Some(info) = actor_info {
        if let Some(peer_id) = info.p2p_peer_id.as_deref() {
            if !info.p2p_peer_addrs.is_empty() {
                let _ = state
                    .delivery
                    .p2p_add_peer_addrs(peer_id, info.p2p_peer_addrs)
                    .await;
            }
            if state
                .delivery
                .deliver_json_p2p(
                    peer_id,
                    &state.private_key_pem,
                    &my_key_id,
                    &receipt_url,
                    Some(sender_public_key_pem),
                    &body_bytes,
                )
                .await
                .is_ok()
            {
                return Ok(());
            }
            if state
                .delivery
                .deliver_json_webrtc(
                    sender_actor_url,
                    peer_id,
                    &state.private_key_pem,
                    &my_key_id,
                    &receipt_url,
                    &body_bytes,
                )
                .await
                .is_ok()
            {
                return Ok(());
            }
        }
    }

    let _ = state
        .delivery
        .deliver_json(
            &state.private_key_pem,
            &my_key_id,
            &receipt_url,
            &body_bytes,
        )
        .await;
    Ok(())
}

/// Extract the declared actor from an activity, accepting both a string and an object with `id`.
fn activity_actor(activity: &serde_json::Value) -> Option<&str> {
    match activity.get("actor") {
        Some(serde_json::Value::String(v)) => Some(v.as_str()),
        Some(serde_json::Value::Object(o)) => o.get("id").and_then(|v| v.as_str()),
        _ => None,
    }
}

pub(crate) fn same_origin(a: &str, b: &str) -> bool {
    match (Uri::try_from(a), Uri::try_from(b)) {
        (Ok(ua), Ok(ub)) => {
            ua.scheme_str() == ub.scheme_str()
                && ua.host().map(|h| h.to_ascii_lowercase())
                    == ub.host().map(|h| h.to_ascii_lowercase())
                && ua.port() == ub.port()
        }
        _ => false,
    }
}

/// SEC-02/P0-07: `activity.actor` must equal the actor whose key signed the request.
/// If `attributedTo` is present it must also match.
fn actor_binding_matches(activity: &serde_json::Value, signed_actor: &str) -> bool {
    let Some(actor) = activity_actor(activity) else {
        return false;
    };
    if !same_origin(actor, signed_actor)
        || actor.trim_end_matches('/') != signed_actor.trim_end_matches('/')
    {
        // Exact actor URL match is required (same server, different user is not enough).
        return false;
    }
    if let Some(attributed) = activity.get("attributedTo").and_then(|v| v.as_str()) {
        if attributed.trim_end_matches('/') != actor.trim_end_matches('/') {
            return false;
        }
    }
    true
}

pub(crate) fn p2p_activity_allowed(
    state: &ApState,
    activity: &serde_json::Value,
    actor: &str,
) -> bool {
    !is_blocked_actor(state, actor) && p2p_activity_identity_allowed(activity, actor)
}

fn p2p_activity_identity_allowed(activity: &serde_json::Value, actor: &str) -> bool {
    if !actor_binding_matches(activity, actor) {
        return false;
    }
    if let Some(id) = activity.get("id").and_then(|v| v.as_str()) {
        if !object_origin_matches(actor, id) {
            return false;
        }
    }
    if matches!(
        activity.get("type").and_then(|v| v.as_str()),
        Some("Create" | "Update" | "Delete")
    ) {
        if let Some(id) = activity_object_id(activity) {
            if !object_owned_by(
                actor,
                &id,
                activity_object_attributed_to(activity).as_deref(),
            ) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod p2p_sync_identity_tests {
    use super::*;
    #[test]
    fn sync_rejects_forged_authors_and_objects_but_allows_federated_reactions() {
        let actor = "https://remote.test/users/alice";
        let mut activity = serde_json::json!({"id": "https://remote.test/activities/one", "actor": actor, "type": "Announce", "object": "https://elsewhere.test/notes/one"});
        assert!(p2p_activity_identity_allowed(&activity, actor));
        activity["type"] = serde_json::json!("Like");
        assert!(p2p_activity_identity_allowed(&activity, actor));
        activity["type"] = serde_json::json!("Create");
        assert!(!p2p_activity_identity_allowed(&activity, actor));
        activity["object"] = serde_json::json!({"id": "https://remote.test/notes/one", "attributedTo": "https://remote.test/users/bob"});
        assert!(!p2p_activity_identity_allowed(&activity, actor));
        activity["object"]["attributedTo"] = serde_json::json!(actor);
        assert!(p2p_activity_identity_allowed(&activity, actor));
        activity["actor"] = serde_json::json!("https://remote.test/users/bob");
        assert!(!p2p_activity_identity_allowed(&activity, actor));
    }
}

/// Origin check used for P2P/gossip/legacy ingest: the object id must belong to the actor's origin.
fn object_origin_matches(actor: &str, object_id: &str) -> bool {
    if object_id.starts_with(actor.trim_end_matches('/')) {
        return true;
    }
    same_origin(actor, object_id)
}

fn activity_object_attributed_to(activity: &serde_json::Value) -> Option<String> {
    let obj = activity.get("object")?;
    let map = obj.as_object()?;
    map.get("attributedTo")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn activity_object_id(activity: &serde_json::Value) -> Option<String> {
    extract_object_id(activity)
}

fn object_owned_by(actor: &str, object_id: &str, attributed_to: Option<&str>) -> bool {
    if let Some(att) = attributed_to {
        return att.trim_end_matches('/') == actor.trim_end_matches('/');
    }
    object_origin_matches(actor, object_id)
}

pub(crate) fn is_blocked_actor(state: &ApState, actor_url: &str) -> bool {
    crate::moderation::is_blocked(state, actor_url)
}

pub(crate) fn host_from_url(url: &str) -> Option<String> {
    let uri: Uri = url.parse().ok()?;
    uri.host().map(|h| h.to_ascii_lowercase())
}

/// Inserted only by the authenticated outbound relay tunnel, never from HTTP headers.
#[derive(Clone)]
pub(crate) struct AuthenticatedRelayForward;

fn client_ip_from_request(parts: &http::request::Parts) -> Option<String> {
    if let Some(axum::extract::ConnectInfo(peer)) = parts
        .extensions
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
    {
        return Some(peer.ip().to_string());
    }
    parts.extensions.get::<AuthenticatedRelayForward>()?;
    // The relay/Caddy appends the observed sender; an attacker-controlled prefix
    // must not select the limiter bucket. P2P requests have no trusted marker.
    parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next_back())
        .or_else(|| parts.headers.get("x-real-ip").and_then(|v| v.to_str().ok()))
        .and_then(|v| v.trim().parse::<std::net::IpAddr>().ok())
        .map(|ip| ip.to_string())
}

pub(crate) fn domain_matches(host: &str, pattern: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    let p = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    if p.is_empty() {
        return false;
    }
    if let Some(suffix) = p.strip_prefix("*.") {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    if let Some(suffix) = p.strip_prefix('.') {
        return host == suffix || host.ends_with(&format!(".{suffix}"));
    }
    host == p
}

async fn inbox_rate_limit(state: &ApState, key_id: &str, bytes: u64) -> Result<(), Response<Body>> {
    let limits = state.inbox_limits.clone();
    rate_limit_with(
        state,
        key_id,
        bytes,
        limits.max_reqs_per_min,
        limits.max_bytes_per_min,
    )
    .await
}

/// Shared fixed-window limiter. Media uploads are single, large requests from the
/// local app, so they get their own key namespace and a much bigger byte budget
/// than small federated inbox activities.
async fn rate_limit_with(
    state: &ApState,
    key_id: &str,
    bytes: u64,
    max_reqs_per_min: u32,
    max_bytes_per_min: u64,
) -> Result<(), Response<Body>> {
    let now = now_ms();
    let mut guard = state.inbox_limiter.lock().await;
    let st = guard.entry(key_id.to_string()).or_default();
    if now.saturating_sub(st.window_start_ms) >= 60_000 {
        st.window_start_ms = now;
        st.reqs = 0;
        st.bytes = 0;
    }
    if st.reqs.saturating_add(1) > max_reqs_per_min.max(1) {
        return Err(simple(StatusCode::TOO_MANY_REQUESTS, "rate limited"));
    }
    if st.bytes.saturating_add(bytes) > max_bytes_per_min.max(1024) {
        return Err(simple(StatusCode::TOO_MANY_REQUESTS, "rate limited"));
    }
    st.reqs = st.reqs.saturating_add(1);
    st.bytes = st.bytes.saturating_add(bytes);
    // H-47: hard cap with eviction. A flood of unique keys in the window cannot grow the map
    // beyond the cap because the retain alone may remove nothing.
    const MAX_LIMITER_ENTRIES: usize = 50_000;
    if guard.len() > MAX_LIMITER_ENTRIES {
        guard.retain(|_, v| now.saturating_sub(v.window_start_ms) < 10 * 60_000);
        if guard.len() > MAX_LIMITER_ENTRIES {
            let overflow = guard.len() - MAX_LIMITER_ENTRIES;
            let victims: Vec<String> = guard.keys().take(overflow).cloned().collect();
            for k in victims {
                guard.remove(&k);
            }
        }
    }
    Ok(())
}

fn inbox_quota_limit(state: &ApState, key: &str, bytes: u64) -> Result<(), Response<Body>> {
    let limits = state.inbox_limits.clone();
    let window_ms: i64 = 24 * 3600 * 1000;
    let ok = state
        .social
        .bump_inbox_quota(
            key,
            window_ms,
            limits.max_reqs_per_day,
            limits.max_bytes_per_day,
            bytes,
        )
        .unwrap_or(true);
    if !ok {
        return Err(simple(StatusCode::TOO_MANY_REQUESTS, "rate limited"));
    }
    Ok(())
}

fn short_hash(s: &str) -> String {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(s.as_bytes());
    hex::encode(&h.finalize()[..8])
}

fn abuse_key_for_key_id(key_id: &str) -> String {
    format!("key:{}", short_hash(key_id))
}

fn abuse_key_for_actor(actor_url: &str) -> String {
    format!("actor:{}", short_hash(actor_url))
}

pub(crate) fn activity_dedup_id(activity: &serde_json::Value) -> String {
    if let Some(id) = activity.get("id").and_then(|v| v.as_str()) {
        let id = id.trim();
        if !id.is_empty() {
            return id.to_string();
        }
    }
    let bytes = canonical_json_bytes(activity);
    let mut hasher = sha2::Sha256::new();
    use sha2::Digest as _;
    hasher.update(&bytes);
    format!("urn:fedi3:inbox:{}", hex::encode(hasher.finalize()))
}

pub(crate) fn activity_dedup_id_public(activity: &serde_json::Value) -> String {
    activity_dedup_id(activity)
}

fn canonical_json_bytes(v: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&canonicalize_json(v)).unwrap_or_else(|_| b"null".to_vec())
}

fn canonicalize_json(v: &serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(map) => {
            let mut keys = map.keys().cloned().collect::<Vec<_>>();
            keys.sort();
            let mut out = serde_json::Map::new();
            for k in keys {
                if let Some(val) = map.get(&k) {
                    out.insert(k, canonicalize_json(val));
                }
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(canonicalize_json).collect())
        }
        _ => v.clone(),
    }
}

pub(crate) async fn process_inbox_activity(
    state: &ApState,
    activity: &serde_json::Value,
) -> anyhow::Result<()> {
    process_inbox_activity_inner(state, activity).await?;
    let me = canonical_actor_url(&state.cfg);
    let handle = format!("@{}@{}", state.cfg.username, state.cfg.domain);
    let stored: Option<Vec<u8>> = state
        .social
        .connect()?
        .query_row(
            "SELECT activity_json FROM inbox_items WHERE activity_id=?1",
            [activity_dedup_id(activity)],
            |r| r.get(0),
        )
        .optional()?;
    let accepted_bytes = canonical_json_bytes(activity);
    if stored.as_deref() == Some(accepted_bytes.as_slice())
        && is_notification(state, activity, &me, &handle)
        && crate::notifications::record(state, activity, false)?
    {
        let _ = state.ui_events.send(UiEvent::new(
            "notification",
            activity
                .get("type")
                .and_then(Value::as_str)
                .map(str::to_owned),
            activity
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
        ));
    }
    Ok(())
}

async fn process_inbox_activity_inner(
    state: &ApState,
    activity: &serde_json::Value,
) -> anyhow::Result<()> {
    let ty = activity.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let me = canonical_actor_url(&state.cfg);

    match ty {
        "Create" | "Update" | "Delete" | "Announce" | "Like" | "EmojiReact" => {
            // SEC-02/H-02/H-07: validate that the actor really owns what it claims to write.
            let declared_actor = activity_actor(activity).unwrap_or("");
            if declared_actor.is_empty() {
                return Ok(());
            }
            match ty {
                "Create" | "Update" => {
                    let Some(obj_id) = activity_object_id(activity) else {
                        return Ok(());
                    };
                    let attributed = activity_object_attributed_to(activity);
                    if !object_owned_by(declared_actor, &obj_id, attributed.as_deref()) {
                        return Ok(());
                    }
                }
                "Delete" => {
                    let obj_id = extract_object_id(activity)
                        .or_else(|| extract_object_or_tombstone(activity).map(|(id, _, _)| id));
                    let Some(obj_id) = obj_id else {
                        return Ok(());
                    };
                    let stored_owner = state.social.get_object_actor(&obj_id).ok().flatten();
                    let owned = match stored_owner {
                        Some(owner) => {
                            owner.trim_end_matches('/') == declared_actor.trim_end_matches('/')
                        }
                        None => object_origin_matches(declared_actor, &obj_id),
                    };
                    if !owned {
                        return Ok(());
                    }
                }
                _ => {}
            }

            store_generic_activity(state, activity)?;

            // Index replies (Create Note with inReplyTo) so UI can show replies under posts.
            if ty == "Create" {
                if let Some((_, obj_json)) = extract_object_deep(activity) {
                    if let Ok(obj_v) = serde_json::from_slice::<serde_json::Value>(&obj_json) {
                        if obj_v.get("type").and_then(|v| v.as_str()) == Some("Note") {
                            if let Some(in_reply_to) =
                                obj_v.get("inReplyTo").and_then(|v| v.as_str())
                            {
                                let in_reply_to = in_reply_to.trim();
                                if !in_reply_to.is_empty() {
                                    let act_store_id = activity_dedup_id(activity);
                                    let _ = state.social.upsert_note_reply(
                                        in_reply_to,
                                        &act_store_id,
                                        now_ms(),
                                    );
                                }
                            }
                        }
                    }
                }
            }

            // Apply Create/Update/Delete semantics to the object store, the feeds and
            // the outbox. This is what keeps edits and deletions visible after a refresh.
            apply_activity_object_semantics(state, activity).await?;

            // Basic reaction storage to support interactions.
            let actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            if ty == "Announce" || ty == "Like" || ty == "EmojiReact" {
                if !actor.is_empty() {
                    if let Some(obj_id) = extract_object_id(activity) {
                        let act_id = activity.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        if !act_id.is_empty() {
                            let content = activity
                                .get("content")
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| !s.is_empty());
                            let _ = state
                                .social
                                .upsert_reaction_with_content(act_id, ty, actor, &obj_id, content);
                        }
                        // Ensure we have the object locally.
                        let _ = fetch_and_store_object(state, &obj_id).await;
                    }
                }
            }

            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let handle = format!("@{}@{}", state.cfg.username, state.cfg.domain);
            let event_kind = if is_notification(state, activity, &me, &handle) {
                "notification"
            } else {
                "inbox"
            };
            let _ = state
                .ui_events
                .send(UiEvent::new(event_kind, Some(ty.to_string()), act_id));
            Ok(())
        }
        "Follow" => {
            let actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let object = activity
                .get("object")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if actor.is_empty() || object != me {
                return Ok(());
            }
            // Persist the Follow as an inbox record so /_fedi3/notifications
            // lists it (the UI event alone is transient).
            let _ = store_generic_activity(state, activity);
            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let _ = state.ui_events.send(UiEvent::new(
                "notification",
                Some("Follow".to_string()),
                act_id,
            ));
            if let Some(fid) = activity.get("id").and_then(|v| v.as_str()) {
                let _ = state.social.remember_inbox_follow(fid, actor);
            }

            // H-44: a locked account keeps the Follow pending until the owner approves it. No
            // Accept is sent yet and the actor is not added to followers.
            if state.cfg.manually_approves_followers {
                if !state.social.is_follower(actor)? {
                    let activity_bytes = serde_json::to_vec(activity).ok();
                    state
                        .social
                        .upsert_follow_request(actor, activity_bytes.as_deref())?;
                    let _ = state.ui_events.send(UiEvent::new(
                        "notification",
                        Some("FollowRequest".to_string()),
                        Some(actor.to_string()),
                    ));
                }
                return Ok(());
            }

            state.social.add_follower(actor)?;

            // Invia Accept al follower.
            let accept_id = state.social.new_activity_id(&me);
            let accept = serde_json::json!({
              "@context": "https://www.w3.org/ns/activitystreams",
              "id": accept_id,
              "type": "Accept",
              "actor": me,
              "object": activity,
              "to": [actor]
            });
            let bytes = serde_json::to_vec(&accept)?;
            let id = accept.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if !id.is_empty() {
                let _ = state.social.store_outbox(id, bytes.clone());
            }
            state
                .queue
                .enqueue_activity(bytes, vec![actor.to_string()])
                .await?;
            let _ = state.ui_events.send(UiEvent::new(
                "timeline",
                Some("Accept".to_string()),
                Some(accept_id.clone()),
            ));
            Ok(())
        }
        "Accept" => {
            // Mark the outgoing follow as accepted when its recipient accepts it.
            let accept_actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let obj = activity.get("object");
            let Some(obj) = obj else { return Ok(()) };

            // Some servers send object as the Follow activity id (string). Best-effort fetch.
            let follow_obj: serde_json::Value = match obj {
                serde_json::Value::String(id_or_url) => resolve_activity_ref(state, id_or_url)
                    .await
                    .unwrap_or(serde_json::Value::Null),
                _ => obj.clone(),
            };

            let obj_type = follow_obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if obj_type != "Follow" {
                if !accept_actor.is_empty() {
                    if let Ok(Some(FollowingStatus::Pending)) =
                        state.social.get_following_status(accept_actor)
                    {
                        state
                            .social
                            .set_following(accept_actor, FollowingStatus::Accepted)?;
                        persist_personal_follow_response(state, activity)?;
                        let act_id = activity
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .filter(|s| !s.trim().is_empty());
                        let _ = state.ui_events.send(UiEvent::new(
                            "notification",
                            Some("Accept".to_string()),
                            act_id,
                        ));
                    }
                }
                return Ok(());
            }
            let obj_actor = follow_obj
                .get("actor")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let obj_object = follow_obj
                .get("object")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            // H-45: the embedded Follow must be ours and the Accept must come from its target.
            if obj_actor != me || obj_object.is_empty() {
                return Ok(());
            }
            // Mastodon exposes two actor URLs for the same account
            // (/users/<name> from WebFinger, /ap/users/<id> as canonical id).
            // Treat the canonical alias as the same target, but never accept a
            // different origin.
            if accept_actor.trim_end_matches('/') != obj_object.trim_end_matches('/')
                && !same_origin(accept_actor, obj_object)
            {
                return Ok(());
            }
            state
                .social
                .set_following(obj_object, FollowingStatus::Accepted)?;
            persist_personal_follow_response(state, activity)?;
            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let _ = state.ui_events.send(UiEvent::new(
                "notification",
                Some("Accept".to_string()),
                act_id,
            ));
            Ok(())
        }
        "Reject" => {
            // Reject of our Follow: remove following entry (best-effort).
            let reject_actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let obj = activity.get("object");
            let Some(obj) = obj else { return Ok(()) };
            let follow_obj: serde_json::Value = match obj {
                serde_json::Value::String(id_or_url) => resolve_activity_ref(state, id_or_url)
                    .await
                    .unwrap_or(serde_json::Value::Null),
                _ => obj.clone(),
            };
            if follow_obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                != "Follow"
            {
                if !reject_actor.is_empty() {
                    if let Ok(Some(FollowingStatus::Pending)) =
                        state.social.get_following_status(reject_actor)
                    {
                        let _ = state.social.remove_following(reject_actor);
                        persist_personal_follow_response(state, activity)?;
                        let act_id = activity
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .filter(|s| !s.trim().is_empty());
                        let _ = state.ui_events.send(UiEvent::new(
                            "notification",
                            Some("Reject".to_string()),
                            act_id,
                        ));
                    }
                }
                return Ok(());
            }
            let obj_actor = follow_obj
                .get("actor")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let obj_object = follow_obj
                .get("object")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if obj_actor != me || obj_object.is_empty() {
                return Ok(());
            }
            let _ = state.social.remove_following(obj_object);
            let _ = store_generic_activity(state, activity);
            persist_personal_follow_response(state, activity)?;
            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let _ = state.ui_events.send(UiEvent::new(
                "notification",
                Some("Reject".to_string()),
                act_id,
            ));
            Ok(())
        }
        "Undo" => {
            // Undo Follow/Like/Announce: rimuovi follower o reaction.
            let actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let obj = activity.get("object");
            let Some(obj) = obj else { return Ok(()) };

            // Some servers send object as the original activity id (string). Best-effort fetch.
            let obj_val: serde_json::Value = match obj {
                serde_json::Value::String(id_or_url) => resolve_activity_ref(state, id_or_url)
                    .await
                    .unwrap_or_else(|| serde_json::Value::String(id_or_url.clone())),
                _ => obj.clone(),
            };

            // If we still only have an id string, try to treat it as reaction/follow activity id.
            if let serde_json::Value::String(id) = &obj_val {
                let _ = state.social.remove_reaction(id);
                // If this was an Undo(Follow) with object=id only, use our inbox follow index.
                if !actor.is_empty() {
                    if let Ok(Some(follow_actor)) = state.social.get_inbox_follow_actor(id) {
                        if follow_actor == actor {
                            let _ = state.social.remove_follower(&follow_actor);
                            let _ = state.social.forget_inbox_follow(id);
                        }
                    }
                }
                return Ok(());
            }

            let obj_type = obj_val.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match obj_type {
                "Follow" => {
                    let obj_actor = obj_val.get("actor").and_then(|v| v.as_str()).unwrap_or("");
                    let obj_object = obj_val.get("object").and_then(|v| v.as_str()).unwrap_or("");
                    if actor.is_empty() || obj_actor != actor || obj_object != me {
                        return Ok(());
                    }
                    if let Some(fid) = obj_val.get("id").and_then(|v| v.as_str()) {
                        let _ = state.social.forget_inbox_follow(fid);
                    }
                    state.social.remove_follower(actor)?;
                    Ok(())
                }
                "Like" | "Announce" => {
                    // Many servers use object.id for the reaction activity id; fallback to embedded id.
                    let reaction_id = obj_val.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if !reaction_id.is_empty() {
                        let _ = state.social.remove_reaction(reaction_id);
                    }
                    Ok(())
                }
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

// Called only after the embedded response has been validated against our follow.
// Some peers omit the recipient or send only a Follow reference; retain its
// personal-notification meaning without re-fetching it on another device.
fn persist_personal_follow_response(state: &ApState, activity: &Value) -> anyhow::Result<()> {
    let mut notification = activity.clone();
    let me = canonical_actor_url(&state.cfg);
    if !value_has_actor(notification.get("to"), &me) {
        let mut to = notification
            .get("to")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        to.push(Value::String(me));
        notification["to"] = Value::Array(to);
    }
    store_generic_activity(state, &notification)?;
    crate::notifications::record(state, &notification, false)?;
    Ok(())
}

fn store_generic_activity(state: &ApState, activity: &serde_json::Value) -> anyhow::Result<()> {
    let actor = extract_actor(activity);
    let ty = activity.get("type").and_then(|v| v.as_str());
    let bytes = canonical_json_bytes(activity);
    let id = activity_dedup_id(activity);

    state
        .social
        .store_inbox_activity(&id, actor.as_deref(), ty, bytes.clone())?;
    // Only Create/Announce are timeline entries. Update/Delete are stored as
    // inbox records and applied to the feeds by `apply_activity_object_semantics`.
    let timeline_item = matches!(ty, Some("Create") | Some("Announce"));
    if timeline_item && is_public_activity(activity) {
        let already_present = if ty == Some("Create") {
            activity_object_ref_id(activity)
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
            let _ = state
                .social
                .insert_federated_feed_item(&id, actor.as_deref(), bytes);
        }
    }
    Ok(())
}

async fn reactions_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let object_id = query
        .split('&')
        .find(|p| p.starts_with("object="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if object_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing object");
    }
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);

    let rows = match state.social.list_reaction_counts(&object_id, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(ty, content, count)| serde_json::json!({ "type": ty, "content": content, "count": count }))
        .collect();
    axum::Json(serde_json::json!({ "object": object_id, "items": items })).into_response()
}

async fn reactions_me_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let object_id = query
        .split('&')
        .find(|p| p.starts_with("object="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if object_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing object");
    }

    let me = canonical_actor_url(&state.cfg);

    let rows = match state
        .social
        .list_reactions_for_actor_object(&me, &object_id, 100)
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut like_id: Option<String> = None;
    let mut announce_id: Option<String> = None;
    let mut emojis: Vec<serde_json::Value> = Vec::new();
    for (rid, ty, content) in rows {
        match ty.as_str() {
            "Like" => {
                if like_id.is_none() {
                    like_id = Some(rid);
                }
            }
            "Announce" => {
                if announce_id.is_none() {
                    announce_id = Some(rid);
                }
            }
            "EmojiReact" => {
                let c = content.unwrap_or_default();
                if c.trim().is_empty() {
                    continue;
                }
                emojis.push(serde_json::json!({ "id": rid, "content": c }));
            }
            _ => {}
        }
    }

    axum::Json(serde_json::json!({
      "object": object_id,
      "like": like_id,
      "announce": announce_id,
      "emojis": emojis,
    }))
    .into_response()
}

async fn reactions_actors_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let object_id = query
        .split('&')
        .find(|p| p.starts_with("object="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if object_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing object");
    }
    let ty = query
        .split('&')
        .find(|p| p.starts_with("type="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if ty.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing type");
    }
    let content = query
        .split('&')
        .find(|p| p.starts_with("content="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v));
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);

    let rows = match state.social.list_reaction_actors_for_object(
        &object_id,
        &ty,
        content.as_deref(),
        limit,
    ) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    axum::Json(serde_json::json!({
      "object": object_id,
      "type": ty,
      "content": content,
      "items": rows,
    }))
    .into_response()
}

async fn notifications_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let cursor = query
        .split('&')
        .find(|p| p.starts_with("cursor="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok());

    let page = match state
        .social
        .list_inbox_notifications(limit.saturating_mul(3), cursor)
    {
        Ok(p) => p,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let me_actor = canonical_actor_url(&state.cfg);
    let my_handle = format!("@{}@{}", state.cfg.username, state.cfg.domain);

    let mut items = Vec::<serde_json::Value>::new();
    let mut cache: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    let hidden = crate::moderation::Hidden::load(state);
    for (raw, ts) in page.items {
        if items.len() as u32 >= limit {
            break;
        }
        if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&raw) {
            hydrate_activity(state, &mut v, &mut cache);
            if let Some(ty) = v.get("type").and_then(|v| v.as_str()) {
                if ty == "Create" || ty == "Announce" {
                    if let Some(serde_json::Value::String(obj_ref)) = v.get("object") {
                        if let Some(obj) = resolve_activity_ref(state, obj_ref).await {
                            if let Some(map) = v.as_object_mut() {
                                map.insert("object".to_string(), obj);
                            }
                        }
                    }
                }
            }
            if is_notification(state, &v, &me_actor, &my_handle) && !hidden.activity(&v) {
                items.push(serde_json::json!({ "ts": ts, "activity": v }));
            }
        }
    }

    axum::Json(serde_json::json!({
      "items": items,
      "next": page.next,
    }))
    .into_response()
}

pub(crate) fn is_notification(
    state: &ApState,
    activity: &Value,
    me_actor: &str,
    my_handle: &str,
) -> bool {
    notification_for_account(activity, me_actor, my_handle, |object| {
        let id = object
            .as_str()
            .or_else(|| object.get("id").and_then(Value::as_str))
            .unwrap_or("");
        if id.is_empty() {
            return false;
        }
        let record = state.social.connect().ok().and_then(|c| {
            c.query_row(
                "SELECT actor_id,object_json FROM objects WHERE object_id=?1",
                [id],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Vec<u8>>(1)?)),
            )
            .ok()
        });
        record.is_some_and(|(actor, raw)| {
            actor.as_deref() == Some(me_actor)
                || serde_json::from_slice::<Value>(&raw)
                    .ok()
                    .is_some_and(|v| value_has_actor(v.get("attributedTo"), me_actor))
        })
    })
}

fn value_has_actor(value: Option<&Value>, actor: &str) -> bool {
    match value {
        Some(Value::String(s)) => s == actor,
        Some(Value::Array(list)) => list.iter().any(|v| value_has_actor(Some(v), actor)),
        Some(Value::Object(map)) => map.get("id").and_then(Value::as_str) == Some(actor),
        _ => false,
    }
}

fn notification_for_account(
    activity: &Value,
    me_actor: &str,
    my_handle: &str,
    owns: impl Fn(&Value) -> bool,
) -> bool {
    if value_has_actor(activity.get("actor"), me_actor) {
        return false;
    }
    let object = activity.get("object").unwrap_or(&Value::Null);
    match activity.get("type").and_then(Value::as_str).unwrap_or("") {
        "Follow" => value_has_actor(Some(object), me_actor),
        "Accept" | "Reject" => {
            value_has_actor(object.get("actor"), me_actor)
                || value_has_actor(activity.get("to"), me_actor)
        }
        "Like" | "EmojiReact" | "Announce" => owns(object),
        "Create" if object.get("type").and_then(Value::as_str) == Some("Note") => {
            if object.get("inReplyTo").is_some_and(&owns) {
                return true;
            }
            object
                .get("tag")
                .and_then(Value::as_array)
                .is_some_and(|tags| {
                    tags.iter().any(|tag| {
                        tag.get("type").and_then(Value::as_str) == Some("Mention")
                            && (value_has_actor(tag.get("href"), me_actor)
                                || tag.get("name").and_then(Value::as_str) == Some(my_handle))
                    })
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod notification_policy_tests {
    use super::*;
    #[test]
    fn personal_notifications_exclude_other_peoples_reactions_and_replies() {
        let me = "https://me.example/users/alice";
        let other = "https://other.example/users/alice";
        let owns = |v: &Value| v.as_str() == Some("https://me.example/objects/owned");
        for kind in ["Like", "Announce", "EmojiReact"] {
            assert!(!notification_for_account(
                &serde_json::json!({"type":kind,"actor":other,"object":"https://else.example/users/bob/objects/post","to":[me]}),
                me,
                "@alice@me.example",
                owns
            ));
            assert!(notification_for_account(
                &serde_json::json!({"type":kind,"actor":other,"object":"https://me.example/objects/owned"}),
                me,
                "@alice@me.example",
                owns
            ));
        }
        assert!(!notification_for_account(
            &serde_json::json!({"type":"Follow","actor":other,"object":"https://else.example/users/bob"}),
            me,
            "@alice@me.example",
            owns
        ));
        assert!(notification_for_account(
            &serde_json::json!({"type":"Follow","actor":other,"object":me}),
            me,
            "@alice@me.example",
            owns
        ));
        assert!(!notification_for_account(
            &serde_json::json!({"type":"Create","actor":other,"object":{"type":"Note","inReplyTo":"https://else.example/users/bob/objects/post"}}),
            me,
            "@alice@me.example",
            owns
        ));
        assert!(notification_for_account(
            &serde_json::json!({"type":"Create","actor":other,"object":{"type":"Note","tag":[{"type":"Mention","href":me}]}}),
            me,
            "@alice@me.example",
            owns
        ));
    }
}

fn hydrate_activity(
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
    let Some(obj_map) = activity.get_mut("object").and_then(|o| o.as_object_mut()) else {
        return;
    };
    hydrate_link_field(state, cache, obj_map, "inReplyTo", "fedi3InReplyToObject");
    hydrate_link_field(state, cache, obj_map, "quoteUrl", "fedi3QuoteObject");
    hydrate_link_field(state, cache, obj_map, "quoteUri", "fedi3QuoteObject");
    hydrate_link_field(state, cache, obj_map, "quote", "fedi3QuoteObject");
}

fn hydrate_link_field(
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

async fn resolve_activity_ref(state: &ApState, id_or_url: &str) -> Option<serde_json::Value> {
    let s = id_or_url.trim();
    if s.is_empty() {
        return None;
    }
    if s.starts_with("http://") || s.starts_with("https://") {
        let _ = fetch_and_store_object(state, s).await;
        if let Ok(Some(bytes)) = state.social.get_object_json(s) {
            return serde_json::from_slice(&bytes).ok();
        }
        return None;
    }
    // Non-URL: try local outbox first (our own Follow id).
    if let Ok(Some(bytes)) = state.social.get_outbox(s) {
        return serde_json::from_slice(&bytes).ok();
    }
    // Fallback: maybe we stored it as a generic object.
    if let Ok(Some(bytes)) = state.social.get_object_json(s) {
        return serde_json::from_slice(&bytes).ok();
    }
    None
}

fn extract_actor(activity: &serde_json::Value) -> Option<String> {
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

fn extract_object_id(activity: &serde_json::Value) -> Option<String> {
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

fn extract_object_or_tombstone(activity: &serde_json::Value) -> Option<(String, Vec<u8>, bool)> {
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
fn extract_object_deep(activity: &serde_json::Value) -> Option<(String, Vec<u8>)> {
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
fn merge_partial_update(social: &SocialDb, object_id: &str, update_json: &[u8]) -> Vec<u8> {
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

fn actor_from_object_url(object_url: &str) -> Option<String> {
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

async fn fetch_object_from_peer(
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

    let (p2p_attempted, mut bytes) = fetch_object_from_peer(state, object_url).await?;
    if bytes.is_none() {
        if state.post_delivery_mode == PostDeliveryMode::P2pOnly {
            enqueue_object_fetch(state, object_url, "p2p-only: object not available")?;
            return Ok(());
        }
        if p2p_attempted && state.p2p_relay_fallback.as_secs() > 0 {
            sleep(state.p2p_relay_fallback).await;
        }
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

        let resp = match crate::net_policy::get_checked(object_url, headers).await {
            Ok(response) => response,
            Err(error) => {
                enqueue_object_fetch(state, object_url, &error.to_string())?;
                return Ok(());
            }
        };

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
    let v: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => {
            enqueue_object_fetch(state, object_url, &format!("bad json: {e}"))?;
            return Ok(());
        }
    };
    let id = v.get("id").and_then(|vv| vv.as_str()).unwrap_or(object_url);
    anyhow::ensure!(
        same_origin(object_url, id),
        "fetched object identity origin mismatch"
    );
    let ty = v.get("type").and_then(|vv| vv.as_str()).unwrap_or("");
    let actor_opt = v
        .get("attributedTo")
        .and_then(|a| a.as_str())
        .or_else(|| v.get("actor").and_then(|a| a.as_str()));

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

fn enqueue_object_fetch(state: &ApState, object_url: &str, err: &str) -> anyhow::Result<()> {
    let next = now_ms().saturating_add(10_000);
    state
        .social
        .enqueue_object_fetch(object_url, next, Some(err))?;
    state.object_fetch.notify();
    Ok(())
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[derive(Clone, Copy)]
enum ActivityAccept {
    ActivityJson,
    LdJson,
}

fn accept_activity(headers: &http::HeaderMap) -> Option<ActivityAccept> {
    let accept = headers
        .get(header::ACCEPT)?
        .to_str()
        .ok()?
        .to_ascii_lowercase();
    if accept.contains("application/ld+json") {
        Some(ActivityAccept::LdJson)
    } else if accept.contains("application/activity+json")
        || accept.contains("application/json")
        || accept.contains("*/*")
    {
        Some(ActivityAccept::ActivityJson)
    } else {
        None
    }
}

fn json_activity<T: Serialize>(
    status: StatusCode,
    accept: Option<ActivityAccept>,
    value: &T,
) -> Response<Body> {
    let body = serde_json::to_vec(value).unwrap_or_default();
    let mut resp = Response::new(Body::from(body));
    *resp.status_mut() = status;
    let headers = resp.headers_mut();
    let ct = match accept.unwrap_or(ActivityAccept::ActivityJson) {
        ActivityAccept::ActivityJson => "application/activity+json; charset=utf-8",
        ActivityAccept::LdJson => {
            "application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\"; charset=utf-8"
        }
    };
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_str(ct).unwrap());
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

fn jrd<T: Serialize>(status: StatusCode, value: &T) -> Response<Body> {
    let body = serde_json::to_vec(value).unwrap_or_default();
    let mut resp = Response::new(Body::from(body));
    *resp.status_mut() = status;
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/jrd+json; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

fn is_actor_value(v: &serde_json::Value) -> bool {
    matches!(
        v.get("type").and_then(|t| t.as_str()),
        Some("Person")
            | Some("Service")
            | Some("Organization")
            | Some("Group")
            | Some("Application")
    )
}

fn activity_from_note(note: &serde_json::Value) -> Option<serde_json::Value> {
    let id = note.get("id").and_then(|v| v.as_str()).unwrap_or_default();
    if id.trim().is_empty() {
        return None;
    }
    let actor = note
        .get("attributedTo")
        .or_else(|| note.get("actor"))
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    Some(serde_json::json!({
        "id": format!("{id}#search"),
        "type": "Create",
        "actor": actor,
        "object": note.clone(),
    }))
}

fn note_id_from_activity(v: &serde_json::Value) -> Option<String> {
    v.get("object")
        .and_then(|o| o.get("id"))
        .and_then(|id| id.as_str())
        .map(|s| s.to_string())
}

fn set_search_source(v: &mut serde_json::Value, source: &str) {
    if let Some(obj) = v.as_object_mut() {
        obj.insert(
            "fedi3SearchSource".to_string(),
            serde_json::Value::String(source.to_string()),
        );
    }
}

fn normalize_search_source(input: &str) -> String {
    match input.trim().to_lowercase().as_str() {
        "local" => "local".to_string(),
        "relay" => "relay".to_string(),
        _ => "all".to_string(),
    }
}

fn normalize_search_consistency(input: &str) -> String {
    match input.trim().to_lowercase().as_str() {
        "best" => "best".to_string(),
        _ => "full".to_string(),
    }
}

async fn require_relay_search_coverage(state: &ApState) -> Result<(), Response<Body>> {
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
fn search_coverage_sufficient(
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
struct RelaySearchNotesResponse {
    total: Option<u64>,
    next: Option<String>,
    items: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, serde::Deserialize)]
struct RelayUpdateReq {
    add: Option<Vec<RelayItemInput>>,
    remove: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize)]
struct RelayItemInput {
    #[serde(alias = "relay_url", alias = "base")]
    relay_base_url: String,
    #[serde(alias = "relay_ws", alias = "ws")]
    relay_ws_url: Option<String>,
}

async fn relay_search_notes(
    state: &ApState,
    q: &str,
    tag: &str,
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
    let mut params = vec![
        ("username".to_string(), state.cfg.username.clone()),
        ("q".to_string(), q.to_string()),
        ("tag".to_string(), tag.to_string()),
        ("limit".to_string(), limit.to_string()),
    ];
    if let Some(cur) = cursor {
        params.push(("cursor".to_string(), cur.to_string()));
    }
    if tag.trim().is_empty() && q.trim().is_empty() {
        return Ok(None);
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
        .json::<RelaySearchNotesResponse>()
        .await
        .unwrap_or(RelaySearchNotesResponse {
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
struct RelaySearchUsersResponse {
    total: Option<u64>,
    next: Option<String>,
    items: Option<Vec<serde_json::Value>>,
}

async fn relay_search_users(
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
struct RelaySearchTagsResponse {
    items: Option<Vec<RelayTagItem>>,
}

#[derive(Debug, serde::Deserialize)]
struct RelayTagItem {
    name: String,
    count: u64,
}

async fn relay_search_hashtags(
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

async fn relay_search_coverage(state: &ApState) -> anyhow::Result<serde_json::Value> {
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

fn simple(status: StatusCode, msg: &str) -> Response<Body> {
    let mut resp = Response::new(Body::from(msg.to_string()));
    *resp.status_mut() = status;
    resp
}

fn url_decode(s: &str) -> String {
    // Minimal decoding for `resource=`: percent escapes and '+' only.
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let h1 = bytes[i + 1];
                let h2 = bytes[i + 2];
                if let (Some(a), Some(b)) = (from_hex(h1), from_hex(h2)) {
                    out.push((a * 16 + b) as char);
                    i += 3;
                } else {
                    out.push('%');
                    i += 1;
                }
            }
            c => {
                out.push(c as char);
                i += 1;
            }
        }
    }
    out
}

fn from_hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod anchor_tests {
    use super::*;

    fn cfg(anchor: Option<&str>) -> ApConfig {
        ApConfig {
            username: "alice".to_string(),
            domain: "example.test".to_string(),
            public_base_url: "https://relay.test".to_string(),
            anchor_actor_url: anchor.map(|s| s.to_string()),
            relay_base_url: Some("https://relay.test".to_string()),
            relay_token: Some("token".to_string()),
            public_key_pem: "key".to_string(),
            also_known_as: vec![],
            p2p_peer_id: None,
            p2p_peer_addrs: vec![],
            display_name: None,
            summary: None,
            icon_url: None,
            icon_media_type: None,
            image_url: None,
            image_media_type: None,
            profile_fields: vec![],
            manually_approves_followers: false,
            published_ms: None,
            blocked_domains: vec![],
            blocked_actors: vec![],
            p2p_cache_ttl_secs: 0,
        }
    }

    #[test]
    fn anchor_moves_identity_but_keeps_transport_on_relay() {
        let actor = build_local_actor(&cfg(Some("https://alice.test")));
        assert_eq!(actor.id, "https://alice.test/users/alice");
        assert_eq!(actor.url.as_deref(), Some("https://alice.test/users/alice"));
        assert_eq!(actor.inbox, "https://relay.test/users/alice/inbox");
        assert_eq!(actor.outbox, "https://relay.test/users/alice/outbox");
        assert_eq!(actor.followers, "https://relay.test/users/alice/followers");
        assert_eq!(
            actor.publicKey.id,
            "https://alice.test/users/alice#main-key"
        );
        assert!(actor
            .also_known_as
            .iter()
            .any(|a| a == "https://relay.test/users/alice"));
    }

    #[test]
    fn without_anchor_the_actor_stays_on_the_relay() {
        let actor = build_local_actor(&cfg(None));
        assert_eq!(actor.id, "https://relay.test/users/alice");
        assert_eq!(actor.inbox, "https://relay.test/users/alice/inbox");
    }

    #[test]
    fn anchor_documents_are_static_and_consistent() {
        let (actor, webfinger) = anchor_documents(&cfg(Some("https://alice.test")));
        assert_eq!(actor["id"], "https://alice.test/users/alice");
        assert_eq!(actor["inbox"], "https://relay.test/users/alice/inbox");
        assert_eq!(webfinger["subject"], "acct:alice@alice.test");
        assert_eq!(
            webfinger["links"][0]["href"],
            "https://alice.test/users/alice"
        );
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

#[cfg(test)]
mod request_origin_tests {
    use super::*;
    #[test]
    fn forwarded_ip_cannot_override_direct_socket_or_p2p_origin() {
        let (mut parts, _) = Request::builder()
            .header("x-forwarded-for", "198.51.100.1, 203.0.113.8")
            .header("x-real-ip", "198.51.100.7")
            .body(Body::empty())
            .unwrap()
            .into_parts();
        assert_eq!(client_ip_from_request(&parts), None);
        parts.extensions.insert(axum::extract::ConnectInfo(
            "192.0.2.4:4444".parse::<std::net::SocketAddr>().unwrap(),
        ));
        assert_eq!(client_ip_from_request(&parts).as_deref(), Some("192.0.2.4"));
        parts
            .extensions
            .remove::<axum::extract::ConnectInfo<std::net::SocketAddr>>();
        parts.extensions.insert(AuthenticatedRelayForward);
        assert_eq!(
            client_ip_from_request(&parts).as_deref(),
            Some("203.0.113.8")
        );
    }
}

// ---- Conference (SFU-lite) -------------------------------------------------

/// Sends conference signals over the signed chat envelope, one per recipient.
pub async fn send_conference_signals(state: &ApState, outbound: Vec<crate::conference::Outbound>) {
    // In order for each recipient, but side by side: somebody who is offline
    // must not hold the offers for the others.
    let mut queues: Vec<(String, Vec<crate::conference::Outbound>)> = Vec::new();
    for signal in outbound {
        match queues.iter_mut().find(|(to, _)| *to == signal.to_actor) {
            Some((_, queue)) => queue.push(signal),
            None => queues.push((signal.to_actor.clone(), vec![signal])),
        }
    }
    futures_util::future::join_all(
        queues
            .into_iter()
            .map(|(_, queue)| send_conference_queue(state, queue)),
    )
    .await;
}

async fn send_conference_queue(state: &ApState, queue: Vec<crate::conference::Outbound>) {
    for signal in queue {
        let thread_id = signal.thread_id.as_str();
        // The room is the call: every signal of it carries the same id, so that
        // a device that rings knows when the call was answered or is over.
        let data = serde_json::json!({
            "call_id": signal.wire.room_id,
            "action": signal.wire.action,
            "to": signal.to_actor,
            "data": signal.wire,
        });
        let payload = chat::ChatPayload {
            op: "call".to_string(),
            text: Some(serde_json::to_string(&data).unwrap_or_default()),
            reply_to: None,
            message_id: Some(signal.wire.room_id.clone()),
            status: None,
            thread_id: Some(thread_id.to_string()),
            attachments: None,
            action: Some(signal.wire.action.clone()),
            targets: Some(vec![signal.to_actor.clone()]),
            members: None,
            title: None,
            reaction: None,
        };
        let envelope_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
        let outcome =
            dispatch_chat_payload_to_members(state, thread_id, &payload, &envelope_id).await;
        if outcome.sent == 0 && outcome.queued == 0 {
            warn!(
                thread=%thread_id,
                action=%signal.wire.action,
                to=%signal.to_actor,
                "conference signal not delivered"
            );
        }
    }
}

#[derive(serde::Deserialize)]
struct ConferenceStartReq {
    thread_id: String,
    #[serde(default)]
    room_id: Option<String>,
    #[serde(default)]
    host_peer_id: Option<String>,
    #[serde(default)]
    members: Option<Vec<String>>,
    /// `audio` or `video`.
    #[serde(default)]
    media: Option<String>,
}

async fn conference_start_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ConferenceStartReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing thread_id");
    }
    let self_actor = local_actor(state);
    let members = input.members.unwrap_or_else(|| {
        state
            .social
            .list_chat_members(&input.thread_id)
            .unwrap_or_default()
            .into_iter()
            .map(|(actor, _)| actor)
            .collect()
    });
    if !members
        .iter()
        .any(|m| m.trim_end_matches('/') == self_actor.trim_end_matches('/'))
    {
        return simple(StatusCode::FORBIDDEN, "not a member");
    }
    let room_id = input
        .room_id
        .unwrap_or_else(|| format!("urn:fedi3:conference:{}", chat::random_id()));
    match state
        .conference
        .start_host(
            &input.thread_id,
            &room_id,
            input.host_peer_id.as_deref().unwrap_or_default(),
            members,
            input
                .media
                .filter(|media| matches!(media.as_str(), "audio" | "video")),
        )
        .await
    {
        Ok(started) => {
            send_conference_signals_later(state, started.outbound);
            axum::Json(serde_json::json!({
                "ok": true,
                "room_id": started.room_id,
                "offer": started.self_offer,
            }))
            .into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct ConferenceJoinReq {
    thread_id: String,
    room_id: String,
    host_actor: String,
    #[serde(default)]
    host_peer_id: Option<String>,
}

async fn conference_join_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ConferenceJoinReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.thread_id.trim().is_empty()
        || input.room_id.trim().is_empty()
        || input.host_actor.trim().is_empty()
    {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    match state
        .conference
        .join(
            &input.thread_id,
            &input.room_id,
            &input.host_actor,
            input.host_peer_id.as_deref().unwrap_or_default(),
        )
        .await
    {
        Ok(outbound) => {
            let sent = outbound.len();
            send_conference_signals_later(state, outbound);
            axum::Json(serde_json::json!({"ok": true, "sent": sent})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct ConferenceSdpReq {
    sdp: String,
    /// `offer_id` of the state the answer was made for.
    #[serde(default)]
    offer_id: Option<String>,
}

async fn conference_answer_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 1024 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ConferenceSdpReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    match state
        .conference
        .app_answer(&input.sdp, input.offer_id.as_deref())
        .await
    {
        Ok(outbound) => {
            send_conference_signals_later(state, outbound);
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct ConferenceCandidateReq {
    candidate: serde_json::Value,
}

async fn conference_candidate_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ConferenceCandidateReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    match state.conference.app_candidate(input.candidate).await {
        Ok(outbound) => {
            send_conference_signals_later(state, outbound);
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

/// Prepares the recording of a video message and returns the offer for the app.
async fn video_note_start_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match state.notes.start().await {
        Ok(offer) => axum::Json(serde_json::json!({"ok": true, "offer": offer})).into_response(),
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

async fn video_note_answer_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: ConferenceSdpReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    match state.notes.answer(input.sdp).await {
        Ok(candidates) => {
            axum::Json(serde_json::json!({"ok": true, "candidates": candidates})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

/// Ends the recording and returns the file, which is kept nowhere else.
async fn video_note_finish_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match state.notes.finish().await {
        Ok(Some(video)) => ([(http::header::CONTENT_TYPE, "video/webm")], video).into_response(),
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

async fn video_note_cancel_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    state.notes.cancel().await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn conference_leave_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let outbound = state.conference.leave().await;
    send_conference_signals_later(state, outbound);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn conference_state_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    axum::Json(state.conference.state_json().await).into_response()
}

/// Polls the conference: returns the local client's pending ICE candidates and
/// pushes the host's candidates to the participants.
async fn conference_poll_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let connected = chat_query_value(parts.uri.query().unwrap_or(""), "connected") == "1";
    let outbound = state.conference.tick(connected).await;
    send_conference_signals_later(state, outbound);
    let candidates = state.conference.take_app_candidates().await;
    axum::Json(serde_json::json!({
        "ok": true,
        "state": state.conference.state_json().await,
        "candidates": candidates,
    }))
    .into_response()
}

/// Sends the signals without keeping the app waiting: a delivery can take
/// seconds, and the poll of the app must not stop meanwhile.
fn send_conference_signals_later(state: &ApState, outbound: Vec<crate::conference::Outbound>) {
    if outbound.is_empty() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move { send_conference_signals(&state, outbound).await });
}

// ---- Live broadcasts --------------------------------------------------------

/// Sends live signals straight to each target actor. They ride the signed and
/// encrypted chat envelope in the deterministic DM thread of the two actors,
/// but are ephemeral: no thread is required, nothing is queued for retry and
/// nothing is copied to the account's other clients.
pub async fn send_live_signals(state: &ApState, outbound: Vec<crate::live::LiveOutbound>) {
    let self_actor = local_actor(state);
    // Side by side: one unreachable viewer must not delay the others.
    let self_actor = self_actor.as_str();
    let sends = outbound.into_iter().map(|signal| async move {
        let mut pair = vec![
            self_actor.trim_end_matches('/').to_string(),
            signal.to_actor.trim_end_matches('/').to_string(),
        ];
        pair.sort();
        pair.dedup();
        let thread_id = chat_dm_thread_id(&pair);
        let data = serde_json::json!({
            "call_id": format!("urn:fedi3:chat:live:{}", chat::random_id()),
            "action": signal.wire.action,
            "to": signal.to_actor,
            "data": signal.wire,
        });
        let payload = chat::ChatPayload {
            op: "call".to_string(),
            text: Some(serde_json::to_string(&data).unwrap_or_default()),
            reply_to: None,
            message_id: Some(format!("urn:fedi3:chat:live:{}", chat::random_id())),
            status: None,
            thread_id: Some(thread_id.clone()),
            attachments: None,
            action: Some(signal.wire.action.clone()),
            targets: Some(vec![signal.to_actor.clone()]),
            members: None,
            title: None,
            reaction: None,
        };
        let mut sent = send_ephemeral_chat_payload(state, &thread_id, &signal, &payload).await;
        // The end of a live is said once: a lost signal would leave the viewer
        // on a frozen picture until the heartbeat timeout.
        if signal.wire.action == crate::live::ACTION_END {
            for wait_ms in [500, 2000] {
                if sent.is_ok() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
                sent = send_ephemeral_chat_payload(state, &thread_id, &signal, &payload).await;
            }
        }
        if let Err(e) = sent {
            debug!(to=%signal.to_actor, action=%signal.wire.action, error=%e, "live signal not delivered");
        }
    });
    futures_util::future::join_all(sends).await;
}

/// Sends one envelope to the device taking part in the live. Until that
/// device is known the envelope goes to all devices of the actor: only the
/// right one reacts to it, and duplicates are recognized by its id.
async fn send_ephemeral_chat_payload(
    state: &ApState,
    thread_id: &str,
    signal: &crate::live::LiveOutbound,
    payload: &chat::ChatPayload,
) -> anyhow::Result<()> {
    let envelope_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
    let actor = signal.to_actor.as_str();
    if actor.trim_end_matches('/') == local_actor(state) {
        // Linked devices share the chat identity, so our own bundle fits. The
        // public actor URL can be a static domain without a chat endpoint.
        let bundle = chat::build_chat_bundle(state)?;
        let env =
            chat::encrypt_payload_for_bundle(state, &bundle, thread_id, &envelope_id, payload)?;
        let base = state
            .cfg
            .relay_base_url
            .as_deref()
            .map(str::trim)
            .filter(|base| !base.is_empty())
            .unwrap_or(&state.cfg.public_base_url);
        let inbox = format!(
            "{}/users/{}",
            base.trim_end_matches('/'),
            state.cfg.username
        );
        let peers = match &signal.to_peer {
            Some(peer) => vec![peer.clone()],
            None => own_device_peers(state).await,
        };
        return send_to_devices(state, peers, signal.to_peer.is_none(), &inbox, &env).await;
    }
    let mut peers = resolve_actor_peers(state, actor).await?;
    if let Some(known) = signal.to_peer.as_ref().filter(|p| peers.contains(*p)) {
        peers = vec![known.clone()];
    }
    let broadcast = peers.len() > 1;
    let mut last_error = anyhow::anyhow!("no peer for {actor}");
    if broadcast {
        // All devices of an account share its chat identity: one readable
        // bundle is enough to address every one of them.
        for peer_id in &peers {
            let Ok(Some(bundle)) = fetch_chat_bundle(state, peer_id, actor).await else {
                continue;
            };
            if chat::verify_bundle(state, &bundle).await.is_err() {
                continue;
            }
            let env =
                chat::encrypt_payload_for_bundle(state, &bundle, thread_id, &envelope_id, payload)?;
            return send_to_devices(state, peers.clone(), true, actor, &env).await;
        }
        anyhow::bail!("no chat bundle for {actor}");
    }
    for peer_id in peers {
        let bundle = match fetch_chat_bundle(state, &peer_id, actor).await {
            Ok(Some(bundle)) => bundle,
            Ok(None) => continue,
            Err(e) => {
                last_error = e;
                continue;
            }
        };
        if let Err(e) = chat::verify_bundle(state, &bundle).await {
            last_error = e;
            continue;
        }
        let env =
            chat::encrypt_payload_for_bundle(state, &bundle, thread_id, &envelope_id, payload)?;
        match chat::send_envelope_to_peer(state, &peer_id, actor, &env).await {
            Ok(_) => return Ok(()),
            Err(e) => last_error = e,
        }
    }
    Err(last_error)
}

/// Delivers `env` to every peer at once and, with `spool`, to the relay,
/// which hands it to all devices of the account. One success is enough.
async fn send_to_devices(
    state: &ApState,
    mut peers: Vec<String>,
    spool: bool,
    actor: &str,
    env: &chat::ChatEnvelope,
) -> anyhow::Result<()> {
    if spool || peers.is_empty() {
        // An empty peer uses the relay only.
        peers.push(String::new());
    }
    let sends = peers
        .iter()
        .map(|peer| chat::send_envelope_to_peer(state, peer, actor, env));
    let mut last_error = anyhow::anyhow!("no device reachable");
    for result in futures_util::future::join_all(sends).await {
        match result {
            Ok(_) => return Ok(()),
            Err(e) => last_error = e,
        }
    }
    Err(last_error)
}

/// What the account is doing on its devices: a live or a call.
async fn device_activity_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let remote: Vec<Value> = state
        .devices
        .remote()
        .into_iter()
        .map(|(device, activity)| serde_json::json!({"device": device, "activity": activity}))
        .collect();
    axum::Json(serde_json::json!({
        "local": state.devices.local(),
        "remote": remote,
    }))
    .into_response()
}

#[derive(serde::Deserialize)]
struct DeviceActivityReq {
    kind: String,
    id: String,
    #[serde(default)]
    title: String,
    active: bool,
}

/// The app reports its calls here; the core itself follows its lives.
async fn device_activity_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: DeviceActivityReq = match live_json_body(state, req, 4 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let id = input.id.trim();
    if input.kind != crate::device_activity::KIND_CALL || id.is_empty() || id.len() > 200 {
        return simple(StatusCode::BAD_REQUEST, "invalid activity");
    }
    let title: String = input.title.trim().chars().take(120).collect();
    let changed = if input.active {
        let new = state.devices.refresh_local(&input.kind, id, &title);
        state
            .devices
            .local()
            .into_iter()
            .find(|a| new && a.kind == input.kind)
    } else {
        state.devices.end_local(&input.kind, id)
    };
    if let Some(activity) = changed {
        let state = state.clone();
        tokio::spawn(async move { crate::device_activity::announce(&state, &activity).await });
    }
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

/// Stories and reels watched on any device of the account.
async fn stories_seen_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match crate::story_seen::list(&state.social) {
        Ok(items) => axum::Json(serde_json::json!({"items": items})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

#[derive(serde::Deserialize)]
struct StoriesSeenReq {
    ids: Vec<String>,
}

async fn stories_seen_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: StoriesSeenReq = match live_json_body(state, req, 512 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if input.ids.len() > crate::story_seen::MAX_BATCH {
        return simple(StatusCode::BAD_REQUEST, "too many ids");
    }
    match crate::story_seen::mark(state, &input.ids) {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

async fn live_json_body<T: serde::de::DeserializeOwned>(
    state: &ApState,
    req: Request<Body>,
    limit: usize,
) -> Result<T, Response<Body>> {
    let (parts, body) = req.into_parts();
    require_internal(state, &parts.headers)?;
    let bytes = axum::body::to_bytes(body, limit)
        .await
        .map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid body"))?;
    let bytes = if bytes.is_empty() {
        axum::body::Bytes::from_static(b"{}")
    } else {
        bytes
    };
    serde_json::from_slice(&bytes).map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid json"))
}

#[derive(serde::Deserialize)]
struct LiveStartReq {
    #[serde(default)]
    title: String,
    /// Anyone who knows the live id may watch; otherwise followers only.
    #[serde(default)]
    public: bool,
    /// Stream a screen with the camera as a picture-in-picture bubble.
    #[serde(default)]
    screen: bool,
}

async fn live_start_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveStartReq = match live_json_body(state, req, 16 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state
        .live
        .start_with_screen(&input.title, input.public, input.screen)
        .await
    {
        Ok((live_id, offer)) => {
            let announcer = state.clone();
            let stale = crate::device_activity::live_started(state, &live_id, &input.title);
            tokio::spawn(async move {
                crate::device_activity::announce_live(&announcer, stale).await;
            });
            axum::Json(serde_json::json!({
                "ok": true,
                "live_id": live_id,
                "host_actor": local_actor(state),
                "offer": offer,
            }))
            .into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct LiveLayoutReq {
    layout: serde_json::Value,
}

/// Moves, reshapes or hides the camera bubble of the local broadcast.
async fn live_layout_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveLayoutReq = match live_json_body(state, req, 4 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.set_layout(&input.layout).await {
        Ok(layout) => axum::Json(serde_json::json!({"ok": true, "layout": layout})).into_response(),
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

async fn live_stop_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    crate::device_activity::end_live(state).await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(serde::Deserialize)]
struct LiveWatchReq {
    host_actor: String,
    live_id: String,
}

async fn live_watch_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveWatchReq = match live_json_body(state, req, 16 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let host = input.host_actor.trim();
    let live_id = input.live_id.trim();
    if !(host.starts_with("https://") || host.starts_with("http://")) || live_id.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing fields");
    }
    // Announcements name the identity anchor; signals use the relay actor.
    let own = canonical_actor_url(&state.cfg);
    let local = local_actor(state);
    let host = if host == own { local.as_str() } else { host };
    match state.live.watch(host, live_id).await {
        Ok(outbound) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

async fn live_leave_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let outbound = state.live.leave().await;
    send_live_signals(state, outbound).await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(serde::Deserialize)]
struct LiveSdpReq {
    sdp: String,
}

async fn live_answer_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveSdpReq = match live_json_body(state, req, 1024 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.app_answer(&input.sdp).await {
        Ok(outbound) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct LiveCandidateReq {
    candidate: serde_json::Value,
}

async fn live_candidate_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveCandidateReq = match live_json_body(state, req, 64 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.app_candidate(input.candidate).await {
        Ok(outbound) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
struct LiveSendReq {
    text: String,
    #[serde(default)]
    reaction: bool,
}

async fn live_send_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveSendReq = match live_json_body(state, req, 16 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.live.send(&input.text, input.reaction).await {
        Ok(outbound) => {
            send_live_signals(state, outbound).await;
            axum::Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

/// The recording of the last live: parts, their length and size, and the
/// chat, reactions and joins of each part.
async fn live_replay_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let replay = state.live.replay().await.map(|r| r.to_json());
    axum::Json(serde_json::json!({"ok": true, "replay": replay})).into_response()
}

#[derive(serde::Deserialize)]
struct LiveReplayPartReq {
    index: usize,
}

/// The WebM file of one part, for the app to publish it.
async fn live_replay_part_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LiveReplayPartReq = match live_json_body(state, req, 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(replay) = state.live.replay().await else {
        return simple(StatusCode::NOT_FOUND, "no replay");
    };
    let Some(part) = replay
        .recording
        .parts
        .iter()
        .find(|p| p.index == input.index)
    else {
        return simple(StatusCode::NOT_FOUND, "no such part");
    };
    let path = part.path.clone();
    let read = tokio::task::spawn_blocking(move || std::fs::read(path))
        .await
        .ok()
        .and_then(|r| r.ok());
    match read.ok_or(()) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "video/webm"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => simple(StatusCode::NOT_FOUND, "part missing"),
    }
}

async fn live_replay_discard_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    state.live.discard_replay().await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(serde::Deserialize)]
struct LivePollReq {
    #[serde(default)]
    cursor: u64,
}

/// Advances the live (candidates, batched chat, heartbeat) and returns its
/// state with the events after `cursor`.
async fn live_poll_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: LivePollReq = match live_json_body(state, req, 4 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    state.devices.touch_local(crate::device_activity::KIND_LIVE);
    let outbound = state.live.tick().await;
    send_live_signals(state, outbound).await;
    axum::Json(state.live.poll_json(input.cursor).await).into_response()
}

#[cfg(test)]
mod client_token_transport_tests {
    use super::*;

    fn req_from(peer: &str, proto: Option<&str>) -> Request<Body> {
        let mut req = Request::new(Body::empty());
        let addr: std::net::SocketAddr = peer.parse().unwrap();
        req.extensions_mut()
            .insert(axum::extract::ConnectInfo(addr));
        if let Some(p) = proto {
            req.headers_mut()
                .insert("x-forwarded-proto", HeaderValue::from_str(p).unwrap());
        }
        req
    }

    #[test]
    fn client_tokens_need_a_protected_hop() {
        assert!(client_token_transport_ok(&req_from("127.0.0.1:5000", None)));
        assert!(client_token_transport_ok(&req_from("[::1]:5000", None)));
        assert!(!client_token_transport_ok(&req_from(
            "192.0.2.7:5000",
            None
        )));
        assert!(!client_token_transport_ok(&req_from(
            "192.0.2.7:5000",
            Some("http")
        )));
        assert!(client_token_transport_ok(&req_from(
            "192.0.2.7:5000",
            Some("https")
        )));
        let mut tunneled = req_from("192.0.2.7:5000", None);
        tunneled.extensions_mut().insert(AuthenticatedRelayForward);
        assert!(client_token_transport_ok(&tunneled));
        // P2P transports carry no TCP peer address.
        assert!(client_token_transport_ok(&Request::new(Body::empty())));
    }
}

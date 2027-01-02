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
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::Mutex;

use crate::chat;
use crate::chat_delivery;
use crate::delivery::{extract_recipients, is_public_activity, Delivery};
use crate::delivery_queue::{DeliveryQueue, PostDeliveryMode};
use crate::http_retry::send_with_retry_metrics;
use crate::http_sig::{
    build_signing_string, parse_signature_header, read_request_signature,
    require_min_signed_headers, sign_request_rsa_sha256, signature_key_id, verify_date,
    verify_digest, verify_signature_rsa_sha256, KeyResolver,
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

mod actor;
mod anchor;
mod catchup;
mod chat_files;
mod chat_messages;
mod chat_threads;
mod client_access;
mod compat;
mod device_feeds;
mod discovery;
mod followed;
mod follows;
mod identity;
mod inbox;
mod inbox_limits;
mod interaction;
mod live;
mod media;
mod migration;
mod moderation;
pub(crate) mod network_feed;
mod news;
mod notifications;
mod objects;
mod outbox;
mod polls;
mod private_posts;
mod query;
mod ranked;
mod receipts;
mod relays;
mod scheduled;
mod search;
mod server_view;
mod spool;
mod status;
mod thread_replies;
mod timelines;
mod video_notes;
pub(crate) mod views;
mod visual;

use actor::*;
pub use anchor::*;
use catchup::*;
use chat_files::*;
pub use chat_messages::*;
pub(crate) use chat_threads::add_group_members;
use chat_threads::*;
pub(crate) use client_access::*;
pub(crate) use compat::*;
use device_feeds::*;
pub use discovery::*;
use followed::*;
pub(crate) use follows::*;
use identity::*;
pub(crate) use inbox::*;
use inbox_limits::*;
pub(crate) use interaction::*;
use live::*;
use media::*;
use migration::*;
pub use moderation::*;
use news::*;
pub(crate) use notifications::*;
pub(crate) use objects::*;
pub(crate) use outbox::*;
pub(crate) use polls::*;
use private_posts::*;
use query::*;
pub use ranked::RankedFeeds;
use ranked::*;
use receipts::*;
use relays::*;
use scheduled::*;
use search::*;
use spool::*;
use status::*;
use timelines::*;
use video_notes::*;
use views::*;
pub(crate) use visual::*;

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
    /// A second relay where the account name is kept ready (see `relay_standby`).
    pub backup_relay: Option<crate::relay_standby::BackupRelay>,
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
    /// Picture behind the profile page (`account_sync::STYLE`).
    pub background_url: Option<String>,
    pub background_media_type: Option<String>,
    /// How the app draws the profile: color, frame and name (`account_sync::STYLE`).
    pub profile_style: std::collections::BTreeMap<String, String>,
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
    /// Wakes the worker that publishes scheduled posts and the totals of polls.
    pub publisher: Arc<tokio::sync::Notify>,
    /// Orders of the feeds that are open.
    pub ranked: Arc<RankedFeeds>,
    /// How much of the account this device has copied since it started.
    pub sync: Arc<crate::sync_progress::SyncProgress>,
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
            featured_get(state, req, accept).await
        }
        ("GET", p) if p == format!("/users/{}/collections/featuredTags", state.cfg.username) => {
            empty_collection_get(state, req, accept, "featuredTags").await
        }
        ("GET", "/.fedi3/media") => media_p2p_get(state, req).await,
        // Internal UI endpoint: fetch an object already stored in the cache/database.
        // Esempio: `GET /_fedi3/object?url=<urlencoded>`
        ("GET", "/_fedi3/object") => object_get(state, req).await,
        // Anchor documents (static identity decoupled from the relay transport).
        ("GET", "/_fedi3/ap/fetch") => signed_fetch_get(state, req).await,
        ("GET", "/_fedi3/anchor") => anchor_get(state, req),
        ("GET", "/_fedi3/anchor/verify") => anchor_verify_get(state, req).await,
        // Backup relay, reachability of the current one and the published identity.
        ("GET", "/_fedi3/resilience") => crate::relay_standby::status_get(state, req).await,
        // Ciphertext envelope flushed from the relay spool: decrypted here, never by the relay.
        ("POST", "/_fedi3/spool/envelope") => spool_envelope_post(state, req).await,
        ("GET", "/_fedi3/blocks") => blocks_list(state, req).await,
        ("POST", "/_fedi3/blocks") => moderation_post(state, req).await,
        ("GET", "/_fedi3/mutes") => mutes_list(state, req),
        ("POST", "/_fedi3/mutes") => moderation_post(state, req).await,
        ("GET", "/_fedi3/muted_words") => muted_words_list(state, req),
        ("POST", "/_fedi3/muted_words") => moderation_post(state, req).await,
        ("POST", "/_fedi3/report") => moderation_post(state, req).await,
        ("GET", "/_fedi3/audit/recent") => audit_recent(state, req).await,
        // Internal relay/telemetry endpoint: expose minimal peer information.
        ("GET", "/_fedi3/hello") => hello_get(state).await,
        ("GET", "/_fedi3/relays") => relays_list_get(state, req).await,
        ("POST", "/_fedi3/relays") => relays_update_post(state, req).await,
        ("POST", "/_fedi3/relays/refresh") => relays_refresh_post(state, req).await,
        ("POST", "/_fedi3/profile/refresh") => profile_refresh_post(state, req).await,
        ("GET", "/_fedi3/profile/pinned") => profile_pinned_get(state, req).await,
        ("POST", "/_fedi3/profile/pinned") => profile_pinned_post(state, req).await,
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
        ("GET", "/_fedi3/timeline/catchup") => catchup_get(state, req).await,
        ("POST", "/_fedi3/timeline/catchup/seen") => catchup_seen(state, req),
        ("GET", "/_fedi3/timeline/unified") => timeline_unified(state, req).await,
        ("GET", "/_fedi3/timeline/federated") => timeline_federated(state, req).await,
        ("GET", "/_fedi3/timeline/dht") => global_timeline(state, req).await,
        ("GET", "/_fedi3/timeline/discover") => discover_timeline(state, req).await,
        ("GET", "/_fedi3/timeline/tag") => timeline_tag(state, req).await,
        ("GET", "/_fedi3/timeline/list") => timeline_list(state, req).await,
        // Followed hashtags and lists of accounts (internal).
        ("GET", "/_fedi3/feeds") => feeds_get(state, req),
        ("POST", "/_fedi3/feeds/tags") => feeds_tags_post(state, req).await,
        ("POST", "/_fedi3/feeds/lists") => feeds_lists_post(state, req).await,
        ("GET", "/_fedi3/feeds/lists/members") => feeds_list_members_get(state, req),
        ("POST", "/_fedi3/feeds/lists/members") => feeds_list_members_post(state, req).await,
        // News reader (internal).
        ("GET", "/_fedi3/news") => news_get(state, req),
        ("POST", "/_fedi3/news/feeds/add") => news_feed_add(state, req).await,
        ("POST", "/_fedi3/news/feeds") => news_feed_post(state, req).await,
        ("POST", "/_fedi3/news/folders") => news_folder_post(state, req).await,
        ("GET", "/_fedi3/news/items") => news_items_get(state, req),
        ("GET", "/_fedi3/news/item") => news_item_get(state, req),
        ("POST", "/_fedi3/news/marks") => news_mark_post(state, req).await,
        ("POST", "/_fedi3/news/read") => news_read_post(state, req).await,
        ("POST", "/_fedi3/news/refresh") => news_refresh_post(state, req).await,
        ("POST", "/_fedi3/news/import") => news_import_post(state, req).await,
        ("GET", "/_fedi3/news/export") => news_export_get(state, req),
        ("GET", "/_fedi3/note/replies") => note_replies_get(state, req).await,
        ("GET", "/_fedi3/search/notes") => search_notes(state, req).await,
        ("GET", "/_fedi3/search/users") => search_users(state, req).await,
        ("GET", "/_fedi3/search/hashtags") => search_hashtags(state, req).await,
        ("GET", "/_fedi3/trending/hashtags") => trending_hashtags(state, req).await,
        ("GET", "/_fedi3/profile/activities") => profile_activities(state, req).await,
        ("POST", "/_fedi3/profile/hydrate") => profile_hydrate(state, req).await,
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
            axum::Json(serde_json::json!({"profile":crate::account_sync::shown_profile(state),"cursor":cursor,"last_ok":state.social.get_local_meta("account_sync_last_ok").ok().flatten(),"error":state.social.get_local_meta("account_sync_error").ok().flatten()})).into_response()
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
        // Posts for friends and private communities (internal).
        ("GET", "/_fedi3/private/friends") => private_friends_get(state, req).await,
        ("POST", "/_fedi3/private/friends") => private_friends_post(state, req).await,
        ("POST", "/_fedi3/private/friends/leave") => private_friends_leave_post(state, req).await,
        ("GET", "/_fedi3/private/communities") => private_communities_get(state, req).await,
        ("POST", "/_fedi3/private/communities") => private_communities_post(state, req).await,
        ("POST", "/_fedi3/private/post") => private_post_post(state, req).await,
        ("GET", "/_fedi3/private/feed") => private_feed_get(state, req).await,
        ("GET", "/_fedi3/private/replies") => private_replies_get(state, req).await,
        ("GET", "/_fedi3/private/unread") => private_unread_get(state, req).await,
        ("POST", "/_fedi3/private/seen") => private_seen_post(state, req).await,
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
        ("POST", "/_fedi3/chat/typing") => chat_typing_post(state, req).await,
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
        ("POST", "/_fedi3/chat/video-note/record") => video_note_record_post(state, req).await,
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
        ("GET", "/_fedi3/views") => views_get(state, req).await,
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
        ("POST", "/_fedi3/chat/thread/invite") => chat_thread_invite_post(state, req).await,
        ("POST", "/_fedi3/chat/thread/clear") => chat_thread_clear_post(state, req).await,
        ("POST", "/_fedi3/chat/thread/join") => chat_thread_join_post(state, req).await,
        ("POST", "/_fedi3/polls/vote") => poll_vote_post(state, req).await,
        ("POST", "/_fedi3/posts/refresh") => thread_replies::posts_refresh(state, req).await,
        ("POST", "/_fedi3/polls/refresh") => poll_refresh_post(state, req).await,
        ("GET", "/_fedi3/scheduled") => scheduled_get(state, req).await,
        ("POST", "/_fedi3/scheduled") => scheduled_post(state, req).await,
        ("POST", "/_fedi3/scheduled/update") => scheduled_update_post(state, req).await,
        ("POST", "/_fedi3/scheduled/delete") => scheduled_delete_post(state, req).await,
        ("POST", "/_fedi3/scheduled/publish") => scheduled_publish_post(state, req).await,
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
        ("GET", "/_fedi3/sync/initial") => {
            if let Err(resp) = require_internal(state, req.headers()) {
                return resp;
            }
            axum::Json(crate::sync_progress::status(state)).into_response()
        }
        // This device was just linked: what happened so far is history, not news.
        ("POST", "/_fedi3/sync/initial") => {
            if let Err(resp) = require_internal(state, req.headers()) {
                return resp;
            }
            match crate::notifications::silence_past(&state.social) {
                Ok(()) => axum::Json(crate::sync_progress::status(state)).into_response(),
                Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("initial sync: {e}")),
            }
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
            let extended = parts
                .uri
                .query()
                .unwrap_or("")
                .split('&')
                .any(|q| q == "ext=1");
            match crate::account_sync::peer_page(state, offset, notifications, key_id, extended) {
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
    let pages = query_number::<usize>(query, "pages")
        .unwrap_or(6)
        .clamp(1, 40);
    let items_per_actor = query_number::<usize>(query, "items")
        .unwrap_or(200)
        .clamp(20, 2000);

    let st = state.clone();
    tokio::spawn(async move {
        let _ = crate::legacy_sync::run_legacy_sync_now(&st, pages, items_per_actor).await;
    });
    let st = state.clone();
    tokio::spawn(async move {
        network_feed::sync_if_due(&st).await;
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

    object_response(state, &parts.headers, &object_url).await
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
async fn object_response(state: &ApState, headers: &HeaderMap, object_url: &str) -> Response<Body> {
    let mut bytes = match state.social.get_object_json(object_url) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return simple(StatusCode::NOT_FOUND, "not found"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let mut object = serde_json::from_slice::<Value>(&bytes).ok();
    if !is_internal(state, headers) {
        let requester = signature_requester_actor(state, headers).await;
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
        if let Some(object) = object.as_mut() {
            let bare = object.get("@context").is_none();
            add_context(object);
            if add_totals(state, object) || bare {
                bytes = serde_json::to_vec(object).unwrap_or(bytes);
            }
        }
    } else if let Some(object) = object.as_mut().filter(|o| o["type"] == "Question") {
        show_own_votes(state, object);
        bytes = serde_json::to_vec(object).unwrap_or(bytes);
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

/// Seconds a request spent in a spool or mailbox: they extend the accepted Date skew.
/// The core adds it to the requests it takes out of one, and nothing in a request that
/// comes from outside can set it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WaitedSecs(pub(crate) u64);
const MAX_SPOOL_SKEW_SECS: u64 = 7 * 24 * 3600;

fn effective_max_date_skew(state: &ApState, parts: &http::request::Parts) -> Duration {
    let waited = parts.extensions.get::<WaitedSecs>().map_or(0, |w| w.0);
    state.max_date_skew + Duration::from_secs(waited.min(MAX_SPOOL_SKEW_SECS))
}

/// The scheme of this account's public address: requests come through the relay without it.
fn public_scheme(state: &ApState) -> &str {
    let base = state.cfg.public_base_url.as_str();
    base.split_once("://").map_or("https", |(scheme, _)| scheme)
}

async fn verify_signature_if_present(
    state: &ApState,
    parts: &http::request::Parts,
) -> Result<(), Response<Body>> {
    // For GET requests, Signature is optional in the wild.
    if !parts.headers.contains_key("signature") {
        return Ok(());
    }
    let sig = read_request_signature(
        &parts.method,
        &parts.uri,
        &parts.headers,
        public_scheme(state),
        None,
        effective_max_date_skew(state, parts),
    )
    .map_err(|(_, answer)| simple(StatusCode::UNAUTHORIZED, &answer))?;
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
        verify_signature_rsa_sha256(&summary.public_key_pem, &sig.signing_string, &sig.signature)
    {
        return Err(simple(
            StatusCode::UNAUTHORIZED,
            &format!("signature invalid: {e}"),
        ));
    }
    Ok(())
}

/// H-39: best-effort requester actor from a (already verified) HTTP Signature keyId.
async fn signature_requester_actor(state: &ApState, headers: &HeaderMap) -> Option<String> {
    // The method and the address do not matter to know which key signed.
    let key_id = signature_key_id(&Method::GET, &Uri::from_static("/"), headers)?;
    // The verification has just read this key: the answer comes from memory.
    let summary = state
        .key_resolver
        .resolve_actor_summary_for_key_id(&key_id)
        .await
        .ok()?;
    Some(summary.actor_url.trim_end_matches('/').to_string())
}

/// Object cache for the app, and for peers that ask over P2P.
async fn object_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    let object_url = query_text(parts.uri.query().unwrap_or(""), "url").unwrap_or_default();

    if object_url.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing url");
    }
    if !is_internal(state, &parts.headers) {
        if let Err(resp) = verify_signature_if_present(state, &parts).await {
            return resp;
        }
    } else if query_text(parts.uri.query().unwrap_or(""), "net").as_deref() == Some("1") {
        return post_or_reason(state, &parts.headers, &object_url).await;
    }
    object_response(state, &parts.headers, &object_url).await
}

/// A post for the app, read from its server when this device does not hold it. The request
/// is signed: many servers answer nothing to one that is not. 404 says that the post is
/// deleted or not for this account, 502 that its server gives no answer now.
async fn post_or_reason(state: &ApState, headers: &HeaderMap, url: &str) -> Response<Body> {
    use objects::MissingPost;
    const TIMEOUT: Duration = Duration::from_secs(12);

    let found = tokio::time::timeout(TIMEOUT, objects::look_up_post(state, url))
        .await
        .unwrap_or(Err(MissingPost::Unanswered));
    match found {
        // From the store, which adds what only this account sees, and with the numbers and the
        // posts around it, as in a timeline.
        Ok(post) => {
            let response =
                object_response(state, headers, post["id"].as_str().unwrap_or(url)).await;
            if response.status() != StatusCode::OK {
                return response;
            }
            axum::Json(objects::hydrate_post(state, post)).into_response()
        }
        Err(MissingPost::Hidden) => simple(StatusCode::NOT_FOUND, "deleted or not visible"),
        Err(MissingPost::Unanswered) => simple(StatusCode::BAD_GATEWAY, "server does not answer"),
    }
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

/// Sends the current actor to the followers (`Update`).
pub(crate) async fn announce_profile(state: &ApState) -> anyhow::Result<u64> {
    send_profile_update(state).await
}

pub(crate) fn is_internal_request(state: &ApState, headers: &http::HeaderMap) -> bool {
    if is_internal(state, headers) {
        return true;
    }
    state.net.auth_failure();
    false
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

#[derive(Debug, serde::Deserialize)]
struct ChatCallSignalReq {
    thread_id: String,
    call_id: String,
    action: String,
    to: Option<String>,
    data: Option<serde_json::Value>,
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
        emojis: None,
        link_preview: None,
    };
    let envelope_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
    // On its own: the app stops waiting after some seconds, and the signal of a phone whose
    // network is just coming back must still leave or be queued.
    let delivery = {
        let (state, thread_id) = (state.clone(), input.thread_id.clone());
        tokio::spawn(async move {
            chat_delivery::dispatch_to_thread(&state, &thread_id, &payload, &envelope_id).await
        })
    };
    let Ok(outcome) = delivery.await else {
        return simple(StatusCode::INTERNAL_SERVER_ERROR, "call signal not sent");
    };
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

pub(crate) fn local_actor(state: &ApState) -> String {
    format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    )
    .trim_end_matches('/')
    .to_string()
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

fn simple(status: StatusCode, msg: &str) -> Response<Body> {
    let mut resp = Response::new(Body::from(msg.to_string()));
    *resp.status_mut() = status;
    resp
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
            backup_relay: None,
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
            background_url: None,
            background_media_type: None,
            profile_style: Default::default(),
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
            emojis: None,
            link_preview: None,
        };
        let envelope_id = format!("urn:fedi3:chat:msg:{}", chat::random_id());
        let outcome =
            chat_delivery::dispatch_to_thread(state, thread_id, &payload, &envelope_id).await;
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
            emojis: None,
            link_preview: None,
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
    let mut peers = chat_delivery::resolve_actor_peers(state, actor).await?;
    if let Some(known) = signal.to_peer.as_ref().filter(|p| peers.contains(*p)) {
        peers = vec![known.clone()];
    }
    let broadcast = peers.len() > 1;
    let mut last_error = anyhow::anyhow!("no peer for {actor}");
    if broadcast {
        // All devices of an account share its chat identity: one readable
        // bundle is enough to address every one of them.
        for peer_id in &peers {
            let sealed =
                chat_delivery::seal(state, peer_id, actor, thread_id, payload, &envelope_id).await;
            let Ok(env) = sealed else {
                continue;
            };
            return send_to_devices(state, peers.clone(), true, actor, &env).await;
        }
        anyhow::bail!("no chat bundle for {actor}");
    }
    for peer_id in peers {
        let sent = async {
            let env = chat_delivery::seal(state, &peer_id, actor, thread_id, payload, &envelope_id)
                .await?;
            chat::send_envelope_to_peer(state, &peer_id, actor, &env).await
        };
        match sent.await {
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

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use anyhow::Result;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, OriginalUri, Path, Query, RawQuery, State,
    },
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode},
    middleware::{from_fn, from_fn_with_state, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{any, get, post, put},
    Router,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use bytes::Bytes;
use deadpool::managed::QueueMode;
use deadpool_postgres::{ManagerConfig, Pool, PoolConfig, RecyclingMethod, Runtime, Timeouts};
use fedi3_protocol::{RelayHttpRequest, RelayHttpResponse};
use futures_util::{SinkExt, StreamExt};
use http::header;
use httpdate::parse_http_date;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::future::Future;
use std::net::IpAddr;
use std::sync::OnceLock;
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::Path as FsPath,
    path::PathBuf,
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use tokio::sync::RwLock as TokioRwLock;
use tokio::sync::{mpsc, oneshot, RwLock, Semaphore};
use tokio_postgres::types::ToSql;
use tokio_postgres::{NoTls, Row};
use tokio_util::sync::CancellationToken;
use tower_http::trace::TraceLayer;
use tracing::{debug, error, info, info_span, warn};

use ed25519_dalek::{Signer as _, Verifier as _};
use rusqlite::{params, Connection, OptionalExtension};
use subtle::ConstantTimeEq;

mod account_sync;
mod accounts;
mod admin;
mod admin_api;
mod admin_logs;
mod admin_panel;
mod admin_session;
mod admin_settings;
mod admin_stats;
mod auth;
mod client_ip;
mod config;
mod db;
mod db_conn;
mod db_dispatch;
mod db_migrations;
#[cfg(test)]
mod db_tests;
mod device_sync;
mod discovery;
mod fetch;
mod forward;
mod http_signature;
mod landing;
mod live;
mod media;
mod media_store;
mod meili;
mod middleware;
mod moves;
#[cfg(test)]
mod network_tests;
mod note_visibility;
mod notes;
mod operations;
mod origin;
mod outbox_index;
mod pairing;
mod rate_limit;
mod receipt_db;
mod receipts;
mod relay_sync;
mod reports;
mod search;
mod shared_inbox;
mod spool_db;
mod spool_delivery;
mod spool_pull;
mod sql;
mod telemetry;
#[cfg(test)]
mod tests;
mod tunnel;
mod webrtc;

use accounts::*;
use admin::*;
use auth::*;
use client_ip::*;
use config::*;
use db_conn::*;
use db_dispatch::DbDispatch;
use db_migrations::*;
use discovery::*;
use fetch::*;
use forward::*;
use http_signature::*;
use live::*;
use media::*;
use meili::*;
use middleware::*;
use moves::*;
use notes::*;
use origin::*;
use pairing::*;
use rate_limit::*;
use relay_sync::*;
use search::*;
use shared_inbox::*;
use telemetry::*;
use tunnel::*;
use webrtc::*;

static REQ_ID: AtomicU64 = AtomicU64::new(1);
static TUNNEL_CONN_ID: AtomicU64 = AtomicU64::new(1);
static STARTED_AT: OnceLock<Instant> = OnceLock::new();
// Aggregate counters for the public live page. They are process-wide, reset on
// restart and never per-user, so the landing page can show real traffic without
// exposing anything about a single account.
static FORWARD_REQUESTS: AtomicU64 = AtomicU64::new(0);
static TUNNEL_REQUEST_BYTES: AtomicU64 = AtomicU64::new(0);
static TUNNEL_RESPONSE_BYTES: AtomicU64 = AtomicU64::new(0);
static FETCH_REQUESTS: AtomicU64 = AtomicU64::new(0);
static FETCH_BYTES: AtomicU64 = AtomicU64::new(0);
const DB_BATCH_DELETE_MAX: usize = 500;
/// Current relay schema version. Bumped by every numbered migration.
const SCHEMA_VERSION: i64 = 2;

fn next_request_id() -> String {
    let id = REQ_ID.fetch_add(1, Ordering::Relaxed);
    format!("req-{id}")
}

#[derive(Debug, Clone)]
struct RelayBlockRow {
    kind: String,
    value: String,
    reason: Option<String>,
    expires_at_ms: Option<i64>,
    created_at_ms: i64,
}

struct SpoolItem {
    id: i64,
    attempts: i64,
    method: String,
    path: String,
    query: String,
    headers_json: String,
    body_b64: String,
    created_at_ms: i64,
}

#[derive(Debug, PartialEq, Eq)]
enum MediaReservation {
    Reserved,
    QuotaExceeded,
    UserUnavailable,
}

#[derive(Debug, Clone)]
struct MediaItem {
    id: String,
    username: String,
    backend: String,
    storage_key: String,
    media_type: String,
    size: i64,
    created_at_ms: i64,
}

#[derive(Debug, Clone)]
struct CollectionPage<T> {
    total: u64,
    items: Vec<T>,
    next: Option<String>,
}

#[derive(Clone)]
struct AppState {
    shutdown: CancellationToken,
    tunnels: Arc<RwLock<HashMap<String, TunnelHandle>>>,
    tunnel_connections: Arc<RwLock<HashMap<u64, RegisteredTunnel>>>,
    inflight_per_user: Arc<RwLock<HashMap<String, Arc<Semaphore>>>>,
    peer_hello: Arc<RwLock<HashMap<String, PeerHello>>>,
    peer_sessions: Arc<RwLock<HashMap<u64, PeerSession>>>,
    cfg: RelayConfig,
    db: Arc<DbDispatch>,
    limiter: Arc<RateLimiter>,
    push_tasks: Arc<Semaphore>,
    account_events: Arc<device_sync::AccountEvents>,
    signers: Arc<fetch::SignerDocuments>,
    outbox_reads: Arc<outbox_index::OutboxReads>,
    spool_flush_locks: Arc<Mutex<HashMap<String, std::sync::Weak<Semaphore>>>>,
    spool_worker_limit: Arc<Semaphore>,
    spool_sessions: Arc<Mutex<HashMap<u64, spool_pull::Session>>>,
    http: reqwest::Client,
    search: Option<Arc<MeiliSearch>>,
    meili_indexer: Option<Arc<MeiliIndexer>>,
    search_cache: Option<Arc<SearchCache>>,
    media_cfg: media_store::MediaConfig,
    media_backend: Arc<dyn media_store::MediaBackend>,
}

#[derive(Clone)]
struct Db {
    driver: DbDriver,
    path: PathBuf,
    db_url: Option<String>,
    db_synchronous: String,
    db_cache_kb: i64,
    db_busy_timeout_ms: u64,
    pg_pool_max_size: usize,
    pg_pool_wait_ms: Option<u64>,
    pg_pool_create_timeout_ms: Option<u64>,
    pg_pool_recycle_timeout_ms: Option<u64>,
    pg_pool_queue_mode: QueueMode,
    pg_init_retries: usize,
    pg_init_backoff_ms: u64,
    pg_pool: OnceLock<Pool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DbDriver {
    Sqlite,
    Postgres,
}

#[tokio::main]
async fn main() {
    let _ = STARTED_AT.set(Instant::now());
    // Offers X25519MLKEM768 first on outbound HTTPS.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    admin_logs::init();

    let mut cfg = load_config().unwrap_or_else(|e| {
        eprintln!("fedi3_relay config error: {e:#}");
        std::process::exit(2);
    });
    let db_path = std::env::var("FEDI3_RELAY_DB").unwrap_or_else(|_| "fedi3_relay.db".to_string());
    let db = Db {
        driver: cfg.db_driver,
        path: PathBuf::from(db_path),
        db_url: cfg.db_url.clone(),
        db_synchronous: cfg.db_synchronous.clone(),
        db_cache_kb: cfg.db_cache_kb,
        db_busy_timeout_ms: cfg.db_busy_timeout_ms,
        pg_pool_max_size: cfg.pg_pool_max_size,
        pg_pool_wait_ms: cfg.pg_pool_wait_ms,
        pg_pool_create_timeout_ms: cfg.pg_pool_create_timeout_ms,
        pg_pool_recycle_timeout_ms: cfg.pg_pool_recycle_timeout_ms,
        pg_pool_queue_mode: cfg.pg_pool_queue_mode,
        pg_init_retries: cfg.pg_init_retries,
        pg_init_backoff_ms: cfg.pg_init_backoff_ms,
        pg_pool: OnceLock::new(),
    };
    let db = tokio::task::spawn_blocking(move || {
        db.init()?;
        Ok::<_, anyhow::Error>(db)
    })
    .await
    .expect("DB init task")
    .expect("db init");
    let http = fedi3_protocol::net::guard_client(
        reqwest::Client::builder(),
        cfg.allow_private_remote_fetch,
    )
    .timeout(Duration::from_secs(cfg.http_timeout_secs))
    .connect_timeout(Duration::from_secs(cfg.http_connect_timeout_secs))
    .pool_idle_timeout(Duration::from_secs(cfg.http_pool_idle_timeout_secs))
    .pool_max_idle_per_host(cfg.http_pool_max_idle_per_host)
    .redirect(peer_fetch_redirect_policy(cfg.allow_private_remote_fetch))
    .build()
    .expect("http client init");
    if cfg.seed_relays.is_empty() {
        let seeds = fetch_directory_seeds(&http, cfg.public_url.as_deref()).await;
        if !seeds.is_empty() {
            info!("relay directory: discovered {} seed relays", seeds.len());
            cfg.seed_relays = seeds;
        }
    }
    let media_cfg = media_store::MediaConfig {
        backend: cfg.media_backend.clone(),
        local_dir: cfg.media_dir.clone(),
        webdav_base_url: cfg.media_webdav_base_url.clone(),
        webdav_username: cfg.media_webdav_username.clone(),
        webdav_password: cfg.media_webdav_password.clone(),
        webdav_bearer_token: cfg.media_webdav_bearer_token.clone(),
        s3_region: cfg.media_s3_region.clone(),
        s3_bucket: cfg.media_s3_bucket.clone(),
        s3_endpoint: cfg.media_s3_endpoint.clone(),
        s3_access_key: cfg.media_s3_access_key.clone(),
        s3_secret_key: cfg.media_s3_secret_key.clone(),
        s3_path_style: cfg.media_s3_path_style,
    };
    let storage_http = reqwest::Client::builder()
        .timeout(Duration::from_secs(cfg.http_timeout_secs))
        .connect_timeout(Duration::from_secs(cfg.http_connect_timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("storage HTTP client");
    let media_backend = media_store::build_media_backend(&media_cfg, storage_http)
        .await
        .expect("media backend init");
    let search = build_meili(&cfg, &http).await;
    let meili_indexer = search.as_ref().map(|search| {
        Arc::new(MeiliIndexer::new(
            search.clone(),
            cfg.meili_batch_max,
            cfg.meili_flush_ms,
            cfg.meili_queue_max,
        ))
    });
    let search_cache = if cfg.search_cache_ttl_secs == 0 || cfg.search_cache_max_entries == 0 {
        None
    } else {
        Some(Arc::new(SearchCache::new(
            cfg.search_cache_ttl_secs,
            cfg.search_cache_max_entries,
        )))
    };

    let limiter = Arc::new(
        RateLimiter::new(
            cfg.noisy_backoff_base_secs,
            cfg.noisy_backoff_max_secs,
            cfg.redis_url.clone(),
            cfg.redis_prefix.clone(),
            cfg.redis_pool_size,
        )
        .await,
    );

    let state = AppState {
        shutdown: CancellationToken::new(),
        tunnels: Arc::new(RwLock::new(HashMap::new())),
        tunnel_connections: Arc::new(RwLock::new(HashMap::new())),
        inflight_per_user: Arc::new(RwLock::new(HashMap::new())),
        peer_hello: Arc::new(RwLock::new(HashMap::new())),
        peer_sessions: Arc::new(RwLock::new(HashMap::new())),
        cfg,
        db: Arc::new(DbDispatch::new(db)),
        limiter,
        push_tasks: Arc::new(Semaphore::new(8)),
        account_events: Default::default(),
        signers: Default::default(),
        outbox_reads: Default::default(),
        spool_flush_locks: Arc::new(Mutex::new(HashMap::new())),
        spool_worker_limit: Arc::new(Semaphore::new(4)),
        spool_sessions: Arc::new(Mutex::new(HashMap::new())),
        http,
        search,
        meili_indexer,
        search_cache,
        media_cfg,
        media_backend: Arc::from(media_backend),
    };

    let addr = state.cfg.bind;
    let base_domain = state.cfg.base_domain.clone();
    let max_body = state.cfg.max_body_bytes;

    // Relay mesh: periodically learn which users live on peer relays so that requests
    // addressed to a user hosted elsewhere can be routed to their home relay.
    {
        let peer_state = state.clone();
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(Duration::from_secs(peer_state.cfg.peer_sync_secs.max(5)));
            loop {
                interval.tick().await;
                sync_peer_users(&peer_state).await;
            }
        });
    }

    tokio::spawn(operations::retry_push_worker(state.clone()));
    admin_settings::load(&state).await;
    tokio::spawn(admin_stats::sample_forever(state.clone()));
    let purge_state = state.clone();
    tokio::spawn(async move {
        if let Err(e) = note_visibility::purge_private_notes(&purge_state).await {
            error!("private note cleanup failed, it runs again at the next start: {e:#}");
        }
    });
    let cleanup_state = state.clone();
    let spool_delivered_keep_days = cleanup_state.cfg.spool_delivered_keep_days;
    let webrtc_ttl_secs = cleanup_state.cfg.webrtc_signal_ttl_secs;
    let peer_directory_ttl_days = cleanup_state.cfg.peer_directory_ttl_days;
    tokio::spawn(async move {
        // Earlier versions stored the online status of contacts among the messages.
        match cleanup_state.db.purge_spooled_presence().await {
            Ok(0) => {}
            Ok(removed) => info!(removed, "removed stored presence from the chat spool"),
            Err(e) => error!("stored presence cleanup failed: {e}"),
        }
        let mut interval = tokio::time::interval(Duration::from_secs(
            cleanup_state
                .cfg
                .webrtc_signal_cleanup_interval_secs
                .max(10),
        ));
        loop {
            interval.tick().await;
            if let Err(e) =
                cleanup_pending_media_uploads(&cleanup_state, now_ms() - 15 * 60 * 1000).await
            {
                error!("pending media cleanup failed: {e:#}");
            }
            let db = cleanup_state.db.clone();
            if let Err(e) = db.prune_forward_receipts(receipts::ttl()).await {
                error!("forward receipts cleanup failed: {e}");
            }
            match db.cleanup_spool(spool_delivered_keep_days).await {
                Ok(0) => {}
                Ok(deleted) => info!("spool cleanup: {deleted} delivered requests deleted"),
                Err(e) => error!("spool cleanup failed: {e}"),
            }
            if let Err(e) = db
                .prune_chat_spool(now_ms() - CHAT_SPOOL_RETENTION_MS)
                .await
            {
                error!("chat spool cleanup failed: {e}");
            }
            if let Err(e) = db.prune_pair_sessions(now_ms()).await {
                error!("pair session cleanup failed: {e}");
            }
            if let Err(e) = db
                .cleanup_move_notices(cleanup_state.cfg.move_notice_ttl_secs)
                .await
            {
                error!("move_notices cleanup failed: {e}");
            }
            if let Err(e) = db.cleanup_webrtc_signals(webrtc_ttl_secs).await {
                error!("webrtc signals cleanup failed: {e}");
            }
            if peer_directory_ttl_days > 0 {
                if let Err(e) = db.cleanup_peer_directory(peer_directory_ttl_days).await {
                    error!("peer_directory cleanup failed: {e}");
                }
            }
            // Retention for the append-only registry/audit/note tables (M-02 / RD-05).
            for (label, result) in [
                (
                    "admin_audit",
                    db.cleanup_admin_audit(cleanup_state.cfg.admin_audit_ttl_secs)
                        .await,
                ),
                ("relay_notes", {
                    let removed = db
                        .cleanup_relay_notes(cleanup_state.cfg.relay_notes_ttl_secs)
                        .await;
                    if !matches!(removed, Ok(0)) {
                        // Posts still in an outbox go back into the index.
                        cleanup_state.outbox_reads.clear();
                    }
                    removed
                }),
                ("relay_note_tombstones", {
                    let ttl = cleanup_state.cfg.relay_notes_ttl_secs;
                    db.run(move |db| db.cleanup_note_tombstones(ttl)).await
                }),
                (
                    "peer_registry",
                    db.cleanup_peer_registry(cleanup_state.cfg.peer_registry_ttl_secs)
                        .await,
                ),
                (
                    "relay_registry",
                    db.cleanup_relay_registry(cleanup_state.cfg.relay_registry_ttl_secs)
                        .await,
                ),
                (
                    "relay_user_directory",
                    db.cleanup_relay_user_directory(
                        cleanup_state.cfg.relay_user_directory_ttl_secs,
                    )
                    .await,
                ),
                (
                    "inbox_dedupe",
                    db.cleanup_inbox_dedupe(cleanup_state.cfg.inbox_dedupe_ttl_secs)
                        .await,
                ),
            ] {
                if let Err(e) = result {
                    error!("{label} cleanup failed: {e}");
                }
            }
        }
    });

    // Periodic move_notice fanout with retry/backoff.
    let fanout_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(
            fanout_state.cfg.move_notice_fanout_interval_secs.max(10),
        ));
        loop {
            interval.tick().await;
            if let Err(e) = fanout_pending_move_notices(&fanout_state).await {
                error!("move_notice fanout worker failed: {e:#}");
            }
        }
    });

    let index_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(
            index_state.cfg.outbox_index_interval_secs.max(30),
        ));
        loop {
            interval.tick().await;
            if let Err(e) = outbox_index::run_once(&index_state).await {
                error!("outbox indexer failed: {e:#}");
            }
        }
    });

    let relay_sync_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(
            relay_sync_state.cfg.relay_sync_interval_secs.max(30),
        ));
        loop {
            interval.tick().await;
            sync_relays_once(&relay_sync_state).await;
        }
    });

    let app = Router::new()
        .route("/", any(landing::root))
        .route("/it", any(landing::root_it))
        .route("/en", get(landing::root_en))
        .route("/assets/landing/:name", get(landing::asset))
        .route("/invite/:user", get(landing::invite))
        .route("/tunnel/:user", get(tunnel_ws))
        .route("/register", post(register))
        .route("/_fedi3/relay/push-config", get(operations::push_config))
        .route("/_fedi3/relay/forward-log", get(receipts::public_log))
        .route("/_fedi3/relay/receipts/:user", get(receipts::user_receipts))
        .route("/_fedi3/relay/directory", get(operations::relay_directory))
        .route("/transparency", get(operations::transparency_page))
        .route(
            "/_fedi3/relay/transparency",
            get(operations::transparency_json),
        )
        .route(
            "/_fedi3/relay/push/:user",
            put(operations::push_register)
                .delete(operations::push_unregister)
                .get(operations::push_status)
                .layer(axum::extract::DefaultBodyLimit::max(8192)),
        )
        .route("/_fedi3/relay/turn/:user", get(operations::turn_pool))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/.well-known/host-meta", get(host_meta))
        .route("/.well-known/nodeinfo", get(nodeinfo_links))
        .route("/nodeinfo/2.0", get(nodeinfo_2))
        .route("/.well-known/webfinger", get(webfinger))
        .route("/inbox", post(shared_inbox))
        .route("/_fedi3/relay/users", get(relay_user_directory))
        .route("/_fedi3/relay/user_blocks/:user", put(user_blocks_put))
        .route(
            "/_fedi3/relay/reports/:user",
            post(reports::create).layer(axum::extract::DefaultBodyLimit::max(64 * 1024)),
        )
        .route("/admin/reports", get(reports::admin_list))
        .route("/admin/reports/:id/resolve", post(reports::admin_resolve))
        .route(
            "/admin/peers",
            get(admin_list_peers)
                .post(admin_add_peer)
                .delete(admin_delete_peer),
        )
        .route(
            "/admin/blocks",
            get(admin_list_blocks)
                .post(admin_add_block)
                .delete(admin_delete_block),
        )
        .route("/admin", get(admin_panel::page))
        .route("/admin/", get(admin_panel::page))
        .route("/admin/assets/:name", get(admin_panel::asset))
        .route(
            "/admin/session",
            post(admin_session::login).delete(admin_session::logout),
        )
        .route("/admin/overview", get(admin_api::overview))
        .route("/admin/analytics", get(admin_stats::analytics))
        .route("/admin/diagnostics", get(admin_api::diagnostics))
        .route("/admin/logs", get(admin_logs::list))
        .route("/admin/logs/level", put(admin_logs::set_level))
        .route(
            "/admin/settings",
            get(admin_settings::get_settings).put(admin_settings::put_settings),
        )
        .route("/admin/queues", get(admin_api::queues))
        .route("/admin/federation", get(admin_api::federation))
        .route("/admin/media", get(admin_api::list_media))
        .route(
            "/admin/media/:user/:id",
            axum::routing::delete(admin_api::delete_media),
        )
        .route(
            "/admin/notes",
            get(admin_api::list_notes).delete(admin_api::delete_note),
        )
        .route("/admin/reindex", post(admin_api::reindex))
        .route(
            "/admin/users",
            get(admin_list_users).post(admin_api::create_user),
        )
        .route(
            "/admin/users/:user/disconnect",
            post(admin_api::disconnect_user),
        )
        .route(
            "/admin/users/:user/queue/retry",
            post(admin_api::retry_queue),
        )
        .route(
            "/admin/users/:user",
            get(admin_get_user).delete(admin_delete_user),
        )
        .route("/admin/users/:user/disable", post(admin_disable_user))
        .route("/admin/users/:user/enable", post(admin_enable_user))
        .route("/admin/users/:user/rotate_token", post(admin_rotate_token))
        .route("/admin/audit", get(admin_audit_list))
        .route("/_fedi3/relay/stats", get(relay_stats))
        .route("/_fedi3/relay/live", get(relay_live))
        .route("/_fedi3/relay/me", get(relay_me))
        .route("/_fedi3/relay/relays", get(relay_list))
        .route("/_fedi3/relay/peers", get(relay_peers))
        .route("/_fedi3/relay/p2p_infra", get(relay_p2p_infra))
        .route("/_fedi3/relay/metrics", get(relay_metrics_json))
        .route("/_fedi3/relay/metrics.prom", get(relay_metrics_prom))
        .route("/_fedi3/relay/search/notes", get(relay_search_notes))
        .route("/_fedi3/relay/search/users", get(relay_search_users))
        .route("/_fedi3/relay/search/hashtags", get(relay_search_hashtags))
        .route("/_fedi3/relay/search/coverage", get(relay_search_coverage))
        .route("/_fedi3/relay/sync/notes", get(relay_sync_notes))
        .route("/_fedi3/relay/reindex", post(relay_reindex))
        .route("/_fedi3/relay/telemetry", post(relay_telemetry_post))
        .route("/_fedi3/relay/move", post(relay_move_post))
        .route(
            "/_fedi3/relay/move/:user",
            axum::routing::delete(relay_move_delete),
        )
        .route("/_fedi3/relay/move_notice", post(relay_move_notice_post))
        .route("/_fedi3/webrtc/send", post(webrtc_signal_send))
        .route("/_fedi3/webrtc/poll", get(webrtc_signal_poll))
        .route("/_fedi3/webrtc/ack", post(webrtc_signal_ack))
        .route(
            "/_fedi3/users/:user/identity",
            get(user_identity_get).put(user_identity_put),
        )
        .route(
            "/_fedi3/pair/:code",
            get(pair_session_get).put(pair_session_put),
        )
        .route("/_fedi3/pair/:code/status", get(pair_session_status))
        .route("/_fedi3/chat/spool", get(chat_spool_get))
        .route(
            "/_fedi3/spool/pull",
            post(spool_pull::handle).layer(axum::extract::DefaultBodyLimit::max(4096)),
        )
        .route(
            "/_fedi3/account/:user/state",
            get(account_sync::get_state).put(account_sync::put_state),
        )
        .route("/users/:user/media", post(media_upload))
        .route("/users/:user/media/:id/poster", post(media_poster))
        .route(
            "/users/:user/media/:id",
            get(media_get).delete(media_delete),
        )
        .route("/users/:user", any(forward_user_root))
        .route("/users/:user/*rest", any(forward_user_rest))
        .route("/*rest", any(forward_host_any))
        .layer(axum::extract::DefaultBodyLimit::max(max_body))
        .layer(
            TraceLayer::new_for_http().make_span_with(|req: &axum::http::Request<_>| {
                let request_id = req
                    .headers()
                    .get("x-request-id")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("req");
                let correlation_id = req
                    .headers()
                    .get("x-correlation-id")
                    .and_then(|v| v.to_str().ok());
                info_span!(
                    "http",
                    method = %req.method(),
                    uri = %req.uri().path(),
                    request_id = %request_id,
                    correlation_id = ?correlation_id
                )
            }),
        )
        .layer(from_fn_with_state(state.clone(), enforce_ip_policy))
        .layer(from_fn_with_state(state.clone(), add_security_headers))
        .layer(from_fn(ensure_request_ids))
        .layer(from_fn(admin_stats::count_requests))
        .with_state(state.clone());

    // Seed relays + periodic telemetry.
    if let Some(self_url) = state.cfg.public_url.clone() {
        let db = state.db.clone();
        let _ = db
            .upsert_relay(&self_url, state.cfg.base_domain.clone(), None, None)
            .await;
        for r in &state.cfg.seed_relays {
            let _ = db.upsert_relay(r, None, None, None).await;
        }
    }
    let sync_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(
            sync_state.cfg.telemetry_interval_secs.max(10),
        ));
        loop {
            interval.tick().await;
            if let Err(e) = push_telemetry_once(&sync_state).await {
                error!("telemetry push failed: {e:#}");
            }
        }
    });

    info!("fedi3_relay listening on http://{addr}");
    if let Some(d) = base_domain {
        info!("host routing enabled for base domain: {d}");
    }
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal().await;
        state.shutdown.cancel();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while !state.tunnels.read().await.is_empty() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("SIGTERM handler");
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = terminate.recv() => {} }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    info!("shutdown signal received; draining HTTP requests");
}

enum UpsertUserResult {
    Created,
    Exists,
    Updated,
    Unauthorized,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

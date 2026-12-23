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
mod db;
mod db_dispatch;
mod device_sync;
mod landing;
mod media_store;
mod note_visibility;
mod operations;
mod receipt_db;
mod receipts;
mod reports;
mod spool_db;
mod spool_delivery;
mod spool_pull;
use db_dispatch::DbDispatch;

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
// The live snapshot is polled by every visitor: cache the serialized body for a
// few seconds so a busy landing page cannot turn into a database load test.
static LIVE_CACHE: OnceLock<Mutex<(Instant, String)>> = OnceLock::new();
const LIVE_CACHE_TTL: Duration = Duration::from_secs(5);
const LIVE_RATE_LIMIT_PER_MIN: u32 = 600;
const DB_BATCH_DELETE_MAX: usize = 500;
/// Current relay schema version. Bumped by every numbered migration.
const SCHEMA_VERSION: i64 = 2;
/// Chat envelopes are kept for ninety days so a client that was offline for a
/// long time can still catch up.
const CHAT_SPOOL_RETENTION_MS: i64 = 90 * 24 * 60 * 60 * 1000;
/// Hard cap per account: the oldest envelopes are trimmed first.
const CHAT_SPOOL_MAX_PER_USER: i64 = 20_000;
/// Thread id prefix of the envelopes that carry the online status of a contact.
const PRESENCE_THREAD_PREFIX: &str = "presence:";
/// After the first successful read a pairing package stays for one minute.
const PAIR_SESSION_AFTER_READ_MS: i64 = 60_000;
/// A QR pairing package is valid for ten minutes.
const PAIR_SESSION_TTL_MS: i64 = 10 * 60 * 1000;
/// Time between computing the expiry of a package and storing it.
const PAIR_SESSION_CLOCK_SLACK_MS: i64 = 5_000;
/// Identity and single chat envelopes stay small; they only carry keys or one
/// encrypted payload.
const SEALED_ENVELOPE_MAX_BYTES: usize = 256 * 1024;
/// A QR pairing envelope also carries the chat snapshot, so it can be large.
/// The global request body limit still applies.
const PAIR_ENVELOPE_MAX_BYTES: usize = 16 * 1024 * 1024;

fn next_request_id() -> String {
    let id = REQ_ID.fetch_add(1, Ordering::Relaxed);
    format!("req-{id}")
}

#[derive(Debug, Clone, serde::Deserialize)]
struct PeerHello {
    username: String,
    actor: String,
    #[allow(dead_code)]
    core_version: String,
    p2p: Option<PeerHelloP2p>,
}

#[derive(Debug, Clone, serde::Deserialize)]
struct PeerHelloP2p {
    peer_id: Option<String>,
    #[allow(dead_code)]
    addrs: Option<Vec<String>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RelayTelemetry {
    relay_url: String,
    timestamp_ms: i64,
    online_users: u64,
    online_peers: u64,
    total_users: u64,
    total_peers_seen: u64,
    peers_seen_window_ms: i64,
    peers_seen_cutoff_ms: i64,
    base_domain: Option<String>,
    relays: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_indexed_users: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_total_users: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_last_index_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_window_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_relays_total: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_relays_synced: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_relays_last_sync_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_relay_sync_window_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sign_pubkey_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signature_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    users: Vec<RelayUserEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    peers: Vec<RelayPeerEntry>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RelayUserEntry {
    username: String,
    actor_url: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RelayPeerEntry {
    peer_id: String,
    username: String,
    actor_url: String,
}

#[derive(Clone)]
struct MeiliSearch {
    client: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    notes_index: String,
    users_index: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct MeiliNoteDoc {
    id: String,
    note_json: String,
    content_text: String,
    content_html: String,
    tags: Vec<String>,
    created_at_ms: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct MeiliUserDoc {
    id: String,
    username: String,
    actor_url: String,
    actor_json: Option<String>,
    updated_at_ms: i64,
}

#[derive(Debug, serde::Deserialize)]
struct MeiliSearchResponse<T> {
    hits: Vec<T>,
    #[serde(default)]
    #[serde(rename = "estimatedTotalHits")]
    estimated_total_hits: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RelayMoveNotice {
    username: String,
    moved_to_actor: String,
    #[serde(default)]
    old_actor: Option<String>,
    ts_ms: i64,
    nonce: String,
}

#[derive(Debug, Clone)]
struct RelayBlockRow {
    kind: String,
    value: String,
    reason: Option<String>,
    expires_at_ms: Option<i64>,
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
struct RelayNoteIndex {
    note_id: String,
    actor_id: Option<String>,
    published_ms: Option<i64>,
    content_text: String,
    content_html: String,
    note_json: String,
    created_at_ms: i64,
    tags: Vec<String>,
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
struct PeerSession {
    actor_url: String,
    peer_id: String,
    last_seen_ms: i64,
}

const PEER_ONLINE_TTL_MS: i64 = 150_000;

fn online_peer_sessions(
    sessions: &HashMap<u64, PeerSession>,
    now: i64,
) -> std::collections::HashSet<(String, String)> {
    sessions
        .values()
        .filter(|s| now.saturating_sub(s.last_seen_ms) <= PEER_ONLINE_TTL_MS)
        .map(|s| (s.actor_url.clone(), s.peer_id.clone()))
        .collect()
}

#[cfg(test)]
mod peer_session_tests {
    use super::*;
    #[test]
    fn online_state_is_per_device_and_expires_without_heartbeats() {
        let actor = "https://relay.example/users/alice".to_string();
        let mut sessions = HashMap::new();
        sessions.insert(
            1,
            PeerSession {
                actor_url: actor.clone(),
                peer_id: "old-phone".into(),
                last_seen_ms: 1,
            },
        );
        sessions.insert(
            2,
            PeerSession {
                actor_url: actor.clone(),
                peer_id: "new-phone".into(),
                last_seen_ms: 200_000,
            },
        );
        sessions.insert(
            3,
            PeerSession {
                actor_url: actor.clone(),
                peer_id: "desktop".into(),
                last_seen_ms: 200_000,
            },
        );
        let online = online_peer_sessions(&sessions, 200_001);
        assert!(!online.contains(&(actor.clone(), "old-phone".into())));
        assert!(online.contains(&(actor.clone(), "new-phone".into())));
        assert!(online.contains(&(actor.clone(), "desktop".into())));
        assert!(!online.contains(&("https://else.example/users/alice".into(), "desktop".into())));
        sessions.remove(&2);
        assert!(!online_peer_sessions(&sessions, 200_002).contains(&(actor, "new-phone".into())));
    }
}

#[derive(Clone)]
struct TunnelHandle {
    tx: mpsc::Sender<TunnelRequest>,
    conn_id: u64,
    inflight: Arc<RwLock<HashMap<String, oneshot::Sender<RelayHttpResponse>>>>,
}

#[derive(Clone)]
struct RegisteredTunnel {
    user: String,
    handle: TunnelHandle,
    closed: CancellationToken,
}

struct TunnelRequest {
    id: String,
    req: RelayHttpRequest,
    resp_tx: oneshot::Sender<RelayHttpResponse>,
}

enum MeiliItem {
    User(MeiliUserDoc),
    Note(MeiliNoteDoc),
    DeleteNotes(Vec<String>),
}

struct MeiliIndexer {
    tx: mpsc::Sender<MeiliItem>,
}

impl MeiliIndexer {
    fn new(search: Arc<MeiliSearch>, batch_max: usize, flush_ms: u64, queue_max: usize) -> Self {
        let (tx, mut rx) = mpsc::channel(queue_max.max(16));
        let batch_max = batch_max.clamp(1, 500);
        let flush_ms = flush_ms.clamp(50, 5_000);
        tokio::spawn(async move {
            let mut users: Vec<MeiliUserDoc> = Vec::with_capacity(batch_max);
            let mut notes: Vec<MeiliNoteDoc> = Vec::with_capacity(batch_max);
            let mut ticker = tokio::time::interval(Duration::from_millis(flush_ms));
            loop {
                tokio::select! {
                    Some(item) = rx.recv() => {
                        match item {
                            MeiliItem::User(doc) => {
                                users.push(doc);
                                if users.len() >= batch_max {
                                    let _ = search.upsert_users(&users).await;
                                    users.clear();
                                }
                            }
                            MeiliItem::Note(doc) => {
                                notes.push(doc);
                                if notes.len() >= batch_max {
                                    let _ = search.upsert_notes(&notes).await;
                                    notes.clear();
                                }
                            }
                            MeiliItem::DeleteNotes(ids) => {
                                // Keep the order: a pending write must not follow the deletion.
                                let _ = search.upsert_notes(&notes).await;
                                notes.clear();
                                if let Err(e) = search.delete_notes(&ids).await {
                                    warn!("{e:#}");
                                }
                            }
                        }
                    }
                    _ = ticker.tick() => {
                        if !users.is_empty() {
                            let _ = search.upsert_users(&users).await;
                            users.clear();
                        }
                        if !notes.is_empty() {
                            let _ = search.upsert_notes(&notes).await;
                            notes.clear();
                        }
                    }
                }
            }
        });
        Self { tx }
    }

    fn enqueue_user(&self, doc: MeiliUserDoc) {
        let _ = self.tx.try_send(MeiliItem::User(doc));
    }

    fn enqueue_note(&self, doc: MeiliNoteDoc) {
        let _ = self.tx.try_send(MeiliItem::Note(doc));
    }

    fn delete_notes(&self, ids: Vec<String>) {
        let _ = self.tx.try_send(MeiliItem::DeleteNotes(ids));
    }
}

#[derive(Clone)]
struct SearchCache {
    ttl_secs: u64,
    max_entries: usize,
    users: Arc<TokioRwLock<HashMap<String, (i64, serde_json::Value)>>>,
    notes: Arc<TokioRwLock<HashMap<String, (i64, serde_json::Value)>>>,
}

impl SearchCache {
    fn new(ttl_secs: u64, max_entries: usize) -> Self {
        Self {
            ttl_secs: ttl_secs.clamp(5, 300),
            max_entries: max_entries.clamp(64, 10_000),
            users: Arc::new(TokioRwLock::new(HashMap::new())),
            notes: Arc::new(TokioRwLock::new(HashMap::new())),
        }
    }

    async fn get_users(&self, key: &str) -> Option<serde_json::Value> {
        let now = now_ms();
        let map = self.users.read().await;
        let (ts, value) = map.get(key)?.clone();
        if now.saturating_sub(ts) <= (self.ttl_secs as i64 * 1000) {
            Some(value)
        } else {
            None
        }
    }

    async fn clear_notes(&self) {
        self.notes.write().await.clear();
    }

    async fn set_users(&self, key: String, value: serde_json::Value) {
        let now = now_ms();
        let mut map = self.users.write().await;
        if map.len() >= self.max_entries {
            map.clear();
        }
        map.insert(key, (now, value));
    }

    async fn get_notes(&self, key: &str) -> Option<serde_json::Value> {
        let now = now_ms();
        let map = self.notes.read().await;
        let (ts, value) = map.get(key)?.clone();
        if now.saturating_sub(ts) <= (self.ttl_secs as i64 * 1000) {
            Some(value)
        } else {
            None
        }
    }

    async fn set_notes(&self, key: String, value: serde_json::Value) {
        let now = now_ms();
        let mut map = self.notes.write().await;
        if map.len() >= self.max_entries {
            map.clear();
        }
        map.insert(key, (now, value));
    }
}

#[derive(Clone, Debug, Default)]
struct AuditMeta {
    request_id: Option<String>,
    correlation_id: Option<String>,
    user_agent: Option<String>,
}

#[derive(Clone, Debug)]
struct AdminAuditContext {
    ip: String,
    meta: AuditMeta,
}

#[derive(Clone)]
struct RelayConfig {
    bind: SocketAddr,
    base_domain: Option<String>,
    trust_proxy_headers: bool,
    allow_self_register: bool,
    admin_token: Option<String>,
    public_url: Option<String>,
    telemetry_token: Option<String>,
    seed_relays: Vec<String>,
    p2p_infra_peer_id: Option<String>,
    p2p_infra_multiaddrs: Vec<String>,
    p2p_infra_host: Option<String>,
    p2p_infra_port: u16,
    p2p_infra_wss_enable: bool,
    telemetry_interval_secs: u64,
    max_body_bytes: usize,
    http_timeout_secs: u64,
    http_connect_timeout_secs: u64,
    http_pool_idle_timeout_secs: u64,
    http_pool_max_idle_per_host: usize,
    hsts_max_age_secs: u64,
    csp: Option<String>,
    tunnel_timeout_secs: u64,
    rate_limit_register_per_min: u32,
    rate_limit_tunnel_per_min: u32,
    rate_limit_inbox_per_min: u32,
    rate_limit_forward_per_min: u32,
    rate_limit_admin_per_min: u32,
    search_backend: String,
    search_total_mode: SearchTotalMode,
    search_cache_ttl_secs: u64,
    search_cache_max_entries: usize,
    meili_url: Option<String>,
    meili_api_key: Option<String>,
    meili_timeout_secs: u64,
    meili_notes_index: String,
    meili_users_index: String,
    meili_batch_max: usize,
    meili_flush_ms: u64,
    meili_queue_max: usize,
    db_driver: DbDriver,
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
    redis_url: Option<String>,
    redis_prefix: String,
    redis_pool_size: usize,
    ip_allowlist: Vec<IpRule>,
    ip_denylist: Vec<IpRule>,
    noisy_backoff_base_secs: u64,
    noisy_backoff_max_secs: u64,
    max_inbox_fanout: usize,
    max_inflight_per_user: usize,
    spool_ttl_secs: u64,
    move_notice_ttl_secs: u64,
    move_notice_fanout_interval_secs: u64,
    webrtc_signal_ttl_secs: u64,
    webrtc_signal_cleanup_interval_secs: u64,
    webrtc_signal_max_per_peer: u32,
    spool_max_rows_per_user: usize,
    spool_flush_batch: usize,
    peer_directory_ttl_days: u32,
    media_backend: String,
    media_dir: PathBuf,
    media_prefix: String,
    media_webdav_base_url: Option<String>,
    media_webdav_username: Option<String>,
    media_webdav_password: Option<String>,
    media_webdav_bearer_token: Option<String>,
    media_s3_region: Option<String>,
    media_s3_bucket: Option<String>,
    media_s3_endpoint: Option<String>,
    media_s3_access_key: Option<String>,
    media_s3_secret_key: Option<String>,
    media_s3_path_style: bool,
    outbox_index_interval_secs: u64,
    outbox_index_pages: u32,
    outbox_index_page_limit: u32,
    telemetry_users_limit: u32,
    telemetry_peers_limit: u32,
    relay_sync_interval_secs: u64,
    relay_sync_limit: u32,
    allow_private_actor_fetch: bool,
    /// Allow relay-initiated fetches to resolve to loopback/private/link-local
    /// addresses (LAN-only federation). Off by default (SSRF guard, H-35).
    allow_private_remote_fetch: bool,
    forward_send_timeout_ms: u64,
    inbox_dedupe_ttl_secs: u64,
    admin_audit_ttl_secs: u64,
    relay_notes_ttl_secs: u64,
    peer_registry_ttl_secs: u64,
    relay_registry_ttl_secs: u64,
    relay_user_directory_ttl_secs: u64,
    media_max_bytes_per_user: u64,
    spool_max_bytes_per_user: u64,
    /// How often the relay refreshes the user directory of its peers (seconds).
    peer_sync_secs: u64,
    /// Maximum relay-to-relay hops before giving up on routing a request.
    peer_max_hops: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SearchTotalMode {
    Exact,
    Approx,
    None,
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

struct PgConn {
    client: deadpool_postgres::Object,
}

struct PgTx<'a> {
    tx: deadpool_postgres::Transaction<'a>,
}

impl PgConn {
    fn execute(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        block_on_result(self.client.execute(stmt, params))
    }

    fn transaction(&mut self) -> Result<PgTx<'_>> {
        let tx = block_on_result(self.client.transaction())?;
        Ok(PgTx { tx })
    }

    fn batch_execute(&mut self, stmt: &str) -> Result<()> {
        block_on_result(self.client.batch_execute(stmt))
    }

    fn query(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        block_on_result(self.client.query(stmt, params))
    }

    fn query_one(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        block_on_result(self.client.query_one(stmt, params))
    }

    fn query_opt(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Option<Row>> {
        block_on_result(self.client.query_opt(stmt, params))
    }
}

impl<'a> PgTx<'a> {
    fn query(&mut self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        block_on_result(self.tx.query(sql, params))
    }

    fn execute(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        block_on_result(self.tx.execute(stmt, params))
    }

    fn query_one(&mut self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        block_on_result(self.tx.query_one(sql, params))
    }
    fn query_opt(&mut self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Option<Row>> {
        block_on_result(self.tx.query_opt(sql, params))
    }
    fn commit(self) -> Result<()> {
        block_on_result(self.tx.commit())
    }
}

fn block_on_result<F, T, E>(fut: F) -> Result<T>
where
    F: Future<Output = std::result::Result<T, E>>,
    E: std::error::Error + Send + Sync + 'static,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.block_on(fut).map_err(Into::into)
    } else {
        let rt = tokio::runtime::Runtime::new()?;
        rt.block_on(fut).map_err(Into::into)
    }
}

#[derive(Debug, Deserialize)]
struct WebfingerQuery {
    resource: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct RelayMeQuery {
    username: String,
}

#[derive(Debug, Deserialize)]
struct TunnelQuery {
    token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RelayTelemetryQuery {
    limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct RelayPeersQuery {
    q: Option<String>,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct RelaySyncNotesQuery {
    limit: Option<u32>,
    since: Option<i64>,
    cursor: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct WebRtcSignalPollQuery {
    to_peer_id: Option<String>,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct RegisterRequest {
    username: String,
    token: String,
}

#[derive(Debug, serde::Serialize)]
struct AdminRotateResponse {
    token: String,
}

#[derive(Debug, serde::Deserialize)]
struct WebRtcSignalSendReq {
    to_peer_id: String,
    session_id: String,
    kind: String, // offer|answer|candidate
    payload: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
struct WebRtcSignalAckReq {
    to_peer_id: String,
    ids: Vec<String>,
}

#[derive(serde::Serialize)]
struct NodeInfoLinks {
    links: Vec<NodeInfoLink>,
}

#[derive(serde::Serialize)]
struct NodeInfoLink {
    rel: String,
    href: String,
}

#[allow(non_snake_case)]
#[derive(serde::Serialize)]
struct NodeInfo2 {
    version: String,
    software: NodeInfoSoftware,
    protocols: Vec<String>,
    services: NodeInfoServices,
    openRegistrations: bool,
    usage: NodeInfoUsage,
    metadata: serde_json::Value,
}

#[derive(serde::Serialize)]
struct NodeInfoSoftware {
    name: String,
    version: String,
}

#[derive(serde::Serialize)]
struct NodeInfoServices {
    inbound: Vec<String>,
    outbound: Vec<String>,
}

#[derive(serde::Serialize)]
struct NodeInfoUsage {
    users: NodeInfoUsers,
}

#[derive(serde::Serialize)]
struct NodeInfoUsers {
    total: u64,
}

impl MeiliSearch {
    fn req(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let url = format!("{}/{}", self.base_url, path.trim_start_matches('/'));
        let mut builder = self.client.request(method, url);
        if let Some(key) = self.api_key.as_ref() {
            let bearer = format!("Bearer {key}");
            builder = builder
                .header("Authorization", bearer)
                .header("X-Meili-API-Key", key);
        }
        builder
    }

    async fn ensure_indexes(&self) -> Result<()> {
        let notes_body = serde_json::json!({
            "uid": self.notes_index,
            "primaryKey": "id"
        });
        let users_body = serde_json::json!({
            "uid": self.users_index,
            "primaryKey": "id"
        });
        let resp = self
            .req(reqwest::Method::POST, "/indexes")
            .json(&notes_body)
            .send()
            .await?;
        if !resp.status().is_success() && resp.status().as_u16() != 409 {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili create notes index failed: {status} {body}");
        }
        let resp = self
            .req(reqwest::Method::POST, "/indexes")
            .json(&users_body)
            .send()
            .await?;
        if !resp.status().is_success() && resp.status().as_u16() != 409 {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili create users index failed: {status} {body}");
        }

        let notes_settings = serde_json::json!({
            "filterableAttributes": ["tags", "created_at_ms"],
            "sortableAttributes": ["created_at_ms"],
        });
        let users_settings = serde_json::json!({
            "filterableAttributes": ["username", "updated_at_ms"],
            "sortableAttributes": ["updated_at_ms"],
        });
        let resp = self
            .req(
                reqwest::Method::PATCH,
                &format!("/indexes/{}/settings", self.notes_index),
            )
            .json(&notes_settings)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili notes settings failed: {status} {body}");
        }
        let resp = self
            .req(
                reqwest::Method::PATCH,
                &format!("/indexes/{}/settings", self.users_index),
            )
            .json(&users_settings)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili users settings failed: {status} {body}");
        }
        Ok(())
    }

    async fn upsert_notes(&self, docs: &[MeiliNoteDoc]) -> Result<()> {
        if docs.is_empty() {
            return Ok(());
        }
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/documents", self.notes_index),
            )
            .json(docs)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili upsert notes failed: {status} {body}");
        }
        Ok(())
    }

    async fn delete_notes(&self, ids: &[String]) -> Result<()> {
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/documents/delete-batch", self.notes_index),
            )
            .json(ids)
            .send()
            .await?;
        anyhow::ensure!(
            resp.status().is_success(),
            "meili delete notes failed: {}",
            resp.status()
        );
        Ok(())
    }

    async fn delete_all_notes(&self) -> Result<()> {
        let resp = self
            .req(
                reqwest::Method::DELETE,
                &format!("/indexes/{}/documents", self.notes_index),
            )
            .send()
            .await?;
        anyhow::ensure!(
            resp.status().is_success(),
            "meili delete all notes failed: {}",
            resp.status()
        );
        Ok(())
    }

    async fn upsert_users(&self, docs: &[MeiliUserDoc]) -> Result<()> {
        if docs.is_empty() {
            return Ok(());
        }
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/documents", self.users_index),
            )
            .json(docs)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili upsert users failed: {status} {body}");
        }
        Ok(())
    }

    async fn search_notes(
        &self,
        q: &str,
        tag: &str,
        limit: u32,
        cursor: Option<i64>,
        since: Option<i64>,
    ) -> Result<CollectionPage<String>> {
        let mut filters: Vec<String> = Vec::new();
        let tag_norm = tag.trim().trim_start_matches('#');
        if !tag_norm.is_empty() {
            filters.push(format!("tags = \"{}\"", escape_meili_filter(tag_norm)));
        }
        if let Some(since) = since {
            filters.push(format!("created_at_ms > {}", since));
        }
        if let Some(cur) = cursor {
            filters.push(format!("created_at_ms < {}", cur));
        }
        let filter = if filters.is_empty() {
            None
        } else {
            Some(filters.join(" AND "))
        };
        let body = serde_json::json!({
            "q": q,
            "limit": limit.clamp(1, 200),
            "filter": filter,
            "sort": ["created_at_ms:desc"]
        });
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/search", self.notes_index),
            )
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili search notes failed: {status} {body}");
        }
        let out: MeiliSearchResponse<MeiliNoteDoc> = resp.json().await?;
        let mut items = Vec::new();
        let mut last_created = None;
        for hit in out.hits {
            last_created = Some(hit.created_at_ms);
            items.push(hit.note_json);
        }
        let next = if items.len() as u32 == limit.clamp(1, 200) {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage {
            total: out.estimated_total_hits.unwrap_or(items.len() as u64),
            items,
            next,
        })
    }

    async fn search_users(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
        base_template: &str,
    ) -> Result<CollectionPage<String>> {
        let mut filters: Vec<String> = Vec::new();
        if let Some(cur) = cursor {
            filters.push(format!("updated_at_ms < {}", cur));
        }
        let filter = if filters.is_empty() {
            None
        } else {
            Some(filters.join(" AND "))
        };
        let body = serde_json::json!({
            "q": q,
            "limit": limit.clamp(1, 200),
            "filter": filter,
            "sort": ["updated_at_ms:desc"]
        });
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/search", self.users_index),
            )
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili search users failed: {status} {body}");
        }
        let out: MeiliSearchResponse<MeiliUserDoc> = resp.json().await?;
        let mut items = Vec::new();
        let mut last_updated = None;
        for hit in out.hits {
            last_updated = Some(hit.updated_at_ms);
            if let Some(actor_json) = hit.actor_json {
                items.push(actor_json);
            } else {
                let stub = actor_stub_from_actor_url(&hit.username, &hit.actor_url, base_template);
                items.push(serde_json::to_string(&stub).unwrap_or_default());
            }
        }
        let next = if items.len() as u32 == limit.clamp(1, 200) {
            last_updated.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage {
            total: out.estimated_total_hits.unwrap_or(items.len() as u64),
            items,
            next,
        })
    }
}

impl AppState {
    fn meili_index_user(&self, doc: MeiliUserDoc) {
        if let Some(indexer) = self.meili_indexer.as_ref() {
            indexer.enqueue_user(doc);
        }
    }

    fn meili_index_note(&self, doc: MeiliNoteDoc) {
        if let Some(indexer) = self.meili_indexer.as_ref() {
            indexer.enqueue_note(doc);
        }
    }
}

fn escape_meili_filter(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

async fn build_meili(cfg: &RelayConfig, _http: &reqwest::Client) -> Option<Arc<MeiliSearch>> {
    if cfg.search_backend != "meili" {
        return None;
    }
    let base_url = cfg.meili_url.as_ref()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(cfg.meili_timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let search = MeiliSearch {
        client,
        base_url: base_url.trim_end_matches('/').to_string(),
        api_key: cfg.meili_api_key.clone(),
        notes_index: cfg.meili_notes_index.clone(),
        users_index: cfg.meili_users_index.clone(),
    };
    if let Err(e) = search.ensure_indexes().await {
        error!("meili init failed: {e:#}");
        return None;
    }
    Some(Arc::new(search))
}

const DEFAULT_RELAY_DIRECTORY_URLS: &[&str] = &[
    "https://fedi3.redhunt07.ovh/_fedi3/relay/directory",
    "https://raw.githubusercontent.com/redhunt07/Fedi3/main/relays/relays.json",
    "https://cdn.jsdelivr.net/gh/redhunt07/Fedi3@main/relays/relays.json",
];

/// Directory sources: `FEDI3_RELAY_DIRECTORY_URLS` overrides the defaults; an
/// explicitly empty value disables directory discovery.
fn relay_directory_urls() -> Vec<String> {
    match std::env::var("FEDI3_RELAY_DIRECTORY_URLS") {
        Ok(value) => value
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Err(_) => DEFAULT_RELAY_DIRECTORY_URLS
            .iter()
            .map(|s| s.to_string())
            .collect(),
    }
}

/// Extracts relay base URLs from a relay directory document, skipping the
/// relay itself and malformed entries.
fn parse_directory_seeds(value: &serde_json::Value, self_url: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Some(relays) = value.get("relays").and_then(|v| v.as_array()) else {
        return out;
    };
    for item in relays {
        let Some(base) = item.get("url").and_then(|v| v.as_str()) else {
            continue;
        };
        let base = base.trim().trim_end_matches('/');
        if base.is_empty() || !(base.starts_with("https://") || base.starts_with("http://")) {
            continue;
        }
        if let Some(self_url) = self_url {
            if self_url.trim().trim_end_matches('/') == base {
                continue;
            }
        }
        if !out.iter().any(|u| u == base) {
            out.push(base.to_string());
        }
    }
    out
}

/// Best-effort: seed the relay mesh from the shared directory when no manual
/// seed relays are configured.
async fn fetch_directory_seeds(http: &reqwest::Client, self_url: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for url in relay_directory_urls() {
        let resp = match http.get(&url).timeout(Duration::from_secs(8)).send().await {
            Ok(resp) => resp,
            Err(e) => {
                warn!(url = %url, "relay directory fetch failed: {e}");
                continue;
            }
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(value) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        for seed in parse_directory_seeds(&value, self_url) {
            if !out.contains(&seed) {
                out.push(seed);
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

#[tokio::main]
async fn main() {
    let _ = STARTED_AT.set(Instant::now());
    // Offers X25519MLKEM768 first on outbound HTTPS.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("info".parse().unwrap()),
        )
        .init();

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
            let secs = peer_state.cfg.peer_sync_secs.max(5);
            let mut interval = tokio::time::interval(Duration::from_secs(secs));
            loop {
                interval.tick().await;
                let peers = {
                    let db = peer_state.db.clone();
                    db.list_peers().await.unwrap_or_default()
                };
                for (url, _) in peers {
                    let dir_url = format!("{}/_fedi3/relay/users", url.trim_end_matches('/'));
                    let resp = peer_state.http.get(&dir_url).send().await;
                    if let Ok(resp) = resp {
                        if resp.status().is_success() {
                            if let Ok(value) = resp.json::<serde_json::Value>().await {
                                let users: Vec<String> = value
                                    .get("users")
                                    .and_then(|u| u.as_array())
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(|u| u.as_str().map(|s| s.to_string()))
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                let db = peer_state.db.clone();
                                let _ = db.mark_peer_seen(&url).await;
                                for u in users {
                                    let _ = db.upsert_remote_user(&u, &url).await;
                                }
                            }
                        }
                    }
                }
                let cutoff = now_ms() - (secs as i64 * 1000 * 5);
                let db = peer_state.db.clone();
                let _ = db.prune_remote_users(cutoff).await;
            }
        });
    }

    tokio::spawn(operations::retry_push_worker(state.clone()));
    let purge_state = state.clone();
    tokio::spawn(async move {
        if let Err(e) = note_visibility::purge_private_notes(&purge_state).await {
            error!("private note cleanup failed, it runs again at the next start: {e:#}");
        }
    });
    let cleanup_state = state.clone();
    let spool_ttl_secs = cleanup_state.cfg.spool_ttl_secs;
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
            if let Err(e) = db.cleanup_spool(spool_ttl_secs).await {
                error!("spool cleanup failed: {e}");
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
                (
                    "relay_notes",
                    db.cleanup_relay_notes(cleanup_state.cfg.relay_notes_ttl_secs)
                        .await,
                ),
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
            if let Err(e) = run_outbox_index_once(&index_state).await {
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
            if let Err(e) = sync_relays_once(&relay_sync_state).await {
                error!("relay sync failed: {e:#}");
            }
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
        .route("/admin/users", get(admin_list_users))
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

fn postgres_url_from_parts(user: &str, password: &str, database: &str) -> Result<String> {
    anyhow::ensure!(
        !user.is_empty() && !password.is_empty() && !database.is_empty(),
        "empty PostgreSQL credentials"
    );
    let mut url = reqwest::Url::parse("postgres://postgres:5432")?;
    url.set_username(user)
        .map_err(|_| anyhow::anyhow!("invalid PostgreSQL username"))?;
    url.set_password(Some(password))
        .map_err(|_| anyhow::anyhow!("invalid PostgreSQL password"))?;
    url.path_segments_mut()
        .map_err(|_| anyhow::anyhow!("invalid PostgreSQL URL"))?
        .push(database);
    Ok(url.to_string())
}

fn load_config() -> Result<RelayConfig> {
    validate_env_parsing()?;
    let bind = std::env::var("FEDI3_RELAY_BIND").unwrap_or_else(|_| "0.0.0.0:8787".to_string());
    let bind: SocketAddr = bind
        .trim()
        .parse()
        .map_err(|e| anyhow::anyhow!("FEDI3_RELAY_BIND invalid ({bind:?}): {e}"))?;
    let base_domain = std::env::var("FEDI3_RELAY_BASE_DOMAIN")
        .ok()
        .map(normalize_host)
        .filter(|s| !s.is_empty());
    let trust_proxy_headers = std::env::var("FEDI3_RELAY_TRUST_PROXY_HEADERS")
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let allow_self_register = std::env::var("FEDI3_RELAY_ALLOW_SELF_REGISTER")
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    // Fail-fast on the admin token: it is the only credential protecting the
    // admin/health/metrics surface, so an empty or weak value must stop startup
    // instead of silently turning every admin endpoint into a 401 (H-14).
    let admin_token = std::env::var("FEDI3_RELAY_ADMIN_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let admin_token = match admin_token {
        Some(t) if t.len() >= 32 => Some(t),
        Some(t) => anyhow::bail!(
            "FEDI3_RELAY_ADMIN_TOKEN is too short ({} chars, minimum 32)",
            t.len()
        ),
        None => anyhow::bail!("FEDI3_RELAY_ADMIN_TOKEN is required (minimum 32 chars)"),
    };
    let public_url = std::env::var("FEDI3_RELAY_PUBLIC_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty());
    if let Some(url) = &public_url {
        if http::Uri::try_from(url.as_str()).is_err() {
            anyhow::bail!("FEDI3_RELAY_PUBLIC_URL invalid: {url:?}");
        }
    }
    let telemetry_token = std::env::var("FEDI3_RELAY_TELEMETRY_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let seed_relays = std::env::var("FEDI3_RELAY_SEED_RELAYS")
        .ok()
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let p2p_infra_peer_id = std::env::var("FEDI3_P2P_INFRA_PEER_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let path = std::env::var("FEDI3_P2P_INFRA_PEER_ID_FILE")
                .unwrap_or_else(|_| "/p2p_infra/fedi3_p2p_peer_id".to_string());
            match std::fs::read_to_string(&path) {
                Ok(v) => {
                    let t = v.trim().to_string();
                    if t.is_empty() {
                        None
                    } else {
                        Some(t)
                    }
                }
                Err(e) => {
                    warn!(path=%path, "read p2p_infra peer_id file failed: {e}");
                    None
                }
            }
        });
    let p2p_infra_multiaddrs = std::env::var("FEDI3_P2P_INFRA_MULTIADDRS")
        .ok()
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let p2p_infra_host = std::env::var("FEDI3_P2P_INFRA_HOST")
        .ok()
        .map(normalize_host)
        .filter(|s| !s.is_empty());
    let p2p_infra_port = std::env::var("FEDI3_P2P_INFRA_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(4001);
    let telemetry_interval_secs = std::env::var("FEDI3_RELAY_TELEMETRY_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(30);
    let max_body_bytes = std::env::var("FEDI3_RELAY_MAX_BODY_BYTES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(64 * 1024 * 1024)
        .clamp(1024, 256 * 1024 * 1024);
    // Safe-by-default HSTS: a deployment that forgets the variable must not
    // serve plain HTTP without enforcement (M-06 / RC-05).
    let hsts_max_age_secs = std::env::var("FEDI3_RELAY_HSTS_MAX_AGE_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(31_536_000)
        .min(63_072_000);
    let csp = std::env::var("FEDI3_RELAY_CSP")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let http_timeout_secs = std::env::var("FEDI3_RELAY_HTTP_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(30)
        .clamp(5, 120);
    let http_connect_timeout_secs = std::env::var("FEDI3_RELAY_HTTP_CONNECT_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(10)
        .clamp(1, 60);
    let http_pool_idle_timeout_secs = std::env::var("FEDI3_RELAY_HTTP_POOL_IDLE_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(90)
        .clamp(10, 600);
    let http_pool_max_idle_per_host = std::env::var("FEDI3_RELAY_HTTP_POOL_MAX_IDLE_PER_HOST")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(8)
        .clamp(1, 128);
    let tunnel_timeout_secs = std::env::var("FEDI3_RELAY_TUNNEL_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(15);
    let rate_limit_register_per_min = std::env::var("FEDI3_RELAY_RL_REGISTER_PER_MIN")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200);
    let rate_limit_tunnel_per_min = std::env::var("FEDI3_RELAY_RL_TUNNEL_PER_MIN")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(600);
    let rate_limit_inbox_per_min = std::env::var("FEDI3_RELAY_RL_INBOX_PER_MIN")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(600);
    let rate_limit_forward_per_min = std::env::var("FEDI3_RELAY_RL_FORWARD_PER_MIN")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(1200);
    let rate_limit_admin_per_min = std::env::var("FEDI3_RELAY_RL_ADMIN_PER_MIN")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(120);
    let search_backend = std::env::var("FEDI3_RELAY_SEARCH_BACKEND")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "db".to_string());
    if !matches!(search_backend.as_str(), "db" | "meili") {
        anyhow::bail!(
            "FEDI3_RELAY_SEARCH_BACKEND invalid: {search_backend:?} (expected db or meili)"
        );
    }
    let search_total_mode = std::env::var("FEDI3_RELAY_SEARCH_TOTAL_MODE")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
        .and_then(|v| match v.as_str() {
            "exact" => Some(SearchTotalMode::Exact),
            "none" => Some(SearchTotalMode::None),
            "approx" | "approximate" => Some(SearchTotalMode::Approx),
            _ => None,
        })
        .unwrap_or(SearchTotalMode::Approx);
    let search_cache_ttl_secs = std::env::var("FEDI3_RELAY_SEARCH_CACHE_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(10)
        .min(300);
    let search_cache_max_entries = std::env::var("FEDI3_RELAY_SEARCH_CACHE_MAX")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(512)
        .min(10_000);
    let meili_url = std::env::var("FEDI3_RELAY_MEILI_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let meili_api_key = std::env::var("FEDI3_RELAY_MEILI_API_KEY")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let meili_timeout_secs = std::env::var("FEDI3_RELAY_MEILI_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(10)
        .clamp(2, 60);
    let meili_notes_index = std::env::var("FEDI3_RELAY_MEILI_NOTES_INDEX")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "relay_notes".to_string());
    let meili_users_index = std::env::var("FEDI3_RELAY_MEILI_USERS_INDEX")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "relay_users".to_string());
    let meili_batch_max = std::env::var("FEDI3_RELAY_MEILI_BATCH_MAX")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(64)
        .min(500);
    let meili_flush_ms = std::env::var("FEDI3_RELAY_MEILI_FLUSH_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(250)
        .min(5_000);
    let meili_queue_max = std::env::var("FEDI3_RELAY_MEILI_QUEUE_MAX")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(2_000)
        .min(50_000);
    let db_driver = std::env::var("FEDI3_RELAY_DB_DRIVER")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "sqlite".to_string());
    let db_driver = match db_driver.as_str() {
        "postgres" | "postgresql" | "pg" => DbDriver::Postgres,
        "sqlite" | "sqlite3" => DbDriver::Sqlite,
        other => {
            anyhow::bail!("FEDI3_RELAY_DB_DRIVER invalid: {other:?} (expected sqlite or postgres)")
        }
    };
    let mut db_url = std::env::var("FEDI3_RELAY_DB_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    if db_driver == DbDriver::Postgres && db_url.is_none() {
        let user = std::env::var("FEDI3_RELAY_PG_USER").unwrap_or_else(|_| "fedi3".into());
        let password = std::env::var("FEDI3_RELAY_PG_PASSWORD")
            .map_err(|_| anyhow::anyhow!("set FEDI3_RELAY_PG_PASSWORD or FEDI3_RELAY_DB_URL"))?;
        let database = std::env::var("FEDI3_RELAY_PG_DB").unwrap_or_else(|_| "fedi3_relay".into());
        db_url = Some(postgres_url_from_parts(&user, &password, &database)?);
    }
    let db_synchronous = std::env::var("FEDI3_RELAY_DB_SYNC")
        .ok()
        .map(|v| v.trim().to_ascii_uppercase())
        .filter(|v| matches!(v.as_str(), "OFF" | "NORMAL" | "FULL" | "EXTRA"))
        .unwrap_or_else(|| "NORMAL".to_string());
    let mut db_cache_kb = std::env::var("FEDI3_RELAY_DB_CACHE_KB")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(64 * 1024);
    if db_cache_kb == 0 {
        db_cache_kb = 64 * 1024;
    }
    db_cache_kb = -db_cache_kb.abs();
    let db_busy_timeout_ms = std::env::var("FEDI3_RELAY_DB_BUSY_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(2000)
        .min(60_000);
    let pg_pool_max_size = std::env::var("FEDI3_RELAY_PG_POOL_MAX_SIZE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(16)
        .clamp(1, 256);
    let pg_pool_wait_ms = std::env::var("FEDI3_RELAY_PG_POOL_WAIT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0);
    let pg_pool_create_timeout_ms = std::env::var("FEDI3_RELAY_PG_POOL_CREATE_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0);
    let pg_pool_recycle_timeout_ms = std::env::var("FEDI3_RELAY_PG_POOL_RECYCLE_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0);
    let pg_pool_queue_mode = std::env::var("FEDI3_RELAY_PG_POOL_QUEUE_MODE")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
        .and_then(|v| match v.as_str() {
            "lifo" => Some(QueueMode::Lifo),
            "fifo" => Some(QueueMode::Fifo),
            _ => None,
        })
        .unwrap_or(QueueMode::Fifo);
    let pg_init_retries = std::env::var("FEDI3_RELAY_PG_INIT_RETRIES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(30)
        .clamp(1, 300);
    let pg_init_backoff_ms = std::env::var("FEDI3_RELAY_PG_INIT_BACKOFF_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(500)
        .clamp(50, 30_000);
    let redis_url = std::env::var("FEDI3_RELAY_REDIS_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let redis_prefix = std::env::var("FEDI3_RELAY_REDIS_PREFIX")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "fedi3".to_string());
    let redis_pool_size = std::env::var("FEDI3_RELAY_REDIS_POOL_SIZE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(4)
        .clamp(1, 64);
    let ip_allowlist = parse_ip_rules(std::env::var("FEDI3_RELAY_IP_ALLOWLIST").ok());
    let ip_denylist = parse_ip_rules(std::env::var("FEDI3_RELAY_IP_DENYLIST").ok());
    let noisy_backoff_base_secs = std::env::var("FEDI3_RELAY_NOISY_BACKOFF_BASE_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
        .min(3600);
    let noisy_backoff_max_secs = std::env::var("FEDI3_RELAY_NOISY_BACKOFF_MAX_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(600)
        .max(noisy_backoff_base_secs);
    let max_inbox_fanout = std::env::var("FEDI3_RELAY_MAX_INBOX_FANOUT")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(25)
        .clamp(1, 1000);
    let max_inflight_per_user = std::env::var("FEDI3_RELAY_MAX_INFLIGHT_PER_USER")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(32)
        .clamp(1, 1024);
    let spool_ttl_secs = std::env::var("FEDI3_RELAY_SPOOL_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(7 * 24 * 60 * 60)
        .clamp(60, 30 * 24 * 60 * 60);
    let move_notice_ttl_secs = std::env::var("FEDI3_RELAY_MOVE_NOTICE_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(7 * 24 * 60 * 60);
    let move_notice_fanout_interval_secs =
        std::env::var("FEDI3_RELAY_MOVE_NOTICE_FANOUT_INTERVAL_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(60);
    let peer_sync_secs = std::env::var("FEDI3_RELAY_PEER_SYNC_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(60)
        .max(5);
    let peer_max_hops = std::env::var("FEDI3_RELAY_PEER_MAX_HOPS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(3)
        .clamp(1, 8);
    let peer_directory_ttl_days = std::env::var("FEDI3_RELAY_PEER_DIRECTORY_TTL_DAYS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(30)
        .min(3650);

    let webrtc_signal_ttl_secs = std::env::var("FEDI3_RELAY_WEBRTC_SIGNAL_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(10 * 60);
    let webrtc_signal_cleanup_interval_secs =
        std::env::var("FEDI3_RELAY_WEBRTC_SIGNAL_CLEANUP_INTERVAL_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(30);
    let webrtc_signal_max_per_peer = std::env::var("FEDI3_RELAY_WEBRTC_SIGNAL_MAX_PER_PEER")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200);
    let spool_max_rows_per_user = std::env::var("FEDI3_RELAY_SPOOL_MAX_ROWS_PER_USER")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(5_000);
    let spool_flush_batch = std::env::var("FEDI3_RELAY_SPOOL_FLUSH_BATCH")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(50);
    let media_backend =
        std::env::var("FEDI3_RELAY_MEDIA_BACKEND").unwrap_or_else(|_| "local".to_string());
    let media_dir =
        std::env::var("FEDI3_RELAY_MEDIA_DIR").unwrap_or_else(|_| "fedi3_relay_media".to_string());
    let media_prefix = std::env::var("FEDI3_RELAY_MEDIA_PREFIX").unwrap_or_default();
    let media_webdav_base_url = std::env::var("FEDI3_RELAY_MEDIA_WEBDAV_BASE_URL").ok();
    let media_webdav_username = std::env::var("FEDI3_RELAY_MEDIA_WEBDAV_USERNAME").ok();
    let media_webdav_password = std::env::var("FEDI3_RELAY_MEDIA_WEBDAV_PASSWORD").ok();
    let media_webdav_bearer_token = std::env::var("FEDI3_RELAY_MEDIA_WEBDAV_BEARER_TOKEN").ok();
    let media_s3_region = std::env::var("FEDI3_RELAY_MEDIA_S3_REGION").ok();
    let media_s3_bucket = std::env::var("FEDI3_RELAY_MEDIA_S3_BUCKET").ok();
    let media_s3_endpoint = std::env::var("FEDI3_RELAY_MEDIA_S3_ENDPOINT").ok();
    let media_s3_access_key = std::env::var("FEDI3_RELAY_MEDIA_S3_ACCESS_KEY").ok();
    let media_s3_secret_key = std::env::var("FEDI3_RELAY_MEDIA_S3_SECRET_KEY").ok();
    let media_s3_path_style = std::env::var("FEDI3_RELAY_MEDIA_S3_PATH_STYLE")
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let outbox_index_interval_secs = std::env::var("FEDI3_RELAY_OUTBOX_INDEX_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(300);
    let outbox_index_pages = std::env::var("FEDI3_RELAY_OUTBOX_INDEX_PAGES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(5);
    let outbox_index_page_limit = std::env::var("FEDI3_RELAY_OUTBOX_INDEX_PAGE_LIMIT")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(40);
    let telemetry_users_limit = std::env::var("FEDI3_RELAY_TELEMETRY_USERS_LIMIT")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200);
    let telemetry_peers_limit = std::env::var("FEDI3_RELAY_TELEMETRY_PEERS_LIMIT")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200);
    let relay_sync_interval_secs = std::env::var("FEDI3_RELAY_SYNC_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(120);
    let relay_sync_limit = std::env::var("FEDI3_RELAY_SYNC_LIMIT")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200)
        .clamp(1, 1000);
    // Test/deployment hook: allow fetching actor documents from loopback/private
    // addresses. Off by default to close the SSRF hole on remote keyId URLs.
    let allow_private_actor_fetch = std::env::var("FEDI3_RELAY_ALLOW_PRIVATE_ACTOR_FETCH")
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    // Escape hatch for LAN-only deployments: when false (default), every
    // relay-initiated fetch must resolve exclusively to public addresses.
    let allow_private_remote_fetch = std::env::var("FEDI3_ALLOW_PRIVATE_REMOTE_FETCH")
        .ok()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let forward_send_timeout_ms = std::env::var("FEDI3_RELAY_FORWARD_SEND_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(250)
        .clamp(10, 5_000);
    let inbox_dedupe_ttl_secs = std::env::var("FEDI3_RELAY_INBOX_DEDUPE_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(3600)
        .clamp(60, 86_400);
    let admin_audit_ttl_secs = std::env::var("FEDI3_RELAY_ADMIN_AUDIT_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(90 * 24 * 60 * 60)
        .max(3600);
    let relay_notes_ttl_secs = std::env::var("FEDI3_RELAY_NOTES_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(30 * 24 * 60 * 60)
        .max(3600);
    let peer_registry_ttl_secs = std::env::var("FEDI3_RELAY_PEER_REGISTRY_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(30 * 24 * 60 * 60)
        .max(3600);
    let relay_registry_ttl_secs = std::env::var("FEDI3_RELAY_REGISTRY_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(90 * 24 * 60 * 60)
        .max(3600);
    let relay_user_directory_ttl_secs = std::env::var("FEDI3_RELAY_USER_DIRECTORY_TTL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(30 * 24 * 60 * 60)
        .max(3600);
    // 0 means unlimited.
    let media_max_bytes_per_user = std::env::var("FEDI3_RELAY_MEDIA_MAX_BYTES_PER_USER")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1024 * 1024 * 1024);
    let spool_max_bytes_per_user = std::env::var("FEDI3_RELAY_SPOOL_MAX_BYTES_PER_USER")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(64 * 1024 * 1024);
    Ok(RelayConfig {
        bind,
        base_domain,
        trust_proxy_headers,
        allow_self_register,
        admin_token,
        public_url,
        telemetry_token,
        seed_relays,
        p2p_infra_peer_id,
        p2p_infra_multiaddrs,
        p2p_infra_host,
        p2p_infra_port,
        p2p_infra_wss_enable: std::env::var("FEDI3_P2P_INFRA_WSS_ENABLE")
            .is_ok_and(|v| matches!(v.as_str(), "true" | "1")),
        telemetry_interval_secs,
        max_body_bytes,
        http_timeout_secs,
        http_connect_timeout_secs,
        http_pool_idle_timeout_secs,
        http_pool_max_idle_per_host,
        hsts_max_age_secs,
        csp,
        tunnel_timeout_secs,
        rate_limit_register_per_min,
        rate_limit_tunnel_per_min,
        rate_limit_inbox_per_min,
        rate_limit_forward_per_min,
        rate_limit_admin_per_min,
        search_backend,
        search_total_mode,
        search_cache_ttl_secs,
        search_cache_max_entries,
        meili_url,
        meili_api_key,
        meili_timeout_secs,
        meili_notes_index,
        meili_users_index,
        meili_batch_max,
        meili_flush_ms,
        meili_queue_max,
        db_driver,
        db_url,
        db_synchronous,
        db_cache_kb,
        db_busy_timeout_ms,
        pg_pool_max_size,
        pg_pool_wait_ms,
        pg_pool_create_timeout_ms,
        pg_pool_recycle_timeout_ms,
        pg_pool_queue_mode,
        pg_init_retries,
        pg_init_backoff_ms,
        redis_url,
        redis_prefix,
        redis_pool_size,
        ip_allowlist,
        ip_denylist,
        noisy_backoff_base_secs,
        noisy_backoff_max_secs,
        max_inbox_fanout,
        max_inflight_per_user,
        spool_ttl_secs,
        move_notice_ttl_secs,
        move_notice_fanout_interval_secs,
        webrtc_signal_ttl_secs,
        webrtc_signal_cleanup_interval_secs,
        webrtc_signal_max_per_peer,
        spool_max_rows_per_user,
        spool_flush_batch,
        peer_directory_ttl_days,
        media_backend,
        media_dir: PathBuf::from(media_dir),
        media_prefix,
        media_webdav_base_url,
        media_webdav_username,
        media_webdav_password,
        media_webdav_bearer_token,
        media_s3_region,
        media_s3_bucket,
        media_s3_endpoint,
        media_s3_access_key,
        media_s3_secret_key,
        media_s3_path_style,
        outbox_index_interval_secs,
        outbox_index_pages,
        outbox_index_page_limit,
        telemetry_users_limit,
        telemetry_peers_limit,
        relay_sync_interval_secs,
        relay_sync_limit,
        allow_private_actor_fetch,
        allow_private_remote_fetch,
        forward_send_timeout_ms,
        inbox_dedupe_ttl_secs,
        admin_audit_ttl_secs,
        relay_notes_ttl_secs,
        peer_registry_ttl_secs,
        relay_registry_ttl_secs,
        relay_user_directory_ttl_secs,
        media_max_bytes_per_user,
        spool_max_bytes_per_user,
        peer_sync_secs,
        peer_max_hops,
    })
}

/// Strict parsing for every numeric configuration variable: an invalid value
/// must stop startup with a clear message instead of silently becoming the
/// default (RC-01, RC-02, RC-03, M-07).
fn validate_env_parsing() -> Result<()> {
    const U64_VARS: &[&str] = &[
        "FEDI3_RELAY_TELEMETRY_INTERVAL_SECS",
        "FEDI3_RELAY_HSTS_MAX_AGE_SECS",
        "FEDI3_RELAY_HTTP_TIMEOUT_SECS",
        "FEDI3_RELAY_HTTP_CONNECT_TIMEOUT_SECS",
        "FEDI3_RELAY_HTTP_POOL_IDLE_TIMEOUT_SECS",
        "FEDI3_RELAY_TUNNEL_TIMEOUT_SECS",
        "FEDI3_RELAY_MEILI_TIMEOUT_SECS",
        "FEDI3_RELAY_MEILI_FLUSH_MS",
        "FEDI3_RELAY_SEARCH_CACHE_TTL_SECS",
        "FEDI3_RELAY_DB_BUSY_TIMEOUT_MS",
        "FEDI3_RELAY_DB_CACHE_KB",
        "FEDI3_RELAY_PG_POOL_WAIT_MS",
        "FEDI3_RELAY_PG_POOL_CREATE_TIMEOUT_MS",
        "FEDI3_RELAY_PG_POOL_RECYCLE_TIMEOUT_MS",
        "FEDI3_RELAY_PG_INIT_BACKOFF_MS",
        "FEDI3_RELAY_NOISY_BACKOFF_BASE_SECS",
        "FEDI3_RELAY_NOISY_BACKOFF_MAX_SECS",
        "FEDI3_RELAY_SPOOL_TTL_SECS",
        "FEDI3_RELAY_MOVE_NOTICE_TTL_SECS",
        "FEDI3_RELAY_MOVE_NOTICE_FANOUT_INTERVAL_SECS",
        "FEDI3_RELAY_WEBRTC_SIGNAL_TTL_SECS",
        "FEDI3_RELAY_WEBRTC_SIGNAL_CLEANUP_INTERVAL_SECS",
        "FEDI3_RELAY_OUTBOX_INDEX_INTERVAL_SECS",
        "FEDI3_RELAY_SYNC_INTERVAL_SECS",
        "FEDI3_RELAY_FORWARD_SEND_TIMEOUT_MS",
        "FEDI3_RELAY_INBOX_DEDUPE_TTL_SECS",
        "FEDI3_RELAY_ADMIN_AUDIT_TTL_SECS",
        "FEDI3_RELAY_NOTES_TTL_SECS",
        "FEDI3_RELAY_PEER_REGISTRY_TTL_SECS",
        "FEDI3_RELAY_REGISTRY_TTL_SECS",
        "FEDI3_RELAY_USER_DIRECTORY_TTL_SECS",
        "FEDI3_RELAY_MEDIA_MAX_BYTES_PER_USER",
        "FEDI3_RELAY_SPOOL_MAX_BYTES_PER_USER",
    ];
    const USIZE_VARS: &[&str] = &[
        "FEDI3_RELAY_MAX_BODY_BYTES",
        "FEDI3_RELAY_HTTP_POOL_MAX_IDLE_PER_HOST",
        "FEDI3_RELAY_MEILI_BATCH_MAX",
        "FEDI3_RELAY_MEILI_QUEUE_MAX",
        "FEDI3_RELAY_SEARCH_CACHE_MAX",
        "FEDI3_RELAY_PG_POOL_MAX_SIZE",
        "FEDI3_RELAY_PG_INIT_RETRIES",
        "FEDI3_RELAY_REDIS_POOL_SIZE",
        "FEDI3_RELAY_MAX_INBOX_FANOUT",
        "FEDI3_RELAY_MAX_INFLIGHT_PER_USER",
        "FEDI3_RELAY_SPOOL_MAX_ROWS_PER_USER",
        "FEDI3_RELAY_SPOOL_FLUSH_BATCH",
    ];
    const U32_VARS: &[&str] = &[
        "FEDI3_RELAY_RL_REGISTER_PER_MIN",
        "FEDI3_RELAY_RL_TUNNEL_PER_MIN",
        "FEDI3_RELAY_RL_INBOX_PER_MIN",
        "FEDI3_RELAY_RL_FORWARD_PER_MIN",
        "FEDI3_RELAY_RL_ADMIN_PER_MIN",
        "FEDI3_RELAY_WEBRTC_SIGNAL_MAX_PER_PEER",
        "FEDI3_RELAY_OUTBOX_INDEX_PAGES",
        "FEDI3_RELAY_OUTBOX_INDEX_PAGE_LIMIT",
        "FEDI3_RELAY_TELEMETRY_USERS_LIMIT",
        "FEDI3_RELAY_TELEMETRY_PEERS_LIMIT",
        "FEDI3_RELAY_SYNC_LIMIT",
        "FEDI3_RELAY_PEER_DIRECTORY_TTL_DAYS",
    ];
    const U16_VARS: &[&str] = &["FEDI3_P2P_INFRA_PORT"];

    let present = |name: &str| -> Option<String> {
        std::env::var(name)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };

    for name in U64_VARS {
        if let Some(raw) = present(name) {
            if raw.parse::<u64>().is_err() {
                anyhow::bail!("{name} invalid: {raw:?} (expected an unsigned integer)");
            }
        }
    }
    for name in USIZE_VARS {
        if let Some(raw) = present(name) {
            if raw.parse::<usize>().is_err() {
                anyhow::bail!("{name} invalid: {raw:?} (expected an unsigned integer)");
            }
        }
    }
    for name in U32_VARS {
        if let Some(raw) = present(name) {
            if raw.parse::<u32>().is_err() {
                anyhow::bail!("{name} invalid: {raw:?} (expected an unsigned 32-bit integer)");
            }
        }
    }
    for name in U16_VARS {
        if let Some(raw) = present(name) {
            if raw.parse::<u16>().is_err() {
                anyhow::bail!("{name} invalid: {raw:?} (expected an unsigned 16-bit integer)");
            }
        }
    }
    Ok(())
}

async fn get_user_semaphore(state: &AppState, user: &str) -> Arc<Semaphore> {
    if let Some(sem) = state.inflight_per_user.read().await.get(user).cloned() {
        return sem;
    }
    let mut map = state.inflight_per_user.write().await;
    map.entry(user.to_string())
        .or_insert_with(|| Arc::new(Semaphore::new(state.cfg.max_inflight_per_user)))
        .clone()
}

async fn tunnel_ws(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    Query(q): Query<TunnelQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    // Prefer Authorization: Bearer over the legacy query-string token so the
    // long-lived credential does not end up in proxy access logs (H-16).
    let token = bearer_token(&headers).or(q.token);
    // Order connections before upgrade/authentication can complete out of order.
    let conn_id = TUNNEL_CONN_ID.fetch_add(1, Ordering::Relaxed);
    ws.on_upgrade(move |socket| handle_tunnel(state, peer, user, token, headers, socket, conn_id))
}

async fn install_tunnel(state: &AppState, user: String, tunnel: TunnelHandle) -> bool {
    // Keep this lock order for registration, disconnect and credential revocation.
    let mut connections = state.tunnel_connections.write().await;
    let mut tunnels = state.tunnels.write().await;
    if tunnels
        .get(&user)
        .is_some_and(|current| current.conn_id > tunnel.conn_id)
    {
        return false;
    }
    connections.insert(
        tunnel.conn_id,
        RegisteredTunnel {
            user: user.clone(),
            handle: tunnel.clone(),
            closed: CancellationToken::new(),
        },
    );
    tunnels.insert(user, tunnel);
    true
}

async fn remove_tunnel(state: &AppState, user: &str, conn_id: u64) {
    let changed = {
        let mut connections = state.tunnel_connections.write().await;
        connections.remove(&conn_id);
        let mut tunnels = state.tunnels.write().await;
        if tunnels.get(user).map(|t| t.conn_id) != Some(conn_id) {
            false
        } else {
            let survivor = connections
                .values()
                .filter(|t| t.user == user && !t.closed.is_cancelled() && !t.handle.tx.is_closed())
                .max_by_key(|t| t.handle.conn_id)
                .map(|t| t.handle.clone());
            if let Some(survivor) = survivor {
                tunnels.insert(user.to_owned(), survivor);
            } else {
                tunnels.remove(user);
            }
            true
        }
    };
    if changed {
        state.peer_hello.write().await.remove(user);
    }
}

async fn disconnect_user_tunnels(state: &AppState, user: &str) {
    {
        let mut connections = state.tunnel_connections.write().await;
        let mut tunnels = state.tunnels.write().await;
        connections.retain(|_, t| {
            if t.user == user {
                t.closed.cancel();
                false
            } else {
                true
            }
        });
        tunnels.remove(user);
    }
    state.peer_hello.write().await.remove(user);
}

/// A core pings at least once a minute, also while its device sleeps.
const TUNNEL_SILENCE_LIMIT: Duration = Duration::from_secs(200);

#[allow(clippy::too_many_arguments)]
async fn handle_tunnel(
    state: AppState,
    peer: SocketAddr,
    user: String,
    token: Option<String>,
    headers: HeaderMap,
    mut socket: WebSocket,
    conn_id: u64,
) {
    if state.shutdown.is_cancelled() {
        return;
    }
    let token = match token {
        Some(t) if !t.is_empty() => t,
        _ => {
            error!(%user, "tunnel rejected: missing token");
            return;
        }
    };
    if token.len() < 16 {
        error!(%user, "tunnel rejected: token too short");
        return;
    }
    // The tunnel is the only path that registers self-service users, so it must
    // apply the same username rules as every other handler (H-29 / RT-03).
    if !is_valid_username(&user) {
        error!(%user, "tunnel rejected: invalid username");
        return;
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "tunnel",
            state.cfg.rate_limit_tunnel_per_min,
        )
        .await
    {
        error!(%user, "tunnel rejected: rate limited");
        return;
    }

    // Auth / registration
    let db = state.db.clone();
    match db.verify_or_register(&state.cfg, &user, &token).await {
        Ok(()) => {}
        Err(e) => {
            error!(%user, "tunnel rejected: {e}");
            return;
        }
    }
    drop(db);

    let encoded = headers
        .get("X-Fedi3-Account-Proof")
        .and_then(|v| v.to_str().ok());
    let proof = encoded
        .filter(|s| s.len() < 16384)
        .and_then(|s| B64.decode(s).ok())
        .and_then(|b| serde_json::from_slice::<fedi3_protocol::account_sync::TunnelProof>(&b).ok());
    if let Some(proof) = proof {
        let nonce = headers
            .get("Sec-WebSocket-Key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let valid = proof.user == user
            && proof.nonce == nonce
            && proof.timestamp.abs_diff(now_ms()) <= 120_000
            && proof
                .signature_b64
                .as_ref()
                .and_then(|s| B64.decode(s).ok())
                .is_some_and(|sig| {
                    fedi3_protocol::crypto::rsa_verify_sha256(
                        &proof.public_key_pem,
                        &proof.signing_bytes().unwrap_or_default(),
                        &sig,
                    )
                    .is_ok()
                });
        if !valid {
            warn!(%user,"tunnel identity proof invalid");
            return;
        }
        let check_user = user.clone();
        if state
            .db
            .run(move |db| {
                db.bind_account_key(&check_user, &proof.actor, &proof.public_key_pem)?;
                db.claim_account_nonce(&check_user, &proof.nonce)
            })
            .await
            .is_err()
        {
            warn!(%user,"tunnel identity mismatch or replay");
            return;
        }
    } else {
        let check_user = user.clone();
        if let Ok(Some((actor, pem))) = state.db.run(move |db| db.account_key(&check_user)).await {
            if std::env::var("FEDI3_RELAY_ALLOW_LEGACY_TUNNELS")
                .ok()
                .as_deref()
                != Some("true")
            {
                let nonce = receipts::random_nonce();
                let id = format!("account-key-proof-{nonce}");
                let path = "/_fedi3/account/key-proof";
                let request = RelayHttpRequest {
                    id: id.clone(),
                    method: "POST".into(),
                    path: path.into(),
                    query: String::new(),
                    headers: vec![(
                        fedi3_protocol::receipts::FORWARD_NONCE_HEADER.into(),
                        nonce.clone(),
                    )],
                    body_b64: String::new(),
                };
                if socket
                    .send(Message::Text(serde_json::to_string(&request).unwrap()))
                    .await
                    .is_err()
                {
                    return;
                }
                let response = tokio::time::timeout(Duration::from_secs(10), async {
                    loop {
                        match socket.recv().await {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(response) =
                                    serde_json::from_str::<RelayHttpResponse>(&text)
                                {
                                    if response.id == id {
                                        return Some(response);
                                    }
                                }
                            }
                            Some(Ok(Message::Ping(bytes))) => {
                                let _ = socket.send(Message::Pong(bytes)).await;
                            }
                            Some(Ok(_)) => {}
                            _ => return None,
                        }
                    }
                })
                .await
                .ok()
                .flatten();
                let valid = response.is_some_and(|r| {
                    let encoded = r
                        .headers
                        .iter()
                        .find(|(name, _)| {
                            name.eq_ignore_ascii_case(fedi3_protocol::receipts::CORE_ACK_HEADER)
                        })
                        .map(|(_, v)| v);
                    let body = B64.decode(r.body_b64).unwrap_or_default();
                    encoded.is_some_and(|ack| {
                        receipts::checked_core_ack(
                            ack,
                            &pem,
                            &actor,
                            &fedi3_protocol::receipts::request_digest(
                                "POST", path, "", &nonce, b"",
                            ),
                            r.status,
                            &body,
                        )
                        .is_ok()
                    })
                });
                if !valid {
                    warn!(%user,"tunnel identity could not be verified; existing connection preserved");
                    return;
                }
            }
        }
    }

    info!(%user, "tunnel connected");

    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::channel::<TunnelRequest>(64);
    let tx_for_hello = tx.clone();
    // The routing map selects a public forward target, while each paired
    // device retains its authenticated socket and independent liveness.
    let connection_lifetime = tx.clone();

    // A connection id makes the disconnect cleanup safe under reconnects: the
    // old socket must not remove the new tunnel entry (H-30 / RT-04).
    let inflight: Arc<RwLock<HashMap<String, oneshot::Sender<RelayHttpResponse>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    if !install_tunnel(
        &state,
        user.clone(),
        TunnelHandle {
            tx,
            conn_id,
            inflight: inflight.clone(),
        },
    )
    .await
    {
        return; // A newer authenticated connection already owns this account.
    }

    let Some(session_closed) = state
        .tunnel_connections
        .read()
        .await
        .get(&conn_id)
        .map(|t| t.closed.clone())
    else {
        return;
    };
    let hello_closed = session_closed.clone();
    // Fetch peer hello (best-effort) and store it for telemetry/online peer id.
    let hello_state = state.clone();
    let hello_user = user.clone();
    tokio::spawn(async move {
        if let Ok(Some(hello)) = fetch_peer_hello(&hello_state, &hello_user, tx_for_hello).await {
            if let Some(p) = hello.p2p.as_ref().and_then(|p| p.peer_id.clone()) {
                let db = hello_state.db.clone();
                let _ = db.upsert_peer_seen(&p).await;
                let actor_url = hello.actor.trim().to_string();
                if !actor_url.is_empty() && hello.username == hello_user {
                    let mut sessions = hello_state.peer_sessions.write().await;
                    if !hello_closed.is_cancelled() {
                        sessions.insert(
                            conn_id,
                            PeerSession {
                                actor_url: actor_url.clone(),
                                peer_id: p.clone(),
                                last_seen_ms: now_ms(),
                            },
                        );
                    }
                    drop(sessions);
                    let _ = db
                        .upsert_peer_directory(&p, &hello.username, &actor_url)
                        .await;
                    let stub = actor_stub_from_actor_url(
                        &hello.username,
                        &actor_url,
                        &user_base_template(&hello_state.cfg),
                    );
                    let doc = MeiliUserDoc {
                        id: meili_doc_id(&actor_url),
                        username: hello.username.clone(),
                        actor_url: actor_url.clone(),
                        actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
                        updated_at_ms: now_ms(),
                    };
                    hello_state.meili_index_user(doc);
                }
            }
            hello_state
                .peer_hello
                .write()
                .await
                .insert(hello_user, hello);
        }
    });

    let cache_state = state.clone();
    let cache_user = user.clone();
    tokio::spawn(async move {
        let _ = ensure_user_cached(&cache_state, &cache_user).await;
        let _ = index_outbox_for_user(&cache_state, &cache_user).await;
    });

    spool_pull::register(&state, &user, conn_id, &headers).await;

    let inflight_writer = inflight.clone();
    let user_writer = user.clone();
    let mut writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let id = msg.id.clone();
            inflight_writer
                .write()
                .await
                .insert(id.clone(), msg.resp_tx);
            let json = match serde_json::to_string(&msg.req) {
                Ok(v) => v,
                Err(e) => {
                    error!(%user_writer, "serialize request failed: {e}");
                    continue;
                }
            };
            if ws_tx.send(Message::Text(json)).await.is_err() {
                break;
            }
        }
    });

    let reader_sessions = state.peer_sessions.clone();
    let inflight_reader = inflight.clone();
    let user_reader = user.clone();
    let service_shutdown = state.shutdown.clone();
    let mut reader = tokio::spawn(async move {
        let mut drain_deadline = None;
        let mut silent_since = tokio::time::Instant::now();
        loop {
            let next = tokio::select! {
                _ = service_shutdown.cancelled(), if drain_deadline.is_none() => {
                    drain_deadline = Some(tokio::time::Instant::now() + Duration::from_secs(5));
                    continue;
                },
                _ = tokio::time::sleep(Duration::from_millis(20)), if drain_deadline.is_some() => {
                    if inflight_reader.read().await.is_empty()
                        || tokio::time::Instant::now() >= drain_deadline.unwrap() { break; }
                    continue;
                },
                next = ws_rx.next() => next,
                // The network of a phone can vanish without closing the socket.
                // Requests must not keep going to it: they belong in the spool.
                _ = tokio::time::sleep_until(silent_since + TUNNEL_SILENCE_LIMIT) => {
                    info!(user = %user_reader, "tunnel silent; closing it");
                    break;
                }
            };
            silent_since = tokio::time::Instant::now();
            let Some(Ok(msg)) = next else {
                break;
            };
            if let Some(session) = reader_sessions.write().await.get_mut(&conn_id) {
                session.last_seen_ms = now_ms();
            }
            let Message::Text(text) = msg else { continue };
            let resp: RelayHttpResponse = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    error!(%user_reader, "deserialize response failed: {e}");
                    continue;
                }
            };
            let tx = inflight_reader.write().await.remove(&resp.id);
            if let Some(tx) = tx {
                let _ = tx.send(resp);
            }
        }
    });

    tokio::select! {
        _ = &mut writer => { reader.abort(); let _ = reader.await; },
        _ = &mut reader => { writer.abort(); let _ = writer.await; },
        _ = session_closed.cancelled() => { writer.abort(); reader.abort(); let _ = writer.await; let _ = reader.await; },
    }
    drop(connection_lifetime);
    session_closed.cancel();
    state.peer_sessions.write().await.remove(&conn_id);
    // Dropping senders wakes requests whose core did not answer by the deadline.
    inflight.write().await.clear();

    state.spool_sessions.lock().await.remove(&conn_id);
    remove_tunnel(&state, &user, conn_id).await;
    info!(%user, "tunnel disconnected");
}

async fn webfinger(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    Query(q): Query<WebfingerQuery>,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &Method::GET,
        "/.well-known/webfinger",
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }
    // Reject requests whose Host is outside the configured base domain instead
    // of echoing it back in `subject`/`href` (M-03 / RW-02).
    if !host_allowed_for_cfg(&state.cfg, &authority_from_headers(&headers)) {
        return (StatusCode::MISDIRECTED_REQUEST, "invalid host").into_response();
    }
    let Some(resource) = q.resource else {
        return (StatusCode::BAD_REQUEST, "missing resource").into_response();
    };

    let acct = resource.strip_prefix("acct:").unwrap_or(&resource);
    let user = acct.split('@').next().unwrap_or("").to_string();
    if user.is_empty() {
        return (StatusCode::BAD_REQUEST, "invalid resource").into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let db = state.db.clone();
    let enabled = db.is_user_enabled(&user).await.unwrap_or(false);
    let moved = db.get_user_move(&user).await.ok().flatten().is_some();
    drop(db);
    if !enabled && !moved {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let mut actor_url = format!("{scheme}://{host}/users/{user}");
    {
        let db = state.db.clone();
        let cached = db.get_actor_cache(&user).await.ok().flatten();
        drop(db);
        if let Some(anchor) = anchor_actor_id(&state, &user, cached.as_deref()) {
            actor_url = anchor;
        }
    }
    let body = serde_json::json!({
      "subject": format!("acct:{user}@{host}"),
      "links": [{
        "rel": "self",
        "type": "application/activity+json",
        "href": actor_url
      }]
    });

    (
        StatusCode::OK,
        [("Content-Type", "application/jrd+json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

async fn register(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<RegisterRequest>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "register",
            state.cfg.rate_limit_register_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if !is_valid_username(&req.username) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    if req.token.len() < 16 {
        return (StatusCode::BAD_REQUEST, "token too short").into_response();
    }

    if !state.cfg.allow_self_register && !is_authorized_admin(&state.cfg, &headers) {
        return (StatusCode::UNAUTHORIZED, "admin token required").into_response();
    }

    let db = state.db.clone();
    let result = db
        .upsert_user_token(&state.cfg, &headers, &req.username, &req.token)
        .await;
    drop(db);
    if matches!(
        result,
        Ok(UpsertUserResult::Created | UpsertUserResult::Updated)
    ) {
        let actor_url = format!("{}/users/{}", relay_self_base(&state.cfg), req.username);
        let stub =
            actor_stub_from_actor_url(&req.username, &actor_url, &user_base_template(&state.cfg));
        let doc = MeiliUserDoc {
            id: meili_doc_id(&actor_url),
            username: req.username.clone(),
            actor_url: actor_url.clone(),
            actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
            updated_at_ms: now_ms(),
        };
        state.meili_index_user(doc);
    }
    match result {
        Ok(UpsertUserResult::Created) => (StatusCode::CREATED, "created").into_response(),
        Ok(UpsertUserResult::Exists) => (StatusCode::OK, "exists").into_response(),
        Ok(UpsertUserResult::Updated) => (StatusCode::OK, "updated").into_response(),
        Ok(UpsertUserResult::Unauthorized) => {
            (StatusCode::UNAUTHORIZED, "invalid token").into_response()
        }
        Err(e) => (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
}

/// Allowlist for uploaded media types (M-16 / RM-03). Anything that can carry
/// active content (e.g. text/html) is rejected.
fn media_type_allowed(content_type: &str) -> bool {
    let base = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    base != "image/svg+xml"
        && (base.starts_with("image/")
            || base.starts_with("video/")
            || base.starts_with("audio/")
            || matches!(
                base.as_str(),
                "application/pdf" | "application/octet-stream"
            ))
}

fn media_signature_matches(content_type: &str, bytes: &[u8]) -> bool {
    let mime = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let riff = |kind: &[u8]| bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(kind);
    let bmff = bytes.get(4..8) == Some(b"ftyp");
    match mime.as_str() {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" | "image/jpg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/webp" => riff(b"WEBP"),
        "image/bmp" => bytes.starts_with(b"BM"),
        "image/tiff" => bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"),
        "image/x-icon" | "image/vnd.microsoft.icon" => bytes.starts_with(b"\0\0\x01\0"),
        "image/avif" | "image/heic" | "image/heif" => bmff,
        "audio/ogg" | "video/ogg" | "application/ogg" => bytes.starts_with(b"OggS"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => riff(b"WAVE"),
        "video/avi" | "video/x-msvideo" => riff(b"AVI "),
        "video/webm" | "audio/webm" | "video/x-matroska" => bytes.starts_with(b"\x1aE\xdf\xa3"),
        "video/mp4" | "audio/mp4" | "audio/x-m4a" | "video/quicktime" => bmff,
        "audio/mpeg" | "audio/aac" => {
            bytes.starts_with(b"ID3")
                || (bytes.first() == Some(&255)
                    && bytes.get(1).map(|b| b & 0xe0 == 0xe0).unwrap_or(false))
        }
        "audio/flac" | "audio/x-flac" => bytes.starts_with(b"fLaC"),
        "audio/amr" => bytes.starts_with(b"#!AMR"),
        "application/pdf" => bytes.starts_with(b"%PDF-"),
        "application/octet-stream" => true,
        _ => false,
    }
}

/// Restrict the extension used in storage keys to a short alphanumeric token
/// (M-15 / RM-08); anything else becomes "bin".
fn safe_extension(ext: &str) -> String {
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if ext.is_empty() || ext.len() > 8 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        "bin".to_string()
    } else {
        ext
    }
}

async fn cleanup_pending_media_uploads(state: &AppState, cutoff: i64) -> Result<()> {
    for item in state
        .db
        .expired_media_reservations(&state.media_cfg.backend, cutoff)
        .await?
    {
        delete_media_blobs(state, &item.storage_key).await?;
        state.db.delete_media_item(&item.username, &item.id).await?;
    }
    Ok(())
}

async fn media_upload(
    State(state): State<AppState>,
    Path(user): Path<String>,
    headers: HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    body: Bytes,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let token = match bearer_token(&headers) {
        Some(v) => v,
        None => return (StatusCode::UNAUTHORIZED, "missing token").into_response(),
    };
    let db = state.db.clone();
    let ok = db.verify_user_token(&user, &token).await.unwrap_or(false);
    let enabled = db.is_user_enabled(&user).await.unwrap_or(false);
    drop(db);
    if !ok || !enabled {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    if !state
        .limiter
        .check_weighted(
            client_ip(&state.cfg, &peer, &headers),
            "media_upload",
            state.cfg.rate_limit_inbox_per_min,
            1,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "empty body").into_response();
    }
    let bytes = body.clone();
    let filename = headers
        .get("X-Filename")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("upload.bin");
    let ext = safe_extension(
        FsPath::new(filename)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("bin"),
    );
    let media_type = headers
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream");
    if !media_type_allowed(media_type) || !media_signature_matches(media_type, &bytes) {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported media type").into_response();
    }
    // Shared media codec: images are re-encoded only when that saves space
    // without visible loss and get a feed preview; audio/video keep their
    // efficient codec byte-for-byte.
    let sniffed = fedi3_media::sniff(&bytes, Some(media_type));
    let mut encoded_image: Option<fedi3_media::ImageOutput> = None;
    if sniffed.kind == fedi3_media::MediaKind::Image && !fedi3_media::is_bmff_image(&bytes) {
        let payload = bytes.clone();
        let opts = fedi3_media::ImageOptions::default();
        match tokio::task::spawn_blocking(move || fedi3_media::encode_image(&payload, None, &opts))
            .await
        {
            Ok(Ok(encoded)) => encoded_image = Some(encoded),
            Ok(Err(e)) => {
                // The signature already matched the declared image type. If a
                // client sends a decodable-looking but corrupt payload, keep it
                // unchanged (no preview) instead of rejecting the upload.
                warn!("image codec skipped: {e:#}");
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("image codec task failed: {e}"),
                )
                    .into_response()
            }
        }
    }
    let (stored_bytes, stored_type, ext) = match encoded_image.as_ref() {
        Some(encoded) => (
            Bytes::from(encoded.bytes.clone()),
            encoded.mime.clone(),
            encoded.ext.clone(),
        ),
        None => (
            Bytes::from(fedi3_media::strip_private_metadata(bytes.to_vec())),
            media_type.to_string(),
            ext,
        ),
    };
    let id = generate_media_id(&safe_extension(&ext));
    let prefix = state.cfg.media_prefix.trim().trim_matches('/').to_string();
    let prefix = if prefix.is_empty() {
        String::new()
    } else {
        format!("{}/", prefix)
    };
    let storage_key = media_store::sanitize_key(&format!("{prefix}{user}/{id}"));
    let item = MediaItem {
        id: id.clone(),
        username: user.clone(),
        backend: state.media_cfg.backend.clone(),
        storage_key: storage_key.clone(),
        media_type: stored_type.clone(),
        size: stored_bytes.len() as i64,
        created_at_ms: now_ms(),
    };
    match state
        .db
        .reserve_media_item(&item, state.cfg.media_max_bytes_per_user)
        .await
    {
        Ok(MediaReservation::Reserved) => {}
        Ok(MediaReservation::QuotaExceeded) => {
            return (StatusCode::PAYLOAD_TOO_LARGE, "media quota exceeded").into_response()
        }
        Ok(MediaReservation::UserUnavailable) => {
            return (StatusCode::FORBIDDEN, "user unavailable").into_response()
        }
        Err(_) => return (StatusCode::BAD_GATEWAY, "quota database unavailable").into_response(),
    }
    let saved = match state
        .media_backend
        .save_upload(&storage_key, &stored_type, &stored_bytes)
        .await
    {
        Ok(saved)
            if saved.size == stored_bytes.len() as u64 && saved.storage_key == storage_key =>
        {
            saved
        }
        _ => {
            if delete_media_blobs(&state, &storage_key).await.is_ok() {
                let _ = state.db.delete_media_item(&user, &id).await;
            }
            return (StatusCode::BAD_GATEWAY, "media storage failed").into_response();
        }
    };
    if !matches!(state.db.finish_media_upload(&item).await, Ok(true)) {
        if delete_media_blobs(&state, &storage_key).await.is_ok() {
            let _ = state.db.delete_media_item(&user, &id).await;
        }
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "upload cancelled; retry later",
        )
            .into_response();
    }
    if let Some(thumb) = encoded_image
        .as_ref()
        .and_then(|encoded| encoded.thumb.as_ref())
    {
        let thumb_key = fedi3_media::thumbnail_key(&storage_key);
        let thumb_bytes = Bytes::from(thumb.bytes.clone());
        if let Err(e) = state
            .media_backend
            .save_upload(&thumb_key, &thumb.mime, &thumb_bytes)
            .await
        {
            warn!(thumb_key, "failed to persist media preview: {e:#}");
        }
    }
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let url = format!("{scheme}://{host}/users/{user}/media/{id}");
    let mut body = serde_json::json!({
      "id": id,
      "url": url,
      "mediaType": saved.media_type,
      "size": saved.size
    });
    if let Some(encoded) = encoded_image.as_ref() {
        body["width"] = serde_json::json!(encoded.width);
        body["height"] = serde_json::json!(encoded.height);
        if let Some(blurhash) = encoded.blurhash.as_ref() {
            body["blurhash"] = serde_json::json!(blurhash);
        }
    }
    (
        StatusCode::CREATED,
        [(
            http::header::CONTENT_TYPE,
            "application/json; charset=utf-8",
        )],
        body.to_string(),
    )
        .into_response()
}

async fn media_poster(
    State(state): State<AppState>,
    Path((user, id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return (StatusCode::BAD_REQUEST, "invalid media id").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    let db = state.db.clone();
    let ok = db.verify_user_token(&user, &token).await.unwrap_or(false);
    let item = match db.get_media_item(&user, &id).await {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_GATEWAY, "db error").into_response(),
    };
    drop(db);
    if !ok {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    let Some(item) = item else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "empty poster").into_response();
    }
    let body = match tokio::task::spawn_blocking(move || fedi3_media::normalize_poster(&body)).await
    {
        Ok(Ok(poster)) => Bytes::from(poster),
        _ => return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "poster is not an image").into_response(),
    };
    let thumb_key = fedi3_media::thumbnail_key(&item.storage_key);
    let mime = poster_mime(&body);
    if let Err(e) = state
        .media_backend
        .save_upload(&thumb_key, mime, &body)
        .await
    {
        return (
            StatusCode::BAD_GATEWAY,
            format!("preview storage failed: {e:#}"),
        )
            .into_response();
    }
    (
        StatusCode::CREATED,
        [(
            http::header::CONTENT_TYPE,
            "application/json; charset=utf-8",
        )],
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

async fn media_delete(
    State(state): State<AppState>,
    Path((user, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return (StatusCode::BAD_REQUEST, "invalid media id").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    let db = state.db.clone();
    let ok = db.verify_user_token(&user, &token).await.unwrap_or(false);
    let item = match db.get_media_item(&user, &id).await {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_GATEWAY, "db error").into_response(),
    };
    drop(db);
    if !ok {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    let Some(item) = item else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if let Err(e) = delete_media_blobs(&state, &item.storage_key).await {
        return (StatusCode::BAD_GATEWAY, format!("delete failed: {e:#}")).into_response();
    }
    let db = state.db.clone();
    if let Err(e) = db.delete_media_item(&user, &id).await {
        return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response();
    }
    (StatusCode::OK, "deleted").into_response()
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

/// Delete the stored blob together with its derived preview.
///
/// The original blob error is propagated (callers decide whether to retry);
/// the preview is best-effort so a missing preview never blocks a deletion.
async fn delete_media_blobs(state: &AppState, storage_key: &str) -> Result<()> {
    state.media_backend.delete(storage_key).await?;
    let thumb_key = fedi3_media::thumbnail_key(storage_key);
    let _ = state.media_backend.delete(&thumb_key).await;
    Ok(())
}

async fn media_get(
    State(state): State<AppState>,
    Path((user, id)): Path<(String, String)>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return (StatusCode::BAD_REQUEST, "invalid media id").into_response();
    }
    let db = state.db.clone();
    let item = match db.get_media_item(&user, &id).await {
        Ok(Some(v)) => v,
        Ok(None) => {
            drop(db);
            let is_online = { state.tunnels.read().await.contains_key(&user) };
            if is_online {
                // Preserve the preview request so a core that owns the media
                // can answer it directly.
                let media_path = if wants_thumbnail(uri.query()) {
                    format!("/users/{user}/media/{id}?thumb=1")
                } else {
                    format!("/users/{user}/media/{id}")
                };
                let mut media_headers = HeaderMap::new();
                for name in [
                    header::RANGE,
                    header::IF_RANGE,
                    header::IF_NONE_MATCH,
                    header::ACCEPT,
                ] {
                    if let Some(value) = headers.get(&name) {
                        media_headers.insert(name, value.clone());
                    }
                }
                return forward_to_user(
                    state,
                    user.clone(),
                    Method::GET,
                    &media_path,
                    String::new(),
                    media_headers,
                    Bytes::new(),
                )
                .await;
            }
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
        Err(_) => return (StatusCode::BAD_GATEWAY, "db error").into_response(),
    };
    drop(db);
    if wants_thumbnail(uri.query()) {
        let thumb_key = fedi3_media::thumbnail_key(&item.storage_key);
        if let Ok(body) = state.media_backend.load(&thumb_key, None).await {
            if let Ok(bytes) = axum::body::to_bytes(body, 8 * 1024 * 1024).await {
                let etag = format!("\"{}\"", token_hash_hex(&format!("{thumb_key}:thumb")));
                let not_modified = headers
                    .get(http::header::IF_NONE_MATCH)
                    .and_then(|h| h.to_str().ok())
                    .map(|value| {
                        value
                            .split(',')
                            .any(|v| v.trim() == "*" || v.trim().trim_start_matches("W/") == etag)
                    })
                    .unwrap_or(false);
                let mut out = HeaderMap::new();
                out.insert(
                    http::header::CONTENT_TYPE,
                    HeaderValue::from_static(fedi3_media::thumbnail_mime(&bytes)),
                );
                out.insert(
                    http::header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=31536000, immutable"),
                );
                out.insert(
                    http::header::ETAG,
                    HeaderValue::from_str(&etag).expect("hex ETag"),
                );
                out.insert(
                    http::header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                );
                out.insert(
                    http::header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static("default-src 'none'; sandbox"),
                );
                if not_modified {
                    return (StatusCode::NOT_MODIFIED, out, axum::body::Body::empty())
                        .into_response();
                }
                out.insert(
                    http::header::CONTENT_LENGTH,
                    HeaderValue::from_str(&bytes.len().to_string()).expect("numeric length"),
                );
                return (StatusCode::OK, out, bytes).into_response();
            }
        }
        // Never stream a full video for a preview request: the client falls
        // back to the original URL when no preview was generated.
        return (StatusCode::NOT_FOUND, "no preview").into_response();
    }
    let size = item.size.max(0) as u64;
    let etag = format!(
        "\"{}\"",
        token_hash_hex(&format!("{}:{size}", item.storage_key))
    );
    let not_modified = headers
        .get(http::header::IF_NONE_MATCH)
        .and_then(|h| h.to_str().ok())
        .map(|value| {
            value
                .split(',')
                .any(|v| v.trim() == "*" || v.trim().trim_start_matches("W/") == etag)
        })
        .unwrap_or(false);
    let range = if not_modified
        || headers
            .get(http::header::IF_RANGE)
            .map(|h| h.as_bytes() != etag.as_bytes())
            .unwrap_or(false)
    {
        None
    } else {
        match media_byte_range(
            headers
                .get(http::header::RANGE)
                .and_then(|h| h.to_str().ok()),
            size,
        ) {
            Ok(range) => range,
            Err(()) => {
                return (
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    [(http::header::CONTENT_RANGE, format!("bytes */{size}"))],
                )
                    .into_response()
            }
        }
    };
    let body = if not_modified {
        Ok(axum::body::Body::empty())
    } else {
        state.media_backend.load(&item.storage_key, range).await
    };
    match body {
        Ok(body) => {
            let mut headers_out = HeaderMap::new();
            headers_out.insert(
                http::header::CONTENT_TYPE,
                HeaderValue::from_str(&item.media_type)
                    .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
            );
            headers_out.insert(
                http::header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
            headers_out.insert(
                http::header::ETAG,
                HeaderValue::from_str(&etag).expect("hex ETag"),
            );
            headers_out.insert(
                http::header::ACCEPT_RANGES,
                HeaderValue::from_static("bytes"),
            );
            headers_out.insert(
                http::header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src 'none'; sandbox"),
            );
            headers_out.insert(
                http::header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            if not_modified {
                return (StatusCode::NOT_MODIFIED, headers_out, body).into_response();
            }
            let (status, length) = if let Some((start, end)) = range {
                headers_out.insert(
                    http::header::CONTENT_RANGE,
                    HeaderValue::from_str(&format!("bytes {start}-{end}/{size}"))
                        .expect("numeric range"),
                );
                (StatusCode::PARTIAL_CONTENT, end - start + 1)
            } else {
                (StatusCode::OK, size)
            };
            headers_out.insert(
                http::header::CONTENT_LENGTH,
                HeaderValue::from_str(&length.to_string()).expect("numeric length"),
            );
            (status, headers_out, body).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

fn media_byte_range(value: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(value) = value else {
        return Ok(None);
    };
    let Some(value) = value.strip_prefix("bytes=") else {
        return Ok(None);
    };
    // Multipart ranges are optional; serve the full representation instead.
    if value.contains(',') {
        return Ok(None);
    }
    let (start, end) = value.trim().split_once('-').ok_or(())?;
    if size == 0 {
        return Err(());
    }
    if start.is_empty() {
        let suffix: u64 = end.parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        return Ok(Some((size.saturating_sub(suffix), size - 1)));
    }
    let start: u64 = start.parse().map_err(|_| ())?;
    let end: u64 = if end.is_empty() {
        size - 1
    } else {
        end.parse::<u64>().map_err(|_| ())?.min(size - 1)
    };
    if start >= size || start > end {
        return Err(());
    }
    Ok(Some((start, end)))
}

async fn healthz() -> impl IntoResponse {
    // Liveness probe: unauthenticated, no DB access, no audit row (H-23 / C6).
    (StatusCode::OK, "ok").into_response()
}

async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    // Readiness probe: unauthenticated, read-only DB ping, no audit side effect.
    let db_ok = {
        let db = state.db.clone();
        matches!(
            tokio::time::timeout(Duration::from_secs(1), db.health_check()).await,
            Ok(Ok(()))
        )
    };
    if !db_ok {
        return (StatusCode::SERVICE_UNAVAILABLE, "db not ready").into_response();
    }
    if state.media_backend.health_check().await.is_err() {
        return (StatusCode::SERVICE_UNAVAILABLE, "media not ready").into_response();
    }
    (StatusCode::OK, "ready").into_response()
}

async fn add_security_headers(
    State(state): State<AppState>,
    req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let req_headers = req.headers();
    let request_id = req_headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_else(next_request_id);
    let correlation = req_headers
        .get("x-correlation-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        "X-Request-Id",
        HeaderValue::from_str(&request_id).unwrap_or_else(|_| HeaderValue::from_static("req")),
    );
    if let Some(correlation) = correlation {
        headers.insert(
            "X-Correlation-Id",
            HeaderValue::from_str(&correlation)
                .unwrap_or_else(|_| HeaderValue::from_static("corr")),
        );
    }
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
    if state.cfg.hsts_max_age_secs > 0 {
        let value = format!(
            "max-age={}; includeSubDomains; preload",
            state.cfg.hsts_max_age_secs
        );
        headers.insert(
            "Strict-Transport-Security",
            HeaderValue::from_str(&value).unwrap_or_else(|_| HeaderValue::from_static("max-age=0")),
        );
    }
    if let Some(csp) = &state.cfg.csp {
        headers.insert(
            "Content-Security-Policy",
            HeaderValue::from_str(csp)
                .unwrap_or_else(|_| HeaderValue::from_static("default-src 'none'")),
        );
    }
    resp
}

async fn ensure_request_ids(
    mut req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let headers = req.headers_mut();
    if headers.get("x-request-id").is_none() {
        let request_id = next_request_id();
        headers.insert(
            "x-request-id",
            HeaderValue::from_str(&request_id).unwrap_or_else(|_| HeaderValue::from_static("req")),
        );
    }
    if headers.get("x-correlation-id").is_none() {
        if let Some(req_id) = headers.get("x-request-id").and_then(|v| v.to_str().ok()) {
            headers.insert(
                "x-correlation-id",
                HeaderValue::from_str(req_id).unwrap_or_else(|_| HeaderValue::from_static("corr")),
            );
        }
    }
    next.run(req).await
}

async fn enforce_ip_policy(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let ip = client_ip_addr(&state.cfg, &peer, req.headers());
    if !is_ip_allowed(&state.cfg, ip) {
        return (StatusCode::FORBIDDEN, "ip blocked").into_response();
    }
    if let Some(retry_secs) = state.limiter.noisy_block_remaining(&ip.to_string()).await {
        let mut resp = (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
        resp.headers_mut().insert(
            "Retry-After",
            HeaderValue::from_str(&retry_secs.to_string())
                .unwrap_or_else(|_| HeaderValue::from_static("60")),
        );
        return resp;
    }
    next.run(req).await
}

async fn relay_metrics_json(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<RelayTelemetryQuery>,
) -> impl IntoResponse {
    let _ = q;
    let audit = match admin_guard(&state, &peer, &headers, "admin_metrics_json", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let telemetry = match build_self_telemetry(&state).await {
        Ok(t) => t,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response()
        }
    };
    let _ = state
        .db
        .clone()
        .insert_admin_audit(
            "admin_metrics_json",
            None,
            None,
            Some(&audit.ip),
            true,
            None,
            &audit.meta,
        )
        .await;
    axum::Json(telemetry).into_response()
}

async fn relay_metrics_prom(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_metrics_prom", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let telemetry = match build_self_telemetry(&state).await {
        Ok(t) => t,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response()
        }
    };
    let mut out = String::new();
    out.push_str("# TYPE fedi3_relay_online_users gauge\n");
    out.push_str(&format!(
        "fedi3_relay_online_users {}\n",
        telemetry.online_users
    ));
    out.push_str("# TYPE fedi3_relay_online_peers gauge\n");
    out.push_str(&format!(
        "fedi3_relay_online_peers {}\n",
        telemetry.online_peers
    ));
    out.push_str("# TYPE fedi3_relay_total_users gauge\n");
    out.push_str(&format!(
        "fedi3_relay_total_users {}\n",
        telemetry.total_users
    ));
    out.push_str("# TYPE fedi3_relay_total_peers_seen gauge\n");
    out.push_str(&format!(
        "fedi3_relay_total_peers_seen {}\n",
        telemetry.total_peers_seen
    ));
    out.push_str("# TYPE fedi3_relay_relays_total gauge\n");
    out.push_str(&format!(
        "fedi3_relay_relays_total {}\n",
        telemetry.relays.len()
    ));
    if let Some(v) = telemetry.search_indexed_users {
        out.push_str("# TYPE fedi3_relay_search_indexed_users gauge\n");
        out.push_str(&format!("fedi3_relay_search_indexed_users {v}\n"));
    }
    let resp = (
        StatusCode::OK,
        [("Content-Type", "text/plain; version=0.0.4")],
        out,
    )
        .into_response();
    let _ = state
        .db
        .clone()
        .insert_admin_audit(
            "admin_metrics_prom",
            None,
            None,
            Some(&audit.ip),
            true,
            None,
            &audit.meta,
        )
        .await;
    resp
}

async fn host_meta(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &Method::GET,
        "/.well-known/host-meta",
        None,
    ) {
        return resp.into_response();
    }
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let template = format!("{scheme}://{host}/.well-known/webfinger?resource={{uri}}");
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<XRD xmlns="http://docs.oasis-open.org/ns/xri/xrd-1.0">
  <Link rel="lrdd" type="application/xrd+xml" template="{template}"/>
</XRD>
"#
    );
    (
        StatusCode::OK,
        [("Content-Type", "application/xrd+xml; charset=utf-8")],
        body,
    )
        .into_response()
}

async fn nodeinfo_links(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &Method::GET,
        "/.well-known/nodeinfo",
        None,
    ) {
        return resp.into_response();
    }
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let href = format!("{scheme}://{host}/nodeinfo/2.0");
    axum::Json(NodeInfoLinks {
        links: vec![NodeInfoLink {
            rel: "http://nodeinfo.diaspora.software/ns/schema/2.0".to_string(),
            href,
        }],
    })
    .into_response()
}

async fn nodeinfo_2(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    let total_users = {
        let db = state.db.clone();
        db.count_users().await.unwrap_or(0)
    };
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);

    axum::Json(NodeInfo2 {
        version: "2.0".to_string(),
        // Directory crawlers (FediDB, fediverse.observer) group servers by
        // software.name. Report the project name, not the internal binary
        // name, or the relay shows up as an unknown "fedi3-relay" product.
        software: NodeInfoSoftware {
            name: "fedi3".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        },
        protocols: vec!["activitypub".to_string()],
        services: NodeInfoServices {
            inbound: vec![],
            outbound: vec![],
        },
        openRegistrations: state.cfg.allow_self_register,
        usage: NodeInfoUsage {
            users: NodeInfoUsers { total: total_users },
        },
        metadata: serde_json::json!({
            "nodeName": "Fedi3 relay",
            "nodeType": "relay",
            "repository": "https://github.com/redhunt07/Fedi3",
            "homepage": format!("{scheme}://{host}/"),
        }),
    })
}

async fn forward_host_any(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    Path(rest): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &method,
        &format!("/{rest}"),
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }

    // Don't shadow reserved endpoints.
    if rest.starts_with("tunnel/")
        || rest == "register"
        || rest == "healthz"
        || rest == "readyz"
        || rest.starts_with(".well-known/")
    {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let Some(user) = user_from_host(&state.cfg, &headers) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };

    let path = format!("/{rest}");
    let query = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    forward_to_user(state, user, method, &path, query, headers, body).await
}

async fn forward_user_root(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    RawQuery(raw_query): RawQuery,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &method,
        &format!("/users/{user}"),
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    if method == Method::GET {
        let cached = {
            let db = state.db.clone();
            db.get_actor_cache(&user).await.ok().flatten()
        };
        if let Some(actor_id) = anchor_actor_id(&state, &user, cached.as_deref()) {
            // Identity lives on a static anchor: send remote servers to the canonical URL.
            return Redirect::temporary(&actor_id).into_response();
        }
    }

    let path = format!("/users/{user}");
    let query = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    let local = {
        let db = state.db.clone();
        db.user_exists(&user).await.unwrap_or(false)
    };
    if !local {
        if let Some(resp) =
            forward_to_peer(&state, &user, &method, &path, &query, &headers, &body).await
        {
            return resp.into_response();
        }
    }
    forward_to_user(state, user, method, &path, query, headers, body).await
}

async fn forward_user_rest(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((user, rest)): Path<(String, String)>,
    RawQuery(raw_query): RawQuery,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &method,
        &format!("/users/{user}/{rest}"),
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    // Per-user moderation on the inbox path: a blocked sender is acknowledged and dropped
    // before it reaches the core, so the relay enforces the user's blocklist as well.
    if method == Method::POST && rest == "inbox" && sender_blocked(&state, &user, &body).await {
        return (StatusCode::ACCEPTED, "blocked").into_response();
    }

    // Allow internal UI/core endpoints to be accessed via the relay when the client
    // chooses to talk "through" the relay (e.g. UI-only device). We rewrite:
    //   /users/<user>/_fedi3/...  ->  /_fedi3/...
    // so the core's internal router matches.
    let path = if rest == "_fedi3" || rest.starts_with("_fedi3/") {
        format!("/{rest}")
    } else {
        format!("/users/{user}/{rest}")
    };
    let query = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    let local = {
        let db = state.db.clone();
        db.user_exists(&user).await.unwrap_or(false)
    };
    if !local {
        if let Some(resp) =
            forward_to_peer(&state, &user, &method, &path, &query, &headers, &body).await
        {
            return resp.into_response();
        }
    } else if method == Method::POST && rest == "_fedi3/chat/inbox" {
        // The spool is the durable copy for every client of the account. Store
        // before forwarding so an offline client still receives the envelope.
        return spool_chat_envelope(state, user, method, path, query, headers, body).await;
    }
    forward_to_user(state, user, method, &path, query, headers, body).await
}

async fn validate_chat_spool_envelope(state: &AppState, body: &Bytes) -> Result<String> {
    use fedi3_protocol::chat::ChatEnvelope;
    anyhow::ensure!(
        !body.is_empty() && body.len() <= SEALED_ENVELOPE_MAX_BYTES,
        "invalid envelope size"
    );
    let mut env: ChatEnvelope = serde_json::from_slice(body)?;
    anyhow::ensure!(
        !env.thread_id.is_empty()
            && env.thread_id.len() <= 256
            && !env.message_id.is_empty()
            && env.message_id.len() <= 256
            && env.sender_actor.len() <= 2048,
        "invalid chat envelope"
    );
    anyhow::ensure!(
        env.created_at_ms >= now_ms().saturating_sub(CHAT_SPOOL_RETENTION_MS)
            && env.created_at_ms <= now_ms().saturating_add(300_000),
        "expired chat envelope"
    );
    anyhow::ensure!(
        env.kem_ciphertext_len() == Some(B64.decode(&env.kem_ciphertext_b64)?.len())
            && B64.decode(&env.nonce_b64)?.len() == 12
            && B64.decode(&env.ciphertext_b64)?.len() >= 16,
        "invalid ciphertext"
    );
    let signature = B64.decode(
        env.signature_b64
            .take()
            .ok_or_else(|| anyhow::anyhow!("missing signature"))?,
    )?;
    let url = reqwest::Url::parse(&env.sender_actor)?;
    let user = url
        .path_segments()
        .and_then(|mut p| p.next_back())
        .unwrap_or("");
    let cached = state.db.get_actor_cache(user).await?;
    let actor_json = match cached.filter(|raw| {
        serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .is_some_and(|v| v["id"] == env.sender_actor)
    }) {
        Some(raw) => raw,
        None => fetch_actor_document(state, &env.sender_actor).await?,
    };
    let actor: serde_json::Value = serde_json::from_str(&actor_json)?;
    anyhow::ensure!(
        actor["id"] == env.sender_actor && actor["publicKey"]["owner"] == env.sender_actor,
        "actor binding mismatch"
    );
    let pem =
        user_public_key_pem(&actor_json).ok_or_else(|| anyhow::anyhow!("missing actor key"))?;
    anyhow::ensure!(
        verify_signature_rsa_sha256(&pem, &serde_json::to_string(&env)?, &signature),
        "invalid signature"
    );
    Ok(String::from_utf8(body.to_vec())?)
}

/// Online status travels as a chat envelope, but it means nothing later: a client
/// only applies it when it arrives live. Stored, it woke a sleeping phone every
/// minute and filled the space reserved for messages.
fn is_presence_envelope(envelope: &str) -> bool {
    serde_json::from_str::<fedi3_protocol::chat::ChatEnvelope>(envelope)
        .is_ok_and(|env| env.thread_id.starts_with(PRESENCE_THREAD_PREFIX))
}

async fn spool_chat_envelope(
    state: AppState,
    user: String,
    method: Method,
    path: String,
    query: String,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state.db.is_user_enabled(&user).await.unwrap_or(false) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let envelope = match tokio::time::timeout(
        Duration::from_secs(8),
        validate_chat_spool_envelope(&state, &body),
    )
    .await
    {
        Ok(Ok(envelope)) => envelope,
        _ => return (StatusCode::BAD_REQUEST, "invalid signed chat envelope").into_response(),
    };
    if is_presence_envelope(&envelope) {
        // A phone in the background is not connected and cannot answer: the relay
        // says for it that the app is still open.
        let background = if state.tunnels.read().await.contains_key(&user) {
            None
        } else {
            state.account_events.background_status(&user)
        };
        // Accepted also when nobody is connected, or the sender would fall back
        // to the P2P mailboxes.
        let _ = receipts::forward(
            state, user, method, &path, query, headers, body, false, None,
        )
        .await;
        let mut response = (StatusCode::ACCEPTED, "accepted").into_response();
        if let Some(status) = background {
            response.headers_mut().insert(
                fedi3_protocol::chat::RECIPIENT_PRESENCE_HEADER,
                HeaderValue::from_static(status),
            );
        }
        return response;
    }
    if let Err(e) = state
        .db
        .insert_chat_spool_bounded(
            &user,
            &envelope,
            CHAT_SPOOL_MAX_PER_USER,
            state.cfg.spool_max_bytes_per_user as i64,
        )
        .await
    {
        warn!(user=%user,error=%e,"chat spool rejected envelope");
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "chat spool unavailable or full",
        )
            .into_response();
    }
    state.account_events.wake(&user);
    operations::notify_user(&state, &user);
    // Live delivery is best effort. The spool already owns durability, so a
    // tunnel that is down must not turn into a sender retry.
    let _ = forward_to_user(state, user, method, &path, query, headers, body).await;
    (StatusCode::ACCEPTED, "accepted").into_response()
}

fn sealed_envelope(body: &Bytes, max_bytes: usize) -> Option<String> {
    if body.is_empty() || body.len() > max_bytes {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    if !value.is_object() {
        return None;
    }
    Some(String::from_utf8_lossy(body).into_owned())
}

fn envelope_version(envelope: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(envelope)
        .ok()?
        .get("v")?
        .as_u64()
}

fn decode_query_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                {
                    Some(decoded) => {
                        out.push(decoded as char);
                        i += 3;
                    }
                    None => {
                        out.push('%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(' ');
                i += 1;
            }
            byte => {
                out.push(byte as char);
                i += 1;
            }
        }
    }
    out
}

fn query_value(raw: Option<&str>, name: &str) -> Option<String> {
    let raw = raw?;
    for pair in raw.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key == name {
            return Some(decode_query_value(value));
        }
    }
    None
}

fn is_valid_pair_code(code: &str) -> bool {
    (16..=64).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

async fn user_identity_get(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "identity", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
    match state.db.get_user_identity(&user).await {
        Ok(Some(envelope)) => match serde_json::from_str::<serde_json::Value>(&envelope) {
            Ok(value) if matches!(value["v"].as_u64(), Some(2 | 3)) => {
                ([(header::CACHE_CONTROL, "no-store")], axum::Json(value)).into_response()
            }
            Ok(_) => (
                StatusCode::GONE,
                "legacy identity transfer disabled; use an updated existing client",
            )
                .into_response(),
            Err(_) => (
                StatusCode::OK,
                [("Content-Type", "application/json; charset=utf-8")],
                envelope,
            )
                .into_response(),
        },
        Ok(None) => (StatusCode::NOT_FOUND, "no identity").into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
}

async fn user_identity_put(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "identity", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
    let Some(envelope) = sealed_envelope(&body, SEALED_ENVELOPE_MAX_BYTES) else {
        return (StatusCode::BAD_REQUEST, "invalid identity envelope").into_response();
    };

    let version = envelope_version(&envelope);
    if !matches!(version, Some(2 | 3)) {
        return (
            StatusCode::BAD_REQUEST,
            "upgrade client: independent identity secret required",
        )
            .into_response();
    }
    // Version 3 no longer depends on the RSA key. An older linked client that cannot
    // read it must not put the weaker package back.
    let stored = match state.db.get_user_identity(&user).await {
        Ok(stored) => stored.as_deref().and_then(envelope_version),
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    };
    if stored > version {
        return (
            StatusCode::CONFLICT,
            "a stronger identity package is stored",
        )
            .into_response();
    }
    match state.db.upsert_user_identity(&user, &envelope).await {
        Ok(()) => (StatusCode::NO_CONTENT, "").into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
}

async fn pair_session_put(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(code): Path<String>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_valid_pair_code(&code) {
        return (StatusCode::BAD_REQUEST, "invalid code").into_response();
    }
    let Some(user) = query_value(raw_query.as_deref(), "user") else {
        return (StatusCode::BAD_REQUEST, "missing user").into_response();
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "pair", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
    let Some(envelope) = sealed_envelope(&body, PAIR_ENVELOPE_MAX_BYTES) else {
        return (StatusCode::BAD_REQUEST, "invalid pairing envelope").into_response();
    };

    if serde_json::from_str::<serde_json::Value>(&envelope)
        .ok()
        .and_then(|v| v["v"].as_u64())
        != Some(2)
    {
        return (
            StatusCode::BAD_REQUEST,
            "upgrade client: independent identity secret required",
        )
            .into_response();
    }
    let expires_at_ms = now_ms().saturating_add(PAIR_SESSION_TTL_MS);
    match state
        .db
        .put_pair_session(&code, &user, &envelope, expires_at_ms)
        .await
    {
        Ok(()) => {
            let _ = state.db.prune_pair_sessions(now_ms()).await;
            (StatusCode::NO_CONTENT, "").into_response()
        }
        Err(e) => (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
}

async fn pair_session_get(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_pair_code(&code) {
        return (StatusCode::BAD_REQUEST, "invalid code").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "pair", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    match state.db.get_pair_session(&code, now_ms()).await {
        Ok(Some(envelope)) => {
            // The sealed package carries the account's private identity. Once a
            // device has fetched it, keep it only for a short retry window
            // instead of the full ten minutes.
            if let Err(e) = state
                .db
                .shorten_pair_session(&code, now_ms() + PAIR_SESSION_AFTER_READ_MS)
                .await
            {
                warn!("pair session shorten failed: {e}");
            }
            pair_envelope_response(envelope)
        }
        Ok(None) => (StatusCode::NOT_FOUND, "no pairing session").into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
}

/// Tells the device that shows the QR whether another one has scanned it.
/// Reading the status leaves the package as it is.
async fn pair_session_status(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_pair_code(&code) {
        return (StatusCode::BAD_REQUEST, "invalid code").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "pair", 120)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let now = now_ms();
    match state
        .db
        .run(move |db| db.pair_session_lifetime(&code, now))
        .await
    {
        // A read shortens the lifetime of the package.
        Ok(Some(lifetime_ms)) => axum::Json(serde_json::json!({
            "scanned": lifetime_ms < PAIR_SESSION_TTL_MS - PAIR_SESSION_CLOCK_SLACK_MS,
        }))
        .into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "no pairing session").into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
}

fn pair_envelope_response(envelope: String) -> Response {
    match serde_json::from_str::<serde_json::Value>(&envelope) {
        Ok(value) if value["v"] == 2 => {
            ([(header::CACHE_CONTROL, "no-store")], axum::Json(value)).into_response()
        }
        Ok(_) => (
            StatusCode::GONE,
            "legacy identity transfer disabled; use an updated existing client",
        )
            .into_response(),
        Err(_) => (
            StatusCode::OK,
            [("Content-Type", "application/json; charset=utf-8")],
            envelope,
        )
            .into_response(),
    }
}

async fn chat_spool_get(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
) -> Response {
    let Some(user) = query_value(raw_query.as_deref(), "user") else {
        return (StatusCode::BAD_REQUEST, "missing user").into_response();
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "chat_spool", 300)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    match state.db.verify_token(&user, &token).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, "invalid token").into_response(),
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    }
    spool_pull::legacy_request(&state, &user).await;
    let after = query_value(raw_query.as_deref(), "after")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);
    let limit = query_value(raw_query.as_deref(), "limit")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(100)
        .clamp(1, 500);
    let device = device_sync::PollingDevice::from_query(raw_query.as_deref());
    state.account_events.note_client(&user, &device);
    let (rows, account_cursor) =
        match device_sync::wait_for_news(&state, &user, after, limit, &device).await {
            Ok(news) => news,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
        };
    let hybrid_ready = state.account_events.hybrid_ready(&user);
    let mut items = Vec::with_capacity(rows.len());
    let mut latest_id = after;
    for (id, envelope) in rows {
        latest_id = latest_id.max(id);
        match serde_json::from_str::<serde_json::Value>(&envelope) {
            Ok(value) => items.push(serde_json::json!({"id": id, "envelope": value})),
            Err(_) => continue,
        }
    }
    let notifications_cursor = match state.db.run(move |db| db.notification_cursor(&user)).await {
        Ok(cursor) => cursor,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    axum::Json(serde_json::json!({
        "items": items,
        "latest_id": latest_id,
        "notifications_cursor": notifications_cursor,
        "account_cursor": account_cursor,
        "pq": {"ready": hybrid_ready},
    }))
    .into_response()
}

/// Route a request for a user hosted on a peer relay (relay mesh). Returns `None` when the
/// user is unknown, the hop budget is exhausted, or the peer call fails.
async fn forward_to_peer(
    state: &AppState,
    user: &str,
    method: &Method,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
) -> Option<Response> {
    let relay_url = {
        let db = state.db.clone();
        db.get_remote_user_relay(user).await.ok().flatten()
    }?;
    let hops = headers
        .get("x-fedi3-hops")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if hops >= state.cfg.peer_max_hops {
        return None;
    }
    let mut url = format!("{}{}", relay_url.trim_end_matches('/'), path);
    // Callers pass the query with its leading `?`, as the tunnel expects it.
    let query = query.trim_start_matches('?');
    if !query.is_empty() {
        url.push('?');
        url.push_str(query);
    }
    ensure_fetch_target_allowed(&url, state.cfg.allow_private_remote_fetch)
        .await
        .ok()?;
    let mut req = state
        .http
        .request(method.clone(), &url)
        .header("x-fedi3-hops", (hops + 1).to_string());
    for (k, v) in headers.iter() {
        if !peer_forward_header_allowed(k.as_str(), headers) {
            continue;
        }
        req = req.header(k, v);
    }
    let resp = req.body(body.clone()).send().await.ok()?;
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    let bytes = read_body_capped(resp, state.cfg.max_body_bytes)
        .await
        .ok()?;
    let mut out = Response::builder().status(status);
    for (k, v) in resp_headers.iter() {
        if k == header::CONTENT_LENGTH
            || !peer_forward_header_allowed(k.as_str(), &resp_headers)
            || k == header::SET_COOKIE
        {
            continue;
        }
        out = out.header(k, v);
    }
    out.body(axum::body::Body::from(bytes)).ok()
}

fn peer_forward_header_allowed(name: &str, headers: &HeaderMap) -> bool {
    let name = name.to_ascii_lowercase();
    if matches!(
        name.as_str(),
        "authorization"
            | "cookie"
            | "proxy-authorization"
            | "proxy-authenticate"
            | "connection"
            | "keep-alive"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "host"
            | "x-fedi3-hops"
            | "x-fedi3-internal"
            | "x-fedi3-telemetry-token"
    ) {
        return false;
    }
    !headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|v| v.trim().eq_ignore_ascii_case(&name))
}

/// Extract the sender actor of an activity body (string or embedded object form).
fn sender_from_body(body: &Bytes) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let actor = v.get("actor")?;
    if let Some(s) = actor.as_str() {
        return Some(s.trim().to_string());
    }
    actor
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
}

async fn sender_blocked(state: &AppState, user: &str, body: &Bytes) -> bool {
    let Some(actor) = sender_from_body(body) else {
        return false;
    };
    let db = state.db.clone();
    db.is_blocked(user, &actor).await.unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
async fn forward_to_user(
    state: AppState,
    user: String,
    method: Method,
    path: &str,
    query: String,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    receipts::forward(state, user, method, path, query, headers, body, true, None).await
}

#[allow(clippy::too_many_arguments)]
async fn forward_to_user_inner(
    state: AppState,
    user: String,
    method: Method,
    path: &str,
    query: String,
    headers: HeaderMap,
    body: Bytes,
    allow_spool: bool,
    selected_tunnel: Option<TunnelHandle>,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    {
        let db = state.db.clone();
        if !db.user_exists(&user).await.unwrap_or(false) {
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
    }

    // If the user is offline, still serve cached profile/collections to improve
    // legacy compatibility (profile/key discovery + collection fetches).
    if method == Method::GET
        && (path == format!("/users/{user}") || is_cached_collection_path(&user, path))
    {
        let is_online = { state.tunnels.read().await.contains_key(&user) };
        if !is_online {
            let db = state.db.clone();
            if let Ok(Some((moved_to, _moved_at_ms))) = db.get_user_move(&user).await {
                if path == format!("/users/{user}") {
                    if wants_activity_json(&headers) {
                        // Prefer serving a movedTo stub actor so legacy servers can pick up the migration.
                        if let Ok(Some(actor_json)) = db.get_actor_cache(&user).await {
                            if let Some(patched) = patch_actor_with_moved_to(&actor_json, &moved_to)
                            {
                                return (
                                    StatusCode::OK,
                                    [("Content-Type", "application/activity+json; charset=utf-8")],
                                    patched,
                                )
                                    .into_response();
                            }
                        }
                        let stub = moved_actor_stub_json(&state.cfg, &headers, &user, &moved_to);
                        return (
                            StatusCode::OK,
                            [("Content-Type", "application/activity+json; charset=utf-8")],
                            stub,
                        )
                            .into_response();
                    }
                    return (StatusCode::PERMANENT_REDIRECT, [("Location", moved_to)], "")
                        .into_response();
                }

                // For collections, redirect to the new actor URL + same suffix.
                let suffix = path.strip_prefix(&format!("/users/{user}")).unwrap_or("");
                let location = format!("{}{}", moved_to.trim_end_matches('/'), suffix);
                return (StatusCode::PERMANENT_REDIRECT, [("Location", location)], "")
                    .into_response();
            }
            if path == format!("/users/{user}") {
                if let Ok(Some(actor_json)) = db.get_actor_cache(&user).await {
                    return (
                        StatusCode::OK,
                        [("Content-Type", "application/activity+json; charset=utf-8")],
                        actor_json,
                    )
                        .into_response();
                }
            } else if let Some(kind) = collection_kind_from_path(&user, path) {
                if let Ok(Some(json)) = db.get_collection_cache(&user, kind).await {
                    let body = if kind == "outbox" {
                        let base = user_base_url(&state.cfg, &user);
                        let actor_url = format!("{}/users/{user}", base.trim_end_matches('/'));
                        let visible = filter_expired_outbox(
                            normalize_outbox_actors(&json, &actor_url).unwrap_or(json),
                        );
                        note_visibility::without_deleted_items(&state, visible).await
                    } else {
                        json
                    };
                    return (
                        StatusCode::OK,
                        [("Content-Type", "application/activity+json; charset=utf-8")],
                        body,
                    )
                        .into_response();
                }
                let stub = collection_stub_json(&user, kind, &headers);
                return (
                    StatusCode::OK,
                    [("Content-Type", "application/activity+json; charset=utf-8")],
                    stub,
                )
                    .into_response();
            }
            return (StatusCode::SERVICE_UNAVAILABLE, "user offline").into_response();
        }
    }

    let sem = get_user_semaphore(&state, &user).await;
    let Ok(_permit) = sem.try_acquire_owned() else {
        return forward_failure(
            &state,
            &user,
            &method,
            path,
            &query,
            &headers,
            &body,
            StatusCode::TOO_MANY_REQUESTS,
            "user inflight limit",
            allow_spool,
        )
        .await;
    };

    if state.shutdown.is_cancelled() {
        return forward_failure(
            &state,
            &user,
            &method,
            path,
            &query,
            &headers,
            &body,
            StatusCode::SERVICE_UNAVAILABLE,
            "relay shutting down",
            allow_spool,
        )
        .await;
    }

    // Clone the sender and release the tunnels lock *before* awaiting. Holding
    // the read guard across `tx.send().await` blocked every other forward and
    // tunnel upgrade behind one slow client (H-10 / C4).
    let (tunnel_tx, tunnel_inflight) = if let Some(tunnel) = selected_tunnel {
        (tunnel.tx, tunnel.inflight)
    } else {
        let tunnels = state.tunnels.read().await;
        let Some(tunnel) = tunnels.get(&user) else {
            drop(tunnels);
            return forward_failure(
                &state,
                &user,
                &method,
                path,
                &query,
                &headers,
                &body,
                StatusCode::SERVICE_UNAVAILABLE,
                "user offline",
                allow_spool,
            )
            .await;
        };
        (tunnel.tx.clone(), tunnel.inflight.clone())
    };

    let headers_vec = headers_to_vec(&headers);
    let id = format!("{user}-{}", REQ_ID.fetch_add(1, Ordering::Relaxed));
    let req = RelayHttpRequest {
        id: id.clone(),
        method: method.to_string(),
        path: path.to_string(),
        query: query.clone(),
        headers: headers_vec,
        body_b64: B64.encode(&body),
    };
    let (resp_tx, resp_rx) = oneshot::channel();
    let msg = TunnelRequest {
        id: id.clone(),
        req,
        resp_tx,
    };
    // The tunnel carries base64 payloads inside JSON frames, so the encoded
    // length is the real wire cost of this request.
    let request_wire_bytes = msg.req.body_b64.len() as u64;

    // Bounded send: a full channel means the client stopped reading.
    match tokio::time::timeout(
        Duration::from_millis(state.cfg.forward_send_timeout_ms),
        tunnel_tx.send(msg),
    )
    .await
    {
        Err(_) => {
            tunnel_inflight.write().await.remove(&id);
            return forward_failure(
                &state,
                &user,
                &method,
                path,
                &query,
                &headers,
                &body,
                StatusCode::SERVICE_UNAVAILABLE,
                "tunnel send timeout",
                allow_spool,
            )
            .await;
        }
        Ok(Err(_)) => {
            tunnel_inflight.write().await.remove(&id);
            return forward_failure(
                &state,
                &user,
                &method,
                path,
                &query,
                &headers,
                &body,
                StatusCode::SERVICE_UNAVAILABLE,
                "tunnel send failed",
                allow_spool,
            )
            .await;
        }
        Ok(Ok(())) => {
            FORWARD_REQUESTS.fetch_add(1, Ordering::Relaxed);
            TUNNEL_REQUEST_BYTES.fetch_add(request_wire_bytes, Ordering::Relaxed);
        }
    }

    let resp =
        match tokio::time::timeout(Duration::from_secs(state.cfg.tunnel_timeout_secs), resp_rx)
            .await
        {
            Err(_) => {
                // Drop the stale inflight entry so a client that stops answering
                // cannot leak one oneshot sender per request forever (H-31 / RT-09).
                tunnel_inflight.write().await.remove(&id);
                return forward_failure(
                    &state,
                    &user,
                    &method,
                    path,
                    &query,
                    &headers,
                    &body,
                    StatusCode::GATEWAY_TIMEOUT,
                    "tunnel timeout",
                    allow_spool,
                )
                .await;
            }
            Ok(Err(_)) => {
                tunnel_inflight.write().await.remove(&id);
                return forward_failure(
                    &state,
                    &user,
                    &method,
                    path,
                    &query,
                    &headers,
                    &body,
                    StatusCode::BAD_GATEWAY,
                    "tunnel response dropped",
                    allow_spool,
                )
                .await;
            }
            Ok(Ok(resp)) => resp,
        };
    let mut resp = resp;
    TUNNEL_RESPONSE_BYTES.fetch_add(resp.body_b64.len() as u64, Ordering::Relaxed);

    // Any retryable failure is queued for the next reconnect instead of being
    // lost (H-11 / C4). GETs are cache/fetch probes and are not spooled, so a
    // slow client cannot flood the spool with background cache reads.
    if allow_spool && method != Method::GET && (resp.status == 429 || resp.status >= 500) {
        let _ = spool_request(&state, &user, &method, path, &query, &headers, &body).await;
    }

    if method == Method::GET && resp.status == 200 {
        if let Ok(bytes) = B64.decode(resp.body_b64.as_bytes()) {
            if let Ok(mut actor_json) = String::from_utf8(bytes) {
                if let Some(kind) = collection_kind_from_path(&user, path) {
                    if kind == "outbox" {
                        let base = user_base_url(&state.cfg, &user);
                        let actor_url = format!("{}/users/{user}", base.trim_end_matches('/'));
                        if let Some(normalized) = normalize_outbox_actors(&actor_json, &actor_url) {
                            actor_json = normalized;
                            resp.body_b64 = B64.encode(actor_json.as_bytes());
                        }
                    }
                }
                let db = state.db.clone();
                if path == format!("/users/{user}") {
                    let _ = db.upsert_actor_cache(&user, &actor_json).await;
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&actor_json) {
                        let actor_url = v
                            .get("id")
                            .and_then(|id| id.as_str())
                            .unwrap_or("")
                            .to_string();
                        let meili_raw_id = if actor_url.is_empty() {
                            format!("user:{user}")
                        } else {
                            actor_url.clone()
                        };
                        let doc = MeiliUserDoc {
                            id: meili_doc_id(&meili_raw_id),
                            username: user.clone(),
                            actor_url,
                            actor_json: Some(actor_json.clone()),
                            updated_at_ms: now_ms(),
                        };
                        state.meili_index_user(doc);
                    }
                } else if let Some(kind) = collection_kind_from_path(&user, path).filter(|_| {
                    !note_visibility::request_is_authenticated(&headers)
                        && !query.contains("cursor=")
                }) {
                    // A signed answer can hold followers-only posts, while this copy is
                    // served to anyone when the user is offline. Later pages would replace
                    // the newest posts with older ones.
                    let copy = if kind == "outbox" {
                        note_visibility::public_outbox(&actor_json)
                    } else {
                        Some(actor_json)
                    };
                    if let Some(copy) = copy {
                        let _ = db.upsert_collection_cache(&user, kind, &copy).await;
                    }
                    if kind == "outbox" {
                        if let Ok(page) = serde_json::from_slice(
                            &B64.decode(resp.body_b64.as_bytes()).unwrap_or_default(),
                        ) {
                            note_visibility::OutboxScan::default()
                                .index_page(&state, &user, &page)
                                .await;
                        }
                    }
                }
            }
        }
    }

    build_response(resp)
}

/// Pseudo-headers that mark a spooled row as end-to-end encrypted. The relay stores only
/// ciphertext and forwards it as an envelope; the private key never leaves the user's core.
const SPOOL_ENC_HEADER: &str = "x-fedi3-spool-enc";
const SPOOL_ENC_ALG: &str = "aes256gcm+rsa-oaep-sha256";
const SPOOL_ENC_KEY: &str = "x-fedi3-spool-key";
const SPOOL_ENC_NONCE: &str = "x-fedi3-spool-nonce";
const SPOOL_ENC_LEN: &str = "x-fedi3-spool-len";

fn user_public_key_pem(actor_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    let pem = v
        .get("publicKey")
        .and_then(|k| k.get("publicKeyPem"))
        .and_then(|p| p.as_str())?;
    let pem = pem.trim();
    if pem.is_empty() {
        None
    } else {
        Some(pem.to_string())
    }
}

/// Hybrid encryption: AES-256-GCM for the body, RSA-OAEP-SHA256 to wrap the one-time key.
/// Returns `(ciphertext, wrapped_key_b64, nonce_b64)`.
fn encrypt_spool_body(pub_pem: &str, plaintext: &[u8]) -> Option<(Vec<u8>, String, String)> {
    use aes_gcm::aead::Aead;
    use rand::RngCore;
    let mut key = [0u8; 32];
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut key);
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let ciphertext = cipher.encrypt(Nonce::from_slice(&nonce), plaintext).ok()?;
    let wrapped = fedi3_protocol::crypto::rsa_oaep_encrypt(pub_pem, &key).ok()?;
    Some((ciphertext, B64.encode(wrapped), B64.encode(nonce)))
}

/// Queue a request for delivery on the next tunnel reconnect (spool) and
/// answer 503. Returns false when spooling itself failed.
async fn spool_request(
    state: &AppState,
    user: &str,
    method: &Method,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
) -> bool {
    let actor_json = {
        let db = state.db.clone();
        db.get_actor_cache(user).await.ok().flatten()
    };
    let mut stored_headers = headers_to_vec(headers);
    let stored_body = match actor_json
        .as_deref()
        .and_then(user_public_key_pem)
        .and_then(|pem| encrypt_spool_body(&pem, body))
    {
        Some((ciphertext, key_b64, nonce_b64)) => {
            stored_headers.push((SPOOL_ENC_HEADER.to_string(), SPOOL_ENC_ALG.to_string()));
            stored_headers.push((SPOOL_ENC_KEY.to_string(), key_b64));
            stored_headers.push((SPOOL_ENC_NONCE.to_string(), nonce_b64));
            stored_headers.push((SPOOL_ENC_LEN.to_string(), body.len().to_string()));
            B64.encode(ciphertext)
        }
        None => B64.encode(body),
    };
    let db = state.db.clone();
    let queued = db
        .enqueue_spool(
            &state.cfg,
            user,
            method.as_str(),
            path,
            query,
            &stored_headers,
            &stored_body,
            body.len() as i64,
        )
        .await
        .is_ok();
    if queued {
        receipts::spooled(state, user, method, path, query, body, headers).await;
        operations::notify_user(state, user);
    }
    queued
}

/// Failure path for a forward: spool the request so it is retried after the
/// user reconnects, then return 503/504/429 to the caller (H-11 / C4).
#[allow(clippy::too_many_arguments)]
async fn forward_failure(
    state: &AppState,
    user: &str,
    method: &Method,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
    status: StatusCode,
    reason: &'static str,
    allow_spool: bool,
) -> Response {
    if allow_spool && *method != Method::GET {
        let _ = spool_request(state, user, method, path, query, headers, body).await;
    }
    (status, reason).into_response()
}

fn is_cached_collection_path(user: &str, path: &str) -> bool {
    collection_kind_from_path(user, path).is_some()
}

fn collection_kind_from_path<'a>(user: &str, path: &'a str) -> Option<&'a str> {
    if path == format!("/users/{user}/outbox") {
        return Some("outbox");
    }
    if path == format!("/users/{user}/followers") {
        return Some("followers");
    }
    if path == format!("/users/{user}/following") {
        return Some("following");
    }
    None
}

fn collection_stub_json(user: &str, kind: &str, headers: &HeaderMap) -> String {
    let host = host_only(headers);
    let scheme = scheme_from_headers(headers);
    let id = format!("{scheme}://{host}/users/{user}/{kind}");
    serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": id,
      "type": "OrderedCollection",
      "totalItems": 0,
      "first": format!("{id}?page=true")
    })
    .to_string()
}

fn wants_activity_json(headers: &HeaderMap) -> bool {
    let accept = headers
        .get("Accept")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let accept = accept.to_ascii_lowercase();
    accept.contains("application/activity+json")
        || accept.contains("application/ld+json")
        || accept.contains("application/json")
        || accept.contains("*/*")
        || accept.is_empty()
}

fn moved_actor_stub_json(
    cfg: &RelayConfig,
    headers: &HeaderMap,
    user: &str,
    moved_to_actor: &str,
) -> String {
    let (scheme, host) = origin_for_links_with_cfg(cfg, headers);
    let id = format!("{scheme}://{host}/users/{user}");
    let inbox = format!("{scheme}://{host}/inbox");
    serde_json::json!({
      "@context": [
        "https://www.w3.org/ns/activitystreams",
        "https://w3id.org/security/v1"
      ],
      "id": id,
      "type": "Person",
      "preferredUsername": user,
      "inbox": inbox,
      "movedTo": moved_to_actor,
      "alsoKnownAs": [moved_to_actor],
    })
    .to_string()
}

fn patch_actor_with_moved_to(actor_json: &str, moved_to_actor: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    if !v.is_object() {
        return None;
    }
    v["movedTo"] = serde_json::Value::String(moved_to_actor.to_string());
    let aka = v.get_mut("alsoKnownAs");
    match aka {
        Some(serde_json::Value::Array(arr)) => {
            if !arr.iter().any(|x| x.as_str() == Some(moved_to_actor)) {
                arr.push(serde_json::Value::String(moved_to_actor.to_string()));
            }
        }
        Some(_) => {
            v["alsoKnownAs"] = serde_json::Value::Array(vec![serde_json::Value::String(
                moved_to_actor.to_string(),
            )]);
        }
        None => {
            v["alsoKnownAs"] = serde_json::Value::Array(vec![serde_json::Value::String(
                moved_to_actor.to_string(),
            )]);
        }
    }
    serde_json::to_string(&v).ok()
}

async fn shared_inbox(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    uri: OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    // sharedInbox POST fan-out: route to user tunnels based on recipients.
    if method != Method::POST {
        return (StatusCode::METHOD_NOT_ALLOWED, "method not allowed").into_response();
    }

    // Cheap abuse gate before the (remote) signature check.
    let ip = client_ip(&state.cfg, &peer, &headers);
    if !state
        .limiter
        .check_weighted(ip, "inbox_pre", state.cfg.rate_limit_inbox_per_min, 1)
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    // The relay used to accept every POST on trust (P0-06 / SEC-01). Verify the
    // HTTP signature and its mandatory signed headers before doing any work.
    let (verified_actor, _) = match verify_actor_signature_for_request(
        &state,
        &Method::POST,
        &uri.0,
        &headers,
        Some(&body),
    )
    .await
    {
        Ok(verified) => verified,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };
    if sender_from_body(&body).as_deref() != Some(verified_actor.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            "activity actor does not match signer",
        )
            .into_response();
    }

    // Before the recipient checks: most servers address a deletion only to the public
    // collection, which names no local user.
    let is_delete = match note_visibility::apply_signed_delete(&state, &verified_actor, &body).await
    {
        Ok(is_delete) => is_delete,
        Err(e) => {
            error!("relay note deletion failed: {e:#}");
            return (StatusCode::SERVICE_UNAVAILABLE, "deletion not applied").into_response();
        }
    };

    let users = match extract_users_from_activity(&body) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, format!("bad json: {e}")).into_response(),
    };
    // Only recipients that exist on this relay are ours (RI-05).
    let users: Vec<String> = {
        let db = state.db.clone();
        let mut local = Vec::new();
        for user in users {
            if db.user_exists(&user).await.unwrap_or(false) {
                local.push(user);
            }
        }
        local
    };
    if users.is_empty() && is_delete {
        return (StatusCode::ACCEPTED, "accepted").into_response();
    }
    if users.is_empty() {
        return (StatusCode::BAD_REQUEST, "no local recipients").into_response();
    }
    // Per-user and relay-wide moderation: blocked senders are acknowledged but never
    // forwarded, so the block is enforced before any core sees the activity.
    let sender = sender_from_body(&body);
    let users: Vec<String> = {
        let db = state.db.clone();
        let mut allowed = Vec::new();
        for user in users {
            let blocked = match sender.as_deref() {
                Some(actor) => db.is_blocked(&user, actor).await.unwrap_or(true),
                None => false,
            };
            if !blocked {
                allowed.push(user);
            }
        }
        allowed
    };
    if users.is_empty() {
        return (StatusCode::ACCEPTED, "no local recipients").into_response();
    }

    if users.len() > state.cfg.max_inbox_fanout {
        return (StatusCode::PAYLOAD_TOO_LARGE, "too many recipients").into_response();
    }

    // Weighted rate limiting with the real fan-out cost.
    if !state
        .limiter
        .check_weighted(
            client_ip(&state.cfg, &peer, &headers),
            "inbox",
            state.cfg.rate_limit_inbox_per_min,
            users.len().max(1) as u32,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let activity_id = extract_activity_id(&body);
    let total = users.len() as u32;
    let mut delivered = 0u32;
    let mut spooled = 0u32;
    let mut duplicate = 0u32;
    note_visibility::index_signed_activity(&state, &verified_actor, &body).await;

    for user in &users {
        // Dedupe per (activity_id, recipient): sender retries must not deliver
        // the same activity twice (H-20 / RI-06 / SEC-12).
        if let Some(aid) = activity_id.as_deref() {
            let inserted = {
                let db = state.db.clone();
                db.insert_inbox_dedupe(aid, user).await.unwrap_or(true)
            };
            if !inserted {
                duplicate += 1;
                continue;
            }
        }

        let mut ok = false;
        let is_online = { state.tunnels.read().await.contains_key(user) };
        if is_online {
            let resp = forward_to_user(
                state.clone(),
                user.clone(),
                Method::POST,
                "/inbox",
                String::new(),
                headers.clone(),
                body.clone(),
            )
            .await;
            if resp.status().is_success() {
                delivered += 1;
                ok = true;
            } else {
                let status = resp.status();
                if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                    // forward_to_user already queued the request in the spool.
                    spooled += 1;
                    ok = true;
                } else if spool_request(&state, user, &Method::POST, "/inbox", "", &headers, &body)
                    .await
                {
                    spooled += 1;
                    ok = true;
                }
            }
        } else {
            match state.db.is_user_enabled(user).await {
                Ok(true) => {
                    if spool_request(&state, user, &Method::POST, "/inbox", "", &headers, &body)
                        .await
                    {
                        spooled += 1;
                        ok = true;
                    }
                }
                Ok(false) => {}
                Err(e) => error!(%user, "db error: {e}"),
            }
        }

        if !ok {
            if let Some(aid) = activity_id.as_deref() {
                let db = state.db.clone();
                let _ = db.delete_inbox_dedupe(aid, user).await;
            }
        }
    }

    let accounted = delivered + spooled + duplicate;
    if accounted == 0 || accounted < total {
        (StatusCode::SERVICE_UNAVAILABLE, "delivery incomplete").into_response()
    } else {
        (StatusCode::ACCEPTED, "accepted").into_response()
    }
}

/// Extract the ActivityPub activity id used for relay-side dedupe.
fn extract_activity_id(body: &Bytes) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    v.get("id")
        .and_then(|id| id.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

async fn run_outbox_index_once(state: &AppState) -> Result<()> {
    let mut offset = 0u32;
    let batch = 200u32;
    loop {
        let users = {
            let db = state.db.clone();
            db.list_users(batch, offset).await.unwrap_or_default()
        };
        if users.is_empty() {
            break;
        }
        for (user, _created_at_ms, disabled) in users {
            if disabled != 0 {
                continue;
            }
            if let Err(e) = index_outbox_for_user(state, &user).await {
                error!(%user, "outbox index error: {e:#}");
                let db = state.db.clone();
                let _ = db.upsert_outbox_index_state(&user, false).await;
            }
        }
        offset = offset.saturating_add(batch);
    }
    let db = state.db.clone();
    let _ = db
        .relay_meta_set("search_index_last_ms", &now_ms().to_string())
        .await;
    Ok(())
}

async fn index_outbox_for_user(state: &AppState, user: &str) -> Result<()> {
    // Offline users are answered from the cached page, which says nothing about
    // the notes that are missing from it.
    let was_online = state.tunnels.read().await.contains_key(user);
    let mut scan = note_visibility::OutboxScan::default();
    let mut next_url: Option<String> = Some(outbox_first_page_url(state, user));
    let mut pages = 0u32;
    let mut failed = false;
    while let Some(url) = next_url.take() {
        if pages >= state.cfg.outbox_index_pages.max(1) {
            next_url = Some(url);
            break;
        }
        pages += 1;
        let Some(value) = fetch_json_url(state, &url).await else {
            failed = true;
            break;
        };
        scan.index_page(state, user, &value).await;
        next_url = next_url_from_collection(state, user, &value);
    }
    if was_online && !failed && state.tunnels.read().await.contains_key(user) {
        scan.remove_missing(state, user, next_url.is_none()).await?;
    }
    let db = state.db.clone();
    let _ = db.upsert_outbox_index_state(user, true).await;
    Ok(())
}

async fn ensure_user_cached(state: &AppState, user: &str) -> Result<()> {
    // Prefer the tunnel: the canonical actor may live on a static anchor that is unreachable
    // from the relay, and the tunnel is also the only source of the freshest key material.
    if state.tunnels.read().await.contains_key(user) {
        let resp = forward_to_user(
            state.clone(),
            user.to_string(),
            Method::GET,
            &format!("/users/{user}"),
            String::new(),
            HeaderMap::new(),
            Bytes::new(),
        )
        .await;
        if resp.status().is_success() {
            if let Ok(bytes) = axum::body::to_bytes(resp.into_body(), MAX_PEER_PAGE_BYTES).await {
                if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if let Ok(json) = serde_json::to_string(&value) {
                        let db = state.db.clone();
                        let _ = db.upsert_actor_cache(user, &json).await;
                        return Ok(());
                    }
                }
            }
        }
    }
    let url = format!("{}/users/{user}", user_base_url(&state.cfg, user));
    let _ = fetch_json_url(state, &url).await;
    Ok(())
}

fn outbox_first_page_url(state: &AppState, user: &str) -> String {
    let base = user_base_url(&state.cfg, user);
    format!(
        "{base}/users/{user}/outbox?page=true&limit={}",
        state.cfg.outbox_index_page_limit.max(1)
    )
}

fn next_url_from_collection(
    state: &AppState,
    user: &str,
    value: &serde_json::Value,
) -> Option<String> {
    let next = value.get("next")?;
    let raw = if let Some(s) = next.as_str() {
        s.to_string()
    } else if let Some(obj) = next.as_object() {
        obj.get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    if raw.trim().is_empty() {
        return None;
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Some(raw);
    }
    let base = user_base_url(&state.cfg, user);
    if raw.starts_with('/') {
        return Some(format!("{base}{raw}"));
    }
    Some(format!("{base}/users/{user}/outbox?{raw}"))
}

async fn fetch_json_url(state: &AppState, url: &str) -> Option<serde_json::Value> {
    const ACCEPT: &str = "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\", application/json";
    match fetch_peer_json::<serde_json::Value>(state, url, ACCEPT, MAX_PEER_PAGE_BYTES).await {
        Ok(value) => Some(value),
        Err(e) => {
            debug!(%url, "peer JSON fetch skipped: {e:#}");
            None
        }
    }
}

fn relay_self_base(cfg: &RelayConfig) -> String {
    if let Some(public_url) = cfg.public_url.as_ref() {
        return public_url.trim_end_matches('/').to_string();
    }
    let ip = cfg.bind.ip();
    let host = if ip.is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        ip.to_string()
    };
    format!("http://{}:{}", host, cfg.bind.port())
}

fn origin_host(url: &str) -> Option<String> {
    url.parse::<http::Uri>().ok()?.host().map(|h| h.to_string())
}

fn origin_of(url: &str) -> Option<String> {
    let u = url.parse::<http::Uri>().ok()?;
    let scheme = u.scheme_str()?;
    let host = u.host()?;
    Some(match u.port_u16() {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

/// Canonical actor id of a local user when it lives on a different origin (identity anchor).
fn anchor_actor_id(state: &AppState, user: &str, cached_json: Option<&str>) -> Option<String> {
    let json = cached_json?;
    let (actor_id, _) = extract_actor_ids_from_json(json);
    let actor_id = actor_id?;
    let relay_origin = origin_of(&user_base_url(&state.cfg, user));
    let self_origin = origin_of(&relay_self_base(&state.cfg));
    let actor_origin = origin_of(&actor_id);
    if actor_origin != relay_origin && actor_origin != self_origin {
        Some(actor_id)
    } else {
        None
    }
}

fn user_base_url(cfg: &RelayConfig, user: &str) -> String {
    if let Some(base_domain) = cfg.base_domain.as_ref() {
        let scheme = cfg
            .public_url
            .as_ref()
            .and_then(|u| u.parse::<http::Uri>().ok())
            .and_then(|u| u.scheme_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "https".to_string());
        return format!("{scheme}://{}.{}", user, base_domain);
    }
    relay_self_base(cfg)
}

fn user_base_template(cfg: &RelayConfig) -> String {
    if let Some(base_domain) = cfg.base_domain.as_ref() {
        let scheme = cfg
            .public_url
            .as_ref()
            .and_then(|u| u.parse::<http::Uri>().ok())
            .and_then(|u| u.scheme_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "https".to_string());
        return format!("{scheme}://{{user}}.{base_domain}");
    }
    relay_self_base(cfg)
}

#[cfg(test)]
async fn flush_spool_for_user(state: AppState, user: String) {
    spool_delivery::flush(state, user).await;
}

fn extract_users_from_activity(body: &Bytes) -> anyhow::Result<Vec<String>> {
    let v: serde_json::Value = serde_json::from_slice(body)?;
    let mut out: Vec<String> = Vec::new();
    collect_users(&v, "to", &mut out);
    collect_users(&v, "cc", &mut out);
    collect_users(&v, "bcc", &mut out);
    collect_users(&v, "audience", &mut out);
    out.sort();
    out.dedup();
    Ok(out)
}

fn collect_users(v: &serde_json::Value, field: &str, out: &mut Vec<String>) {
    let Some(val) = v.get(field) else { return };
    match val {
        serde_json::Value::String(s) => out.extend(extract_user_from_string(s)),
        serde_json::Value::Array(arr) => {
            for item in arr {
                if let serde_json::Value::String(s) = item {
                    out.extend(extract_user_from_string(s));
                }
            }
        }
        _ => {}
    }
}

fn extract_user_from_string(s: &str) -> Vec<String> {
    // Match ".../users/<user>" or ".../users/<user>/inbox"
    let mut out = Vec::new();
    let needle = "/users/";
    let mut start = 0usize;
    while let Some(idx) = s[start..].find(needle) {
        let ustart = start + idx + needle.len();
        let rest = &s[ustart..];
        let uname: String = rest
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_' || *c == '-')
            .collect();
        if !uname.is_empty() && is_valid_username(&uname) {
            out.push(uname);
        }
        start = ustart;
    }
    out
}

fn extract_actor_ids_from_json(actor_json: &str) -> (Option<String>, Option<String>) {
    let v: serde_json::Value = match serde_json::from_str(actor_json) {
        Ok(v) => v,
        Err(_) => return (None, None),
    };
    let actor_id = v
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());
    let actor_url = extract_actor_url_from_value(&v).or_else(|| actor_id.clone());
    (actor_id, actor_url)
}

fn extract_actor_url_from_value(v: &serde_json::Value) -> Option<String> {
    let url_val = v.get("url")?;
    if let Some(s) = url_val.as_str() {
        let s = s.trim();
        return if s.is_empty() {
            None
        } else {
            Some(s.to_string())
        };
    }
    if let Some(obj) = url_val.as_object() {
        if let Some(s) = obj.get("href").and_then(|v| v.as_str()) {
            let s = s.trim();
            return if s.is_empty() {
                None
            } else {
                Some(s.to_string())
            };
        }
    }
    if let Some(arr) = url_val.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                let s = s.trim();
                if !s.is_empty() {
                    return Some(s.to_string());
                }
            }
            if let Some(obj) = item.as_object() {
                if let Some(s) = obj.get("href").and_then(|v| v.as_str()) {
                    let s = s.trim();
                    if !s.is_empty() {
                        return Some(s.to_string());
                    }
                }
            }
        }
    }
    None
}

fn audit_meta_from_headers(headers: &HeaderMap) -> AuditMeta {
    AuditMeta {
        request_id: headers
            .get("x-request-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string()),
        correlation_id: headers
            .get("x-correlation-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string()),
        user_agent: headers
            .get("user-agent")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string()),
    }
}

/// Migrated accounts can keep activities authored by their previous actor URL
/// in the outbox. The relay serves the current actor, so rewrite authorship
/// before caching and forwarding to classic instances.
fn normalize_outbox_actors(json: &str, actor_url: &str) -> Option<String> {
    fn rewrite(activity: &mut serde_json::Value, actor_url: &str) {
        if !activity.is_object() {
            return;
        }
        let ty = activity.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if ty != "Create" && ty != "Announce" {
            return;
        }
        activity["actor"] = serde_json::Value::String(actor_url.to_string());
        if let Some(obj) = activity.get_mut("object") {
            if obj.is_object() {
                obj["attributedTo"] = serde_json::Value::String(actor_url.to_string());
            }
        }
    }

    let mut value: serde_json::Value = serde_json::from_str(json).ok()?;
    if let Some(items) = value.get_mut("orderedItems").and_then(|v| v.as_array_mut()) {
        for item in items {
            rewrite(item, actor_url);
        }
    }
    serde_json::to_string(&value).ok()
}

fn build_response(resp: RelayHttpResponse) -> Response {
    let status = StatusCode::from_u16(resp.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut headers = HeaderMap::new();
    for (k, v) in resp.headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&v),
        ) {
            headers.append(name, value);
        }
    }
    let body = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
    (status, headers, body).into_response()
}

fn headers_to_vec(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|vs| (k.to_string(), vs.to_string())))
        .collect()
}

// (intentionally left out; was used for forward-webfinger)

fn is_authorized_admin(cfg: &RelayConfig, headers: &HeaderMap) -> bool {
    let Some(expected) = cfg.admin_token.as_deref() else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }
    token_matches(expected, bearer_token(headers).as_deref())
}

fn is_valid_username(user: &str) -> bool {
    if user.is_empty() || user.len() > 64 {
        return false;
    }
    user.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn normalize_host(host: String) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn user_from_host(cfg: &RelayConfig, headers: &HeaderMap) -> Option<String> {
    let base = cfg.base_domain.as_ref()?;
    let host = headers.get("Host")?.to_str().ok()?;
    let host = normalize_host(host.split(':').next().unwrap_or(host).to_string());

    // Expect: <user>.<base_domain>
    let suffix = format!(".{base}");
    if !host.ends_with(&suffix) {
        return None;
    }
    let prefix = host.strip_suffix(&suffix)?;
    if prefix.is_empty() || prefix.contains('.') {
        return None;
    }
    let user = prefix.to_string();
    if is_valid_username(&user) {
        Some(user)
    } else {
        None
    }
}

/// Numbered, fail-fast schema migration for SQLite. Only the expected
/// "duplicate column name" error is tolerated; any other error aborts startup
/// instead of being swallowed like the old `let _ =` statements (H-24 / RD-02).
fn migrate_sqlite_schema(conn: &Connection) -> Result<()> {
    let current: Option<i64> = conn
        .query_row("SELECT version FROM schema_version WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(v) = current {
        if v > SCHEMA_VERSION {
            anyhow::bail!(
                "relay database schema version {v} is newer than this binary supports ({SCHEMA_VERSION})"
            );
        }
    }

    // Migration 2: columns added after the first release.
    const MIGRATIONS: &[(&str, &str)] = &[
        (
            "users.disabled",
            "ALTER TABLE users ADD COLUMN disabled INTEGER NOT NULL DEFAULT 0",
        ),
        (
            "user_cache.actor_id",
            "ALTER TABLE user_cache ADD COLUMN actor_id TEXT NULL",
        ),
        (
            "user_cache.actor_url",
            "ALTER TABLE user_cache ADD COLUMN actor_url TEXT NULL",
        ),
        (
            "relay_registry.sign_pubkey_b64",
            "ALTER TABLE relay_registry ADD COLUMN sign_pubkey_b64 TEXT NULL",
        ),
        (
            "admin_audit.request_id",
            "ALTER TABLE admin_audit ADD COLUMN request_id TEXT NULL",
        ),
        (
            "admin_audit.correlation_id",
            "ALTER TABLE admin_audit ADD COLUMN correlation_id TEXT NULL",
        ),
        (
            "admin_audit.user_agent",
            "ALTER TABLE admin_audit ADD COLUMN user_agent TEXT NULL",
        ),
    ];
    for (label, sql) in MIGRATIONS {
        match conn.execute(sql, []) {
            Ok(_) => {}
            Err(rusqlite::Error::SqliteFailure(_, Some(msg)))
                if msg.contains("duplicate column name") => {}
            Err(e) => return Err(anyhow::anyhow!("schema migration failed for {label}: {e}")),
        }
    }

    match current {
        Some(v) if v < SCHEMA_VERSION => {
            conn.execute(
                "UPDATE schema_version SET version = ?1 WHERE id = 1",
                params![SCHEMA_VERSION],
            )?;
        }
        None => {
            conn.execute(
                "INSERT INTO schema_version(id, version) VALUES (1, ?1)",
                params![SCHEMA_VERSION],
            )?;
        }
        _ => {}
    }
    Ok(())
}

/// PostgreSQL `search_tsv`/`tag_tsv` migration for databases created by an
/// older schema. Fresh databases get generated columns from
/// `sql/postgres_schema.sql`; upgraded databases may have a plain `tsvector`
/// column (or none), which makes search silently return nothing.
///
/// The statements below are idempotent and safe to run on every startup. Docker
/// is not available in this test environment, so the live Postgres path is
/// covered only by unit tests asserting the shape of these statements; run the
/// upgrade once against a staging database before production rollout.
const PG_SEARCH_TSV_ADD_COLUMN_SQL: &str = r#"ALTER TABLE relay_notes
  ADD COLUMN IF NOT EXISTS search_tsv tsvector GENERATED ALWAYS AS (
    to_tsvector('simple', coalesce(content_text, ''))
  ) STORED"#;

const PG_SEARCH_TSV_BACKFILL_SQL: &str = r#"UPDATE relay_notes
SET search_tsv = to_tsvector('simple', coalesce(content_text, ''))
WHERE search_tsv IS DISTINCT FROM to_tsvector('simple', coalesce(content_text, ''))"#;

const PG_SEARCH_TSV_INDEX_SQL: &str =
    "CREATE INDEX IF NOT EXISTS idx_relay_notes_search_tsv ON relay_notes USING GIN (search_tsv)";

const PG_SEARCH_TSV_TRIGGER_SQL: &str = r#"CREATE OR REPLACE FUNCTION relay_notes_search_tsv_sync() RETURNS trigger AS $$
BEGIN
  NEW.search_tsv := to_tsvector('simple', coalesce(NEW.content_text, ''));
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS relay_notes_search_tsv_tr ON relay_notes;
CREATE TRIGGER relay_notes_search_tsv_tr
  BEFORE INSERT OR UPDATE OF content_text ON relay_notes
  FOR EACH ROW EXECUTE FUNCTION relay_notes_search_tsv_sync()"#;

const PG_TAG_TSV_ADD_COLUMN_SQL: &str = r#"ALTER TABLE relay_note_tags
  ADD COLUMN IF NOT EXISTS tag_tsv tsvector GENERATED ALWAYS AS (
    to_tsvector('simple', coalesce(tag, ''))
  ) STORED"#;

const PG_TAG_TSV_BACKFILL_SQL: &str = r#"UPDATE relay_note_tags
SET tag_tsv = to_tsvector('simple', coalesce(tag, ''))
WHERE tag_tsv IS DISTINCT FROM to_tsvector('simple', coalesce(tag, ''))"#;

const PG_TAG_TSV_INDEX_SQL: &str =
    "CREATE INDEX IF NOT EXISTS idx_relay_note_tags_tsv ON relay_note_tags USING GIN (tag_tsv)";

const PG_TAG_TSV_TRIGGER_SQL: &str = r#"CREATE OR REPLACE FUNCTION relay_note_tags_tag_tsv_sync() RETURNS trigger AS $$
BEGIN
  NEW.tag_tsv := to_tsvector('simple', coalesce(NEW.tag, ''));
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS relay_note_tags_tag_tsv_tr ON relay_note_tags;
CREATE TRIGGER relay_note_tags_tag_tsv_tr
  BEFORE INSERT OR UPDATE OF tag ON relay_note_tags
  FOR EACH ROW EXECUTE FUNCTION relay_note_tags_tag_tsv_sync()"#;

/// Returns `Some(true)` for a generated column, `Some(false)` for a plain
/// column, and `None` when the column does not exist.
fn pg_column_is_generated(conn: &mut PgConn, table: &str, column: &str) -> Result<Option<bool>> {
    // Avoid a `$1::regclass` cast: tokio-postgres would infer the parameter as
    // `regclass` while we send text. `to_regclass` resolves the unqualified name
    // through the same search_path as the DDL in the schema file.
    let row = conn.query_opt(
        "SELECT a.attgenerated <> '' AS generated
         FROM pg_attribute a
         WHERE a.attrelid = to_regclass($1)
           AND a.attname::text = $2
           AND NOT a.attisdropped",
        &[&table, &column],
    )?;
    Ok(row.map(|r| r.get(0)))
}

fn migrate_postgres_search_tsv(conn: &mut PgConn) -> Result<()> {
    match pg_column_is_generated(conn, "relay_notes", "search_tsv")? {
        None => {
            conn.batch_execute(PG_SEARCH_TSV_ADD_COLUMN_SQL)?;
            info!("postgres migration: added generated relay_notes.search_tsv column");
        }
        Some(true) => {
            debug!("postgres migration: relay_notes.search_tsv is already generated");
        }
        Some(false) => {
            conn.batch_execute(PG_SEARCH_TSV_BACKFILL_SQL)?;
            conn.batch_execute(PG_SEARCH_TSV_TRIGGER_SQL)?;
            info!(
                "postgres migration: backfilled relay_notes.search_tsv and installed sync trigger"
            );
        }
    }
    conn.batch_execute(PG_SEARCH_TSV_INDEX_SQL)?;

    match pg_column_is_generated(conn, "relay_note_tags", "tag_tsv")? {
        None => {
            conn.batch_execute(PG_TAG_TSV_ADD_COLUMN_SQL)?;
            info!("postgres migration: added generated relay_note_tags.tag_tsv column");
        }
        Some(true) => {
            debug!("postgres migration: relay_note_tags.tag_tsv is already generated");
        }
        Some(false) => {
            conn.batch_execute(PG_TAG_TSV_BACKFILL_SQL)?;
            conn.batch_execute(PG_TAG_TSV_TRIGGER_SQL)?;
            info!(
                "postgres migration: backfilled relay_note_tags.tag_tsv and installed sync trigger"
            );
        }
    }
    conn.batch_execute(PG_TAG_TSV_INDEX_SQL)?;
    Ok(())
}

enum UpsertUserResult {
    Created,
    Exists,
    Updated,
    Unauthorized,
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let v = headers
        .get("Authorization")?
        .to_str()
        .ok()?
        .trim()
        .to_string();
    let v = v
        .strip_prefix("Bearer ")
        .or_else(|| v.strip_prefix("bearer "))?;
    let v = v.trim();
    if v.is_empty() {
        None
    } else {
        Some(v.to_string())
    }
}

/// Constant-time comparison for credentials. Length differences are not
/// secret; the byte comparison itself must not short-circuit (H-14 / B5).
fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.ct_eq(b).into()
}

fn ct_eq_str(a: &str, b: &str) -> bool {
    ct_eq_bytes(a.as_bytes(), b.as_bytes())
}

fn token_matches(expected: &str, provided: Option<&str>) -> bool {
    match provided {
        Some(p) if !p.is_empty() => ct_eq_str(expected, p),
        _ => false,
    }
}

struct RateLimiter {
    inner: Mutex<HashMap<String, WindowCounter>>,
    noisy: Mutex<HashMap<String, NoisyState>>,
    noisy_backoff_base_secs: u64,
    noisy_backoff_max_secs: u64,
    redis: Option<Vec<Mutex<ConnectionManager>>>,
    redis_index: AtomicUsize,
    redis_prefix: String,
}

#[derive(Clone, Copy)]
struct WindowCounter {
    window_start_ms: i64,
    count: u32,
}

#[derive(Clone, Copy)]
struct NoisyState {
    strikes: u32,
    blocked_until_ms: i64,
    last_hit_ms: i64,
}

impl RateLimiter {
    fn redis_handle(&self) -> Option<&Mutex<ConnectionManager>> {
        let redis = self.redis.as_ref()?;
        let idx = self.redis_index.fetch_add(1, Ordering::Relaxed) % redis.len();
        redis.get(idx)
    }

    async fn new(
        noisy_backoff_base_secs: u64,
        noisy_backoff_max_secs: u64,
        redis_url: Option<String>,
        redis_prefix: String,
        redis_pool_size: usize,
    ) -> Self {
        let redis = match redis_url {
            Some(url) => {
                let client = match redis::Client::open(url.as_str()) {
                    Ok(client) => client,
                    Err(e) => {
                        error!("redis init failed: {e}");
                        return Self {
                            inner: Mutex::new(HashMap::new()),
                            noisy: Mutex::new(HashMap::new()),
                            noisy_backoff_base_secs,
                            noisy_backoff_max_secs,
                            redis: None,
                            redis_index: AtomicUsize::new(0),
                            redis_prefix,
                        };
                    }
                };
                let mut conns = Vec::with_capacity(redis_pool_size.max(1));
                for _ in 0..redis_pool_size.max(1) {
                    match ConnectionManager::new(client.clone()).await {
                        Ok(conn) => conns.push(Mutex::new(conn)),
                        Err(e) => error!("redis init failed: {e}"),
                    }
                }
                if conns.is_empty() {
                    None
                } else {
                    Some(conns)
                }
            }
            None => None,
        };
        Self {
            inner: Mutex::new(HashMap::new()),
            noisy: Mutex::new(HashMap::new()),
            noisy_backoff_base_secs,
            noisy_backoff_max_secs,
            redis,
            redis_index: AtomicUsize::new(0),
            redis_prefix,
        }
    }

    async fn check(&self, ip: String, bucket: &str, per_minute: u32) -> bool {
        self.check_weighted(ip, bucket, per_minute, 1).await
    }

    async fn check_weighted(&self, ip: String, bucket: &str, per_minute: u32, weight: u32) -> bool {
        if self.noisy_block_remaining(&ip).await.is_some() {
            return false;
        }
        if let Some(ok) = self
            .redis_check_weighted(&ip, bucket, per_minute, weight)
            .await
        {
            if !ok {
                let now = now_ms();
                self.register_noisy(&ip, now).await;
            }
            return ok;
        }
        let key = format!("{bucket}:{ip}");
        let mut map = self.inner.lock().await;
        let now = now_ms();

        // Opportunistic cleanup to bound memory: prune entries inactive for >2 minutes.
        if map.len() > 10_000 {
            let cutoff = now - 120_000;
            map.retain(|_, v| v.window_start_ms >= cutoff);
        }

        let win = map.entry(key).or_insert(WindowCounter {
            window_start_ms: now,
            count: 0,
        });
        if now - win.window_start_ms > 60_000 {
            win.window_start_ms = now;
            win.count = 0;
        }
        let weight = weight.max(1);
        if win.count.saturating_add(weight) > per_minute {
            drop(map);
            self.register_noisy(&ip, now).await;
            return false;
        }
        win.count = win.count.saturating_add(weight);
        true
    }

    async fn noisy_block_remaining(&self, ip: &str) -> Option<u64> {
        if self.noisy_backoff_base_secs == 0 {
            return None;
        }
        if let Some(ttl) = self.redis_noisy_remaining(ip).await {
            return Some(ttl);
        }
        let now = now_ms();
        let mut noisy = self.noisy.lock().await;
        if noisy.len() > 10_000 {
            let cutoff = now - 24 * 3600 * 1000;
            noisy.retain(|_, v| v.last_hit_ms >= cutoff);
        }
        let state = noisy.get(ip)?;
        if state.blocked_until_ms <= now {
            return None;
        }
        let remaining_ms = state.blocked_until_ms.saturating_sub(now);
        Some((remaining_ms as u64).div_ceil(1000))
    }

    async fn register_noisy(&self, ip: &str, now: i64) {
        if self.noisy_backoff_base_secs == 0 {
            return;
        }
        if self.redis.is_some() {
            let _ = self.redis_register_noisy(ip).await;
        }
        let mut noisy = self.noisy.lock().await;
        let entry = noisy.entry(ip.to_string()).or_insert(NoisyState {
            strikes: 0,
            blocked_until_ms: 0,
            last_hit_ms: now,
        });
        if now - entry.last_hit_ms > 10 * 60 * 1000 {
            entry.strikes = 0;
        }
        entry.strikes = entry.strikes.saturating_add(1);
        let shift = entry.strikes.saturating_sub(1).min(10);
        let base = self.noisy_backoff_base_secs.saturating_mul(1u64 << shift);
        let backoff = base.min(
            self.noisy_backoff_max_secs
                .max(self.noisy_backoff_base_secs),
        );
        entry.blocked_until_ms = now + (backoff as i64).saturating_mul(1000);
        entry.last_hit_ms = now;
    }

    async fn redis_check_weighted(
        &self,
        ip: &str,
        bucket: &str,
        per_minute: u32,
        weight: u32,
    ) -> Option<bool> {
        let redis = self.redis_handle()?;
        let key = format!(
            "{}:rl:{}:{}:{}",
            self.redis_prefix,
            bucket,
            ip,
            now_ms() / 60_000
        );
        let script = r#"
            local v = redis.call("INCRBY", KEYS[1], ARGV[1])
            if v == tonumber(ARGV[1]) then
              redis.call("EXPIRE", KEYS[1], 60)
            end
            return v
        "#;
        let mut conn = redis.lock().await;
        let res: redis::RedisResult<i64> = redis::Script::new(script)
            .key(key)
            .arg(weight.max(1) as i64)
            .invoke_async(&mut *conn)
            .await;
        match res {
            Ok(v) => Some(v <= per_minute as i64),
            Err(e) => {
                error!("redis rate limit error: {e}");
                None
            }
        }
    }

    async fn redis_noisy_remaining(&self, ip: &str) -> Option<u64> {
        let redis = self.redis_handle()?;
        let key = format!("{}:noisy:block:{}", self.redis_prefix, ip);
        let mut conn = redis.lock().await;
        let ttl: redis::RedisResult<i64> = conn.ttl(key).await;
        match ttl {
            Ok(v) if v > 0 => Some(v as u64),
            _ => None,
        }
    }

    async fn redis_register_noisy(&self, ip: &str) -> Option<()> {
        let redis = self.redis_handle()?;
        let base = self.noisy_backoff_base_secs.max(1);
        let max = self.noisy_backoff_max_secs.max(base);
        let mut conn = redis.lock().await;
        let strikes_key = format!("{}:noisy:strikes:{}", self.redis_prefix, ip);
        let block_key = format!("{}:noisy:block:{}", self.redis_prefix, ip);
        let strikes: i64 = conn.incr(&strikes_key, 1).await.ok()?;
        let _: redis::RedisResult<i64> = conn.expire(&strikes_key, 600).await;
        let shift = (strikes - 1).clamp(0, 10) as u32;
        let backoff = base.saturating_mul(1u64 << shift).min(max);
        let _: redis::RedisResult<()> = conn.set_ex(&block_key, 1, backoff as u64).await;
        Some(())
    }
}

fn peer_ip(peer: &SocketAddr) -> String {
    peer.ip().to_string()
}

fn client_ip(cfg: &RelayConfig, peer: &SocketAddr, headers: &HeaderMap) -> String {
    if !cfg.trust_proxy_headers {
        return peer_ip(peer);
    }

    // The relay only trusts these headers when deployed behind a reverse proxy
    // that overwrites them. Caddy *appends* the real client IP to any inbound
    // X-Forwarded-For, so the last element is the only trustworthy one; taking
    // the first let clients spoof the rate-limit/allowlist key (H-13 / RL-06).
    if let Some(v) = headers.get("X-Forwarded-For").and_then(|v| v.to_str().ok()) {
        for part in v.split(',').rev() {
            if let Some(ip) = parse_ip_str(part) {
                return ip;
            }
        }
    }
    if let Some(v) = headers.get("X-Real-IP").and_then(|v| v.to_str().ok()) {
        if let Some(ip) = parse_ip_str(v) {
            return ip;
        }
    }
    if let Some(v) = headers.get("Forwarded").and_then(|v| v.to_str().ok()) {
        if let Some(ip) = parse_forwarded_for_ip(v) {
            return ip;
        }
    }

    peer_ip(peer)
}

fn client_ip_addr(cfg: &RelayConfig, peer: &SocketAddr, headers: &HeaderMap) -> IpAddr {
    client_ip(cfg, peer, headers)
        .parse()
        .unwrap_or_else(|_| peer.ip())
}

fn is_ip_allowed(cfg: &RelayConfig, ip: IpAddr) -> bool {
    if ip_in_rules(&cfg.ip_denylist, ip) {
        return false;
    }
    if !cfg.ip_allowlist.is_empty() && !ip_in_rules(&cfg.ip_allowlist, ip) {
        return false;
    }
    true
}

fn parse_ip_str(s: &str) -> Option<String> {
    let s = s.trim().trim_matches('"').trim();
    // Bracketed IPv6, optionally with a port: [::1] or [::1]:443
    if let Some(rest) = s.strip_prefix('[') {
        let ip_part = rest.split(']').next()?.trim();
        return ip_part.parse::<IpAddr>().ok().map(|ip| ip.to_string());
    }
    // Bare address (IPv4 or IPv6).
    if let Ok(ip) = s.parse::<IpAddr>() {
        return Some(ip.to_string());
    }
    // host:port (IPv4 only; bare IPv6 already matched above).
    if let Some((host, port)) = s.rsplit_once(':') {
        if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(ip) = host.parse::<IpAddr>() {
                return Some(ip.to_string());
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
enum IpRule {
    Single(IpAddr),
    Cidr(IpAddr, u8),
}

fn parse_ip_rules(env: Option<String>) -> Vec<IpRule> {
    let Some(raw) = env else {
        return Vec::new();
    };
    raw.split([',', ' ', '\n', '\t'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .filter_map(parse_ip_rule)
        .collect()
}

fn parse_ip_rule(s: &str) -> Option<IpRule> {
    let s = s.trim();
    if let Some((addr, prefix)) = s.split_once('/') {
        let ip: IpAddr = addr.trim().parse().ok()?;
        let prefix: u8 = prefix.trim().parse().ok()?;
        return Some(IpRule::Cidr(ip, prefix));
    }
    let ip: IpAddr = s.parse().ok()?;
    Some(IpRule::Single(ip))
}

fn ip_in_rules(rules: &[IpRule], ip: IpAddr) -> bool {
    rules.iter().any(|rule| match rule {
        IpRule::Single(addr) => *addr == ip,
        IpRule::Cidr(addr, prefix) => ip_in_cidr(ip, *addr, *prefix),
    })
}

fn ip_in_cidr(ip: IpAddr, base: IpAddr, prefix: u8) -> bool {
    match (ip, base) {
        (IpAddr::V4(ip), IpAddr::V4(base)) => {
            let prefix = prefix.min(32);
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - prefix)
            };
            (u32::from(ip) & mask) == (u32::from(base) & mask)
        }
        (IpAddr::V6(ip), IpAddr::V6(base)) => {
            let prefix = prefix.min(128);
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - prefix)
            };
            (u128::from(ip) & mask) == (u128::from(base) & mask)
        }
        _ => false,
    }
}

fn parse_forwarded_for_ip(forwarded: &str) -> Option<String> {
    // Forwarded: for=...;proto=https;host=...
    // Multiple forwarded elements may be present; the last one is the one added
    // by our trusted proxy.
    let mut last = None;
    for part in forwarded.split(';') {
        let part = part.trim();
        let lower = part.to_ascii_lowercase();
        if !lower.starts_with("for=") {
            continue;
        }
        let raw = part.split_once('=')?.1.trim();
        if let Some(ip) = parse_ip_str(raw) {
            last = Some(ip);
        }
    }
    last
}

#[allow(clippy::result_large_err)]
async fn admin_guard(
    state: &AppState,
    peer: &SocketAddr,
    headers: &HeaderMap,
    action: &str,
    username: Option<&str>,
) -> std::result::Result<AdminAuditContext, Response> {
    let ip = client_ip(&state.cfg, peer, headers);
    let meta = audit_meta_from_headers(headers);
    if !state
        .limiter
        .check(ip.clone(), "admin", state.cfg.rate_limit_admin_per_min)
        .await
    {
        let _ = state
            .db
            .clone()
            .insert_admin_audit(
                action,
                username,
                None,
                Some(&ip),
                false,
                Some("rate limited"),
                &meta,
            )
            .await;
        return Err((StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response());
    }
    if !is_authorized_admin(&state.cfg, headers) {
        let _ = state
            .db
            .clone()
            .insert_admin_audit(
                action,
                username,
                None,
                Some(&ip),
                false,
                Some("unauthorized"),
                &meta,
            )
            .await;
        return Err((StatusCode::UNAUTHORIZED, "admin token required").into_response());
    }
    Ok(AdminAuditContext { ip, meta })
}

#[derive(Debug, Deserialize)]
struct PeerReq {
    url: String,
}

#[derive(Debug, Deserialize)]
struct UserBlocksReq {
    #[serde(default)]
    blocked_actors: Vec<String>,
    #[serde(default)]
    blocked_domains: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct BlockReq {
    kind: String,
    value: String,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    expires_at_ms: Option<i64>,
}

/// Public relay directory used by peers to learn which users are hosted here.
async fn relay_user_directory(State(state): State<AppState>) -> impl IntoResponse {
    let db = state.db.clone();
    let users = db.list_local_usernames().await.unwrap_or_default();
    drop(db);
    let body = serde_json::json!({
        "relay": relay_self_base(&state.cfg),
        "users": users,
    });
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

async fn admin_list_peers(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_peers", None).await {
        return resp;
    }
    let db = state.db.clone();
    let peers = db.list_peers().await.unwrap_or_default();
    drop(db);
    let body = serde_json::json!({
        "peers": peers
            .into_iter()
            .map(|(url, seen)| serde_json::json!({"url": url, "last_seen_ms": seen}))
            .collect::<Vec<_>>()
    });
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

async fn admin_add_peer(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<PeerReq>,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_add_peer", None).await {
        return resp;
    }
    let url = req.url.trim().trim_end_matches('/').to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid peer url").into_response();
    }
    let db = state.db.clone();
    match db.upsert_peer(&url).await {
        Ok(()) => (StatusCode::OK, "ok").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

async fn admin_delete_peer(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_delete_peer", None).await {
        return resp;
    }
    let Some(url) = q
        .get("url")
        .map(|s| s.trim().trim_end_matches('/').to_string())
    else {
        return (StatusCode::BAD_REQUEST, "missing url").into_response();
    };
    let db = state.db.clone();
    match db.delete_peer(&url).await {
        Ok(()) => (StatusCode::OK, "ok").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

async fn admin_list_blocks(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_blocks", None).await {
        return resp;
    }
    let db = state.db.clone();
    let blocks = db.list_relay_blocks().await.unwrap_or_default();
    drop(db);
    let body = serde_json::json!({
        "blocks": blocks
            .into_iter()
            .map(|row| serde_json::json!({
                "kind": row.kind,
                "value": row.value,
                "reason": row.reason,
                "expires_at_ms": row.expires_at_ms,
            }))
            .collect::<Vec<_>>()
    });
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

async fn admin_add_block(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<BlockReq>,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_add_block", None).await {
        return resp;
    }
    let kind = req.kind.trim().to_lowercase();
    if kind != "actor" && kind != "domain" {
        return (StatusCode::BAD_REQUEST, "kind must be actor or domain").into_response();
    }
    let value = req.value.trim().trim_end_matches('/').to_string();
    if value.is_empty() {
        return (StatusCode::BAD_REQUEST, "empty value").into_response();
    }
    let db = state.db.clone();
    match db
        .upsert_relay_block(
            &kind,
            &value,
            req.reason.as_deref(),
            Some("admin"),
            req.expires_at_ms,
        )
        .await
    {
        Ok(()) => (StatusCode::OK, "ok").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

async fn admin_delete_block(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_delete_block", None).await {
        return resp;
    }
    let (Some(kind), Some(value)) = (q.get("kind"), q.get("value")) else {
        return (StatusCode::BAD_REQUEST, "missing kind or value").into_response();
    };
    let db = state.db.clone();
    match db
        .delete_relay_block(kind.trim(), value.trim().trim_end_matches('/'))
        .await
    {
        Ok(()) => (StatusCode::OK, "ok").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

/// Per-user blocklist pushed by the core over the relay token. The relay enforces it on the
/// inbox path, so a user's moderation choices apply before the core is even reached.
async fn user_blocks_put(
    State(state): State<AppState>,
    Path(user): Path<String>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<UserBlocksReq>,
) -> impl IntoResponse {
    let token = headers
        .get("x-fedi3-relay-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if token.is_empty() {
        return (StatusCode::UNAUTHORIZED, "missing relay token").into_response();
    }
    let db = state.db.clone();
    if !db.user_token_matches(&user, token).await.unwrap_or(false) {
        return (StatusCode::UNAUTHORIZED, "invalid relay token").into_response();
    }
    match db
        .replace_user_blocks(&user, &req.blocked_actors, &req.blocked_domains)
        .await
    {
        Ok(()) => (StatusCode::OK, "ok").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

async fn admin_list_users(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_list_users", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let limit = q
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(100)
        .min(500);
    let offset = q
        .get("offset")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    let db = state.db.clone();
    match db.list_users(limit, offset).await {
        Ok(users) => {
            let _ = db
                .insert_admin_audit(
                    "admin_list_users",
                    None,
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            axum::Json(
                users
                    .into_iter()
                    .map(|(u, created_at_ms, disabled)| {
                        serde_json::json!({
                          "username": u,
                          "created_at_ms": created_at_ms,
                          "disabled": disabled != 0
                        })
                    })
                    .collect::<Vec<_>>(),
            )
            .into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_list_users",
                    None,
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response()
        }
    }
}

async fn admin_get_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_get_user", Some(&user)).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }

    let online = state.tunnels.read().await.contains_key(&user);
    let db = state.db.clone();
    let row = match db.get_user(&user).await {
        Ok(v) => v,
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_get_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response();
        }
    };
    let Some((created_at_ms, disabled)) = row else {
        let _ = db
            .insert_admin_audit(
                "admin_get_user",
                Some(&user),
                None,
                Some(&audit.ip),
                false,
                Some("not found"),
                &audit.meta,
            )
            .await;
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let (spool_count, spool_bytes) = db.spool_stats(&user).await.unwrap_or((0, 0));
    let spool_delivery = db.spool_delivery_stats(&user).await.ok();
    let _ = db
        .insert_admin_audit(
            "admin_get_user",
            Some(&user),
            None,
            Some(&audit.ip),
            true,
            None,
            &audit.meta,
        )
        .await;

    axum::Json(serde_json::json!({
      "username": user,
      "created_at_ms": created_at_ms,
      "disabled": disabled != 0,
      "online": online,
      "spool": { "count": spool_count, "bytes": spool_bytes, "delivery": spool_delivery }
    }))
    .into_response()
}

async fn admin_disable_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_disable_user", Some(&user)).await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let db = state.db.clone();
    match db.set_disabled(&user, true).await {
        Ok(()) => {
            disconnect_user_tunnels(&state, &user).await;
            let _ = db
                .insert_admin_audit(
                    "admin_disable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            (StatusCode::OK, "disabled").into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_disable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response()
        }
    }
}

async fn admin_enable_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_enable_user", Some(&user)).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let db = state.db.clone();
    match db.set_disabled(&user, false).await {
        Ok(()) => {
            let _ = db
                .insert_admin_audit(
                    "admin_enable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            (StatusCode::OK, "enabled").into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_enable_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response()
        }
    }
}

async fn admin_rotate_token(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_rotate_token", Some(&user)).await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let token = generate_token();
    let db = state.db.clone();
    match db.rotate_token(&user, &token).await {
        Ok(()) => {
            disconnect_user_tunnels(&state, &user).await;
            let _ = db
                .insert_admin_audit(
                    "admin_rotate_token",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            axum::Json(AdminRotateResponse { token }).into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_rotate_token",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response()
        }
    }
}

async fn relay_stats(
    State(state): State<AppState>,
    Query(q): Query<RelayTelemetryQuery>,
) -> impl IntoResponse {
    let _ = q;
    let telemetry = match build_self_telemetry(&state).await {
        Ok(t) => t,
        Err(e) => {
            return (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response()
        }
    };
    axum::Json(telemetry).into_response()
}

/// Public aggregate snapshot for the landing page animation.
///
/// Everything here is a count or a process-wide byte counter: no usernames, no
/// peer ids, no per-account data. Counters reset on restart, so clients must
/// treat a decrease as a restart instead of negative traffic.
async fn relay_live(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "live",
            LIVE_RATE_LIMIT_PER_MIN,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let cache =
        LIVE_CACHE.get_or_init(|| Mutex::new((Instant::now() - LIVE_CACHE_TTL, String::new())));
    {
        let guard = cache.lock().await;
        if !guard.1.is_empty() && guard.0.elapsed() < LIVE_CACHE_TTL {
            return live_response(guard.1.clone());
        }
    }

    let now = now_ms();
    let online_users = state.tunnels.read().await.len() as u64;
    let online_peers = online_peer_sessions(&*state.peer_sessions.read().await, now).len() as u64;
    let peers_seen_cutoff_ms = now.saturating_sub(30 * 24 * 3600 * 1000);

    let (total_users, peers_seen, known_peers, relay_rows) = {
        let db = state.db.clone();
        let total_users = db.count_users_total().await.unwrap_or(0);
        let peers_seen = db
            .count_peers_seen_since(peers_seen_cutoff_ms)
            .await
            .unwrap_or(0);
        let known_peers = db
            .list_peer_directory("", 500)
            .await
            .map(|v| v.len() as u64)
            .unwrap_or(0);
        let relay_rows = db.list_relays(200).await.unwrap_or_default();
        (total_users, peers_seen, known_peers, relay_rows)
    };

    // A relay that synced within three mesh intervals is reachable; below that
    // it is shown as offline instead of pretending the mesh is complete.
    let online_window_secs = state.cfg.peer_sync_secs.saturating_mul(3).max(300);
    let online_window_ms = (online_window_secs as i64) * 1000;
    let self_url = state
        .cfg
        .public_url
        .as_deref()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();

    let mut relays_online = 0u64;
    let mut relays_offline = 0u64;
    let mut items = Vec::new();
    for (url, base_domain, last_seen_ms, _, _) in relay_rows {
        if url.trim_end_matches('/') == self_url {
            continue;
        }
        let online = last_seen_ms > 0 && last_seen_ms >= now.saturating_sub(online_window_ms);
        if online {
            relays_online += 1;
        } else {
            relays_offline += 1;
        }
        items.push(serde_json::json!({
            "url": url,
            "base_domain": base_domain,
            "last_seen_ms": last_seen_ms,
            "online": online,
        }));
    }

    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let uptime_secs = STARTED_AT
        .get()
        .map(|started| started.elapsed().as_secs())
        .unwrap_or(0);

    let body = serde_json::json!({
        "relay_url": format!("{scheme}://{host}"),
        "timestamp_ms": now,
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_secs": uptime_secs,
        "users": { "online": online_users, "total": total_users },
        "peers": {
            "online": online_peers,
            "seen_30d": peers_seen,
            "known": known_peers,
        },
        "relays": {
            "online": relays_online,
            "offline": relays_offline,
            "total": relays_online + relays_offline,
            "items": items,
        },
        "mesh": {
            "sync_secs": state.cfg.peer_sync_secs,
            "max_hops": state.cfg.peer_max_hops,
            "online_window_secs": online_window_secs,
        },
        "traffic": {
            "forward_requests": FORWARD_REQUESTS.load(Ordering::Relaxed),
            "tunnel_request_bytes": TUNNEL_REQUEST_BYTES.load(Ordering::Relaxed),
            "tunnel_response_bytes": TUNNEL_RESPONSE_BYTES.load(Ordering::Relaxed),
            "fetch_requests": FETCH_REQUESTS.load(Ordering::Relaxed),
            "fetch_bytes": FETCH_BYTES.load(Ordering::Relaxed),
        },
    });

    let body = body.to_string();
    {
        let mut guard = cache.lock().await;
        *guard = (Instant::now(), body.clone());
    }
    live_response(body)
}

fn live_response(body: String) -> Response {
    (
        StatusCode::OK,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_TYPE, "application/json"),
        ],
        body,
    )
        .into_response()
}

async fn relay_me(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RelayMeQuery>,
) -> impl IntoResponse {
    if !is_valid_username(&q.username) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let Some(tok) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing bearer token").into_response();
    };

    let online = { state.tunnels.read().await.contains_key(&q.username) };
    let db = state.db.clone();
    let known = db.user_exists(&q.username).await.unwrap_or(false);
    let enabled = db.is_user_enabled(&q.username).await.unwrap_or(false);
    let token_ok = db.verify_token(&q.username, &tok).await.unwrap_or(false);

    axum::Json(serde_json::json!({
      "username": q.username,
      "known": known,
      "enabled": enabled,
      "online": online,
      "token_ok": token_ok
    }))
    .into_response()
}

#[derive(Debug, serde::Serialize)]
struct RelayP2pInfraResponse {
    peer_id: Option<String>,
    multiaddrs: Vec<String>,
}

fn relay_p2p_infra_multiaddrs(cfg: &RelayConfig) -> Vec<String> {
    if !cfg.p2p_infra_multiaddrs.is_empty() {
        return cfg.p2p_infra_multiaddrs.clone();
    }
    let Some(peer_id) = cfg.p2p_infra_peer_id.as_ref() else {
        return Vec::new();
    };
    let host = if let Some(host) = cfg.p2p_infra_host.as_ref() {
        host.to_string()
    } else if let Some((_, host)) = canonical_origin(cfg) {
        normalize_host(host.split(':').next().unwrap_or(&host).to_string())
    } else {
        return Vec::new();
    };
    if host.is_empty() {
        return Vec::new();
    }
    let port = cfg.p2p_infra_port;
    let mut addrs = Vec::new();
    if cfg.p2p_infra_wss_enable {
        addrs.push(format!(
            "/dns4/{host}/tcp/443/tls/sni/{host}/x-parity-ws/%2F_fedi3%2Fp2p/p2p/{peer_id}"
        ));
    }
    addrs.extend([
        format!("/dns4/{host}/tcp/{port}/p2p/{peer_id}"),
        format!("/dns4/{host}/udp/{port}/quic-v1/p2p/{peer_id}"),
    ]);
    addrs
}

async fn relay_p2p_infra(State(state): State<AppState>) -> impl IntoResponse {
    let mut cfg = state.cfg.clone();
    if std::env::var("FEDI3_P2P_INFRA_PEER_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .is_none()
    {
        let path = std::env::var("FEDI3_P2P_INFRA_PEER_ID_FILE")
            .unwrap_or_else(|_| "/p2p_infra/fedi3_p2p_peer_id".into());
        if let Ok(Ok(value)) =
            tokio::time::timeout(Duration::from_millis(200), tokio::fs::read_to_string(path)).await
        {
            let value = value.trim();
            if (32..=128).contains(&value.len()) && value.bytes().all(|c| c.is_ascii_alphanumeric())
            {
                cfg.p2p_infra_peer_id = Some(value.to_owned());
            }
        }
    }
    let multiaddrs = relay_p2p_infra_multiaddrs(&cfg);
    axum::Json(RelayP2pInfraResponse {
        peer_id: cfg.p2p_infra_peer_id.clone(),
        multiaddrs,
    })
    .into_response()
}

#[derive(Debug, serde::Deserialize)]
struct RelaySearchQuery {
    username: String,
    q: Option<String>,
    tag: Option<String>,
    limit: Option<u32>,
    cursor: Option<i64>,
    since: Option<i64>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct RelaySyncNoteItem {
    note: serde_json::Value,
    created_at_ms: i64,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct RelaySyncNotesResponse {
    items: Vec<RelaySyncNoteItem>,
    next: Option<String>,
    /// Notes removed since `since`. Older relays do not send it.
    #[serde(default)]
    deleted: Vec<String>,
}

async fn relay_search_notes(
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
    let page = if let Some(search) = state.search.as_ref() {
        match search
            .search_notes(&query, &tag, limit, cursor, since)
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
            .search_relay_notes(
                &query,
                &tag,
                limit,
                cursor,
                since,
                state.cfg.search_total_mode,
            )
            .await
        {
            Ok(p) => p,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
        }
    };
    let mut items: Vec<serde_json::Value> = page
        .items
        .into_iter()
        .filter_map(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .filter(|note| !relay_story_expired(note) && note_visibility::is_public(note))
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

async fn relay_sync_notes(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<RelaySyncNotesQuery>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "relay_sync",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let limit = q.limit.unwrap_or(200).min(200);
    let db = state.db.clone();
    let page = match db.list_relay_notes_sync(limit, q.since, q.cursor).await {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    };
    let items = page
        .items
        .into_iter()
        .filter_map(|(note_json, created_at_ms)| {
            serde_json::from_str::<serde_json::Value>(&note_json)
                .ok()
                .filter(note_visibility::is_public)
                .map(|note| RelaySyncNoteItem {
                    note,
                    created_at_ms,
                })
        })
        .collect::<Vec<_>>();
    // Once per sync: the following pages carry a cursor.
    let deleted = if q.cursor.is_none() {
        match db.run(move |db| db.relay_note_tombstones(q.since)).await {
            Ok(v) => v,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
        }
    } else {
        Vec::new()
    };
    axum::Json(RelaySyncNotesResponse {
        items,
        next: page.next,
        deleted,
    })
    .into_response()
}

async fn relay_search_users(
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
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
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

async fn relay_search_hashtags(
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
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    };
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(name, count)| serde_json::json!({ "name": name, "count": count }))
        .collect();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

#[derive(Debug, serde::Deserialize)]
struct RelayCoverageQuery {
    username: Option<String>,
}

async fn relay_search_coverage(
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

async fn relay_reindex(State(state): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !is_authorized_admin(&state.cfg, &headers) {
        return (StatusCode::UNAUTHORIZED, "admin token required").into_response();
    }
    let st = state.clone();
    tokio::spawn(async move {
        if let Err(e) = run_outbox_index_once(&st).await {
            error!("manual reindex failed: {e:#}");
        }
    });
    (StatusCode::ACCEPTED, "reindex started").into_response()
}

async fn relay_list(
    State(state): State<AppState>,
    Query(q): Query<RelayTelemetryQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(200).min(500);
    let db = state.db.clone();
    let rows = match db.list_relays(limit).await {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    };
    drop(db);

    let mut relays = Vec::new();
    for (url, base_domain, last_seen_ms, last_json, sign_pubkey_b64) in rows {
        let parsed: Option<serde_json::Value> = last_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok());
        relays.push(serde_json::json!({
          "relay_url": url,
          "base_domain": base_domain,
          "last_seen_ms": last_seen_ms,
          "sign_pubkey_b64": sign_pubkey_b64,
          "telemetry": parsed,
        }));
    }
    axum::Json(serde_json::json!({ "relays": relays })).into_response()
}

async fn relay_peers(
    State(state): State<AppState>,
    Query(q): Query<RelayPeersQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(200).min(500);
    let query = q.q.unwrap_or_default();
    let online_peers = online_peer_sessions(&*state.peer_sessions.read().await, now_ms());
    let db = state.db.clone();
    let rows = match db.list_peer_directory(&query, limit).await {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    };
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(peer_id, username, actor_url)| {
            serde_json::json!({
              "peer_id": peer_id,
              "username": username,
              "actor_url": actor_url,
              "online": online_peers.contains(&(actor_url.clone(), peer_id.clone())),
            })
        })
        .collect();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

async fn relay_telemetry_post(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(input): axum::Json<RelayTelemetry>,
) -> impl IntoResponse {
    // Optional auth.
    if let Some(expected) = &state.cfg.telemetry_token {
        let got = headers
            .get("X-Fedi3-Telemetry-Token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !ct_eq_str(got, expected) {
            return (StatusCode::UNAUTHORIZED, "telemetry token required").into_response();
        }
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "telemetry",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if !(input.relay_url.starts_with("http://") || input.relay_url.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid relay_url").into_response();
    }

    // Verify relay telemetry signature (TOFU pinning per relay_url).
    let provided_pk = match input.sign_pubkey_b64.as_deref() {
        Some(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => return (StatusCode::BAD_REQUEST, "missing sign_pubkey_b64").into_response(),
    };
    if input
        .signature_b64
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        return (StatusCode::BAD_REQUEST, "missing signature_b64").into_response();
    }

    // Store incoming relay + its advertised relays.
    let db = state.db.clone();

    if let Ok(Some(existing)) = db.get_relay_pubkey_b64(&input.relay_url).await {
        if existing.trim() != provided_pk {
            return (StatusCode::UNAUTHORIZED, "relay pubkey mismatch").into_response();
        }
    }
    if let Err(_e) = verify_telemetry_signature(&input) {
        return (StatusCode::UNAUTHORIZED, "bad telemetry signature").into_response();
    }

    // A self-signed payload alone does not prove control of its claimed origin.
    let origin = match reqwest::Url::parse(&input.relay_url) {
        Ok(url)
            if url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && (url.scheme() == "https" || state.cfg.allow_private_remote_fetch) =>
        {
            url
        }
        _ => return (StatusCode::BAD_REQUEST, "invalid relay origin").into_response(),
    };
    let proof_url = format!(
        "{}/_fedi3/relay/stats",
        origin.as_str().trim_end_matches('/')
    );
    let proof = fetch_peer_json::<RelayTelemetry>(
        &state,
        &proof_url,
        "application/json",
        MAX_PEER_PAGE_BYTES,
    )
    .await;
    match proof {
        Ok(proof)
            if proof.relay_url.trim_end_matches('/') == input.relay_url.trim_end_matches('/')
                && proof.sign_pubkey_b64.as_deref() == Some(provided_pk.as_str())
                && verify_telemetry_signature(&proof).is_ok() => {}
        _ => return (StatusCode::UNAUTHORIZED, "relay origin proof failed").into_response(),
    }

    let telemetry_json = serde_json::to_string(&input).ok();
    let _ = db
        .upsert_relay(
            &input.relay_url,
            input.base_domain.clone(),
            telemetry_json,
            Some(provided_pk.clone()),
        )
        .await;
    for r in &input.relays {
        if r.starts_with("http://") || r.starts_with("https://") {
            let _ = db.upsert_relay(r, None, None, None).await;
        }
    }
    for u in &input.users {
        let username = u.username.trim();
        let actor_url = u.actor_url.trim();
        if username.is_empty() || actor_url.is_empty() {
            continue;
        }
        let _ = db
            .upsert_relay_user_directory(username, actor_url, &input.relay_url)
            .await;
        let stub = actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
        let doc = MeiliUserDoc {
            id: meili_doc_id(actor_url),
            username: username.to_string(),
            actor_url: actor_url.to_string(),
            actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
            updated_at_ms: now_ms(),
        };
        state.meili_index_user(doc);
    }
    for p in &input.peers {
        let peer_id = p.peer_id.trim();
        let username = p.username.trim();
        let actor_url = p.actor_url.trim();
        if peer_id.is_empty() || username.is_empty() || actor_url.is_empty() {
            continue;
        }
        let _ = db.upsert_peer_directory(peer_id, username, actor_url).await;
        let stub = actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
        let doc = MeiliUserDoc {
            id: meili_doc_id(actor_url),
            username: username.to_string(),
            actor_url: actor_url.to_string(),
            actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
            updated_at_ms: now_ms(),
        };
        state.meili_index_user(doc);
    }
    drop(db);

    // Reply with our telemetry snapshot (includes our known relays list).
    match build_self_telemetry(&state).await {
        Ok(t) => axum::Json(t).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response(),
    }
}

#[derive(Debug, serde::Deserialize)]
struct RelayMoveReq {
    username: String,
    moved_to_actor: String,
}

async fn relay_move_post(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<RelayMoveReq>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "move",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let user = req.username.trim().to_string();
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let moved_to = req.moved_to_actor.trim().to_string();
    if !(moved_to.starts_with("http://") || moved_to.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid moved_to_actor").into_response();
    }

    let bearer = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else if let Some(tok) = bearer.as_deref() {
        db.verify_token(&user, tok).await.unwrap_or(false)
    } else {
        false
    };

    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }

    // A move to the same actor would make every collection fetch redirect to
    // itself forever; treat it as clearing the move.
    let self_actor = format!("{}/users/{}", relay_self_base(&state.cfg), user);
    if moved_to.trim_end_matches('/') == self_actor.trim_end_matches('/') {
        if let Err(e) = db.clear_user_move(&user).await {
            return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response();
        }
        return (StatusCode::OK, "ok").into_response();
    }

    if let Err(e) = db.set_user_move(&user, &moved_to).await {
        return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response();
    }
    (StatusCode::OK, "ok").into_response()
}

async fn relay_move_delete(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "move",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }

    let bearer = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let db = state.db.clone();
    let authorized = if is_authorized_admin(&state.cfg, &headers) {
        true
    } else if let Some(tok) = bearer.as_deref() {
        db.verify_token(&user, tok).await.unwrap_or(false)
    } else {
        false
    };
    if !authorized {
        return (StatusCode::UNAUTHORIZED, "admin or user token required").into_response();
    }
    let _ = db.clear_user_move(&user).await;
    (StatusCode::OK, "ok").into_response()
}

async fn relay_move_notice_post(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "move_notice",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let notice: RelayMoveNotice = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid json").into_response(),
    };
    let user = notice.username.trim().to_string();
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let moved_to = notice.moved_to_actor.trim().to_string();
    if !(moved_to.starts_with("http://") || moved_to.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid moved_to_actor").into_response();
    }

    // Hop protection.
    let hop = headers
        .get("X-Fedi3-Notice-Hop")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    if hop > 5 {
        return (StatusCode::OK, "ok").into_response();
    }

    let bearer = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());

    let sig_ok = match verify_move_notice_signature(&state, &headers, &user, &body).await {
        Ok(v) => v,
        Err(e) => {
            error!(%user, "move_notice signature error: {e}");
            false
        }
    };

    let db = state.db.clone();
    let authorized = if sig_ok || is_authorized_admin(&state.cfg, &headers) {
        true
    } else if let Some(tok) = bearer.as_deref() {
        db.verify_token(&user, tok).await.unwrap_or(false)
    } else {
        false
    };
    if !authorized {
        return (
            StatusCode::UNAUTHORIZED,
            "signature or admin/user token required",
        )
            .into_response();
    }

    let notice_id = notice_id_hex(&notice);
    if db.has_move_notice(&notice_id).await.unwrap_or(false) {
        // Already seen: ensure mapping exists and stop.
        let _ = db.set_user_move(&user, &moved_to).await;
        return (StatusCode::OK, "ok").into_response();
    }

    if let Err(e) = db.set_user_move(&user, &moved_to).await {
        return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response();
    }
    let _ = db
        .upsert_move_notice(
            &notice_id,
            &serde_json::to_string(&notice).unwrap_or_default(),
        )
        .await;
    drop(db);

    // Fan-out the signed notice to other relays (best-effort).
    tokio::spawn(fanout_move_notice(
        state.clone(),
        notice_id,
        body.to_vec(),
        hop + 1,
    ));

    (StatusCode::OK, "ok").into_response()
}

async fn webrtc_signal_send(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: OriginalUri,
    body: Bytes,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "webrtc_send",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if body.len() > 256 * 1024 {
        return (StatusCode::PAYLOAD_TOO_LARGE, "payload too large").into_response();
    }

    let req: WebRtcSignalSendReq = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid json").into_response(),
    };
    let to_peer_id = req.to_peer_id.trim().to_string();
    if to_peer_id.is_empty() || to_peer_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid to_peer_id").into_response();
    }
    let session_id = req.session_id.trim().to_string();
    if session_id.is_empty() || session_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid session_id").into_response();
    }
    let kind = req.kind.trim().to_ascii_lowercase();
    if kind != "offer" && kind != "answer" && kind != "candidate" {
        return (StatusCode::BAD_REQUEST, "invalid kind").into_response();
    }

    let (actor, _actor_json) = match verify_actor_signature_for_request(
        &state,
        &Method::POST,
        &uri.0,
        &headers,
        Some(&body),
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };

    // Backpressure / anti-abuse: cap queued signals per peer.
    {
        let db = state.db.clone();
        match db.count_webrtc_signals_for_peer(&to_peer_id).await {
            Ok(n) if n >= state.cfg.webrtc_signal_max_per_peer as u64 => {
                return (StatusCode::TOO_MANY_REQUESTS, "queue full").into_response();
            }
            Ok(_) => {}
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
        }
    }

    let signal_id = generate_token();
    let payload_json = serde_json::to_string(&req.payload).unwrap_or_else(|_| "null".to_string());
    {
        let db = state.db.clone();
        if let Err(e) = db
            .insert_webrtc_signal(
                &signal_id,
                &to_peer_id,
                &actor,
                &session_id,
                &kind,
                &payload_json,
            )
            .await
        {
            return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response();
        }
    }

    axum::Json(serde_json::json!({ "ok": true, "id": signal_id })).into_response()
}

async fn webrtc_signal_poll(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: OriginalUri,
    Query(q): Query<WebRtcSignalPollQuery>,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "webrtc_poll",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let to_peer_id = q.to_peer_id.unwrap_or_default().trim().to_string();
    if to_peer_id.is_empty() || to_peer_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid to_peer_id").into_response();
    }
    let limit = q.limit.unwrap_or(50).clamp(1, 200);

    let (actor, actor_json) = match verify_actor_signature_for_request(
        &state,
        &Method::GET,
        &uri.0,
        &headers,
        None,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };
    let actor_peer = extract_peer_id_from_actor_json(&actor_json).unwrap_or_default();
    if actor_peer != to_peer_id {
        return (StatusCode::FORBIDDEN, "peer mismatch").into_response();
    }

    let rows = {
        let db = state.db.clone();
        match db.list_webrtc_signals(&to_peer_id, limit).await {
            Ok(v) => v,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
        }
    };

    let mut out = Vec::new();
    for (id, from_actor, session_id, kind, payload_json) in rows {
        let payload: serde_json::Value =
            serde_json::from_str(&payload_json).unwrap_or(serde_json::Value::Null);
        out.push(serde_json::json!({
          "id": id,
          "from_actor": from_actor,
          "session_id": session_id,
          "kind": kind,
          "payload": payload,
        }));
    }

    axum::Json(serde_json::json!({ "ok": true, "actor": actor, "messages": out })).into_response()
}

async fn webrtc_signal_ack(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    uri: OriginalUri,
    body: Bytes,
) -> impl IntoResponse {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "webrtc_ack",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if body.len() > 64 * 1024 {
        return (StatusCode::PAYLOAD_TOO_LARGE, "payload too large").into_response();
    }

    let req: WebRtcSignalAckReq = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid json").into_response(),
    };
    let to_peer_id = req.to_peer_id.trim().to_string();
    if to_peer_id.is_empty() || to_peer_id.len() > 128 {
        return (StatusCode::BAD_REQUEST, "invalid to_peer_id").into_response();
    }

    let (_actor, actor_json) = match verify_actor_signature_for_request(
        &state,
        &Method::POST,
        &uri.0,
        &headers,
        Some(&body),
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            return (StatusCode::UNAUTHORIZED, format!("signature invalid: {e}")).into_response()
        }
    };
    let actor_peer = extract_peer_id_from_actor_json(&actor_json).unwrap_or_default();
    if actor_peer != to_peer_id {
        return (StatusCode::FORBIDDEN, "peer mismatch").into_response();
    }

    let deleted = {
        let db = state.db.clone();
        match db.delete_webrtc_signals(&to_peer_id, &req.ids).await {
            Ok(v) => v,
            Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
        }
    };

    axum::Json(serde_json::json!({ "ok": true, "deleted": deleted })).into_response()
}

async fn admin_delete_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(user): Path<String>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_delete_user", Some(&user)).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }

    // Disable before collecting blobs: new quota reservations are refused.
    if state.db.set_disabled(&user, true).await.is_err() {
        return (StatusCode::BAD_GATEWAY, "cannot prepare account deletion").into_response();
    }
    disconnect_user_tunnels(&state, &user).await;
    loop {
        let batch = match state.db.list_user_media(&user).await {
            Ok(batch) => batch,
            Err(_) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    "media cleanup pending; retry deletion",
                )
                    .into_response()
            }
        };
        if batch.is_empty() {
            break;
        }
        for item in batch {
            if item
                .backend
                .strip_prefix("pending:")
                .unwrap_or(&item.backend)
                != state.media_cfg.backend
            {
                return (
                    StatusCode::CONFLICT,
                    "configure original media backend and retry deletion",
                )
                    .into_response();
            }
            if delete_media_blobs(&state, &item.storage_key).await.is_err()
                || state.db.delete_media_item(&user, &item.id).await.is_err()
            {
                return (
                    StatusCode::BAD_GATEWAY,
                    "media cleanup pending; account disabled; retry deletion",
                )
                    .into_response();
            }
        }
    }

    let db = state.db.clone();
    match db.delete_user(&user).await {
        Ok(true) => {
            let _ = db
                .insert_admin_audit(
                    "admin_delete_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            (StatusCode::OK, "deleted").into_response()
        }
        Ok(false) => {
            let _ = db
                .insert_admin_audit(
                    "admin_delete_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("not found"),
                    &audit.meta,
                )
                .await;
            (StatusCode::NOT_FOUND, "not found").into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_delete_user",
                    Some(&user),
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response()
        }
    }
}

async fn admin_audit_list(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let audit = match admin_guard(&state, &peer, &headers, "admin_audit_list", None).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let limit = q
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200)
        .min(500);
    let offset = q
        .get("offset")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);
    let db = state.db.clone();
    match db.list_admin_audit(limit, offset).await {
        Ok(rows) => {
            let _ = db
                .insert_admin_audit(
                    "admin_audit_list",
                    None,
                    None,
                    Some(&audit.ip),
                    true,
                    None,
                    &audit.meta,
                )
                .await;
            axum::Json(
                rows.into_iter()
                    .map(
                        |(
                            id,
                            action,
                            username,
                            actor,
                            ip,
                            ok,
                            detail,
                            created_at_ms,
                            request_id,
                            correlation_id,
                            user_agent,
                        )| {
                            serde_json::json!({
                                "id": id,
                                "action": action,
                                "username": username,
                                "actor": actor,
                                "ip": ip,
                                "ok": ok,
                                "detail": detail,
                                "created_at_ms": created_at_ms,
                                "request_id": request_id,
                                "correlation_id": correlation_id,
                                "user_agent": user_agent
                            })
                        },
                    )
                    .collect::<Vec<_>>(),
            )
            .into_response()
        }
        Err(e) => {
            let _ = db
                .insert_admin_audit(
                    "admin_audit_list",
                    None,
                    None,
                    Some(&audit.ip),
                    false,
                    Some("db error"),
                    &audit.meta,
                )
                .await;
            (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response()
        }
    }
}

fn generate_token() -> String {
    // 24 random bytes -> 48 hex chars
    let mut b = [0u8; 24];
    use rand::RngCore as _;
    rand::rngs::OsRng.fill_bytes(&mut b);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

fn generate_media_id(ext: &str) -> String {
    let mut b = [0u8; 16];
    use rand::RngCore as _;
    rand::rngs::OsRng.fill_bytes(&mut b);
    let id = b.iter().map(|v| format!("{v:02x}")).collect::<String>();
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if ext.is_empty() {
        id
    } else {
        format!("{id}.{ext}")
    }
}

fn token_hash_hex(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    let bytes = hasher.finalize();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn meili_doc_id(raw: &str) -> String {
    token_hash_hex(raw)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

async fn fetch_peer_hello(
    state: &AppState,
    user: &str,
    tunnel_tx: mpsc::Sender<TunnelRequest>,
) -> Result<Option<PeerHello>> {
    let id = format!("{user}-hello-{}", REQ_ID.fetch_add(1, Ordering::Relaxed));
    let req = RelayHttpRequest {
        id: id.clone(),
        method: Method::GET.to_string(),
        path: "/_fedi3/hello".to_string(),
        query: "".to_string(),
        headers: vec![("accept".to_string(), "application/json".to_string())],
        body_b64: "".to_string(),
    };
    let (resp_tx, resp_rx) = oneshot::channel();
    let msg = TunnelRequest {
        id: id.clone(),
        req,
        resp_tx,
    };
    if tunnel_tx.send(msg).await.is_err() {
        return Ok(None);
    }
    let Ok(resp) =
        tokio::time::timeout(Duration::from_secs(state.cfg.tunnel_timeout_secs), resp_rx).await
    else {
        return Ok(None);
    };
    let Ok(resp) = resp else { return Ok(None) };
    if resp.status != 200 {
        return Ok(None);
    }
    let bytes = match B64.decode(resp.body_b64.as_bytes()) {
        Ok(b) => b,
        Err(_) => return Ok(None),
    };
    let hello: PeerHello = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    Ok(Some(hello))
}

async fn build_self_telemetry(state: &AppState) -> Result<RelayTelemetry> {
    let online_users = state.tunnels.read().await.len() as u64;
    let online_peers =
        online_peer_sessions(&*state.peer_sessions.read().await, now_ms()).len() as u64;

    let peers_seen_window_ms: i64 = 30 * 24 * 3600 * 1000;
    let cutoff_ms = now_ms().saturating_sub(peers_seen_window_ms);
    let search_window_ms: i64 = 24 * 3600 * 1000;
    let search_cutoff_ms = now_ms().saturating_sub(search_window_ms);
    let relay_sync_window_ms: i64 = 24 * 3600 * 1000;
    let relay_sync_cutoff_ms = now_ms().saturating_sub(relay_sync_window_ms);
    let (
        total_users,
        total_peers_seen,
        relays,
        users,
        peers,
        search_indexed_users,
        search_last_index_ms,
        search_relays_total,
        search_relays_synced,
        search_relays_last_sync_ms,
    ) = {
        let db = state.db.clone();
        let total_users = db.count_users_total().await.unwrap_or(0);
        let total_peers_seen = db.count_peers_seen_since(cutoff_ms).await.unwrap_or(0);
        let relays = db
            .list_relays(500)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _, _, _, _)| url)
            .collect::<Vec<_>>();
        let relay_sync = db.list_relay_sync_state().await.unwrap_or_default();
        let mut relays_total = 0u64;
        let mut relays_synced = 0u64;
        let mut last_sync_ms = None;
        for (relay_url, last_ms) in relay_sync {
            let _ = relay_url;
            relays_total += 1;
            if last_ms >= relay_sync_cutoff_ms {
                relays_synced += 1;
            }
            if last_sync_ms.map(|v| last_ms > v).unwrap_or(true) {
                last_sync_ms = Some(last_ms);
            }
        }
        let search_indexed_users = db
            .count_outbox_indexed_since(search_cutoff_ms)
            .await
            .unwrap_or(0);
        let search_last_index_ms = db
            .relay_meta_get("search_index_last_ms")
            .await
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok());
        let users = db
            .list_users(state.cfg.telemetry_users_limit, 0)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(username, _, _)| RelayUserEntry {
                actor_url: format!(
                    "{}/users/{}",
                    user_base_url(&state.cfg, &username),
                    username
                ),
                username,
            })
            .collect::<Vec<_>>();
        let peers = db
            .list_peer_directory("", state.cfg.telemetry_peers_limit)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(peer_id, username, actor_url)| RelayPeerEntry {
                peer_id,
                username,
                actor_url,
            })
            .collect::<Vec<_>>();
        (
            total_users,
            total_peers_seen,
            relays,
            users,
            peers,
            search_indexed_users,
            search_last_index_ms,
            relays_total,
            relays_synced,
            last_sync_ms,
        )
    };

    let mut telemetry = RelayTelemetry {
        relay_url: state
            .cfg
            .public_url
            .clone()
            .unwrap_or_else(|| "unknown".to_string()),
        timestamp_ms: now_ms(),
        online_users,
        online_peers,
        total_users,
        total_peers_seen,
        peers_seen_window_ms,
        peers_seen_cutoff_ms: cutoff_ms,
        base_domain: state.cfg.base_domain.clone(),
        relays,
        search_indexed_users: Some(search_indexed_users),
        search_total_users: Some(total_users),
        search_last_index_ms,
        search_window_ms: Some(search_window_ms),
        search_relays_total: Some(search_relays_total),
        search_relays_synced: Some(search_relays_synced),
        search_relays_last_sync_ms,
        search_relay_sync_window_ms: Some(relay_sync_window_ms),
        sign_pubkey_b64: None,
        signature_b64: None,
        users,
        peers,
    };

    // Sign telemetry with our relay keypair.
    if state.cfg.public_url.is_some() {
        let db = state.db.clone();
        let (pk_b64, sk_b64) = db.load_or_create_signing_keypair_b64().await?;
        telemetry.sign_pubkey_b64 = Some(pk_b64);
        telemetry.signature_b64 = Some(sign_telemetry_b64(&telemetry, &sk_b64)?);
    }

    Ok(telemetry)
}

fn telemetry_bytes_for_signing(t: &RelayTelemetry) -> Result<Vec<u8>> {
    let mut clone = t.clone();
    clone.signature_b64 = None;
    let bytes = serde_json::to_vec(&clone)?;
    Ok(bytes)
}

fn sign_telemetry_b64(t: &RelayTelemetry, sk_b64: &str) -> Result<String> {
    let sk_bytes = B64.decode(sk_b64.as_bytes())?;
    if sk_bytes.len() != 32 {
        return Err(anyhow::anyhow!("bad signing key length"));
    }
    let mut sk = [0u8; 32];
    sk.copy_from_slice(&sk_bytes);
    let signing = ed25519_dalek::SigningKey::from_bytes(&sk);

    let bytes = telemetry_bytes_for_signing(t)?;
    let sig: ed25519_dalek::Signature = signing.sign(&bytes);
    Ok(B64.encode(sig.to_bytes()))
}

fn verify_telemetry_signature(t: &RelayTelemetry) -> Result<()> {
    let pk_b64 = t
        .sign_pubkey_b64
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing pubkey"))?
        .trim();
    let sig_b64 = t
        .signature_b64
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing signature"))?
        .trim();

    let pk_bytes = B64.decode(pk_b64.as_bytes())?;
    if pk_bytes.len() != 32 {
        return Err(anyhow::anyhow!("bad pubkey length"));
    }
    let mut pk = [0u8; 32];
    pk.copy_from_slice(&pk_bytes);
    let verifying = ed25519_dalek::VerifyingKey::from_bytes(&pk)?;

    let sig_bytes = B64.decode(sig_b64.as_bytes())?;
    if sig_bytes.len() != 64 {
        return Err(anyhow::anyhow!("bad signature length"));
    }
    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);
    let sig = ed25519_dalek::Signature::from_bytes(&sig_arr);

    // Basic freshness check (best-effort): reject extremely old/future telemetry to reduce replay abuse.
    let now = now_ms();
    if t.timestamp_ms.abs_diff(now) > 24 * 3600 * 1000 {
        return Err(anyhow::anyhow!("telemetry timestamp out of range"));
    }

    let bytes = telemetry_bytes_for_signing(t)?;
    verifying.verify(&bytes, &sig)?;
    Ok(())
}

async fn push_telemetry_once(state: &AppState) -> Result<()> {
    let Some(self_url) = state.cfg.public_url.clone() else {
        return Ok(());
    };
    let telemetry = build_self_telemetry(state).await?;

    let targets = {
        let db = state.db.clone();
        let mut out = db
            .list_relays(500)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _, _, _, _)| url)
            .collect::<Vec<_>>();
        // Ensure seeds are included.
        for r in &state.cfg.seed_relays {
            out.push(r.clone());
        }
        out.sort();
        out.dedup();
        out.retain(|u| u != &self_url);
        out
    };

    for relay_url in targets {
        let url = format!("{}/_fedi3/relay/telemetry", relay_url.trim_end_matches('/'));
        if let Err(e) =
            ensure_fetch_target_allowed(&url, state.cfg.allow_private_remote_fetch).await
        {
            debug!(relay_url = %relay_url, "telemetry push skipped: {e:#}");
            continue;
        }
        let mut req = state.http.post(url).json(&telemetry);
        if let Some(tok) = &state.cfg.telemetry_token {
            req = req.header("X-Fedi3-Telemetry-Token", tok);
        }
        let resp = match req.send().await {
            Ok(r) => r,
            Err(_) => continue,
        };
        if !resp.status().is_success() {
            continue;
        }
        // Telemetry replies can carry hundreds of relay/user/peer entries, so
        // treat them as a collection page rather than tiny metadata.
        let body = match read_body_capped(resp, MAX_PEER_PAGE_BYTES).await {
            Ok(body) => body,
            Err(e) => {
                debug!(relay_url = %relay_url, "telemetry response skipped: {e:#}");
                continue;
            }
        };
        if let Ok(remote) = serde_json::from_slice::<RelayTelemetry>(&body) {
            if remote.relay_url.trim_end_matches('/') != relay_url.trim_end_matches('/')
                || verify_telemetry_signature(&remote).is_err()
            {
                continue;
            }
            match state.db.get_relay_pubkey_b64(&relay_url).await {
                Ok(Some(pinned)) if Some(pinned.as_str()) != remote.sign_pubkey_b64.as_deref() => {
                    continue
                }
                Err(_) => continue,
                _ => {}
            }
            let telemetry_json = serde_json::to_string(&remote).ok();
            let db = state.db.clone();
            let _ = db
                .upsert_relay(
                    &remote.relay_url,
                    remote.base_domain.clone(),
                    telemetry_json,
                    remote.sign_pubkey_b64.clone(),
                )
                .await;
            for r in remote.relays {
                if r.starts_with("http://") || r.starts_with("https://") {
                    let _ = db.upsert_relay(&r, None, None, None).await;
                }
            }
            for u in &remote.users {
                let username = u.username.trim();
                let actor_url = u.actor_url.trim();
                if username.is_empty() || actor_url.is_empty() {
                    continue;
                }
                let _ = db
                    .upsert_relay_user_directory(username, actor_url, &remote.relay_url)
                    .await;
                let stub =
                    actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
                let doc = MeiliUserDoc {
                    id: meili_doc_id(actor_url),
                    username: username.to_string(),
                    actor_url: actor_url.to_string(),
                    actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
                    updated_at_ms: now_ms(),
                };
                state.meili_index_user(doc);
            }
            for p in &remote.peers {
                let peer_id = p.peer_id.trim();
                let username = p.username.trim();
                let actor_url = p.actor_url.trim();
                if peer_id.is_empty() || username.is_empty() || actor_url.is_empty() {
                    continue;
                }
                let _ = db.upsert_peer_directory(peer_id, username, actor_url).await;
                let stub =
                    actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
                let doc = MeiliUserDoc {
                    id: meili_doc_id(actor_url),
                    username: username.to_string(),
                    actor_url: actor_url.to_string(),
                    actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
                    updated_at_ms: now_ms(),
                };
                state.meili_index_user(doc);
            }
        }
    }
    Ok(())
}

async fn sync_relays_once(state: &AppState) -> Result<()> {
    let self_url = state.cfg.public_url.clone();
    let relays = {
        let db = state.db.clone();
        let mut out = db
            .list_relays(500)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _, _, _, _)| url)
            .collect::<Vec<_>>();
        for r in &state.cfg.seed_relays {
            out.push(r.clone());
        }
        out.sort();
        out.dedup();
        if let Some(self_url) = &self_url {
            out.retain(|u| u != self_url);
        }
        out
    };

    for relay_url in relays {
        if let Err(e) = sync_relay_notes(state, &relay_url).await {
            error!(relay_url = %relay_url, "relay sync failed: {e:#}");
        }
    }
    Ok(())
}

async fn sync_relay_notes(state: &AppState, relay_url: &str) -> Result<()> {
    let key = format!("relay_sync_last_ms:{relay_url}");
    let last_seen = {
        let db = state.db.clone();
        db.relay_meta_get(&key)
            .await
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
    };
    let limit = state.cfg.relay_sync_limit.clamp(1, 200);
    let mut cursor = None;
    let mut since = last_seen;
    let mut max_seen = last_seen.unwrap_or(0);
    let mut pages = 0u32;

    while pages < 3 {
        let mut url = format!(
            "{}/_fedi3/relay/sync/notes?limit={}",
            relay_url.trim_end_matches('/'),
            limit
        );
        if let Some(s) = since {
            url.push_str(&format!("&since={s}"));
        }
        if let Some(c) = cursor {
            url.push_str(&format!("&cursor={c}"));
        }
        let accept = "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\", application/json";
        let data = match fetch_peer_json::<RelaySyncNotesResponse>(
            state,
            &url,
            accept,
            MAX_PEER_PAGE_BYTES,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => {
                debug!(%url, "relay sync page skipped: {e:#}");
                break;
            }
        };
        // First the deletions: a note in the same answer was published again.
        note_visibility::apply_peer_deletions(state, relay_url, data.deleted).await;
        if data.items.is_empty() {
            break;
        }
        let db = state.db.clone();
        for item in data.items {
            if item.created_at_ms > max_seen {
                max_seen = item.created_at_ms;
            }
            if let Some(indexed) = note_to_index(&item.note) {
                let from_home = note_visibility::relay_hosts_note(relay_url, &indexed.note_id);
                let _ = db.upsert_relay_note(&indexed, from_home).await;
            }
        }
        drop(db);
        pages += 1;
        if let Some(next) = data.next.and_then(|v| v.parse::<i64>().ok()) {
            cursor = Some(next);
            since = None;
        } else {
            break;
        }
    }

    if max_seen > last_seen.unwrap_or(0) {
        let db = state.db.clone();
        let _ = db.relay_meta_set(&key, &max_seen.to_string()).await;
    }
    Ok(())
}

fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for c in input.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ => {
                if !in_tag {
                    out.push(c);
                }
            }
        }
    }
    out
}

fn extract_notes_from_value(value: &serde_json::Value) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    match value {
        serde_json::Value::Object(map) => {
            let ty = map.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if ty == "Note" {
                out.push(value.clone());
                return out;
            }
            if ty == "Create" || ty == "Update" || ty == "Announce" {
                if let Some(obj) = map.get("object") {
                    if let serde_json::Value::Object(obj_map) = obj {
                        let inner = if obj_map.get("type").and_then(|t| t.as_str()) == Some("Note")
                        {
                            Some(obj)
                        } else {
                            obj_map.get("object")
                        };
                        if let Some(note) = inner {
                            if note.get("type").and_then(|t| t.as_str()) == Some("Note") {
                                // A boost's audience says nothing about the boosted note.
                                out.push(if ty == "Announce" {
                                    note.clone()
                                } else {
                                    note_visibility::with_activity_audience(note, map)
                                });
                                return out;
                            }
                        }
                    }
                }
            }
            if ty == "OrderedCollection"
                || ty == "OrderedCollectionPage"
                || ty == "Collection"
                || ty == "CollectionPage"
            {
                if let Some(serde_json::Value::Array(arr)) =
                    map.get("orderedItems").or_else(|| map.get("items"))
                {
                    for item in arr {
                        out.extend(extract_notes_from_value(item));
                    }
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                out.extend(extract_notes_from_value(item));
            }
        }
        _ => {}
    }
    out
}

/// Expired stories must not be exposed from relay search or an offline cached
/// outbox. Keep the full JSON for non-expired visual posts and ordinary notes.
fn relay_story_expired(note: &serde_json::Value) -> bool {
    note.get("fedi3MediaKind").and_then(|v| v.as_str()) == Some("story")
        && note
            .get("expiresAt")
            .and_then(|v| v.as_str())
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .is_none_or(|expires| expires <= chrono::Utc::now())
}

fn relay_expired_activity(value: &serde_json::Value) -> bool {
    relay_story_expired(value)
        || value.get("object").is_some_and(|object| {
            relay_story_expired(object) || object.get("object").is_some_and(relay_story_expired)
        })
}

fn filter_expired_stories(value: &mut serde_json::Value) {
    for key in ["items", "orderedItems"] {
        if let Some(items) = value.get_mut(key).and_then(|v| v.as_array_mut()) {
            items.retain(|item| !relay_expired_activity(item));
        }
    }
}

fn filter_expired_outbox(json: String) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&json) else {
        return json;
    };
    filter_expired_stories(&mut value);
    note_visibility::retain_public_items(&mut value);
    value.to_string()
}

#[test]
fn visual_relay_preserves_live_metadata_and_filters_expired_cached_outbox() {
    let story = serde_json::json!({"id":"https://example.test/story","type":"Note",
        "to":["https://www.w3.org/ns/activitystreams#Public"],"fedi3MediaKind":"story","expiresAt":"2999-01-01T00:00:00Z","attachment":[{"mediaType":"image/jpeg","url":"https://example.test/p.jpg"}]});
    let indexed = note_to_index(&story).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&indexed.note_json).unwrap(),
        story
    );
    let mut expired = story.clone();
    expired["expiresAt"] = serde_json::json!("2000-01-01T00:00:00Z");
    assert!(note_to_index(&expired).is_none());
    let body = serde_json::json!({"next":"https://example.test/page2","orderedItems":[
        {"type":"Create","object":expired},{"type":"Create","object":story}
    ]});
    let filtered: serde_json::Value =
        serde_json::from_str(&filter_expired_outbox(body.to_string())).unwrap();
    assert_eq!(filtered["orderedItems"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["next"], body["next"]);
}

fn published_ms(note: &serde_json::Value) -> Option<i64> {
    note.get("published")
        .and_then(|v| v.as_str())
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.timestamp_millis())
}

/// Search and peer sync are public, so only public notes are indexed.
fn note_to_index(note: &serde_json::Value) -> Option<RelayNoteIndex> {
    if relay_story_expired(note) || !note_visibility::is_public(note) {
        return None;
    }
    let id = note
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let actor_id = note
        .get("attributedTo")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());
    let published_ms = published_ms(note);
    let content_html = note
        .get("content")
        .or_else(|| note.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let content_text = strip_html(&content_html);
    let tags = extract_tags(note.get("tag"));
    let note_json = serde_json::to_string(note).unwrap_or_default();
    Some(RelayNoteIndex {
        note_id: id,
        actor_id,
        published_ms,
        content_text,
        content_html,
        note_json,
        created_at_ms: now_ms(),
        tags,
    })
}

fn extract_tags(tag_value: Option<&serde_json::Value>) -> Vec<String> {
    let Some(tag_value) = tag_value else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut push_tag = |name: &str| {
        let t = name.trim().trim_start_matches('#').to_string();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    };
    match tag_value {
        serde_json::Value::Array(arr) => {
            for item in arr {
                if let Some(tag) = extract_tag_name(item) {
                    push_tag(&tag);
                }
            }
        }
        _ => {
            if let Some(tag) = extract_tag_name(tag_value) {
                push_tag(&tag);
            }
        }
    }
    out
}

fn extract_tag_name(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => {
            if s.trim().starts_with('#') {
                Some(s.trim().to_string())
            } else {
                None
            }
        }
        serde_json::Value::Object(map) => {
            let ty = map.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let name = map.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if ty == "Hashtag" || name.starts_with('#') {
                Some(name.to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn host_only(headers: &HeaderMap) -> &str {
    headers
        .get("Host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost")
        .split(':')
        .next()
        .unwrap_or("localhost")
}

/// Full Host authority including an explicit port (M-04).
fn authority_from_headers(headers: &HeaderMap) -> String {
    headers
        .get("Host")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "localhost".to_string())
}

fn split_authority(authority: &str) -> (String, Option<String>) {
    let authority = authority.trim().trim_end_matches('.').to_ascii_lowercase();
    if let Some(rest) = authority.strip_prefix('[') {
        // [ipv6]:port
        if let Some((host, port)) = rest.split_once("]:") {
            return (format!("[{host}]"), Some(port.to_string()));
        }
        return (authority, None);
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            (host.to_string(), Some(port.to_string()))
        }
        _ => (authority, None),
    }
}

fn host_without_port(authority: &str) -> String {
    split_authority(authority)
        .0
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string()
}

/// Normalized `scheme://authority` used for canonical comparisons; default
/// ports are dropped so `http://host` and `http://host:80` compare equal.
fn normalized_origin(scheme: &str, authority: &str) -> String {
    let (host, port) = split_authority(authority);
    let scheme = scheme.trim().to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => Some("80".to_string()),
        "https" => Some("443".to_string()),
        _ => None,
    };
    match port {
        Some(p) if Some(&p) == default_port.as_ref() => format!("{scheme}://{host}"),
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    }
}

/// M-03: in host-routing mode only `base_domain` and its subdomains are
/// accepted, so a spoofed `Host: evil.example` cannot leak into actor URLs.
fn host_allowed_for_cfg(cfg: &RelayConfig, authority: &str) -> bool {
    let Some(base) = cfg.base_domain.as_deref() else {
        return true;
    };
    let host = host_without_port(authority);
    host == base || host.ends_with(&format!(".{base}"))
}

fn actor_stub_json(username: &str, base_template: &str) -> serde_json::Value {
    let base = base_template
        .replace("{user}", username)
        .trim_end_matches('/')
        .to_string();
    let id = if base.contains("/users/") {
        base.clone()
    } else {
        format!("{base}/users/{username}")
    };
    let inbox = format!("{base}/inbox");
    let outbox = format!("{base}/users/{username}/outbox");
    serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": id,
      "type": "Person",
      "preferredUsername": username,
      "inbox": inbox,
      "outbox": outbox,
    })
}

fn actor_stub_from_actor_url(
    username: &str,
    actor_url: &str,
    fallback_base: &str,
) -> serde_json::Value {
    if actor_url.trim().is_empty() {
        return actor_stub_json(username, fallback_base);
    }
    serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": actor_url.trim(),
      "type": "Person",
      "preferredUsername": username,
    })
}

fn origin_for_links_with_cfg(cfg: &RelayConfig, headers: &HeaderMap) -> (String, String) {
    let scheme = scheme_from_headers(headers).to_string();
    let authority = authority_from_headers(headers);
    if cfg.base_domain.is_some() {
        if host_allowed_for_cfg(cfg, &authority) {
            return (scheme, authority);
        }
        // Invalid Host: derive the origin from the configured canonical URL
        // instead of trusting the client-supplied header (M-03).
        if let Some((s, h)) = canonical_origin(cfg) {
            return (s, h);
        }
        return (scheme, cfg.base_domain.clone().unwrap_or(authority));
    }
    if let Some((s, h)) = canonical_origin(cfg) {
        return (s, h);
    }
    (scheme, authority)
}

fn canonical_origin(cfg: &RelayConfig) -> Option<(String, String)> {
    let public_url = cfg.public_url.as_ref()?;
    let uri: http::Uri = public_url.parse().ok()?;
    let scheme = uri.scheme_str()?.to_string();
    let authority = uri.authority()?.as_str().to_string();
    Some((scheme, authority))
}

fn maybe_redirect_canonical(
    cfg: &RelayConfig,
    headers: &HeaderMap,
    method: &Method,
    path: &str,
    raw_query: Option<&str>,
) -> Option<Response> {
    // Never redirect non-idempotent requests: POST inbox signatures would break.
    if *method != Method::GET && *method != Method::HEAD {
        return None;
    }
    // Only enforce canonical origin in path-based mode.
    if cfg.base_domain.is_some() {
        return None;
    }
    let (canon_scheme, canon_authority) = canonical_origin(cfg)?;

    let cur_scheme = scheme_from_headers(headers);
    let cur_authority = authority_from_headers(headers);
    // Compare the full authority, including an explicit port: comparing only
    // the hostname made `http://localhost:8787` redirect to itself forever (M-04).
    if normalized_origin(cur_scheme, &cur_authority)
        == normalized_origin(&canon_scheme, &canon_authority)
    {
        return None;
    }

    let qs = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    let location = format!("{canon_scheme}://{canon_authority}{path}{qs}");
    Some((StatusCode::PERMANENT_REDIRECT, [("Location", location)], "").into_response())
}

fn scheme_from_headers(headers: &HeaderMap) -> &str {
    if let Some(v) = headers
        .get("X-Forwarded-Proto")
        .and_then(|v| v.to_str().ok())
    {
        if v.eq_ignore_ascii_case("https") {
            return "https";
        }
        if v.eq_ignore_ascii_case("http") {
            return "http";
        }
    }
    if let Some(v) = headers.get("Forwarded").and_then(|v| v.to_str().ok()) {
        // Forwarded: for=...;proto=https;host=...
        let lower = v.to_ascii_lowercase();
        if lower.contains("proto=https") {
            return "https";
        }
    }
    "http"
}

fn notice_id_hex(notice: &RelayMoveNotice) -> String {
    let json = serde_json::to_vec(notice).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&json);
    let bytes = hasher.finalize();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn fanout_move_notice(state: AppState, notice_id: String, body: Vec<u8>, hop: u32) {
    let relays = {
        let db = state.db.clone();
        db.list_relays(200)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _base, _seen, _t, _pk)| url)
            .collect::<Vec<_>>()
    };
    for relay_url in relays {
        let _ = fanout_move_notice_to_relay(&state, &notice_id, &relay_url, &body, hop).await;
    }
}

async fn fanout_move_notice_to_relay(
    state: &AppState,
    notice_id: &str,
    relay_url: &str,
    body: &[u8],
    hop: u32,
) -> Result<bool> {
    if let Some(self_url) = state.cfg.public_url.as_ref() {
        if relay_url.trim_end_matches('/') == self_url.trim_end_matches('/') {
            return Ok(false);
        }
    }

    // Retry/backoff per (notice_id, relay_url).
    {
        let db = state.db.clone();
        if let Ok(Some((tries, last_try_ms, sent_ok))) =
            db.get_fanout_status(notice_id, relay_url).await
        {
            if sent_ok != 0 {
                return Ok(true);
            }
            let now = now_ms();
            let backoff_ms = (2_i64.saturating_pow((tries as u32).min(8))) * 1_000;
            if now.saturating_sub(last_try_ms) < backoff_ms {
                return Ok(false);
            }
        }
    }

    let url = format!(
        "{}/_fedi3/relay/move_notice",
        relay_url.trim_end_matches('/')
    );
    if let Err(e) = ensure_fetch_target_allowed(&url, state.cfg.allow_private_remote_fetch).await {
        debug!(relay_url = %relay_url, "move notice fan-out skipped: {e:#}");
        let db = state.db.clone();
        let _ = db.record_fanout_attempt(notice_id, relay_url, false).await;
        return Ok(false);
    }
    let target: http::Uri = url
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid relay URL {url:?}: {e}"))?;
    let host = target
        .authority()
        .map(|a| a.as_str().to_string())
        .unwrap_or_default();
    // Sign the fan-out with the relay Ed25519 key; the receiver verifies it
    // against the key pinned in its registry (H-08 / RN-02).
    let signed_headers =
        signed_relay_headers(state, "POST", "/_fedi3/relay/move_notice", &host, body).await?;
    let mut req = state
        .http
        .post(url)
        .header("Content-Type", "application/json")
        .header("X-Fedi3-Notice-Id", notice_id.to_string())
        .header("X-Fedi3-Notice-Hop", hop.to_string())
        .body(body.to_vec());
    for (name, value) in signed_headers {
        req = req.header(name, value);
    }
    let ok = match req.send().await {
        Ok(resp) if resp.status().is_success() => read_body_capped(resp, MAX_PEER_METADATA_BYTES)
            .await
            .is_ok(),
        Ok(_) => false,
        Err(_) => false,
    };
    let db = state.db.clone();
    let _ = db.record_fanout_attempt(notice_id, relay_url, ok).await;
    Ok(ok)
}

async fn fanout_pending_move_notices(state: &AppState) -> Result<()> {
    let cutoff = now_ms().saturating_sub((state.cfg.move_notice_ttl_secs as i64) * 1000);
    let items = {
        let db = state.db.clone();
        db.list_recent_move_notices(cutoff, 200)
            .await
            .unwrap_or_default()
    };
    if items.is_empty() {
        return Ok(());
    }

    let relays = {
        let db = state.db.clone();
        db.list_relays(200)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _base, _seen, _t, _pk)| url)
            .collect::<Vec<_>>()
    };

    for (notice_id, notice_json, _created_at_ms) in items {
        let body = notice_json.as_bytes();
        for relay_url in &relays {
            let _ = fanout_move_notice_to_relay(state, &notice_id, relay_url, body, 1).await;
        }
    }
    Ok(())
}

#[derive(Debug)]
struct SignatureParams {
    key_id: String,
    algorithm: Option<String>,
    headers: Vec<String>,
    signature: Vec<u8>,
}

/// Parse a `Signature` header with quoted-string support and case-insensitive
/// parameter names. Splitting on commas broke quoted values and `keyId=` was
/// case-sensitive before (H-15).
fn parse_signature_header(value: &str) -> Result<SignatureParams> {
    let mut key_id: Option<String> = None;
    let mut algorithm: Option<String> = None;
    let mut headers_raw: Option<String> = None;
    let mut signature_b64: Option<String> = None;
    let bytes = value.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            anyhow::bail!("malformed Signature parameter");
        }
        let key = value[key_start..i].trim().to_ascii_lowercase();
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let mut out = String::new();
            let mut closed = false;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => {
                        i += 1;
                        if i < bytes.len() {
                            out.push(bytes[i] as char);
                            i += 1;
                        }
                    }
                    b'"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    b => {
                        out.push(b as char);
                        i += 1;
                    }
                }
            }
            if !closed {
                anyhow::bail!("unterminated quoted string in Signature header");
            }
            out
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            value[start..i].trim().to_string()
        };
        match key.as_str() {
            "keyid" => key_id = Some(val),
            "algorithm" => algorithm = Some(val.to_ascii_lowercase()),
            "headers" => headers_raw = Some(val),
            "signature" => signature_b64 = Some(val),
            _ => {}
        }
    }

    let key_id = key_id
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Signature missing keyId"))?;
    let headers_raw = headers_raw.ok_or_else(|| anyhow::anyhow!("Signature missing headers"))?;
    let headers: Vec<String> = headers_raw
        .split_whitespace()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    if headers.is_empty() {
        anyhow::bail!("Signature headers empty");
    }
    let signature_b64 =
        signature_b64.ok_or_else(|| anyhow::anyhow!("Signature missing signature"))?;
    let signature = B64.decode(signature_b64.trim().as_bytes())?;
    if signature.is_empty() {
        anyhow::bail!("Signature empty");
    }
    Ok(SignatureParams {
        key_id,
        algorithm,
        headers,
        signature,
    })
}

/// Minimum signed-header set. Without these an attacker can rewrite the body,
/// the path or the Date while the signature still verifies (H-01 / H-15).
fn require_signed_headers(params: &SignatureParams, has_body: bool) -> Result<()> {
    let mut required = vec!["(request-target)", "host", "date"];
    if has_body {
        required.push("digest");
    }
    for name in required {
        if !params.headers.iter().any(|h| h == name) {
            anyhow::bail!("signed headers missing {name}");
        }
    }
    Ok(())
}

fn build_signing_string(
    method: &Method,
    uri: &http::Uri,
    headers: &HeaderMap,
    signed_headers: &[String],
) -> Result<String> {
    let mut out = String::new();
    for (i, name) in signed_headers.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if name == "(request-target)" {
            let path = uri.path();
            let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
            out.push_str("(request-target): ");
            out.push_str(&method.as_str().to_ascii_lowercase());
            out.push(' ');
            out.push_str(path);
            out.push_str(&query);
            continue;
        }
        let header_name = HeaderName::from_bytes(name.as_bytes())?;
        let value = headers
            .get(&header_name)
            .ok_or_else(|| anyhow::anyhow!("missing signed header: {name}"))?
            .to_str()?;
        out.push_str(name);
        out.push_str(": ");
        out.push_str(value.trim());
    }
    Ok(out)
}

/// Verify a `Digest` header. For requests with a body the digest is mandatory
/// and SHA-256 is the only accepted algorithm (H-01 / B4).
fn verify_digest_header(headers: &HeaderMap, body: Option<&[u8]>, required: bool) -> Result<()> {
    let digest = headers
        .get("Digest")
        .or_else(|| headers.get("digest"))
        .and_then(|v| v.to_str().ok());
    match (body, digest) {
        (Some(body), Some(raw)) => {
            let mut sha256: Option<&str> = None;
            for part in raw.split(',') {
                if let Some((alg, val)) = part.split_once('=') {
                    if alg.trim().eq_ignore_ascii_case("SHA-256") {
                        sha256 = Some(val.trim());
                    }
                }
            }
            let Some(value) = sha256 else {
                anyhow::bail!("unsupported Digest algorithm (SHA-256 required)");
            };
            let expected = B64.decode(value.as_bytes()).unwrap_or_default();
            let actual = Sha256::digest(body);
            if !ct_eq_bytes(&expected, &actual) {
                anyhow::bail!("Digest mismatch");
            }
        }
        (Some(_), None) if required => anyhow::bail!("missing Digest"),
        _ => {}
    }
    Ok(())
}

fn verify_signature_rsa_sha256(
    public_key_pem: &str,
    signing_string: &str,
    signature: &[u8],
) -> bool {
    fedi3_protocol::crypto::rsa_verify_sha256(public_key_pem, signing_string.as_bytes(), signature)
        .is_ok()
}

/// Ed25519 verification for modern ActivityPub implementations and for the
/// relay's own signed move-notice fan-out. Accepts an SPKI PEM or a raw
/// base64-encoded 32-byte public key (the format used by relay telemetry).
fn verify_signature_ed25519(key_material: &str, signing_string: &str, signature: &[u8]) -> bool {
    let key_material = key_material.trim();
    if key_material.is_empty() {
        return false;
    }
    let Ok(sig) = ed25519_dalek::Signature::from_slice(signature) else {
        return false;
    };
    if key_material.contains("BEGIN") {
        use ed25519_dalek::pkcs8::DecodePublicKey as _;
        let Ok(vk) = ed25519_dalek::VerifyingKey::from_public_key_pem(key_material) else {
            return false;
        };
        return vk.verify(signing_string.as_bytes(), &sig).is_ok();
    }
    let Ok(bytes) = B64.decode(key_material.as_bytes()) else {
        return false;
    };
    if bytes.len() != 32 {
        return false;
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    let Ok(vk) = ed25519_dalek::VerifyingKey::from_bytes(&arr) else {
        return false;
    };
    vk.verify(signing_string.as_bytes(), &sig).is_ok()
}

fn verify_signature_with_algorithm(
    key_material: &str,
    signing_string: &str,
    signature: &[u8],
    algorithm: Option<&str>,
) -> bool {
    match algorithm.unwrap_or("rsa-sha256") {
        "ed25519" => verify_signature_ed25519(key_material, signing_string, signature),
        // hs2019 does not pin the algorithm; accept either RSA or Ed25519.
        "hs2019" | "rsa-sha256" => {
            verify_signature_rsa_sha256(key_material, signing_string, signature)
                || verify_signature_ed25519(key_material, signing_string, signature)
        }
        _ => {
            verify_signature_rsa_sha256(key_material, signing_string, signature)
                || verify_signature_ed25519(key_material, signing_string, signature)
        }
    }
}

fn extract_public_key_pem_from_actor_json(actor_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    let pk = v.get("publicKey")?;
    let pem = pk
        .get("publicKeyPem")
        .or_else(|| pk.get("publicKeyBase64"))
        .and_then(|v| v.as_str())?;
    let pem = pem.trim();
    if pem.is_empty() {
        None
    } else {
        Some(pem.to_string())
    }
}

fn extract_peer_id_from_actor_json(actor_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    let endpoints = v.get("endpoints")?;
    let pid = endpoints.get("fedi3PeerId")?.as_str()?;
    let pid = pid.trim();
    if pid.is_empty() {
        None
    } else {
        Some(pid.to_string())
    }
}

fn actor_from_key_id(key_id: &str) -> Option<String> {
    let k = key_id.trim();
    if k.is_empty() {
        return None;
    }
    // Typical ActivityPub `keyId` is `https://host/users/alice#main-key`.
    let actor = k.split('#').next().unwrap_or("").trim();
    if actor.starts_with("http://") || actor.starts_with("https://") {
        Some(actor.to_string())
    } else {
        None
    }
}

/// Origin (`scheme://authority`) of a keyId, used to look up a relay's pinned
/// Ed25519 key in the registry.
fn relay_origin_from_key_id(key_id: &str) -> Option<String> {
    let k = key_id.split('#').next().unwrap_or("").trim();
    let uri: http::Uri = k.parse().ok()?;
    let scheme = uri.scheme_str()?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = uri.authority()?.as_str();
    Some(format!("{scheme}://{authority}"))
}

/// Maximum redirects followed by any relay-initiated fetch.
const MAX_PEER_FETCH_REDIRECTS: usize = 3;
/// Cap for paginated ActivityPub collections (sync pages, outbox pages).
const MAX_PEER_PAGE_BYTES: usize = 2 * 1024 * 1024;
/// Cap for small peer metadata (actor documents, telemetry, receipts).
const MAX_PEER_METADATA_BYTES: usize = 256 * 1024;

/// True only for addresses that are globally routable. Conservative on
/// purpose: a single non-public resolution result is enough to reject a URL.
fn is_public_ip(ip: &IpAddr) -> bool {
    fedi3_protocol::net::is_public_ip(ip)
}

/// Redirect policy shared by every relay-initiated HTTP client: at most three
/// hops, http(s) only, and no hop to a literal non-public address.
fn peer_fetch_redirect_policy(allow_private: bool) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_PEER_FETCH_REDIRECTS {
            return attempt.error("too many redirects");
        }
        let url = attempt.url();
        if !matches!(url.scheme(), "http" | "https") {
            return attempt.error("redirect to unsupported scheme");
        }
        if !allow_private {
            if let Some(host) = url.host_str() {
                let host = host.trim_start_matches('[').trim_end_matches(']');
                if let Ok(ip) = host.parse::<IpAddr>() {
                    if !is_public_ip(&ip) {
                        return attempt.error("redirect to non-public address");
                    }
                }
            }
        }
        attempt.follow()
    })
}

/// SSRF guard for URLs announced by remote peers (H-35): only http(s), and
/// unless the escape hatch is set, every resolved address must be public.
async fn ensure_fetch_target_allowed(url: &str, allow_private: bool) -> Result<()> {
    let uri: http::Uri = url
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid fetch URL {url:?}: {e}"))?;
    let scheme = uri.scheme_str().unwrap_or("");
    if scheme != "http" && scheme != "https" {
        anyhow::bail!("unsupported fetch scheme {scheme:?} for {url:?}");
    }
    if allow_private {
        return Ok(());
    }
    let host = uri
        .host()
        .ok_or_else(|| anyhow::anyhow!("fetch URL has no host: {url:?}"))?;
    // `http::Uri::host` keeps IPv6 brackets; strip them before parsing.
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public_ip(&ip) {
            anyhow::bail!("fetch URL {url:?} points to non-public address {ip}");
        }
        return Ok(());
    }
    let port = uri
        .port_u16()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });
    let mut resolved = false;
    for addr in tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| anyhow::anyhow!("failed to resolve {host:?}: {e}"))?
    {
        resolved = true;
        if !is_public_ip(&addr.ip()) {
            anyhow::bail!(
                "fetch URL {url:?} resolves to non-public address {}",
                addr.ip()
            );
        }
    }
    if !resolved {
        anyhow::bail!("fetch URL host {host:?} did not resolve");
    }
    Ok(())
}

/// Read a response body with a hard streaming cap. `Content-Length` is checked
/// first, but the streaming limit is authoritative (a peer can lie or omit it).
async fn read_body_capped(resp: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            anyhow::bail!("response body too large: {len} bytes > {max_bytes}");
        }
    }
    let mut body = Vec::new();
    let mut resp = resp;
    while let Some(chunk) = resp.chunk().await? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            anyhow::bail!("response body exceeded {max_bytes} bytes");
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Fetch and parse JSON from a peer URL under the shared SSRF/body policy.
async fn fetch_peer_json<T: serde::de::DeserializeOwned>(
    state: &AppState,
    url: &str,
    accept: &str,
    max_bytes: usize,
) -> Result<T> {
    ensure_fetch_target_allowed(url, state.cfg.allow_private_remote_fetch).await?;
    let resp = state
        .http
        .get(url)
        .header(header::ACCEPT, accept)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("fetch {url:?} failed with status {status}");
    }
    let body = read_body_capped(resp, max_bytes).await?;
    FETCH_REQUESTS.fetch_add(1, Ordering::Relaxed);
    FETCH_BYTES.fetch_add(body.len() as u64, Ordering::Relaxed);
    serde_json::from_slice(&body).map_err(|e| anyhow::anyhow!("invalid JSON from {url:?}: {e}"))
}

/// Fetch an actor document for key resolution, rejecting non-public targets
/// (SSRF, SEC-07) and capping the response size. The legacy
/// `FEDI3_RELAY_ALLOW_PRIVATE_ACTOR_FETCH` flag still applies here so existing
/// deployments keep working; the new global escape hatch also unlocks it.
async fn fetch_actor_document(state: &AppState, url: &str) -> Result<String> {
    let allow_private = state.cfg.allow_private_remote_fetch || state.cfg.allow_private_actor_fetch;
    ensure_fetch_target_allowed(url, allow_private).await?;
    let resp = state
        .http
        .get(url)
        .header(
            "Accept",
            "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\"",
        )
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("actor fetch failed with status {}", resp.status());
    }
    let bytes = read_body_capped(resp, MAX_PEER_METADATA_BYTES).await?;
    Ok(String::from_utf8(bytes)?)
}

async fn verify_actor_signature_for_request(
    state: &AppState,
    method: &Method,
    uri: &http::Uri,
    headers: &HeaderMap,
    body: Option<&[u8]>,
) -> Result<(String, String)> {
    let sig = headers
        .get("Signature")
        .or_else(|| headers.get("signature"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if sig.trim().is_empty() {
        anyhow::bail!("missing Signature");
    }
    let params = parse_signature_header(sig)?;
    require_signed_headers(&params, body.is_some())?;

    // Date skew (5 minutes).
    let date = headers
        .get("Date")
        .or_else(|| headers.get("date"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if date.is_empty() {
        anyhow::bail!("missing Date");
    }
    let ts = parse_http_date(date)?;
    let now = std::time::SystemTime::now();
    let diff = if now > ts {
        now.duration_since(ts).unwrap_or_default()
    } else {
        ts.duration_since(now).unwrap_or_default()
    };
    if diff > Duration::from_secs(300) {
        anyhow::bail!("Date skew too large");
    }

    // POST bodies must carry a valid Digest (H-01).
    verify_digest_header(headers, body, body.is_some())?;

    let signing_string = build_signing_string(method, uri, headers, &params.headers)?;

    let actor = actor_from_key_id(&params.key_id)
        .ok_or_else(|| anyhow::anyhow!("invalid keyId {:?}", params.key_id))?;
    let actor_json = fetch_actor_document(state, &actor).await?;
    let pem = extract_public_key_pem_from_actor_json(&actor_json)
        .ok_or_else(|| anyhow::anyhow!("actor missing publicKeyPem"))?;
    if !verify_signature_with_algorithm(
        &pem,
        &signing_string,
        &params.signature,
        params.algorithm.as_deref(),
    ) {
        anyhow::bail!("signature invalid");
    }
    Ok((actor, actor_json))
}

/// Sign an outgoing request with the relay's Ed25519 key and return the
/// headers needed by the receiver (Signature, Date, Digest, Host).
async fn signed_relay_headers(
    state: &AppState,
    method: &str,
    path_and_query: &str,
    host: &str,
    body: &[u8],
) -> Result<Vec<(String, String)>> {
    let (_, sk_b64) = {
        let db = state.db.clone();
        db.load_or_create_signing_keypair_b64().await?
    };
    let date = httpdate::fmt_http_date(std::time::SystemTime::now());
    let digest = format!("SHA-256={}", B64.encode(Sha256::digest(body)));
    let signing_string = format!(
        "(request-target): {} {}\nhost: {}\ndate: {}\ndigest: {}",
        method.to_ascii_lowercase(),
        path_and_query,
        host,
        date,
        digest
    );
    let sk_bytes = B64.decode(sk_b64.as_bytes())?;
    if sk_bytes.len() != 32 {
        anyhow::bail!("bad relay signing key length");
    }
    let mut sk = [0u8; 32];
    sk.copy_from_slice(&sk_bytes);
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&sk);
    let signature: ed25519_dalek::Signature = signing_key.sign(signing_string.as_bytes());

    let public_url = state
        .cfg
        .public_url
        .clone()
        .ok_or_else(|| anyhow::anyhow!("FEDI3_RELAY_PUBLIC_URL required for signed fan-out"))?;
    let key_id = format!(
        "{}/_fedi3/relay/move_notice",
        public_url.trim_end_matches('/')
    );
    let signature_header = format!(
        "keyId=\"{}\",algorithm=\"ed25519\",headers=\"(request-target) host date digest\",signature=\"{}\"",
        key_id,
        B64.encode(signature.to_bytes())
    );
    Ok(vec![
        ("Signature".to_string(), signature_header),
        ("Date".to_string(), date),
        ("Digest".to_string(), digest),
        ("Host".to_string(), host.to_string()),
    ])
}

async fn verify_move_notice_signature(
    state: &AppState,
    headers: &HeaderMap,
    user: &str,
    body: &[u8],
) -> Result<bool> {
    let sig = headers
        .get("Signature")
        .or_else(|| headers.get("signature"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if sig.trim().is_empty() {
        return Ok(false);
    }
    let Ok(params) = parse_signature_header(sig) else {
        return Ok(false);
    };
    if require_signed_headers(&params, true).is_err() {
        return Ok(false);
    }

    // Date skew (5 minutes).
    let date = headers
        .get("Date")
        .or_else(|| headers.get("date"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if date.is_empty() {
        return Ok(false);
    }
    let Ok(ts) = parse_http_date(date) else {
        return Ok(false);
    };
    let now = std::time::SystemTime::now();
    let diff = if now > ts {
        now.duration_since(ts).unwrap_or_default()
    } else {
        ts.duration_since(now).unwrap_or_default()
    };
    if diff > Duration::from_secs(300) {
        return Ok(false);
    }

    if verify_digest_header(headers, Some(body), true).is_err() {
        return Ok(false);
    }

    let uri: http::Uri = "/_fedi3/relay/move_notice".parse()?;
    let Ok(signing_string) = build_signing_string(&Method::POST, &uri, headers, &params.headers)
    else {
        return Ok(false);
    };

    // Fan-out notices are signed by the sending relay with its Ed25519 key; the
    // public key is pinned in relay_registry (H-08 / RN-02).
    let key_path = params.key_id.split('#').next().unwrap_or("").trim();
    if key_path.contains("/_fedi3/relay/") {
        if let Some(origin) = relay_origin_from_key_id(&params.key_id) {
            let pinned = {
                let db = state.db.clone();
                db.get_relay_pubkey_b64(&origin).await.ok().flatten()
            };
            if let Some(pk) = pinned.filter(|v| !v.trim().is_empty()) {
                return Ok(verify_signature_ed25519(
                    &pk,
                    &signing_string,
                    &params.signature,
                ));
            }
        }
    }

    // Legacy/actor-signed notices: verify against the cached actor key.
    let mut pem = {
        let db = state.db.clone();
        db.get_actor_cache(user)
            .await
            .ok()
            .flatten()
            .and_then(|actor_json| extract_public_key_pem_from_actor_json(&actor_json))
            .unwrap_or_default()
    };
    if pem.trim().is_empty() {
        if let Ok(notice) = serde_json::from_slice::<RelayMoveNotice>(body) {
            if let Some(old_actor) = notice
                .old_actor
                .as_deref()
                .map(str::trim)
                .filter(|v| v.starts_with("http://") || v.starts_with("https://"))
            {
                if let Ok(text) = fetch_actor_document(state, old_actor).await {
                    if let Some(got) = extract_public_key_pem_from_actor_json(&text) {
                        pem = got;
                    }
                }
            }
        }
    }
    if pem.trim().is_empty() {
        return Ok(false);
    }
    Ok(verify_signature_with_algorithm(
        &pem,
        &signing_string,
        &params.signature,
        params.algorithm.as_deref(),
    ))
}

#[cfg(test)]
mod tests {
    include!("spool_tests.rs");
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::sync::Mutex as StdMutex;

    static TEST_DIR_ID: AtomicU64 = AtomicU64::new(1);
    static ENV_LOCK: StdMutex<()> = StdMutex::new(());

    #[test]
    fn wss_infrastructure_is_advertised_only_when_tls_proxy_is_enabled() {
        let mut cfg = test_cfg();
        cfg.p2p_infra_host = Some("relay.example".into());
        cfg.p2p_infra_peer_id = Some("peer".into());
        assert_eq!(relay_p2p_infra_multiaddrs(&cfg).len(), 2);
        cfg.p2p_infra_wss_enable = true;
        let addrs = relay_p2p_infra_multiaddrs(&cfg);
        assert_eq!(addrs.len(), 3);
        assert!(addrs[0].contains("/tcp/443/tls/sni/relay.example/x-parity-ws/%2F_fedi3%2Fp2p/"));
    }

    pub(super) fn test_cfg() -> RelayConfig {
        RelayConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            base_domain: None,
            trust_proxy_headers: false,
            allow_self_register: true,
            admin_token: Some("a".repeat(48)),
            public_url: Some("http://127.0.0.1:8787".to_string()),
            telemetry_token: None,
            seed_relays: Vec::new(),
            p2p_infra_peer_id: None,
            p2p_infra_multiaddrs: Vec::new(),
            p2p_infra_host: None,
            p2p_infra_port: 4001,
            p2p_infra_wss_enable: false,
            telemetry_interval_secs: 30,
            max_body_bytes: 1024 * 1024,
            http_timeout_secs: 5,
            http_connect_timeout_secs: 2,
            http_pool_idle_timeout_secs: 90,
            http_pool_max_idle_per_host: 8,
            hsts_max_age_secs: 31_536_000,
            csp: None,
            tunnel_timeout_secs: 1,
            rate_limit_register_per_min: 10_000,
            rate_limit_tunnel_per_min: 10_000,
            rate_limit_inbox_per_min: 10_000,
            rate_limit_forward_per_min: 10_000,
            rate_limit_admin_per_min: 10_000,
            search_backend: "db".to_string(),
            search_total_mode: SearchTotalMode::Exact,
            search_cache_ttl_secs: 0,
            search_cache_max_entries: 0,
            meili_url: None,
            meili_api_key: None,
            meili_timeout_secs: 10,
            meili_notes_index: "relay_notes".to_string(),
            meili_users_index: "relay_users".to_string(),
            meili_batch_max: 64,
            meili_flush_ms: 250,
            meili_queue_max: 2000,
            db_driver: DbDriver::Sqlite,
            db_url: None,
            db_synchronous: "NORMAL".to_string(),
            db_cache_kb: -65536,
            db_busy_timeout_ms: 2000,
            pg_pool_max_size: 16,
            pg_pool_wait_ms: None,
            pg_pool_create_timeout_ms: None,
            pg_pool_recycle_timeout_ms: None,
            pg_pool_queue_mode: QueueMode::Fifo,
            pg_init_retries: 1,
            pg_init_backoff_ms: 50,
            redis_url: None,
            redis_prefix: "fedi3".to_string(),
            redis_pool_size: 4,
            ip_allowlist: Vec::new(),
            ip_denylist: Vec::new(),
            noisy_backoff_base_secs: 0,
            noisy_backoff_max_secs: 600,
            max_inbox_fanout: 25,
            max_inflight_per_user: 32,
            spool_ttl_secs: 3600,
            move_notice_ttl_secs: 3600,
            move_notice_fanout_interval_secs: 60,
            webrtc_signal_ttl_secs: 600,
            webrtc_signal_cleanup_interval_secs: 30,
            webrtc_signal_max_per_peer: 200,
            spool_max_rows_per_user: 100,
            spool_flush_batch: 50,
            peer_directory_ttl_days: 30,
            media_backend: "local".to_string(),
            media_dir: PathBuf::from("test-media"),
            media_prefix: String::new(),
            media_webdav_base_url: None,
            media_webdav_username: None,
            media_webdav_password: None,
            media_webdav_bearer_token: None,
            media_s3_region: None,
            media_s3_bucket: None,
            media_s3_endpoint: None,
            media_s3_access_key: None,
            media_s3_secret_key: None,
            media_s3_path_style: false,
            outbox_index_interval_secs: 300,
            outbox_index_pages: 5,
            outbox_index_page_limit: 40,
            telemetry_users_limit: 200,
            telemetry_peers_limit: 200,
            relay_sync_interval_secs: 120,
            relay_sync_limit: 200,
            allow_private_actor_fetch: true,
            allow_private_remote_fetch: true,
            forward_send_timeout_ms: 50,
            inbox_dedupe_ttl_secs: 3600,
            admin_audit_ttl_secs: 3600,
            relay_notes_ttl_secs: 3600,
            peer_registry_ttl_secs: 3600,
            relay_registry_ttl_secs: 3600,
            relay_user_directory_ttl_secs: 3600,
            media_max_bytes_per_user: 1024 * 1024,
            spool_max_bytes_per_user: 1024 * 1024,
            peer_sync_secs: 60,
            peer_max_hops: 3,
        }
    }

    fn temp_dir() -> PathBuf {
        let id = TEST_DIR_ID.fetch_add(1, AtomicOrdering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("fedi3-relay-unit-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn telemetry_cannot_pin_another_origins_key() {
        let (mut state, _dir) = test_state(test_cfg()).await;
        state.cfg.allow_private_remote_fetch = true;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let claimed = format!("http://{}", listener.local_addr().unwrap());
        let (mut origin, _dir2) = test_state(test_cfg()).await;
        origin.cfg.public_url = Some(claimed.clone());
        let proof = build_self_telemetry(&origin).await.unwrap();
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route(
                    "/_fedi3/relay/stats",
                    get(move || {
                        let proof = proof.clone();
                        async move { axum::Json(proof) }
                    }),
                ),
            )
            .await
            .unwrap();
        });
        let mut forged = build_self_telemetry(&state).await.unwrap();
        forged.relay_url = claimed.clone();
        let (_, secret) = state.db.load_or_create_signing_keypair_b64().await.unwrap();
        forged.signature_b64 = Some(sign_telemetry_b64(&forged, &secret).unwrap());
        assert!(verify_telemetry_signature(&forged).is_ok());
        let response = relay_telemetry_post(
            State(state.clone()),
            ConnectInfo("127.0.0.1:12345".parse().unwrap()),
            HeaderMap::new(),
            axum::Json(forged),
        )
        .await
        .into_response();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert!(state
            .db
            .get_relay_pubkey_b64(&claimed)
            .await
            .unwrap()
            .is_none());
        server.abort();
    }

    #[tokio::test]
    async fn mesh_forward_does_not_disclose_credentials_to_peer() {
        let (state, _dir) = test_state(test_cfg()).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (sent, received) = tokio::sync::oneshot::channel();
        let sent = Arc::new(std::sync::Mutex::new(Some(sent)));
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route(
                    "/users/alice",
                    get(move |headers: HeaderMap| {
                        let sent = sent.clone();
                        async move {
                            if let Some(sender) = sent.lock().unwrap().take() {
                                let _ = sender.send(headers);
                            }
                            ([("Set-Cookie", "peer-secret=1")], "ok")
                        }
                    }),
                ),
            )
            .await
            .unwrap();
        });
        state.db.upsert_remote_user("alice", &url).await.unwrap();
        let headers = hmap(&[
            ("Authorization", "Bearer user-secret"),
            ("Cookie", "sid=user-secret"),
            ("Connection", "x-private"),
            ("x-private", "private"),
            ("Host", "signed-origin.example"),
        ]);
        let response = forward_to_peer(
            &state,
            "alice",
            &Method::GET,
            "/users/alice",
            "",
            &headers,
            &Bytes::new(),
        )
        .await
        .unwrap();
        let forwarded = received.await.unwrap();
        assert!(!forwarded.contains_key("authorization"));
        assert!(!forwarded.contains_key("cookie"));
        assert!(!forwarded.contains_key("x-private"));
        assert_eq!(
            forwarded.get("host").unwrap(),
            url.trim_start_matches("http://")
        );
        assert!(!response.headers().contains_key("set-cookie"));
        server.abort();
    }

    #[tokio::test]
    async fn peer_forward_keeps_the_query_intact() {
        let (mut state, _dir) = test_state(test_cfg()).await;
        state.cfg.allow_private_remote_fetch = true;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let app = Router::new().route(
                "/users/alice/outbox",
                get(|RawQuery(query): RawQuery| async move { query.unwrap_or_default() }),
            );
            axum::serve(listener, app).await.unwrap();
        });
        state.db.upsert_remote_user("alice", &url).await.unwrap();
        for (sent, expected) in [("?page=true&limit=5", "page=true&limit=5"), ("", "")] {
            let response = forward_to_peer(
                &state,
                "alice",
                &Method::GET,
                "/users/alice/outbox",
                sent,
                &HeaderMap::new(),
                &Bytes::new(),
            )
            .await
            .unwrap();
            let body = axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap();
            assert_eq!(body, expected);
        }
        server.abort();
    }

    #[test]
    fn uploaded_media_must_match_mime_and_svg_is_disabled() {
        assert!(!media_type_allowed("image/svg+xml"));
        assert!(!media_signature_matches(
            "image/png",
            b"<html>active</html>"
        ));
        assert!(media_signature_matches(
            "image/png",
            b"\x89PNG\r\n\x1a\nbytes"
        ));
    }

    #[test]
    fn peer_headers_strip_credentials_and_connection_nominated_fields() {
        let headers = hmap(&[
            ("Authorization", "Bearer secret"),
            ("Cookie", "sid=secret"),
            ("Connection", "x-secret"),
            ("x-secret", "secret"),
            ("Accept", "application/json"),
        ]);
        for name in [
            "authorization",
            "cookie",
            "x-secret",
            "connection",
            "x-fedi3-internal",
        ] {
            assert!(!peer_forward_header_allowed(name, &headers));
        }
        assert!(peer_forward_header_allowed("accept", &headers));
        assert!(!peer_forward_header_allowed("host", &headers));
    }

    #[test]
    fn sqlite_media_quota_reservation_is_atomic_under_parallel_writes() {
        let (db, _dir) = test_db();
        db.create_user("alice", "test-user-token-123456").unwrap();
        let db = Arc::new(db);
        let barrier = Arc::new(std::sync::Barrier::new(16));
        let jobs: Vec<_> = (0..16)
            .map(|n| {
                let db = db.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    db.reserve_media_item(
                        &MediaItem {
                            id: format!("{n}.bin"),
                            username: "alice".into(),
                            backend: "local".into(),
                            storage_key: format!("alice/{n}.bin"),
                            media_type: "application/octet-stream".into(),
                            size: 7,
                            created_at_ms: now_ms(),
                        },
                        70,
                    )
                    .unwrap()
                })
            })
            .collect();
        let admitted = jobs
            .into_iter()
            .filter_map(|job| (job.join().unwrap() == MediaReservation::Reserved).then_some(()))
            .count();
        assert_eq!(admitted, 10);
        assert_eq!(db.user_media_bytes("alice").unwrap(), 70);
        db.set_disabled("alice", true).unwrap();
        let item = db.list_user_media("alice").unwrap().remove(0);
        assert!(!db.finish_media_upload(&item).unwrap());
        assert!(
            db.delete_user("alice").is_err(),
            "must preserve blob retry metadata"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
    async fn postgres_media_quota_reservation_is_atomic() {
        let url = std::env::var("FEDI3_TEST_POSTGRES_URL").expect("isolated PostgreSQL URL");
        let (mut db, _dir) = test_db();
        db.driver = DbDriver::Postgres;
        db.db_url = Some(url);
        db.pg_pool = OnceLock::new();
        let db = tokio::task::spawn_blocking(move || {
            db.init().unwrap();
            db
        })
        .await
        .unwrap();
        let db = DbDispatch::new(db);
        db.create_user("quota-test", "postgres-test-token")
            .await
            .unwrap();
        let jobs = (0..20).map(|n| {
            let db = db.clone();
            async move {
                db.reserve_media_item(
                    &MediaItem {
                        id: format!("quota-{n}.bin"),
                        username: "quota-test".into(),
                        backend: "local".into(),
                        storage_key: format!("quota-test/{n}.bin"),
                        media_type: "application/octet-stream".into(),
                        size: 7,
                        created_at_ms: now_ms(),
                    },
                    70,
                )
                .await
                .unwrap()
            }
        });
        let results = futures_util::future::join_all(jobs).await;
        assert_eq!(
            results
                .iter()
                .filter(|r| **r == MediaReservation::Reserved)
                .count(),
            10
        );
        assert_eq!(db.user_media_bytes("quota-test").await.unwrap(), 70);
        // The same real PostgreSQL fixture covers the offline spool row lock.
        let mut cfg = test_cfg();
        cfg.spool_max_bytes_per_user = 10;
        cfg.spool_max_rows_per_user = 2;
        let jobs = (0..8).map(|_| {
            let db = db.clone();
            let cfg = cfg.clone();
            async move {
                db.enqueue_spool(&cfg, "quota-test", "POST", "/inbox", "", &[], "e30=", 8)
                    .await
                    .is_ok()
            }
        });
        assert_eq!(
            futures_util::future::join_all(jobs)
                .await
                .into_iter()
                .filter(|ok| *ok)
                .count(),
            1
        );
        assert_eq!(db.spool_stats("quota-test").await.unwrap(), (1, 8));
        // Real PostgreSQL serialization and key creation for the receipt journal.
        let keys = futures_util::future::join_all((0..8).map(|_| {
            let db = db.clone();
            async move { db.load_or_create_signing_keypair_b64().await.unwrap() }
        }))
        .await;
        assert!(keys.iter().all(|pair| pair == &keys[0]));
        let public = keys[0].0.clone();
        let secret: [u8; 32] = B64.decode(&keys[0].1).unwrap().try_into().unwrap();
        let jobs = (0..8).map(|_| {
            let db = db.clone();
            let public = public.clone();
            async move {
                db.append_forward_receipt(
                    "quota-test".into(),
                    "https://fixture.invalid".into(),
                    receipts::ReceiptEvent {
                        id: receipts::random_nonce(),
                        timestamp_ms: now_ms(),
                        outcome: "spooled".into(),
                        request_digest: "d".repeat(64),
                        status: 202,
                        core_ack: None,
                        core_public_key_pem: None,
                    },
                    public,
                    secret,
                    86400,
                    1000,
                )
                .await
                .unwrap()
            }
        });
        futures_util::future::join_all(jobs).await;
        let public_rows = db.forward_receipt_rows(None, 0, 100).await.unwrap();
        assert_eq!(public_rows.len(), 8);
        for window in public_rows.windows(2) {
            assert_eq!(window[1]["previous_hash"], window[0]["hash"]);
        }

        // Regression: global chat IDs are not per-account counters.
        db.create_user("chat-trim", "fixture-token-0123456")
            .await
            .unwrap();
        db.create_user("chat-other", "fixture-token-0123456")
            .await
            .unwrap();
        db.insert_chat_spool("chat-trim", "first").await.unwrap();
        for _ in 0..5 {
            db.insert_chat_spool("chat-other", "other").await.unwrap();
        }
        db.insert_chat_spool("chat-trim", "second").await.unwrap();
        db.insert_chat_spool("chat-other", r#"{"v":1,"thread_id":"presence:x"}"#)
            .await
            .unwrap();
        assert_eq!(db.purge_spooled_presence().await.unwrap(), 1);
        db.trim_chat_spool("chat-trim", 2).await.unwrap();
        assert_eq!(
            db.chat_spool_after("chat-trim", 0, 100)
                .await
                .unwrap()
                .len(),
            2
        );
        let results = futures_util::future::join_all((0..8).map(|_| {
            let db = db.clone();
            async move {
                db.insert_chat_spool_bounded("quota-test", "accepted", 2, 100)
                    .await
                    .is_ok()
            }
        }))
        .await;
        assert_eq!(results.into_iter().filter(|ok| *ok).count(), 2);
        let registrations=futures_util::future::join_all((0..8).map(|i| {let db=db.clone();async move {
            db.update_push_registration("quota-test",&format!("installation-{i:016}"),Some(serde_json::json!({"provider":"apns","token":format!("phone-{i}"),"expires_at_ms":now_ms()+60000}).to_string())).await
        }})).await;
        assert!(registrations.iter().all(Result::is_ok));
        assert_eq!(db.push_registrations("quota-test").await.unwrap().len(), 8);
        db.update_push_registration("quota-test", "installation-0000000000000000", None)
            .await
            .unwrap();
        assert_eq!(db.push_registrations("quota-test").await.unwrap().len(), 7);
        db.upsert_user_identity("quota-test", "{}").await.unwrap();
        db.put_pair_session("pair-code-123456789", "quota-test", "{}", now_ms() + 60000)
            .await
            .unwrap();

        let user = "quota-test".to_string();
        db.run(move |inner| {
            let public = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/public.pem");
            inner.bind_account_key(&user, "https://self.example/users/quota-test", public)?;
            let mut row = fedi3_protocol::account_sync::AccountEnvelope {
                v: fedi3_protocol::account_sync::AccountEnvelope::LEGACY,
                actor: "https://self.example/users/quota-test".into(),
                kind: "objects".into(),
                key: "a".repeat(64),
                clock: 10,
                device: "device-1".into(),
                terminal: false,
                nonce_b64: B64.encode([0u8; 12]),
                ciphertext_b64: B64.encode(b"opaque"),
                signature_b64: None,
            };
            inner.store_account_state(&user, &[row.clone()])?;
            row.clock = 20;
            row.terminal = true;
            inner.store_account_state(&user, &[row.clone()])?;
            row.clock = 100;
            row.terminal = false;
            inner.store_account_state(&user, &[row])?;
            let page = inner.account_state_page(&user, 0)?;
            assert_eq!(page.items.len(), 1);
            assert!(page.items[0].1.terminal);
            inner.claim_account_nonce(&user, "proof-nonce")?;
            assert!(inner.claim_account_nonce(&user, "proof-nonce").is_err());
            Ok(())
        })
        .await
        .unwrap();
        db.set_disabled("quota-test", true).await.unwrap();
        for item in db.list_user_media("quota-test").await.unwrap() {
            assert!(!db.finish_media_upload(&item).await.unwrap());
            db.delete_media_item("quota-test", &item.id).await.unwrap();
        }
        assert!(db.delete_user("quota-test").await.unwrap());
        assert!(db.get_user_identity("quota-test").await.unwrap().is_none());
        assert!(db
            .get_pair_session("pair-code-123456789", now_ms())
            .await
            .unwrap()
            .is_none());
        assert!(db
            .chat_spool_after("quota-test", 0, 10)
            .await
            .unwrap()
            .is_empty());
        assert!(db
            .push_registrations("quota-test")
            .await
            .unwrap()
            .is_empty());
        assert!(db.upsert_user_identity("quota-test", "{}").await.is_err());
        assert!(db
            .put_pair_session("late-pair-123456789", "quota-test", "{}", now_ms() + 60000)
            .await
            .is_err());
        assert!(db
            .insert_chat_spool_bounded("quota-test", "late", 2, 100)
            .await
            .is_err());

        db.append_forward_receipt(
            "quota-test".into(),
            "https://fixture.invalid".into(),
            receipts::ReceiptEvent {
                id: receipts::random_nonce(),
                timestamp_ms: now_ms(),
                outcome: "spooled".into(),
                request_digest: "d".repeat(64),
                status: 202,
                core_ack: None,
                core_public_key_pem: None,
            },
            keys[0].0.clone(),
            secret,
            86400,
            1000,
        )
        .await
        .unwrap();
        assert!(db
            .forward_receipt_rows(Some("quota-test".into()), 0, 100)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn media_thumbnail_route_serves_the_derived_preview() {
        let (state, _dir) = test_state(test_cfg()).await;
        state
            .db
            .create_user("alice", "test-user-token-123456")
            .await
            .unwrap();
        let storage_key = "alice/pic.webp".to_string();
        state
            .media_backend
            .save_upload(
                &storage_key,
                "image/webp",
                &Bytes::from_static(b"original-image"),
            )
            .await
            .unwrap();
        let thumb = Bytes::from_static(b"RIFF\x00\x00\x00\x00WEBPpreview");
        state
            .media_backend
            .save_upload(
                &fedi3_media::thumbnail_key(&storage_key),
                "image/webp",
                &thumb,
            )
            .await
            .unwrap();
        let item = MediaItem {
            id: "pic.webp".into(),
            username: "alice".into(),
            backend: "local".into(),
            storage_key: storage_key.clone(),
            media_type: "image/webp".into(),
            size: 14,
            created_at_ms: now_ms(),
        };
        assert_eq!(
            state.db.reserve_media_item(&item, 100).await.unwrap(),
            MediaReservation::Reserved
        );
        assert!(state.db.finish_media_upload(&item).await.unwrap());
        let uri: axum::http::Uri = "/users/alice/media/pic.webp?thumb=1".parse().unwrap();
        let response = media_get(
            State(state.clone()),
            Path(("alice".to_string(), "pic.webp".to_string())),
            OriginalUri(uri),
            hmap(&[]),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        assert_eq!(&body[..], &thumb[..]);
    }

    #[tokio::test]
    async fn account_deletion_retries_blobs_before_removing_metadata() {
        struct RetryBackend {
            inner: media_store::LocalMediaBackend,
            fail: std::sync::atomic::AtomicBool,
        }
        #[async_trait::async_trait]
        impl media_store::MediaBackend for RetryBackend {
            async fn save_upload(
                &self,
                key: &str,
                mime: &str,
                bytes: &Bytes,
            ) -> Result<media_store::MediaSaved> {
                media_store::MediaBackend::save_upload(&self.inner, key, mime, bytes).await
            }
            async fn load(&self, key: &str, range: Option<(u64, u64)>) -> Result<axum::body::Body> {
                media_store::MediaBackend::load(&self.inner, key, range).await
            }
            async fn delete(&self, key: &str) -> Result<()> {
                if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
                    anyhow::bail!("simulated storage outage");
                }
                media_store::MediaBackend::delete(&self.inner, key).await
            }
            async fn health_check(&self) -> Result<()> {
                Ok(())
            }
        }
        let (mut state, dir) = test_state(test_cfg()).await;
        let storage = dir.join("retry-media");
        let backend = Arc::new(RetryBackend {
            inner: media_store::LocalMediaBackend::new(storage.clone()),
            fail: std::sync::atomic::AtomicBool::new(true),
        });
        state.media_backend = backend.clone();
        state
            .db
            .create_user("alice", "test-user-token-123456")
            .await
            .unwrap();
        let item = MediaItem {
            id: "retry.bin".into(),
            username: "alice".into(),
            backend: "local".into(),
            storage_key: "alice/retry.bin".into(),
            media_type: "application/octet-stream".into(),
            size: 3,
            created_at_ms: now_ms(),
        };
        assert_eq!(
            state.db.reserve_media_item(&item, 100).await.unwrap(),
            MediaReservation::Reserved
        );
        media_store::MediaBackend::save_upload(
            &*backend,
            &item.storage_key,
            &item.media_type,
            &Bytes::from_static(b"abc"),
        )
        .await
        .unwrap();
        let headers = hmap(&[(
            "Authorization",
            &format!("Bearer {}", state.cfg.admin_token.as_deref().unwrap()),
        )]);
        let peer = ConnectInfo("127.0.0.1:12345".parse().unwrap());
        let first = admin_delete_user(
            State(state.clone()),
            peer,
            headers.clone(),
            Path("alice".into()),
        )
        .await
        .into_response();
        assert_eq!(first.status(), StatusCode::BAD_GATEWAY);
        assert!(state.db.user_exists("alice").await.unwrap());
        assert!(!state.db.is_user_enabled("alice").await.unwrap());
        assert_eq!(state.db.list_user_media("alice").await.unwrap().len(), 1);
        backend
            .fail
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let retry = admin_delete_user(State(state.clone()), peer, headers, Path("alice".into()))
            .await
            .into_response();
        assert_eq!(retry.status(), StatusCode::OK);
        assert!(!state.db.user_exists("alice").await.unwrap());
        assert!(!storage.join(&item.storage_key).exists());
    }

    #[test]
    fn postgres_url_escapes_compose_credentials() {
        let raw = postgres_url_from_parts("test@user", "pass:@/?#$ value", "db/name").unwrap();
        let parsed: tokio_postgres::Config = raw.parse().unwrap();
        assert_eq!(parsed.get_user(), Some("test@user"));
        assert_eq!(parsed.get_password(), Some(b"pass:@/?#$ value".as_slice()));
        assert_eq!(parsed.get_dbname(), Some("db/name"));
    }

    #[tokio::test]
    async fn expired_upload_reservation_releases_quota_without_deleting_finished_media() {
        let (state, _dir) = test_state(test_cfg()).await;
        state
            .db
            .create_user("alice", "test-user-token-123456")
            .await
            .unwrap();
        for id in ["stale.bin", "finished.bin"] {
            let item = MediaItem {
                id: id.into(),
                username: "alice".into(),
                backend: "local".into(),
                storage_key: format!("alice/{id}"),
                media_type: "application/octet-stream".into(),
                size: 3,
                created_at_ms: 0,
            };
            assert_eq!(
                state.db.reserve_media_item(&item, 100).await.unwrap(),
                MediaReservation::Reserved
            );
            state
                .media_backend
                .save_upload(
                    &item.storage_key,
                    &item.media_type,
                    &Bytes::from_static(b"abc"),
                )
                .await
                .unwrap();
            if id == "finished.bin" {
                assert!(state.db.finish_media_upload(&item).await.unwrap());
            }
        }
        cleanup_pending_media_uploads(&state, now_ms() - 900_000)
            .await
            .unwrap();
        let rows = state.db.list_user_media("alice").await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "finished.bin");
        assert_eq!(rows[0].backend, "local");
        assert_eq!(state.db.user_media_bytes("alice").await.unwrap(), 3);
        assert!(state
            .media_backend
            .load("alice/stale.bin", None)
            .await
            .is_err());
        assert!(state
            .media_backend
            .load("alice/finished.bin", None)
            .await
            .is_ok());
    }

    #[test]
    fn pair_session_lifetime_shows_a_scan() {
        let (db, _dir) = test_db();
        db.create_user("alice", "test-user-token-123456").unwrap();
        let now = now_ms();
        let code = "pair-status-123456";
        assert_eq!(db.pair_session_lifetime(code, now).unwrap(), None);
        db.put_pair_session(code, "alice", "{}", now + PAIR_SESSION_TTL_MS)
            .unwrap();
        let limit = PAIR_SESSION_TTL_MS - PAIR_SESSION_CLOCK_SLACK_MS;
        assert!(db.pair_session_lifetime(code, now).unwrap().unwrap() >= limit);
        db.shorten_pair_session(code, now + PAIR_SESSION_AFTER_READ_MS)
            .unwrap();
        assert!(db.pair_session_lifetime(code, now).unwrap().unwrap() < limit);
    }

    #[test]
    fn pair_session_read_window_only_shrinks() {
        let (db, _dir) = test_db();
        db.create_user("alice", "test-user-token-123456").unwrap();
        let now = now_ms();
        db.put_pair_session("pair-window-123456", "alice", "{}", now + 600_000)
            .unwrap();
        db.shorten_pair_session("pair-window-123456", now + 60_000)
            .unwrap();
        assert!(db
            .get_pair_session("pair-window-123456", now + 59_000)
            .unwrap()
            .is_some());
        assert!(db
            .get_pair_session("pair-window-123456", now + 61_000)
            .unwrap()
            .is_none());
        // A later read never extends the window again.
        db.shorten_pair_session("pair-window-123456", now + 600_000)
            .unwrap();
        assert!(db
            .get_pair_session("pair-window-123456", now + 61_000)
            .unwrap()
            .is_none());
    }

    #[test]
    fn deleting_user_removes_owned_metadata_and_preserves_other_signals() {
        let (db, _dir) = test_db();
        db.create_user("alice", "test-user-token-123456").unwrap();
        let actor = "https://example.test/users/alice";
        let conn = db.open_sqlite_conn().unwrap();
        conn.execute("INSERT INTO user_cache(username,actor_json,updated_at_ms,actor_id,actor_url) VALUES ('alice','{}',0,?1,?1)",[actor]).unwrap();
        conn.execute("INSERT INTO peer_directory(peer_id,username,actor_url,updated_at_ms) VALUES ('alice-peer','alice',?1,0)",[actor]).unwrap();
        conn.execute_batch("INSERT INTO user_blocks VALUES ('alice','actor','blocked',0); INSERT INTO user_moves VALUES ('alice','https://new.example/users/alice',0); INSERT INTO relay_outbox_index VALUES ('alice',0,1);").unwrap();
        conn.execute(
            "INSERT INTO webrtc_signals VALUES ('owned','alice-peer',?1,'call','offer','{}',0)",
            [actor],
        )
        .unwrap();
        conn.execute_batch("INSERT INTO webrtc_signals VALUES ('foreign','other-peer','https://else.example/users/bob','call','offer','{}',0)").unwrap();
        conn.execute("INSERT INTO relay_notes(note_id,actor_id,content_text,content_html,note_json,created_at_ms) VALUES ('alice-note',?1,'text','text','{}',0)",[actor]).unwrap();
        conn.execute_batch("INSERT INTO relay_note_tags VALUES ('alice-note','tag')")
            .unwrap();
        db.upsert_user_identity("alice", "{}").unwrap();
        db.put_pair_session("pair-session-123456", "alice", "{}", now_ms() + 60000)
            .unwrap();
        db.insert_chat_spool("alice", "{}").unwrap();
        db.update_push_registration(
            "alice",
            "installation-0123456",
            Some(&serde_json::json!({"expires_at_ms":now_ms()+60000}).to_string()),
        )
        .unwrap();
        assert!(db.delete_user("alice").unwrap());
        for table in [
            "user_identity",
            "pair_sessions",
            "chat_spool",
            "user_cache",
            "peer_directory",
            "user_blocks",
            "user_moves",
            "relay_outbox_index",
            "relay_notes",
            "relay_note_tags",
        ] {
            let count: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0, "{table}");
        }
        let signals: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM webrtc_signals WHERE signal_id='foreign'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(signals, 1);
    }

    pub(super) fn test_db() -> (Db, PathBuf) {
        let dir = temp_dir();
        let path = dir.join("relay.db");
        let db = Db {
            driver: DbDriver::Sqlite,
            path: path.clone(),
            db_url: None,
            db_synchronous: "NORMAL".to_string(),
            db_cache_kb: -65536,
            db_busy_timeout_ms: 2000,
            pg_pool_max_size: 16,
            pg_pool_wait_ms: None,
            pg_pool_create_timeout_ms: None,
            pg_pool_recycle_timeout_ms: None,
            pg_pool_queue_mode: QueueMode::Fifo,
            pg_init_retries: 1,
            pg_init_backoff_ms: 50,
            pg_pool: OnceLock::new(),
        };
        db.init().unwrap();
        (db, dir)
    }

    pub(super) async fn test_state(cfg: RelayConfig) -> (AppState, PathBuf) {
        let dir = temp_dir();
        let mut db = test_db().0;
        db.path = dir.join("state.db");
        db.init().unwrap();
        let media_cfg = media_store::MediaConfig {
            backend: "local".to_string(),
            local_dir: dir.join("media"),
            webdav_base_url: None,
            webdav_username: None,
            webdav_password: None,
            webdav_bearer_token: None,
            s3_region: None,
            s3_bucket: None,
            s3_endpoint: None,
            s3_access_key: None,
            s3_secret_key: None,
            s3_path_style: false,
        };
        let http = reqwest::Client::new();
        let media_backend = media_store::build_media_backend(&media_cfg, http.clone())
            .await
            .unwrap();
        let limiter = Arc::new(RateLimiter::new(0, 600, None, "fedi3".to_string(), 1).await);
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
            spool_flush_locks: Arc::new(Mutex::new(HashMap::new())),
            spool_worker_limit: Arc::new(Semaphore::new(4)),
            spool_sessions: Arc::new(Mutex::new(HashMap::new())),
            http,
            search: None,
            meili_indexer: None,
            search_cache: None,
            media_cfg,
            media_backend: Arc::from(media_backend),
        };
        (state, dir)
    }

    fn hmap(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (k, v) in pairs {
            headers.insert(
                HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn ct_eq_is_exact() {
        assert!(ct_eq_str("abcdef", "abcdef"));
        assert!(!ct_eq_str("abcdef", "abcdeg"));
        assert!(!ct_eq_str("abc", "abcd"));
        assert!(ct_eq_bytes(b"", b""));
    }

    #[test]
    fn token_matches_rejects_empty_and_prefixes() {
        assert!(token_matches(
            "secret-token-value",
            Some("secret-token-value")
        ));
        assert!(!token_matches(
            "secret-token-value",
            Some("secret-token-valu")
        ));
        assert!(!token_matches(
            "secret-token-value",
            Some("secret-token-valueX")
        ));
        assert!(!token_matches("secret-token-value", Some("")));
        assert!(!token_matches("secret-token-value", None));
    }

    #[test]
    fn bearer_token_parses_and_rejects_empty() {
        assert_eq!(
            bearer_token(&hmap(&[("Authorization", "Bearer abc123")])),
            Some("abc123".to_string())
        );
        assert_eq!(
            bearer_token(&hmap(&[("Authorization", "bearer abc123")])),
            Some("abc123".to_string())
        );
        assert_eq!(bearer_token(&hmap(&[("Authorization", "Bearer ")])), None);
        assert_eq!(bearer_token(&HeaderMap::new()), None);
    }

    #[test]
    fn admin_authorization_cases() {
        let cfg = test_cfg();
        let token = cfg.admin_token.clone().unwrap();
        assert!(is_authorized_admin(
            &cfg,
            &hmap(&[("Authorization", &format!("Bearer {token}"))])
        ));
        assert!(!is_authorized_admin(
            &cfg,
            &hmap(&[("Authorization", "Bearer wrong")])
        ));
        // Correct prefix, wrong suffix must fail.
        let wrong = format!("{}x", &token[..token.len() - 1]);
        assert!(!is_authorized_admin(
            &cfg,
            &hmap(&[("Authorization", &format!("Bearer {wrong}"))])
        ));
        assert!(!is_authorized_admin(&cfg, &HeaderMap::new()));
        let mut empty_cfg = test_cfg();
        empty_cfg.admin_token = None;
        assert!(!is_authorized_admin(&empty_cfg, &HeaderMap::new()));
    }

    #[test]
    fn token_hash_is_sha256_hex() {
        // SHA-256("abc")
        assert_eq!(
            token_hash_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn env_validation_rejects_invalid_values() {
        let _guard = ENV_LOCK.lock().unwrap();
        let names = [
            "FEDI3_RELAY_MAX_BODY_BYTES",
            "FEDI3_RELAY_DB_DRIVER",
            "FEDI3_RELAY_SEARCH_BACKEND",
        ];
        for name in names {
            std::env::remove_var(name);
        }
        std::env::set_var("FEDI3_RELAY_MAX_BODY_BYTES", "64M");
        let err = validate_env_parsing().unwrap_err();
        assert!(format!("{err}").contains("MAX_BODY_BYTES"));

        std::env::set_var("FEDI3_RELAY_MAX_BODY_BYTES", "67108864");
        std::env::set_var("FEDI3_RELAY_RL_INBOX_PER_MIN", "not-a-number");
        assert!(validate_env_parsing().is_err());

        std::env::remove_var("FEDI3_RELAY_RL_INBOX_PER_MIN");
        assert!(validate_env_parsing().is_ok());
        for name in names {
            std::env::remove_var(name);
        }
    }

    #[test]
    fn client_ip_prefers_last_forwarded_element() {
        let mut cfg = test_cfg();
        cfg.trust_proxy_headers = true;
        let peer: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        let headers = hmap(&[("X-Forwarded-For", "6.6.6.6, 203.0.113.9")]);
        assert_eq!(client_ip(&cfg, &peer, &headers), "203.0.113.9");
        let headers = hmap(&[("X-Forwarded-For", "6.6.6.6")]);
        assert_eq!(client_ip(&cfg, &peer, &headers), "6.6.6.6");
        let headers = hmap(&[("X-Real-IP", "198.51.100.4")]);
        assert_eq!(client_ip(&cfg, &peer, &headers), "198.51.100.4");
    }

    #[test]
    fn client_ip_ignores_forwarding_headers_when_untrusted() {
        let cfg = test_cfg();
        let peer: SocketAddr = "192.0.2.10:5000".parse().unwrap();
        let headers = hmap(&[("X-Forwarded-For", "6.6.6.6")]);
        assert_eq!(client_ip(&cfg, &peer, &headers), "192.0.2.10");
    }

    #[test]
    fn parse_ip_handles_ports_and_ipv6() {
        assert_eq!(parse_ip_str("203.0.113.7"), Some("203.0.113.7".to_string()));
        assert_eq!(
            parse_ip_str("203.0.113.7:443"),
            Some("203.0.113.7".to_string())
        );
        assert_eq!(parse_ip_str("[::1]:443"), Some("::1".to_string()));
        assert_eq!(parse_ip_str("::1"), Some("::1".to_string()));
        assert_eq!(parse_ip_str("not-an-ip"), None);
    }

    #[test]
    fn cidr_rules_and_allowlist() {
        assert!(ip_in_cidr(
            "10.1.2.3".parse().unwrap(),
            "10.0.0.0".parse().unwrap(),
            8
        ));
        assert!(!ip_in_cidr(
            "11.0.0.1".parse().unwrap(),
            "10.0.0.0".parse().unwrap(),
            8
        ));
        assert!(ip_in_cidr(
            "1.2.3.4".parse().unwrap(),
            "0.0.0.0".parse().unwrap(),
            0
        ));
        let rule = parse_ip_rule("192.0.2.1/32").unwrap();
        assert!(ip_in_rules(&[rule], "192.0.2.1".parse().unwrap()));
        let mut cfg = test_cfg();
        cfg.ip_denylist = vec![parse_ip_rule("10.0.0.0/8").unwrap()];
        assert!(!is_ip_allowed(&cfg, "10.9.9.9".parse().unwrap()));
        assert!(is_ip_allowed(&cfg, "8.8.8.8".parse().unwrap()));
        cfg.ip_allowlist = vec![parse_ip_rule("8.8.8.8").unwrap()];
        assert!(!is_ip_allowed(&cfg, "1.1.1.1".parse().unwrap()));
    }

    #[tokio::test]
    async fn rate_limiter_memory_fallback() {
        let limiter = RateLimiter::new(0, 600, None, "fedi3".to_string(), 1).await;
        assert!(limiter.check("1.1.1.1".to_string(), "b", 2).await);
        assert!(limiter.check("1.1.1.1".to_string(), "b", 2).await);
        assert!(!limiter.check("1.1.1.1".to_string(), "b", 2).await);
        // Separate bucket is independent.
        assert!(limiter.check("1.1.1.1".to_string(), "other", 2).await);
        // Weighted requests count against the limit.
        assert!(
            !limiter
                .check_weighted("2.2.2.2".to_string(), "w", 3, 5)
                .await
        );
    }

    #[tokio::test]
    async fn rate_limiter_noisy_backoff() {
        let limiter = RateLimiter::new(1, 10, None, "fedi3".to_string(), 1).await;
        assert!(limiter.noisy_block_remaining("9.9.9.9").await.is_none());
        limiter.register_noisy("9.9.9.9", now_ms()).await;
        assert!(limiter.noisy_block_remaining("9.9.9.9").await.is_some());
        assert!(!limiter.check("9.9.9.9".to_string(), "b", 100).await);
    }

    #[test]
    fn normalized_origin_handles_default_ports() {
        assert_eq!(
            normalized_origin("http", "localhost:80"),
            normalized_origin("http", "localhost")
        );
        assert_eq!(
            normalized_origin("https", "relay.example:443"),
            normalized_origin("https", "relay.example")
        );
        assert_ne!(
            normalized_origin("http", "localhost:8787"),
            normalized_origin("http", "localhost")
        );
    }

    #[test]
    fn host_allowed_for_base_domain() {
        let mut cfg = test_cfg();
        cfg.base_domain = Some("relay.example".to_string());
        assert!(host_allowed_for_cfg(&cfg, "alice.relay.example"));
        assert!(host_allowed_for_cfg(&cfg, "relay.example"));
        assert!(!host_allowed_for_cfg(&cfg, "evil.example"));
        assert!(!host_allowed_for_cfg(&cfg, "alice.relay.example.evil.com"));
        let mut no_base = test_cfg();
        no_base.base_domain = None;
        assert!(host_allowed_for_cfg(&no_base, "anything.example"));
    }

    #[test]
    fn canonical_redirect_with_explicit_port() {
        let cfg = test_cfg();
        let headers = hmap(&[("Host", "127.0.0.1:8787")]);
        assert!(maybe_redirect_canonical(&cfg, &headers, &Method::GET, "/users/u", None).is_none());

        let headers = hmap(&[("Host", "127.0.0.1")]);
        let resp = maybe_redirect_canonical(&cfg, &headers, &Method::GET, "/users/u", Some("a=1"))
            .expect("redirect expected");
        assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            resp.headers().get("Location").unwrap().to_str().unwrap(),
            "http://127.0.0.1:8787/users/u?a=1"
        );
        // POST must never redirect (signature would break).
        assert!(maybe_redirect_canonical(&cfg, &headers, &Method::POST, "/inbox", None).is_none());
    }

    #[test]
    fn signature_header_quoted_parsing() {
        let raw = r#"keyId="https://relay.example/users/a#k",algorithm="ed25519",headers="(request-target) host date digest",signature="c2ln""#;
        let params = parse_signature_header(raw).unwrap();
        assert_eq!(params.key_id, "https://relay.example/users/a#k");
        assert_eq!(params.algorithm.as_deref(), Some("ed25519"));
        assert_eq!(
            params.headers,
            vec!["(request-target)", "host", "date", "digest"]
        );
        assert_eq!(params.signature, b"sig");
    }

    #[test]
    fn signature_header_case_insensitive_and_quoted_commas() {
        let raw = r#"KEYID="https://x.example/users/a#k",Headers="(request-target) host date",Signature="c2ln",Algorithm="HS2019""#;
        let params = parse_signature_header(raw).unwrap();
        assert_eq!(params.algorithm.as_deref(), Some("hs2019"));
        assert_eq!(params.signature, b"sig");
        assert!(parse_signature_header(r#"keyId="x""#).is_err());
        assert!(parse_signature_header(r#"headers="date",signature="c2ln""#).is_err());
    }

    #[test]
    fn signed_header_minimum_set_is_enforced() {
        let params = parse_signature_header(
            r#"keyId="https://x/users/a#k",headers="(request-target) host date",signature="c2ln""#,
        )
        .unwrap();
        assert!(require_signed_headers(&params, false).is_ok());
        assert!(require_signed_headers(&params, true).is_err());
    }

    #[test]
    fn signing_string_includes_request_target() {
        let headers = hmap(&[
            ("Host", "relay.example"),
            ("Date", "Tue, 01 Jan 2030 00:00:00 GMT"),
        ]);
        let uri: http::Uri = "/inbox?x=1".parse().unwrap();
        let signed = build_signing_string(
            &Method::POST,
            &uri,
            &headers,
            &[
                "(request-target)".to_string(),
                "host".to_string(),
                "date".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(
            signed,
            "(request-target): post /inbox?x=1\nhost: relay.example\ndate: Tue, 01 Jan 2030 00:00:00 GMT"
        );
        assert!(build_signing_string(
            &Method::POST,
            &uri,
            &headers,
            &["host".to_string(), "missing".to_string()]
        )
        .is_err());
    }

    #[test]
    fn digest_verification() {
        let body = b"hello world";
        let digest = format!("SHA-256={}", B64.encode(Sha256::digest(body)));
        let headers = hmap(&[("Digest", &digest)]);
        assert!(verify_digest_header(&headers, Some(body), true).is_ok());
        // Multi-algorithm header: SHA-256 entry is accepted.
        let multi = format!("SHA-512=abc,{}", digest);
        let headers = hmap(&[("Digest", &multi)]);
        assert!(verify_digest_header(&headers, Some(body), true).is_ok());
        // Wrong digest.
        let headers = hmap(&[("Digest", "SHA-256=AAAA")]);
        assert!(verify_digest_header(&headers, Some(body), true).is_err());
        // Missing digest on POST.
        assert!(verify_digest_header(&HeaderMap::new(), Some(body), true).is_err());
        // Unsupported algorithm only.
        let headers = hmap(&[("Digest", "SHA-512=abc")]);
        assert!(verify_digest_header(&headers, Some(body), true).is_err());
    }

    #[test]
    fn ed25519_signature_roundtrip() {
        use rand::{rngs::OsRng, RngCore as _};
        let mut seed = [0u8; 32];
        OsRng.fill_bytes(&mut seed);
        let signing = ed25519_dalek::SigningKey::from_bytes(&seed);
        let verifying = signing.verifying_key();
        let message = b"relay-signed-request";
        let sig = signing.sign(message);
        let raw_pk = B64.encode(verifying.to_bytes());
        assert!(verify_signature_ed25519(
            &raw_pk,
            "relay-signed-request",
            &sig.to_bytes()
        ));
        assert!(!verify_signature_ed25519(
            &raw_pk,
            "relay-signed-requesT",
            &sig.to_bytes()
        ));
        assert!(verify_signature_with_algorithm(
            &raw_pk,
            "relay-signed-request",
            &sig.to_bytes(),
            Some("ed25519")
        ));
    }

    #[test]
    fn rsa_signature_roundtrip() {
        let private = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
        let pem = fedi3_protocol::crypto::rsa_public_pem(&private).unwrap();
        let message = "signed-string";
        let sig = fedi3_protocol::crypto::rsa_sign_sha256(&private, message.as_bytes()).unwrap();
        assert!(verify_signature_rsa_sha256(&pem, message, &sig));
        assert!(!verify_signature_rsa_sha256(&pem, "tampered", &sig));
        assert!(verify_signature_with_algorithm(
            &pem,
            message,
            &sig,
            Some("rsa-sha256")
        ));
    }

    #[test]
    fn escape_like_and_strip_html() {
        assert_eq!(escape_like("100%_x\\y"), "100\\%\\_x\\\\y");
        assert_eq!(strip_html("<b>hello</b> world"), "hello world");
        assert_eq!(strip_html("no tags"), "no tags");
    }

    #[test]
    fn activity_id_and_username_validation() {
        let body = Bytes::from(r#"{"id":"https://x.example/activities/1","type":"Create"}"#);
        assert_eq!(
            extract_activity_id(&body),
            Some("https://x.example/activities/1".to_string())
        );
        assert_eq!(extract_activity_id(&Bytes::from("{}")), None);
        assert!(is_valid_username("alice_01-x"));
        assert!(!is_valid_username("Alice"));
        assert!(!is_valid_username(""));
        assert!(!is_valid_username("a.b"));
    }

    #[test]
    fn media_type_and_extension_policy() {
        assert!(media_type_allowed("image/png"));
        assert!(media_type_allowed("video/mp4; codecs=avc1"));
        assert!(media_type_allowed("application/pdf"));
        assert!(media_type_allowed("application/octet-stream"));
        assert!(!media_type_allowed("text/html"));
        assert_eq!(safe_extension("PNG"), "png");
        assert_eq!(safe_extension("tar.gz"), "bin");
        assert_eq!(safe_extension("#weird?"), "bin");
    }

    #[test]
    fn sanitize_key_rejects_traversal() {
        assert_eq!(media_store::sanitize_key("../etc/passwd"), "etc/passwd");
        assert_eq!(media_store::sanitize_key("a//b/./c"), "a/b/c");
        assert_eq!(
            media_store::sanitize_key("/prefix/alice/x.png"),
            "prefix/alice/x.png"
        );
    }

    #[test]
    fn sqlite_schema_migration_is_idempotent() {
        let (db, _dir) = test_db();
        db.init().unwrap();
        let conn = db.open_sqlite_conn().unwrap();
        let version: i64 = conn
            .query_row("SELECT version FROM schema_version WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        // A newer database must be rejected explicitly (RD-03).
        conn.execute(
            "UPDATE schema_version SET version = ?1 WHERE id = 1",
            params![SCHEMA_VERSION + 1],
        )
        .unwrap();
        let err = db.init().unwrap_err();
        assert!(format!("{err}").contains("newer"));
    }

    #[test]
    fn inbox_dedupe_prevents_double_delivery() {
        let (db, _dir) = test_db();
        assert!(db.insert_inbox_dedupe("act-1", "alice").unwrap());
        assert!(!db.insert_inbox_dedupe("act-1", "alice").unwrap());
        assert!(db.insert_inbox_dedupe("act-1", "bob").unwrap());
        db.delete_inbox_dedupe("act-1", "alice").unwrap();
        assert!(db.insert_inbox_dedupe("act-1", "alice").unwrap());
    }

    #[tokio::test]
    async fn late_authentication_cannot_replace_a_newer_tunnel() {
        let (state, _dir) = test_state(test_cfg()).await;
        let handle = |conn_id| {
            let (tx, _rx) = mpsc::channel(1);
            TunnelHandle {
                tx,
                conn_id,
                inflight: Arc::new(RwLock::new(HashMap::new())),
            }
        };
        assert!(install_tunnel(&state, "alice".into(), handle(2)).await);
        assert!(!install_tunnel(&state, "alice".into(), handle(1)).await);
        assert_eq!(state.tunnels.read().await["alice"].conn_id, 2);
    }

    #[tokio::test]
    async fn paired_tunnel_disconnect_routes_to_survivor_and_revocation_closes_all() {
        let (state, _dir) = test_state(test_cfg()).await;
        let (a, _a_rx) = mpsc::channel(1);
        let (b, _b_rx) = mpsc::channel(1);
        let (c, _c_rx) = mpsc::channel(1);
        let handle = |tx, conn_id| TunnelHandle {
            tx,
            conn_id,
            inflight: Arc::new(RwLock::new(HashMap::new())),
        };
        assert!(install_tunnel(&state, "alice".into(), handle(a, 1)).await);
        assert!(install_tunnel(&state, "alice".into(), handle(b, 2)).await);
        assert!(install_tunnel(&state, "bob".into(), handle(c, 3)).await);
        let alice_closed = state.tunnel_connections.read().await[&1].closed.clone();
        let bob_closed = state.tunnel_connections.read().await[&3].closed.clone();
        remove_tunnel(&state, "alice", 2).await;
        assert_eq!(state.tunnels.read().await["alice"].conn_id, 1);
        disconnect_user_tunnels(&state, "alice").await;
        assert!(alice_closed.is_cancelled());
        assert!(!bob_closed.is_cancelled());
        assert!(!state.tunnels.read().await.contains_key("alice"));
        assert_eq!(state.tunnels.read().await["bob"].conn_id, 3);
        remove_tunnel(&state, "alice", 1).await;
        assert!(!state.tunnels.read().await.contains_key("alice"));
    }

    #[test]
    fn concurrent_spool_writers_respect_atomic_quota() {
        let (db, _dir) = test_db();
        db.create_user("alice", "test-token-for-spool").unwrap();
        let db = Arc::new(db);
        let mut cfg = test_cfg();
        cfg.spool_max_bytes_per_user = 10;
        cfg.spool_max_rows_per_user = 2;
        let gate = Arc::new(std::sync::Barrier::new(8));
        let tasks: Vec<_> = (0..8)
            .map(|_| {
                let db = db.clone();
                let cfg = cfg.clone();
                let gate = gate.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    db.enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 8)
                        .is_ok()
                })
            })
            .collect();
        assert_eq!(
            tasks
                .into_iter()
                .filter_map(|task| task.join().unwrap().then_some(()))
                .count(),
            1
        );
        let (rows, bytes) = db.spool_stats("alice").unwrap();
        assert_eq!(rows, 1);
        assert_eq!(bytes, 8);
    }

    #[test]
    fn spool_byte_cap_rejects_new_without_evicting_oldest() {
        let (db, _dir) = test_db();
        db.create_user("alice", "test-token-for-spool").unwrap();
        let mut cfg = test_cfg();
        cfg.spool_max_bytes_per_user = 10;
        cfg.spool_max_rows_per_user = 100;
        db.enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 8)
            .unwrap();
        assert!(db
            .enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 8)
            .is_err());
        let items = db.list_spool("alice", 10).unwrap();
        assert_eq!(items.len(), 1);
        // A body larger than the whole cap is rejected instead of evicting all.
        assert!(db
            .enqueue_spool(&cfg, "alice", "POST", "/inbox", "", &[], "b64", 11)
            .is_err());
    }

    #[test]
    fn retention_cleanup_removes_old_rows() {
        let (db, _dir) = test_db();
        let old = now_ms() - 10_000;
        {
            let conn = db.open_sqlite_conn().unwrap();
            conn.execute(
                "INSERT INTO admin_audit(action, ok, created_at_ms) VALUES ('old', 1, ?1)",
                params![old],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO peer_registry(peer_id, last_seen_ms) VALUES ('old-peer', ?1)",
                params![old],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO relay_registry(relay_url, last_seen_ms) VALUES ('https://old.example', ?1)",
                params![old],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO relay_user_directory(actor_url, username, relay_url, updated_at_ms) VALUES ('https://old.example/users/a','a','https://old.example', ?1)",
                params![old],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO inbox_dedupe(activity_id, recipient, created_at_ms) VALUES ('act','a', ?1)",
                params![old],
            )
            .unwrap();
        }
        let note = RelayNoteIndex {
            note_id: "note-old".to_string(),
            actor_id: None,
            published_ms: None,
            content_text: "old".to_string(),
            content_html: "old".to_string(),
            note_json: "{}".to_string(),
            created_at_ms: old,
            tags: Vec::new(),
        };
        db.upsert_relay_note(&note, true).unwrap();

        assert_eq!(db.cleanup_admin_audit(1).unwrap(), 1);
        assert_eq!(db.cleanup_peer_registry(1).unwrap(), 1);
        assert_eq!(db.cleanup_relay_registry(1).unwrap(), 1);
        assert_eq!(db.cleanup_relay_user_directory(1).unwrap(), 1);
        assert_eq!(db.cleanup_inbox_dedupe(1).unwrap(), 1);
        assert_eq!(db.cleanup_relay_notes(1).unwrap(), 1);

        let conn = db.open_sqlite_conn().unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM relay_notes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn relay_search_uses_escape_and_ignores_html() {
        let (db, _dir) = test_db();
        for (id, text, html) in [
            ("n1", "100% off", "<p>100% off</p>"),
            ("n2", "foo_bar", "<p>foo_bar</p>"),
            ("n3", "fooXbar", "<p>fooXbar</p>"),
            ("n4", "plain text", "<b>marker</b>"),
        ] {
            let note = RelayNoteIndex {
                note_id: id.to_string(),
                actor_id: Some("https://x.example/users/a".to_string()),
                published_ms: None,
                content_text: text.to_string(),
                content_html: html.to_string(),
                note_json: format!(r#"{{"id":"{id}","type":"Note"}}"#),
                created_at_ms: now_ms(),
                tags: Vec::new(),
            };
            db.upsert_relay_note(&note, true).unwrap();
        }
        let page = db
            .search_relay_notes("100%", "", 10, None, None, SearchTotalMode::Exact)
            .unwrap();
        assert_eq!(page.items.len(), 1);
        assert!(page.items[0].contains("n1"));

        let page = db
            .search_relay_notes("foo_bar", "", 10, None, None, SearchTotalMode::Exact)
            .unwrap();
        assert_eq!(page.items.len(), 1);
        assert!(page.items[0].contains("n2"));

        // content_html is no longer part of the search (M-01).
        let page = db
            .search_relay_notes("marker", "", 10, None, None, SearchTotalMode::Exact)
            .unwrap();
        assert_eq!(page.items.len(), 0);
    }

    #[tokio::test]
    async fn forward_timeout_spools_and_clears_inflight() {
        let cfg = test_cfg();
        let (state, _dir) = test_state(cfg).await;
        {
            let db = state.db.clone();
            db.create_user("alice", &"t".repeat(32)).await.unwrap();
        }
        let (tx, _rx) = mpsc::channel::<TunnelRequest>(4);
        let inflight = Arc::new(RwLock::new(HashMap::new()));
        state.tunnels.write().await.insert(
            "alice".to_string(),
            TunnelHandle {
                tx,
                conn_id: 1,
                inflight: inflight.clone(),
            },
        );
        let resp = forward_to_user(
            state.clone(),
            "alice".to_string(),
            Method::POST,
            "/users/alice/outbox",
            String::new(),
            HeaderMap::new(),
            Bytes::from_static(b"{}"),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::GATEWAY_TIMEOUT);
        assert!(inflight.read().await.is_empty());
        let db = state.db.clone();
        assert_eq!(db.list_spool("alice", 10).await.unwrap().len(), 1);
    }

    #[test]
    fn public_ip_classification_rejects_ssrf_targets() {
        let public = ["8.8.8.8", "1.1.1.1", "2001:4860::1", "2606:4700::1111"];
        let non_public = [
            "127.0.0.1",
            "127.0.0.2",
            "::1",
            "0.0.0.0",
            "::",
            "10.0.0.1",
            "10.255.255.254",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.0.1",
            "192.168.255.254",
            "169.254.169.254",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "fc00::1",
            "fd12:3456:789a::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ];
        for raw in public {
            let ip: IpAddr = raw.parse().unwrap();
            assert!(is_public_ip(&ip), "{raw} should be public");
        }
        for raw in non_public {
            let ip: IpAddr = raw.parse().unwrap();
            assert!(!is_public_ip(&ip), "{raw} should be rejected");
        }
    }

    #[tokio::test]
    async fn fetch_policy_rejects_non_http_and_private_literals() {
        assert!(ensure_fetch_target_allowed("ftp://example.com/x", false)
            .await
            .is_err());
        assert!(
            ensure_fetch_target_allowed("http://127.0.0.1:5432/x", false)
                .await
                .is_err()
        );
        assert!(ensure_fetch_target_allowed("http://[::1]:8080/x", false)
            .await
            .is_err());
        // The escape hatch bypasses only the address check, never the scheme.
        assert!(ensure_fetch_target_allowed("http://127.0.0.1:5432/x", true)
            .await
            .is_ok());
        assert!(ensure_fetch_target_allowed("ftp://127.0.0.1/x", true)
            .await
            .is_err());
    }

    #[test]
    fn postgres_search_tsv_migration_is_idempotent_and_complete() {
        // Live Postgres is unavailable in this environment (no Docker), so the
        // migration statements themselves are asserted here.
        assert!(
            PG_SEARCH_TSV_ADD_COLUMN_SQL.contains("ADD COLUMN IF NOT EXISTS search_tsv tsvector")
        );
        assert!(PG_SEARCH_TSV_ADD_COLUMN_SQL.contains("GENERATED ALWAYS AS"));
        assert!(PG_SEARCH_TSV_ADD_COLUMN_SQL.contains("to_tsvector('simple'"));
        assert!(PG_SEARCH_TSV_BACKFILL_SQL.contains("UPDATE relay_notes"));
        assert!(PG_SEARCH_TSV_BACKFILL_SQL.contains("IS DISTINCT FROM"));
        assert!(PG_SEARCH_TSV_INDEX_SQL.contains("CREATE INDEX IF NOT EXISTS"));
        assert!(PG_SEARCH_TSV_INDEX_SQL.contains("USING GIN (search_tsv)"));
        assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("CREATE OR REPLACE FUNCTION"));
        assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("DROP TRIGGER IF EXISTS"));
        assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("CREATE TRIGGER relay_notes_search_tsv_tr"));
        assert!(PG_SEARCH_TSV_TRIGGER_SQL.contains("BEFORE INSERT OR UPDATE OF content_text"));

        assert!(PG_TAG_TSV_ADD_COLUMN_SQL.contains("ADD COLUMN IF NOT EXISTS tag_tsv tsvector"));
        assert!(PG_TAG_TSV_BACKFILL_SQL.contains("UPDATE relay_note_tags"));
        assert!(PG_TAG_TSV_INDEX_SQL.contains("CREATE INDEX IF NOT EXISTS"));
        assert!(PG_TAG_TSV_INDEX_SQL.contains("USING GIN (tag_tsv)"));
        assert!(PG_TAG_TSV_TRIGGER_SQL.contains("CREATE OR REPLACE FUNCTION"));
        assert!(PG_TAG_TSV_TRIGGER_SQL.contains("DROP TRIGGER IF EXISTS"));
        assert!(PG_TAG_TSV_TRIGGER_SQL.contains("CREATE TRIGGER relay_note_tags_tag_tsv_tr"));

        // Fresh installs must get the same DDL from the shipped schema.
        let schema = include_str!("../sql/postgres_schema.sql");
        assert!(schema.contains("ADD COLUMN IF NOT EXISTS search_tsv tsvector"));
        assert!(schema.contains("ADD COLUMN IF NOT EXISTS tag_tsv tsvector"));
        assert!(schema.contains("idx_relay_notes_search_tsv"));
        assert!(schema.contains("idx_relay_note_tags_tsv"));
        assert!(schema.contains("relay_notes_search_tsv_sync"));
        assert!(schema.contains("relay_note_tags_tag_tsv_sync"));
        assert!(schema.contains("CREATE TRIGGER relay_notes_search_tsv_tr"));
        assert!(schema.contains("CREATE TRIGGER relay_note_tags_tag_tsv_tr"));
    }

    #[test]
    fn parses_directory_seeds_and_skips_self_and_invalid_entries() {
        let value = serde_json::json!({
            "schema": "fedi3-relay-directory/v1",
            "relays": [
                {"url": "https://self.example.test/"},
                {"url": "https://relay-a.example.test"},
                {"url": "ftp://ignored.example.test"},
                {"url": "https://relay-a.example.test"},
                {"url": "https://relay-b.example.test"}
            ]
        });
        let seeds = parse_directory_seeds(&value, Some("https://self.example.test"));
        assert_eq!(
            seeds,
            vec![
                "https://relay-a.example.test".to_string(),
                "https://relay-b.example.test".to_string(),
            ]
        );
    }

    #[test]
    fn default_directory_sources_are_https() {
        assert!(!DEFAULT_RELAY_DIRECTORY_URLS.is_empty());
        for url in DEFAULT_RELAY_DIRECTORY_URLS {
            assert!(url.starts_with("https://"));
        }
    }

    #[tokio::test]
    async fn identity_pair_and_chat_spool_roundtrip() {
        let (state, _dir) = test_state(test_cfg()).await;
        let token = "test-token-0123456789abcdef";
        state
            .db
            .verify_or_register(&state.cfg, "alice", token)
            .await
            .unwrap();
        let auth = hmap(&[("Authorization", &format!("Bearer {token}"))]);
        let peer: SocketAddr = "127.0.0.1:12345".parse().unwrap();
        let envelope = serde_json::json!({
            "v": 2,
            "alg": "aes-256-gcm",
            "kdf": "hkdf-sha256",
            "salt_b64": "AA==",
            "nonce_b64": "AA==",
            "ciphertext_b64": "AA==",
            "mac_b64": "AA=="
        });
        let body = Bytes::from(serde_json::to_vec(&envelope).unwrap());

        let response = user_identity_put(
            State(state.clone()),
            ConnectInfo(peer),
            Path("alice".to_string()),
            auth.clone(),
            body.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);

        let response = user_identity_get(
            State(state.clone()),
            ConnectInfo(peer),
            Path("alice".to_string()),
            auth.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let stored: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(stored, envelope);

        // Once the stronger package is stored, an older client cannot put its own back.
        for (version, expected) in [
            (3, StatusCode::NO_CONTENT),
            (2, StatusCode::CONFLICT),
            (4, StatusCode::BAD_REQUEST),
            (3, StatusCode::NO_CONTENT),
        ] {
            let mut package = envelope.clone();
            package["v"] = version.into();
            let response = user_identity_put(
                State(state.clone()),
                ConnectInfo(peer),
                Path("alice".to_string()),
                auth.clone(),
                Bytes::from(serde_json::to_vec(&package).unwrap()),
            )
            .await;
            assert_eq!(response.status(), expected, "version {version}");
        }

        let code = "0123456789abcdef0123456789abcdef";
        let response = pair_session_put(
            State(state.clone()),
            ConnectInfo(peer),
            Path(code.to_string()),
            RawQuery(Some("user=alice".to_string())),
            auth.clone(),
            body.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);

        let response = pair_session_get(
            State(state.clone()),
            ConnectInfo(peer),
            Path(code.to_string()),
            HeaderMap::new(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let chat_envelope = serde_json::json!({
            "v": 1,
            "thread_id": "thread-1",
            "message_id": "message-1",
            "sender_actor": "https://relay.example/users/alice",
            "sender_device": "dev-1",
            "sender_peer_id": "peer-1",
            "created_at_ms": 1,
            "kem_alg": "kyber768",
            "kem_ciphertext_b64": "AA==",
            "kem_key_id": "identity",
            "nonce_b64": "AA==",
            "ciphertext_b64": "AA=="
        });
        let id = state
            .db
            .insert_chat_spool("alice", &serde_json::to_string(&chat_envelope).unwrap())
            .await
            .unwrap();
        assert!(id > 0);

        let response = chat_spool_get(
            State(state.clone()),
            ConnectInfo(peer),
            RawQuery(Some("user=alice&after=0&limit=10".to_string())),
            auth.clone(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let spool: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(spool["items"][0]["id"], id);
        assert_eq!(spool["items"][0]["envelope"]["message_id"], "message-1");
        assert_eq!(spool["latest_id"], id);

        let bad = hmap(&[("Authorization", "Bearer wrong-token-0123456789")]);
        let response = user_identity_get(
            State(state.clone()),
            ConnectInfo(peer),
            Path("alice".to_string()),
            bad,
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn chat_inbox_is_spooled_before_forwarding() {
        let (state, _dir) = test_state(test_cfg()).await;
        let token = "test-token-0123456789abcdef";
        state
            .db
            .verify_or_register(&state.cfg, "alice", token)
            .await
            .unwrap();
        let peer: SocketAddr = "127.0.0.1:12345".parse().unwrap();
        let body = signed_chat_fixture(&state).await;
        let response = forward_user_rest(
            State(state.clone()),
            ConnectInfo(peer),
            Path(("alice".to_string(), "_fedi3/chat/inbox".to_string())),
            RawQuery(None),
            Method::POST,
            HeaderMap::new(),
            body,
        )
        .await
        .into_response();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let rows = state.db.chat_spool_after("alice", 0, 10).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].1.contains("message-1"));
    }

    #[tokio::test]
    async fn presence_reaches_a_connected_client_and_is_never_stored() {
        let (state, _dir) = test_state(test_cfg()).await;
        state
            .db
            .verify_or_register(&state.cfg, "alice", "fixture-token-0123456789")
            .await
            .unwrap();
        let body = signed_chat_fixture_in(&state, "presence:https://relay.example/users/bob").await;
        let send = |state: AppState, body: Bytes| {
            spool_chat_envelope(
                state,
                "alice".into(),
                Method::POST,
                "/_fedi3/chat/inbox".into(),
                String::new(),
                HeaderMap::new(),
                body,
            )
        };

        let response = send(state.clone(), body.clone()).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);

        // An app in the background is reported as away, until it connects.
        let away_header = fedi3_protocol::chat::RECIPIENT_PRESENCE_HEADER;
        assert!(response.headers().get(away_header).is_none());
        let poll = device_sync::PollingDevice::from_query(Some("pq=keepalive&presence=away"));
        state.account_events.note_client("alice", &poll);
        let response = send(state.clone(), body.clone()).await;
        assert_eq!(
            response.headers().get(away_header).unwrap(),
            fedi3_protocol::chat::RECIPIENT_AWAY
        );

        let (tx, mut rx) = mpsc::channel::<TunnelRequest>(4);
        let tunnel = TunnelHandle {
            tx,
            conn_id: 1,
            inflight: Arc::new(RwLock::new(HashMap::new())),
        };
        assert!(install_tunnel(&state, "alice".into(), tunnel).await);
        let client = tokio::spawn(async move {
            let msg = rx.recv().await.unwrap();
            let _ = msg.resp_tx.send(RelayHttpResponse {
                id: msg.id,
                status: 200,
                headers: Vec::new(),
                body_b64: String::new(),
            });
            msg.req
        });
        let response = send(state.clone(), body.clone()).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        assert!(response.headers().get(away_header).is_none());
        assert_eq!(client.await.unwrap().body_b64, B64.encode(&body));

        assert!(state
            .db
            .chat_spool_after("alice", 0, 10)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(state.db.spool_stats("alice").await.unwrap().0, 0);
    }

    #[tokio::test]
    async fn stored_presence_is_removed_and_messages_stay() {
        let (state, _dir) = test_state(test_cfg()).await;
        let message = signed_chat_fixture(&state).await;
        let presence =
            signed_chat_fixture_in(&state, "presence:https://relay.example/users/bob").await;
        for body in [&presence, &message, &presence] {
            let envelope = std::str::from_utf8(body).unwrap();
            state.db.insert_chat_spool("alice", envelope).await.unwrap();
        }
        assert_eq!(state.db.purge_spooled_presence().await.unwrap(), 2);
        let rows = state.db.chat_spool_after("alice", 0, 10).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1.as_bytes(), &message[..]);
        // Ids are not reused: clients keep a cursor on the last one they read.
        let next = state.db.insert_chat_spool("alice", "{}").await.unwrap();
        assert!(next > 3);
    }

    async fn signed_chat_fixture(state: &AppState) -> Bytes {
        signed_chat_fixture_in(state, "thread-1").await
    }

    async fn signed_chat_fixture_in(state: &AppState, thread_id: &str) -> Bytes {
        use fedi3_protocol::chat::ChatEnvelope;
        let private = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
        let public = fedi3_protocol::crypto::rsa_public_pem(private).unwrap();
        let actor = "https://relay.example/users/alice";
        state
            .db
            .upsert_actor_cache(
                "alice",
                &serde_json::json!({"id":actor,"publicKey":{"owner":actor,"publicKeyPem":public}})
                    .to_string(),
            )
            .await
            .unwrap();
        let mut env = ChatEnvelope {
            v: 1,
            thread_id: thread_id.into(),
            message_id: "message-1".into(),
            sender_actor: actor.into(),
            sender_device: "dev-1".into(),
            sender_peer_id: "peer-1".into(),
            created_at_ms: now_ms(),
            kem_alg: "kyber768".into(),
            kem_ciphertext_b64: B64.encode([0u8; 1088]),
            kem_key_id: "identity".into(),
            nonce_b64: B64.encode([0u8; 12]),
            ciphertext_b64: B64.encode([0u8; 16]),
            signature_b64: None,
        };
        env.signature_b64 = Some(
            B64.encode(
                fedi3_protocol::crypto::rsa_sign_sha256(
                    private,
                    &serde_json::to_vec(&env).unwrap(),
                )
                .unwrap(),
            ),
        );
        Bytes::from(serde_json::to_vec(&env).unwrap())
    }

    #[tokio::test]
    async fn chat_spool_rejects_unsigned_tampered_and_disabled_without_writing() {
        let (state, _dir) = test_state(test_cfg()).await;
        state
            .db
            .verify_or_register(&state.cfg, "alice", "fixture-token-0123456789")
            .await
            .unwrap();
        let signed = signed_chat_fixture(&state).await;
        assert!(validate_chat_spool_envelope(&state, &signed).await.is_ok());
        let mut forged: serde_json::Value = serde_json::from_slice(&signed).unwrap();
        forged["message_id"] = serde_json::json!("forged");
        for body in [
            Bytes::from_static(b"{}"),
            Bytes::from(serde_json::to_vec(&forged).unwrap()),
        ] {
            let response = spool_chat_envelope(
                state.clone(),
                "alice".into(),
                Method::POST,
                "/_fedi3/chat/inbox".into(),
                String::new(),
                HeaderMap::new(),
                body,
            )
            .await;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        }
        assert!(state
            .db
            .chat_spool_after("alice", 0, 10)
            .await
            .unwrap()
            .is_empty());
        state.db.set_disabled("alice", true).await.unwrap();
        let response = spool_chat_envelope(
            state.clone(),
            "alice".into(),
            Method::POST,
            "/_fedi3/chat/inbox".into(),
            String::new(),
            HeaderMap::new(),
            signed,
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(state
            .db
            .chat_spool_after("alice", 0, 10)
            .await
            .unwrap()
            .is_empty());
    }

    #[test]
    fn chat_spool_trims_by_account_count_not_global_id_distance() {
        let (db, _dir) = test_db();
        db.create_user("alice", "fixture-token-0123456").unwrap();
        db.insert_chat_spool("alice", "first").unwrap();
        let conn = db.open_sqlite_conn().unwrap();
        conn.execute("INSERT INTO chat_spool(id,username,envelope,created_at_ms) VALUES(30000,'bob','other',0)",[]).unwrap();
        db.insert_chat_spool("alice", "second").unwrap();
        db.trim_chat_spool("alice", 20000).unwrap();
        assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap().len(), 2);
        db.trim_chat_spool("alice", 1).unwrap();
        assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap()[0].1, "second");
    }

    #[test]
    fn chat_spool_capacity_is_atomic_and_never_evicts_accepted_messages() {
        let (db, _dir) = test_db();
        db.create_user("alice", "fixture-token-0123456").unwrap();
        let db = Arc::new(db);
        let jobs: Vec<_> = (0..8)
            .map(|_| {
                let db = db.clone();
                std::thread::spawn(move || {
                    db.insert_chat_spool_bounded("alice", "accepted", 2, 100)
                        .is_ok()
                })
            })
            .collect();
        assert_eq!(
            jobs.into_iter()
                .map(|j| j.join().unwrap())
                .filter(|ok| *ok)
                .count(),
            2
        );
        assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap().len(), 2);
        assert!(db
            .insert_chat_spool_bounded("alice", "oversize", 20, 1)
            .is_err());
        assert_eq!(db.chat_spool_after("alice", 0, 10).unwrap().len(), 2);
    }

    #[test]
    fn push_installations_register_concurrently_and_revoke_independently() {
        let (db, _dir) = test_db();
        db.create_user("alice", "fixture-token-0123456").unwrap();
        let db = Arc::new(db);
        db.relay_meta_set(
            "push:alice",
            &serde_json::json!({"provider":"apns","token":"legacy","expires_at_ms":now_ms()+60000})
                .to_string(),
        )
        .unwrap();
        let jobs:Vec<_>=(0..8).map(|i|{let db=db.clone();std::thread::spawn(move || db.update_push_registration("alice",&format!("installation-{i:016}"),Some(&serde_json::json!({"provider":"apns","token":format!("phone-{i}"),"expires_at_ms":now_ms()+60000}).to_string())).unwrap())}).collect();
        for job in jobs {
            job.join().unwrap();
        }
        assert_eq!(db.push_registrations("alice").unwrap().len(), 9);
        db.update_push_registration("alice", "installation-0000000000000000", None)
            .unwrap();
        assert_eq!(db.push_registrations("alice").unwrap().len(), 8);
        db.update_push_registration("alice", "legacy", None)
            .unwrap();
        assert_eq!(db.push_registrations("alice").unwrap().len(), 7);
        db.delete_user("alice").unwrap();
        assert!(db.push_registrations("alice").unwrap().is_empty());
        assert!(db
            .update_push_registration("alice", "late", Some("{}"))
            .is_err());
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Settings read from the environment.
use super::*;

#[derive(Clone)]
pub(super) struct RelayConfig {
    pub(super) bind: SocketAddr,
    pub(super) base_domain: Option<String>,
    pub(super) trust_proxy_headers: bool,
    pub(super) allow_self_register: admin_settings::Switch,
    pub(super) admin_token: Option<String>,
    pub(super) public_url: Option<String>,
    pub(super) telemetry_token: Option<String>,
    pub(super) seed_relays: Vec<String>,
    pub(super) p2p_infra_peer_id: Option<String>,
    pub(super) p2p_infra_multiaddrs: Vec<String>,
    pub(super) p2p_infra_host: Option<String>,
    pub(super) p2p_infra_port: u16,
    pub(super) p2p_infra_wss_enable: bool,
    pub(super) telemetry_interval_secs: u64,
    pub(super) max_body_bytes: usize,
    pub(super) http_timeout_secs: u64,
    pub(super) http_connect_timeout_secs: u64,
    pub(super) http_pool_idle_timeout_secs: u64,
    pub(super) http_pool_max_idle_per_host: usize,
    pub(super) hsts_max_age_secs: u64,
    pub(super) csp: Option<String>,
    pub(super) tunnel_timeout_secs: u64,
    pub(super) rate_limit_register_per_min: u32,
    pub(super) rate_limit_tunnel_per_min: u32,
    pub(super) rate_limit_inbox_per_min: u32,
    pub(super) rate_limit_forward_per_min: u32,
    pub(super) rate_limit_admin_per_min: u32,
    pub(super) search_backend: String,
    pub(super) search_total_mode: SearchTotalMode,
    pub(super) search_cache_ttl_secs: u64,
    pub(super) search_cache_max_entries: usize,
    pub(super) meili_url: Option<String>,
    pub(super) meili_api_key: Option<String>,
    pub(super) meili_timeout_secs: u64,
    pub(super) meili_notes_index: String,
    pub(super) meili_users_index: String,
    pub(super) meili_batch_max: usize,
    pub(super) meili_flush_ms: u64,
    pub(super) meili_queue_max: usize,
    pub(super) db_driver: DbDriver,
    pub(super) db_url: Option<String>,
    pub(super) db_synchronous: String,
    pub(super) db_cache_kb: i64,
    pub(super) db_busy_timeout_ms: u64,
    pub(super) pg_pool_max_size: usize,
    pub(super) pg_pool_wait_ms: Option<u64>,
    pub(super) pg_pool_create_timeout_ms: Option<u64>,
    pub(super) pg_pool_recycle_timeout_ms: Option<u64>,
    pub(super) pg_pool_queue_mode: QueueMode,
    pub(super) pg_init_retries: usize,
    pub(super) pg_init_backoff_ms: u64,
    pub(super) redis_url: Option<String>,
    pub(super) redis_prefix: String,
    pub(super) redis_pool_size: usize,
    pub(super) ip_allowlist: Vec<IpRule>,
    pub(super) ip_denylist: Vec<IpRule>,
    pub(super) noisy_backoff_base_secs: u64,
    pub(super) noisy_backoff_max_secs: u64,
    pub(super) max_inbox_fanout: usize,
    pub(super) max_inflight_per_user: usize,
    pub(super) spool_ttl_secs: u64,
    /// Days a delivered request stays stored; zero keeps it forever.
    pub(super) spool_delivered_keep_days: u64,
    pub(super) move_notice_ttl_secs: u64,
    pub(super) move_notice_fanout_interval_secs: u64,
    pub(super) webrtc_signal_ttl_secs: u64,
    pub(super) webrtc_signal_cleanup_interval_secs: u64,
    pub(super) webrtc_signal_max_per_peer: u32,
    pub(super) spool_max_rows_per_user: usize,
    pub(super) spool_flush_batch: usize,
    /// Memory for the large request bodies in progress, all together.
    pub(super) upload_memory_mb: usize,
    pub(super) peer_directory_ttl_days: u32,
    pub(super) media_backend: String,
    pub(super) media_dir: PathBuf,
    pub(super) media_prefix: String,
    pub(super) media_webdav_base_url: Option<String>,
    pub(super) media_webdav_username: Option<String>,
    pub(super) media_webdav_password: Option<String>,
    pub(super) media_webdav_bearer_token: Option<String>,
    pub(super) media_s3_region: Option<String>,
    pub(super) media_s3_bucket: Option<String>,
    pub(super) media_s3_endpoint: Option<String>,
    pub(super) media_s3_access_key: Option<String>,
    pub(super) media_s3_secret_key: Option<String>,
    pub(super) media_s3_path_style: bool,
    pub(super) outbox_index_interval_secs: u64,
    pub(super) outbox_index_pages: u32,
    pub(super) outbox_index_page_limit: u32,
    pub(super) telemetry_users_limit: u32,
    pub(super) telemetry_peers_limit: u32,
    pub(super) relay_sync_interval_secs: u64,
    pub(super) relay_sync_limit: u32,
    pub(super) allow_private_actor_fetch: bool,
    /// Allow relay-initiated fetches to resolve to loopback/private/link-local
    /// addresses (LAN-only federation). Off by default (SSRF guard, H-35).
    pub(super) allow_private_remote_fetch: bool,
    pub(super) forward_send_timeout_ms: u64,
    pub(super) inbox_dedupe_ttl_secs: u64,
    pub(super) admin_audit_ttl_secs: u64,
    pub(super) relay_notes_ttl_secs: u64,
    pub(super) peer_registry_ttl_secs: u64,
    pub(super) relay_registry_ttl_secs: u64,
    pub(super) relay_user_directory_ttl_secs: u64,
    pub(super) media_max_bytes_per_user: u64,
    pub(super) spool_max_bytes_per_user: u64,
    /// How often the relay refreshes the user directory of its peers (seconds).
    pub(super) peer_sync_secs: u64,
    /// Maximum relay-to-relay hops before giving up on routing a request.
    pub(super) peer_max_hops: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchTotalMode {
    Exact,
    Approx,
    None,
}

pub(super) const DEFAULT_RELAY_DIRECTORY_URLS: &[&str] = &[
    "https://fedi3.redhunt07.ovh/_fedi3/relay/directory",
    "https://raw.githubusercontent.com/redhunt07/Fedi3/main/relays/relays.json",
    "https://cdn.jsdelivr.net/gh/redhunt07/Fedi3@main/relays/relays.json",
];

/// Directory sources: `FEDI3_RELAY_DIRECTORY_URLS` overrides the defaults; an
/// explicitly empty value disables directory discovery.
pub(super) fn relay_directory_urls() -> Vec<String> {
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
pub(super) fn parse_directory_seeds(
    value: &serde_json::Value,
    self_url: Option<&str>,
) -> Vec<String> {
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
pub(super) async fn fetch_directory_seeds(
    http: &reqwest::Client,
    self_url: Option<&str>,
) -> Vec<String> {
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

pub(super) fn postgres_url_from_parts(
    user: &str,
    password: &str,
    database: &str,
) -> Result<String> {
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

pub(super) fn load_config() -> Result<RelayConfig> {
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
    let allow_self_register = admin_settings::Switch::new(allow_self_register);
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
        .or(Some(5_000))
        .filter(|v| *v > 0);
    let pg_pool_create_timeout_ms = std::env::var("FEDI3_RELAY_PG_POOL_CREATE_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .or(Some(10_000))
        .filter(|v| *v > 0);
    let pg_pool_recycle_timeout_ms = std::env::var("FEDI3_RELAY_PG_POOL_RECYCLE_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .or(Some(10_000))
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
    let spool_delivered_keep_days = std::env::var("FEDI3_RELAY_SPOOL_DELIVERED_KEEP_DAYS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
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
    let upload_memory_mb = std::env::var("FEDI3_RELAY_UPLOAD_MEMORY_MB")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(256)
        .clamp(8, 1024 * 1024);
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
        spool_delivered_keep_days,
        move_notice_ttl_secs,
        move_notice_fanout_interval_secs,
        webrtc_signal_ttl_secs,
        webrtc_signal_cleanup_interval_secs,
        webrtc_signal_max_per_peer,
        spool_max_rows_per_user,
        spool_flush_batch,
        upload_memory_mb,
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
pub(super) fn validate_env_parsing() -> Result<()> {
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
        "FEDI3_RELAY_SPOOL_DELIVERED_KEEP_DAYS",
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
        "FEDI3_RELAY_UPLOAD_MEMORY_MB",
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

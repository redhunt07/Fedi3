//! Synchronous SQL implementation. Runtime callers use DbDispatch.
use super::*;
use fedi3_protocol::search::{like_contains, SearchQuery};

/// `LIKE` pattern for text that contains `words`; everything when there are none.
const PG_STATEMENT_TIMEOUT_MS: u64 = 60_000;

fn like_pattern(words: &str) -> String {
    if words.is_empty() {
        "%".to_string()
    } else {
        format!("%{}%", escape_like(words))
    }
}

/// A full page may be followed by another one.
fn next_cursor(found: usize, limit: i64, last: Option<i64>) -> Option<String> {
    last.filter(|_| found as i64 == limit)
        .map(|v| v.to_string())
}

/// Actor documents found by a search, each actor once.
#[derive(Default)]
struct ActorResults {
    items: Vec<String>,
    seen: std::collections::HashSet<String>,
}

impl ActorResults {
    /// Gives the document back when it has no actor id.
    fn add(&mut self, actor_json: String) -> std::result::Result<(), String> {
        let id = serde_json::from_str::<serde_json::Value>(&actor_json)
            .ok()
            .and_then(|v| Some(v.get("id")?.as_str()?.to_string()));
        let Some(id) = id else {
            return Err(actor_json);
        };
        if self.seen.insert(id) {
            self.items.push(actor_json);
        }
        Ok(())
    }
}

impl Db {
    pub(super) fn open_pg_conn(&self) -> Result<PgConn> {
        let pool = self
            .pg_pool
            .get()
            .ok_or_else(|| anyhow::anyhow!("postgres pool not initialized"))?;
        let client = block_on_result(pool.get())?;
        Ok(PgConn { client })
    }

    pub(super) fn init(&self) -> Result<()> {
        self.init_base()?;
        self.init_spool_delivery()?;
        self.init_account_state()?;
        self.init_stats()
    }
    fn init_base(&self) -> Result<()> {
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                conn.execute_batch(
                    r#"
            PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS forward_receipts (
 seq BIGINT PRIMARY KEY, username TEXT NOT NULL, created_at_ms BIGINT NOT NULL,
 previous_hash TEXT NOT NULL, entry_hash TEXT NOT NULL, payload_hash TEXT NOT NULL, envelope_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS forward_receipts_user_seq ON forward_receipts(username,seq);
CREATE INDEX IF NOT EXISTS forward_receipts_created ON forward_receipts(created_at_ms);
            CREATE TABLE IF NOT EXISTS users (
              username TEXT PRIMARY KEY,
              token_sha256 TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              disabled INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_users_username_lower ON users(lower(username));
            CREATE TABLE IF NOT EXISTS user_cache (
              username TEXT PRIMARY KEY,
              actor_json TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL,
              actor_id TEXT NULL,
              actor_url TEXT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_user_cache_updated ON user_cache(updated_at_ms DESC);
            CREATE INDEX IF NOT EXISTS idx_user_cache_username_lower ON user_cache(lower(username));
            CREATE INDEX IF NOT EXISTS idx_user_cache_actor_id_lower ON user_cache(lower(actor_id));
            CREATE INDEX IF NOT EXISTS idx_user_cache_actor_url_lower ON user_cache(lower(actor_url));
            CREATE TABLE IF NOT EXISTS user_collection_cache (
              username TEXT NOT NULL,
              kind TEXT NOT NULL,
              json TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL,
              PRIMARY KEY(username, kind)
            );
            CREATE TABLE IF NOT EXISTS inbox_spool (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              username TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              method TEXT NOT NULL,
              path TEXT NOT NULL,
              query TEXT NOT NULL,
              headers_json TEXT NOT NULL,
              body_b64 TEXT NOT NULL,
              body_len INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS inbox_spool_user_created ON inbox_spool(username, created_at_ms);

            CREATE TABLE IF NOT EXISTS relay_registry (
              relay_url TEXT PRIMARY KEY,
              base_domain TEXT NULL,
              last_seen_ms INTEGER NOT NULL,
              last_telemetry_json TEXT NULL,
              sign_pubkey_b64 TEXT NULL,
              pq_sign_pubkey_b64 TEXT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_relay_registry_seen ON relay_registry(last_seen_ms DESC);

            CREATE TABLE IF NOT EXISTS relay_meta (
              key TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS peer_registry (
              peer_id TEXT PRIMARY KEY,
              last_seen_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS relay_peers (
              relay_url TEXT PRIMARY KEY,
              added_at_ms INTEGER NOT NULL,
              last_seen_ms INTEGER NULL
            );
            CREATE TABLE IF NOT EXISTS remote_users (
              username TEXT PRIMARY KEY,
              relay_url TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_remote_users_relay ON remote_users(relay_url);
            CREATE TABLE IF NOT EXISTS reports (
              id TEXT PRIMARY KEY,
              created_at_ms INTEGER NOT NULL,
              reporter TEXT NOT NULL,
              target TEXT NOT NULL,
              objects_json TEXT NOT NULL,
              comment TEXT NOT NULL,
              resolved_at_ms INTEGER NULL
            );
            CREATE INDEX IF NOT EXISTS idx_reports_open ON reports(resolved_at_ms, created_at_ms);
            CREATE TABLE IF NOT EXISTS relay_blocks (
              kind TEXT NOT NULL,
              value TEXT NOT NULL,
              reason TEXT NULL,
              created_at_ms INTEGER NOT NULL,
              created_by TEXT NULL,
              expires_at_ms INTEGER NULL,
              PRIMARY KEY(kind, value)
            );
            CREATE TABLE IF NOT EXISTS user_blocks (
              username TEXT NOT NULL,
              kind TEXT NOT NULL,
              value TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL,
              PRIMARY KEY(username, kind, value)
            );
            CREATE TABLE IF NOT EXISTS peer_directory (
              peer_id TEXT PRIMARY KEY,
              username TEXT NOT NULL,
              actor_url TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_peer_directory_user ON peer_directory(username);
            CREATE INDEX IF NOT EXISTS idx_peer_directory_actor ON peer_directory(actor_url);
            CREATE INDEX IF NOT EXISTS idx_peer_directory_user_lower ON peer_directory(lower(username));
            CREATE INDEX IF NOT EXISTS idx_peer_directory_actor_lower ON peer_directory(lower(actor_url));
            CREATE INDEX IF NOT EXISTS idx_peer_directory_updated ON peer_directory(updated_at_ms DESC);

            CREATE TABLE IF NOT EXISTS relay_user_directory (
              actor_url TEXT PRIMARY KEY,
              username TEXT NOT NULL,
              relay_url TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_relay_user_dir_name ON relay_user_directory(username);
            CREATE INDEX IF NOT EXISTS idx_relay_user_dir_relay ON relay_user_directory(relay_url);
            CREATE INDEX IF NOT EXISTS idx_relay_user_dir_name_lower ON relay_user_directory(lower(username));
            CREATE INDEX IF NOT EXISTS idx_relay_user_dir_actor_lower ON relay_user_directory(lower(actor_url));
            CREATE INDEX IF NOT EXISTS idx_relay_user_dir_updated ON relay_user_directory(updated_at_ms DESC);

            CREATE TABLE IF NOT EXISTS user_moves (
              username TEXT PRIMARY KEY,
              moved_to_actor TEXT NOT NULL,
              moved_at_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS move_notices (
              notice_id TEXT PRIMARY KEY,
              notice_json TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_move_notices_created ON move_notices(created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS move_notice_fanout (
              notice_id TEXT NOT NULL,
              relay_url TEXT NOT NULL,
              tries INTEGER NOT NULL,
              last_try_ms INTEGER NOT NULL,
              sent_ok INTEGER NOT NULL,
              PRIMARY KEY(notice_id, relay_url)
            );

            CREATE TABLE IF NOT EXISTS webrtc_signals (
              signal_id TEXT PRIMARY KEY,
              to_peer_id TEXT NOT NULL,
              from_actor TEXT NOT NULL,
              session_id TEXT NOT NULL,
              kind TEXT NOT NULL,
              payload_json TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_webrtc_to_created ON webrtc_signals(to_peer_id, created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS media_items (
              id TEXT PRIMARY KEY,
              username TEXT NOT NULL,
              backend TEXT NOT NULL,
              storage_key TEXT NOT NULL,
              media_type TEXT NOT NULL,
              size INTEGER NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_media_user_created ON media_items(username, created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS relay_notes (
              note_id TEXT PRIMARY KEY,
              actor_id TEXT NULL,
              published_ms INTEGER NULL,
              content_text TEXT NOT NULL,
              content_html TEXT NOT NULL,
              note_json TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_relay_notes_created ON relay_notes(created_at_ms DESC);
            CREATE INDEX IF NOT EXISTS idx_relay_notes_actor ON relay_notes(actor_id);
            CREATE INDEX IF NOT EXISTS idx_relay_notes_published ON relay_notes(published_ms DESC);

            CREATE TABLE IF NOT EXISTS relay_note_tombstones (
              note_id TEXT PRIMARY KEY,
              deleted_at_ms INTEGER NOT NULL,
              signed INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_relay_note_tombstones_deleted ON relay_note_tombstones(deleted_at_ms DESC);

            CREATE TABLE IF NOT EXISTS relay_note_tags (
              note_id TEXT NOT NULL,
              tag TEXT NOT NULL,
              PRIMARY KEY(note_id, tag)
            );
            CREATE INDEX IF NOT EXISTS idx_relay_note_tags_tag ON relay_note_tags(tag);
            CREATE INDEX IF NOT EXISTS idx_relay_note_tags_tag_lower ON relay_note_tags(lower(tag));

            CREATE TABLE IF NOT EXISTS relay_tag_counts (
              tag TEXT PRIMARY KEY,
              count INTEGER NOT NULL
            );
            INSERT OR IGNORE INTO relay_tag_counts(tag, count)
              SELECT tag, COUNT(*) FROM relay_note_tags GROUP BY tag;
            CREATE TRIGGER IF NOT EXISTS relay_tag_counts_insert
              AFTER INSERT ON relay_note_tags
            BEGIN
              INSERT INTO relay_tag_counts(tag, count) VALUES (NEW.tag, 1)
              ON CONFLICT(tag) DO UPDATE SET count = count + 1;
            END;
            CREATE TRIGGER IF NOT EXISTS relay_tag_counts_delete
              AFTER DELETE ON relay_note_tags
            BEGIN
              UPDATE relay_tag_counts SET count = count - 1 WHERE tag = OLD.tag;
              DELETE FROM relay_tag_counts WHERE tag = OLD.tag AND count <= 0;
            END;

            CREATE TABLE IF NOT EXISTS relay_notes_count (
              id INTEGER PRIMARY KEY CHECK(id = 1),
              count INTEGER NOT NULL
            );
            INSERT OR IGNORE INTO relay_notes_count(id, count)
              VALUES (1, (SELECT COUNT(*) FROM relay_notes));
            CREATE TRIGGER IF NOT EXISTS relay_notes_count_insert
              AFTER INSERT ON relay_notes
            BEGIN
              UPDATE relay_notes_count SET count = count + 1 WHERE id = 1;
            END;
            CREATE TRIGGER IF NOT EXISTS relay_notes_count_delete
              AFTER DELETE ON relay_notes
            BEGIN
              UPDATE relay_notes_count SET count = count - 1 WHERE id = 1;
            END;

            CREATE TABLE IF NOT EXISTS relay_outbox_index (
              username TEXT PRIMARY KEY,
              last_index_ms INTEGER NOT NULL,
              last_ok INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS admin_audit (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              action TEXT NOT NULL,
              username TEXT NULL,
              actor TEXT NULL,
              ip TEXT NULL,
              ok INTEGER NOT NULL,
              detail TEXT NULL,
              created_at_ms INTEGER NOT NULL,
              request_id TEXT NULL,
              correlation_id TEXT NULL,
              user_agent TEXT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_admin_audit_created ON admin_audit(created_at_ms DESC);

            CREATE TABLE IF NOT EXISTS schema_version (
              id INTEGER PRIMARY KEY CHECK(id = 1),
              version INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS inbox_dedupe (
              activity_id TEXT NOT NULL,
              recipient TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              PRIMARY KEY(activity_id, recipient)
            );
            CREATE INDEX IF NOT EXISTS idx_inbox_dedupe_created ON inbox_dedupe(created_at_ms);

            -- Sealed account identity (RSA key + chat identity key). The relay
            -- stores ciphertext only, so it cannot read the private key.
            CREATE TABLE IF NOT EXISTS user_identity (
              username TEXT PRIMARY KEY,
              envelope TEXT NOT NULL,
              updated_at_ms INTEGER NOT NULL
            );

            -- Short-lived QR pairing sessions: the logged-in phone uploads a
            -- sealed identity package under a one-time code.
            CREATE TABLE IF NOT EXISTS pair_sessions (
              code TEXT PRIMARY KEY,
              username TEXT NOT NULL,
              envelope TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL,
              expires_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_pair_sessions_expires ON pair_sessions(expires_at_ms);

            -- Chat envelopes kept for clients that are offline and for the
            -- other clients of the same account. Ciphertext only.
            CREATE TABLE IF NOT EXISTS chat_spool (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              username TEXT NOT NULL,
              envelope TEXT NOT NULL,
              created_at_ms INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_chat_spool_user_id ON chat_spool(username, id);
            CREATE INDEX IF NOT EXISTS idx_chat_spool_created ON chat_spool(created_at_ms);
            "#,
                )?;
                migrate_sqlite_schema(&conn)?;
                Ok(())
            }
            DbDriver::Postgres => {
                let url = self.db_url.as_ref().ok_or_else(|| {
                    anyhow::anyhow!("FEDI3_RELAY_DB_URL is required for postgres")
                })?;
                let mut cfg = deadpool_postgres::Config::new();
                cfg.url = Some(url.to_string());
                // A database that stops answering must free its connections, or every
                // request of the relay ends up waiting for it.
                if !url.contains("options=") {
                    cfg.options = Some(format!("-c statement_timeout={PG_STATEMENT_TIMEOUT_MS}"));
                }
                if !url.contains("connect_timeout=") {
                    cfg.connect_timeout = Some(Duration::from_secs(10));
                }
                if !url.contains("keepalives") {
                    cfg.keepalives_idle = Some(Duration::from_secs(30));
                }
                cfg.manager = Some(ManagerConfig {
                    recycling_method: RecyclingMethod::Fast,
                });
                let mut pool_cfg = PoolConfig::new(self.pg_pool_max_size);
                pool_cfg.queue_mode = self.pg_pool_queue_mode;
                pool_cfg.timeouts = Timeouts {
                    wait: self.pg_pool_wait_ms.map(Duration::from_millis),
                    create: self.pg_pool_create_timeout_ms.map(Duration::from_millis),
                    recycle: self.pg_pool_recycle_timeout_ms.map(Duration::from_millis),
                };
                cfg.pool = Some(pool_cfg);
                let pool = cfg.create_pool(Some(Runtime::Tokio1), NoTls)?;
                let _ = self.pg_pool.set(pool);
                let max_retries = self.pg_init_retries;
                let mut last_err: Option<anyhow::Error> = None;
                for attempt in 1..=max_retries {
                    match self.open_pg_conn() {
                        Ok(mut conn) => {
                            // Building an index on a large table can take minutes.
                            conn.batch_execute("SET statement_timeout=0")?;
                            conn.batch_execute(include_str!("../sql/postgres_schema.sql"))?;
                            migrate_postgres_search_tsv(&mut conn)?;
                            // Reject databases written by a newer binary instead of
                            // silently running against an unknown schema (RD-03).
                            if let Some(row) = conn
                                .query_opt("SELECT version FROM schema_version WHERE id = 1", &[])?
                            {
                                let version: i64 = row.get(0);
                                if version > SCHEMA_VERSION {
                                    anyhow::bail!(
                                        "relay database schema version {version} is newer than this binary supports ({SCHEMA_VERSION})"
                                    );
                                }
                            }
                            conn.execute(
                                "INSERT INTO schema_version(id, version) VALUES (1, $1) ON CONFLICT (id) DO UPDATE SET version = EXCLUDED.version",
                                &[&SCHEMA_VERSION],
                            )?;
                            conn.batch_execute("RESET statement_timeout")?;
                            return Ok(());
                        }
                        Err(err) => {
                            last_err = Some(err);
                            let backoff_ms = (attempt as u64 * self.pg_init_backoff_ms).min(30_000);
                            warn!(
                                "postgres not ready (attempt {attempt}/{max_retries}); retrying in {backoff_ms}ms"
                            );
                            std::thread::sleep(Duration::from_millis(backoff_ms));
                        }
                    }
                }
                Err(anyhow::anyhow!(
                    "db init: Error occurred while creating a new object: {:#}",
                    last_err.unwrap()
                ))
            }
        }
    }

    pub(super) fn health_check(&self) -> Result<()> {
        self.query_one("SELECT 1", &[], |_| Ok(()))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn insert_admin_audit(
        &self,
        action: &str,
        username: Option<&str>,
        actor: Option<&str>,
        ip: Option<&str>,
        ok: bool,
        detail: Option<&str>,
        meta: &AuditMeta,
    ) -> Result<()> {
        let ts = now_ms();
        self.execute(
            "INSERT INTO admin_audit(action, username, actor, ip, ok, detail, created_at_ms, request_id, correlation_id, user_agent) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            &[
                &action,
                &username,
                &actor,
                &ip,
                &ok,
                &detail,
                &ts,
                &meta.request_id,
                &meta.correlation_id,
                &meta.user_agent,
            ],
        )?;
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn list_admin_audit(
        &self,
        limit: u32,
        offset: u32,
    ) -> Result<
        Vec<(
            i64,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            bool,
            Option<String>,
            i64,
            Option<String>,
            Option<String>,
            Option<String>,
        )>,
    > {
        let limit = limit.clamp(1, 500) as i64;
        let offset = offset as i64;
        self.query(
            "SELECT id, action, username, actor, ip, ok, detail, created_at_ms, request_id, correlation_id, user_agent FROM admin_audit ORDER BY created_at_ms DESC LIMIT ?1 OFFSET ?2",
            &[&limit, &offset],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                ))
            },
        )
    }

    pub(super) fn upsert_relay(
        &self,
        relay_url: &str,
        base_domain: Option<String>,
        telemetry_json: Option<String>,
        sign_pubkey_b64: Option<String>,
    ) -> Result<()> {
        let relay_url = relay_url.trim_end_matches('/');
        let now = now_ms();
        self.execute(
            r#"
            INSERT INTO relay_registry(relay_url, base_domain, last_seen_ms, last_telemetry_json, sign_pubkey_b64)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(relay_url) DO UPDATE SET
              base_domain=COALESCE(EXCLUDED.base_domain, relay_registry.base_domain),
              last_seen_ms=EXCLUDED.last_seen_ms,
              last_telemetry_json=COALESCE(EXCLUDED.last_telemetry_json, relay_registry.last_telemetry_json),
              sign_pubkey_b64=COALESCE(relay_registry.sign_pubkey_b64, EXCLUDED.sign_pubkey_b64)
            "#,
            &[&relay_url, &base_domain, &now, &telemetry_json, &sign_pubkey_b64],
        )?;
        Ok(())
    }

    /// Adds a relay named by others. Only a direct contact refreshes `last_seen_ms`, or two
    /// relays would keep a dead one alive by naming it to each other.
    pub(super) fn add_relay_if_unknown(&self, relay_url: &str) -> Result<()> {
        self.execute(
            "INSERT INTO relay_registry(relay_url, last_seen_ms) VALUES (?1, ?2)
             ON CONFLICT(relay_url) DO NOTHING",
            &[&relay_url.trim_end_matches('/'), &now_ms()],
        )?;
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn list_relays(
        &self,
        limit: u32,
    ) -> Result<Vec<(String, Option<String>, i64, Option<String>, Option<String>)>> {
        let limit = limit.min(500) as i64;
        self.query(
            "SELECT relay_url, base_domain, last_seen_ms, last_telemetry_json, sign_pubkey_b64 FROM relay_registry ORDER BY last_seen_ms DESC LIMIT ?1",
            &[&limit],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
    }

    pub(super) fn get_relay_pubkey_b64(&self, relay_url: &str) -> Result<Option<String>> {
        let relay_url = relay_url.trim_end_matches('/');
        Ok(self
            .query_opt(
                "SELECT sign_pubkey_b64 FROM relay_registry WHERE relay_url=?1",
                &[&relay_url],
                |r| r.get::<Option<String>>(0),
            )?
            .flatten())
    }

    /// Keeps the first post-quantum key seen for a relay, like its Ed25519 key.
    pub(super) fn pin_relay_pq_pubkey_b64(&self, relay_url: &str, key: &str) -> Result<()> {
        self.execute(
            "UPDATE relay_registry SET pq_sign_pubkey_b64=COALESCE(pq_sign_pubkey_b64, ?2)
             WHERE relay_url=?1",
            &[&relay_url.trim_end_matches('/'), &key],
        )?;
        Ok(())
    }

    pub(super) fn get_relay_pq_pubkey_b64(&self, relay_url: &str) -> Result<Option<String>> {
        let relay_url = relay_url.trim_end_matches('/');
        Ok(self
            .query_opt(
                "SELECT pq_sign_pubkey_b64 FROM relay_registry WHERE relay_url=?1",
                &[&relay_url],
                |r| r.get::<Option<String>>(0),
            )?
            .flatten())
    }

    /// Atomic per-installation map; legacy clients own only the legacy slot.
    pub(super) fn update_push_registration(
        &self,
        user: &str,
        installation: &str,
        registration: Option<&str>,
    ) -> Result<()> {
        let key = format!("pushv2:{user}");
        fn updated(
            raw: Option<String>,
            installation: &str,
            registration: Option<&str>,
        ) -> Result<String> {
            let mut map: std::collections::BTreeMap<String, String> = raw
                .map(|s| serde_json::from_str(&s))
                .transpose()?
                .unwrap_or_default();
            map.retain(|_, raw| {
                serde_json::from_str::<serde_json::Value>(raw)
                    .ok()
                    .and_then(|v| v["expires_at_ms"].as_i64())
                    .is_some_and(|expiry| expiry > now_ms())
            });
            if let Some(raw) = registration {
                anyhow::ensure!(
                    map.contains_key(installation) || map.len() < 32,
                    "push installation limit"
                );
                map.insert(installation.into(), raw.into());
            } else {
                map.remove(installation);
            }
            Ok(serde_json::to_string(&map)?)
        }
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let enabled: Option<i64> = tx
                    .query_row(
                        "SELECT disabled FROM users WHERE username=?1",
                        [user],
                        |r| r.get(0),
                    )
                    .optional()?;
                anyhow::ensure!(enabled == Some(0), "account unavailable");
                let raw = tx
                    .query_row("SELECT value FROM relay_meta WHERE key=?1", [&key], |r| {
                        r.get(0)
                    })
                    .optional()?;
                let value = updated(raw, installation, registration)?;
                tx.execute("INSERT INTO relay_meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,value])?;
                if installation == "legacy" {
                    tx.execute(
                        "DELETE FROM relay_meta WHERE key=?1",
                        [format!("push:{user}")],
                    )?;
                }
                tx.commit()?;
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                let row = tx.query_opt(
                    "SELECT disabled FROM users WHERE username=$1 FOR UPDATE",
                    &[&user],
                )?;
                anyhow::ensure!(
                    row.is_some_and(|r| !r.get::<_, bool>(0)),
                    "account unavailable"
                );
                let raw = tx
                    .query_opt("SELECT value FROM relay_meta WHERE key=$1", &[&key])?
                    .map(|r| r.get(0));
                let value = updated(raw, installation, registration)?;
                tx.execute("INSERT INTO relay_meta(key,value) VALUES($1,$2) ON CONFLICT(key) DO UPDATE SET value=EXCLUDED.value", &[&key,&value])?;
                if installation == "legacy" {
                    tx.execute(
                        "DELETE FROM relay_meta WHERE key=$1",
                        &[&format!("push:{user}")],
                    )?;
                }
                tx.commit()?;
            }
        }
        Ok(())
    }

    pub(super) fn push_registrations(&self, user: &str) -> Result<Vec<String>> {
        let mut map: std::collections::BTreeMap<String, String> = self
            .relay_meta_get(&format!("pushv2:{user}"))?
            .map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default();
        if let Some(raw) = self.relay_meta_get(&format!("push:{user}"))? {
            if !raw.is_empty() {
                map.entry("legacy".into()).or_insert(raw);
            }
        }
        Ok(map.into_values().collect())
    }

    pub(super) fn relay_meta_get(&self, key: &str) -> Result<Option<String>> {
        self.query_opt("SELECT value FROM relay_meta WHERE key=?1", &[&key], |r| {
            r.get(0)
        })
    }

    /// Keeps the value already stored, also when another process stores one at the same time.
    pub(super) fn relay_meta_init(&self, key: &str, value: &str) -> Result<String> {
        self.execute(
            "INSERT INTO relay_meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO NOTHING",
            &[&key, &value],
        )?;
        self.relay_meta_get(key)?
            .ok_or_else(|| anyhow::anyhow!("{key} not stored"))
    }

    pub(super) fn relay_meta_set(&self, key: &str, value: &str) -> Result<()> {
        self.execute(
            "INSERT INTO relay_meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            &[&key, &value],
        )?;
        Ok(())
    }

    pub(super) fn list_relay_sync_state(&self) -> Result<Vec<(String, i64)>> {
        self.query(
            "SELECT key, value FROM relay_meta WHERE key LIKE 'relay_sync_last_ms:%' ESCAPE '\\'",
            &[],
            |row| {
                let key: String = row.get(0)?;
                let value: String = row.get(1)?;
                let relay_url = key.trim_start_matches("relay_sync_last_ms:").to_string();
                let last_ms = value.parse::<i64>().unwrap_or(0);
                Ok((relay_url, last_ms))
            },
        )
    }

    pub(super) fn load_or_create_signing_keypair_b64(&self) -> Result<(String, String)> {
        let generate = || {
            use rand::Rng as _;
            let mut seed = [0u8; 32];
            rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut seed);
            let signing = ed25519_dalek::SigningKey::from_bytes(&seed);
            (
                B64.encode(signing.verifying_key().to_bytes()),
                B64.encode(signing.to_bytes()),
            )
        };
        let validate = |pk: String, sk: String| -> Result<(String, String)> {
            let bytes: [u8; 32] = B64
                .decode(&sk)?
                .try_into()
                .map_err(|_| anyhow::anyhow!("invalid signing key"))?;
            anyhow::ensure!(
                B64.encode(
                    ed25519_dalek::SigningKey::from_bytes(&bytes)
                        .verifying_key()
                        .to_bytes()
                ) == pk,
                "signing keypair mismatch"
            );
            Ok((pk, sk))
        };
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let pk: Option<String> = tx
                    .query_row(
                        "SELECT value FROM relay_meta WHERE key='sign_pk_b64'",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?;
                let sk: Option<String> = tx
                    .query_row(
                        "SELECT value FROM relay_meta WHERE key='sign_sk_b64'",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?;
                let pair = match (pk, sk) {
                    (Some(pk), Some(sk)) => validate(pk, sk)?,
                    (None, None) => {
                        let (pk, sk) = generate();
                        tx.execute("INSERT INTO relay_meta(key,value) VALUES ('sign_pk_b64',?1),('sign_sk_b64',?2)",params![pk,sk])?;
                        (pk, sk)
                    }
                    _ => anyhow::bail!("incomplete signing keypair"),
                };
                tx.commit()?;
                Ok(pair)
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                tx.execute("INSERT INTO relay_meta(key,value) VALUES ('sign_key_lock','1') ON CONFLICT(key) DO NOTHING",&[])?;
                tx.query_one(
                    "SELECT value FROM relay_meta WHERE key='sign_key_lock' FOR UPDATE",
                    &[],
                )?;
                let rows = tx.query(
                    "SELECT key,value FROM relay_meta WHERE key IN ('sign_pk_b64','sign_sk_b64')",
                    &[],
                )?;
                let mut pk = None;
                let mut sk = None;
                for row in rows {
                    let key: String = row.get(0);
                    if key == "sign_pk_b64" {
                        pk = Some(row.get::<_, String>(1));
                    } else {
                        sk = Some(row.get::<_, String>(1));
                    }
                }
                let pair = match (pk, sk) {
                    (Some(pk), Some(sk)) => validate(pk, sk)?,
                    (None, None) => {
                        let (pk, sk) = generate();
                        tx.execute("INSERT INTO relay_meta(key,value) VALUES ('sign_pk_b64',$1),('sign_sk_b64',$2)",&[&pk,&sk])?;
                        (pk, sk)
                    }
                    _ => anyhow::bail!("incomplete signing keypair"),
                };
                tx.commit()?;
                Ok(pair)
            }
        }
    }

    pub(super) fn upsert_peer_seen(&self, peer_id: &str) -> Result<()> {
        let now = now_ms();
        self.execute(
            r#"
            INSERT INTO peer_registry(peer_id, last_seen_ms) VALUES (?1, ?2)
            ON CONFLICT(peer_id) DO UPDATE SET last_seen_ms=EXCLUDED.last_seen_ms
            "#,
            &[&peer_id, &now],
        )?;
        Ok(())
    }

    pub(super) fn count_peers_seen_since(&self, cutoff_ms: i64) -> Result<u64> {
        self.count(
            "SELECT COUNT(*) FROM peer_registry WHERE last_seen_ms >= ?1",
            &[&cutoff_ms],
        )
    }

    pub(super) fn count_users_total(&self) -> Result<u64> {
        self.count("SELECT COUNT(*) FROM users WHERE disabled=false", &[])
    }

    pub(super) fn create_user(&self, username: &str, token: &str) -> Result<bool> {
        // Nothing is inserted when the name is taken.
        let added = self.execute(
            "INSERT INTO users(username, token_sha256, created_at_ms) VALUES (?1, ?2, ?3) ON CONFLICT(username) DO NOTHING",
            &[&username, &token_hash_hex(token), &now_ms()],
        )?;
        if added > 0 {
            // A notice may have named this account before it existed here.
            self.clear_user_move(username)?;
        }
        Ok(added > 0)
    }

    pub(super) fn update_user_token(&self, username: &str, token: &str) -> Result<()> {
        let hash = token_hash_hex(token);
        self.execute(
            "UPDATE users SET token_sha256=?2 WHERE username=?1",
            &[&username, &hash],
        )?;
        Ok(())
    }

    pub(super) fn user_exists(&self, username: &str) -> Result<bool> {
        self.exists(
            "SELECT username FROM users WHERE username = ?1",
            &[&username],
        )
    }

    pub(super) fn upsert_user_token(
        &self,
        cfg: &RelayConfig,
        headers: &HeaderMap,
        username: &str,
        new_token: &str,
    ) -> Result<UpsertUserResult> {
        if !self.user_exists(username)? {
            let created = self.create_user(username, new_token)?;
            return Ok(if created {
                UpsertUserResult::Created
            } else {
                UpsertUserResult::Exists
            });
        }

        // User exists: only admin can change token unless self-register is enabled
        // and the caller proves ownership by presenting the current token.
        if is_authorized_admin(cfg, headers) {
            self.update_user_token(username, new_token)?;
            return Ok(UpsertUserResult::Updated);
        }
        if cfg.allow_self_register.get() {
            if let Some(old) = bearer_token(headers) {
                if self.verify_token(username, &old)? {
                    self.update_user_token(username, new_token)?;
                    return Ok(UpsertUserResult::Updated);
                }
                return Ok(UpsertUserResult::Unauthorized);
            }
            return Ok(UpsertUserResult::Exists);
        }

        Ok(UpsertUserResult::Unauthorized)
    }

    pub(super) fn verify_or_register(
        &self,
        cfg: &RelayConfig,
        username: &str,
        token: &str,
    ) -> Result<()> {
        match self.check_token(username, token)? {
            Some((_, true)) => anyhow::bail!("user disabled"),
            Some((true, false)) => Ok(()),
            Some((false, false)) => anyhow::bail!("invalid token"),
            None => {
                anyhow::ensure!(
                    cfg.allow_self_register.get(),
                    "unknown user (registration disabled)"
                );
                anyhow::ensure!(self.create_user(username, token)?, "user exists");
                Ok(())
            }
        }
    }

    /// Whether the token is the one of the account and whether the account is disabled.
    fn check_token(&self, username: &str, token: &str) -> Result<Option<(bool, bool)>> {
        self.query_opt(
            "SELECT token_sha256, disabled FROM users WHERE username=?1",
            &[&username],
            |r| {
                let matches = ct_eq_str(&r.get::<String>(0)?, &token_hash_hex(token));
                Ok((matches, r.get(1)?))
            },
        )
    }

    pub(super) fn verify_token(&self, username: &str, token: &str) -> Result<bool> {
        Ok(self.check_token(username, token)? == Some((true, false)))
    }

    /// Store or replace the sealed account identity envelope.
    pub(super) fn upsert_user_identity(&self, username: &str, envelope: &str) -> Result<()> {
        let now = now_ms();
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let enabled: Option<i64> = tx
                    .query_row(
                        "SELECT disabled FROM users WHERE username=?1",
                        [username],
                        |r| r.get(0),
                    )
                    .optional()?;
                anyhow::ensure!(enabled == Some(0), "account unavailable");
                tx.execute(
                    "INSERT INTO user_identity(username, envelope, updated_at_ms) VALUES (?1, ?2, ?3)
                     ON CONFLICT(username) DO UPDATE SET envelope=excluded.envelope, updated_at_ms=excluded.updated_at_ms",
                    params![username, envelope, now],
                )?;
                tx.commit()?;
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                let row = tx.query_opt(
                    "SELECT disabled FROM users WHERE username=$1 FOR KEY SHARE",
                    &[&username],
                )?;
                anyhow::ensure!(
                    row.is_some_and(|r| !r.get::<_, bool>(0)),
                    "account unavailable"
                );
                tx.execute(
                    "INSERT INTO user_identity(username, envelope, updated_at_ms) VALUES ($1, $2, $3)
                     ON CONFLICT (username) DO UPDATE SET envelope=EXCLUDED.envelope, updated_at_ms=EXCLUDED.updated_at_ms",
                    &[&username, &envelope, &now],
                )?;
                tx.commit()?;
            }
        }
        Ok(())
    }

    pub(super) fn get_user_identity(&self, username: &str) -> Result<Option<String>> {
        self.query_opt(
            "SELECT envelope FROM user_identity WHERE username = ?1",
            &[&username],
            |r| r.get(0),
        )
    }

    pub(super) fn put_pair_session(
        &self,
        code: &str,
        username: &str,
        envelope: &str,
        expires_at_ms: i64,
    ) -> Result<()> {
        let now = now_ms();
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let enabled: Option<i64> = tx
                    .query_row(
                        "SELECT disabled FROM users WHERE username=?1",
                        [username],
                        |r| r.get(0),
                    )
                    .optional()?;
                anyhow::ensure!(enabled == Some(0), "account unavailable");
                tx.execute(
                    "INSERT INTO pair_sessions(code, username, envelope, created_at_ms, expires_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(code) DO UPDATE SET
                       username=excluded.username,
                       envelope=excluded.envelope,
                       created_at_ms=excluded.created_at_ms,
                       expires_at_ms=excluded.expires_at_ms",
                    params![code, username, envelope, now, expires_at_ms],
                )?;
                tx.commit()?;
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                let row = tx.query_opt(
                    "SELECT disabled FROM users WHERE username=$1 FOR KEY SHARE",
                    &[&username],
                )?;
                anyhow::ensure!(
                    row.is_some_and(|r| !r.get::<_, bool>(0)),
                    "account unavailable"
                );
                tx.execute(
                    "INSERT INTO pair_sessions(code, username, envelope, created_at_ms, expires_at_ms)
                     VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (code) DO UPDATE SET
                       username=EXCLUDED.username,
                       envelope=EXCLUDED.envelope,
                       created_at_ms=EXCLUDED.created_at_ms,
                       expires_at_ms=EXCLUDED.expires_at_ms",
                    &[&code, &username, &envelope, &now, &expires_at_ms],
                )?;
                tx.commit()?;
            }
        }
        Ok(())
    }

    pub(super) fn get_pair_session(&self, code: &str, now: i64) -> Result<Option<String>> {
        self.query_opt(
            "SELECT envelope FROM pair_sessions WHERE code = ?1 AND expires_at_ms > ?2",
            &[&code, &now],
            |r| r.get(0),
        )
    }

    /// How long a pairing session that is still valid lives in all.
    pub(super) fn pair_session_lifetime(&self, code: &str, now: i64) -> Result<Option<i64>> {
        match self.driver {
            DbDriver::Sqlite => Ok(self
                .open_sqlite_conn()?
                .query_row(
                    "SELECT expires_at_ms - created_at_ms FROM pair_sessions WHERE code = ?1 AND expires_at_ms > ?2",
                    params![code, now],
                    |r| r.get(0),
                )
                .optional()?),
            DbDriver::Postgres => Ok(self
                .open_pg_conn()?
                .query_opt(
                    "SELECT expires_at_ms - created_at_ms FROM pair_sessions WHERE code = $1 AND expires_at_ms > $2",
                    &[&code, &now],
                )?
                .map(|r| r.get(0))),
        }
    }

    /// Brings a pairing session's expiry forward to at most `until`.
    pub(super) fn shorten_pair_session(&self, code: &str, until: i64) -> Result<()> {
        self.execute(
            "UPDATE pair_sessions SET expires_at_ms = ?2 WHERE code = ?1 AND expires_at_ms > ?2",
            &[&code, &until],
        )?;
        Ok(())
    }

    pub(super) fn prune_pair_sessions(&self, now: i64) -> Result<()> {
        self.execute(
            "DELETE FROM pair_sessions WHERE expires_at_ms <= ?1",
            &[&now],
        )?;
        Ok(())
    }

    pub(super) fn insert_chat_spool_bounded(
        &self,
        user: &str,
        envelope: &str,
        max_rows: i64,
        max_bytes: i64,
    ) -> Result<i64> {
        let now = now_ms();
        let cutoff = now.saturating_sub(CHAT_SPOOL_RETENTION_MS);
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let enabled: Option<i64> = tx
                    .query_row(
                        "SELECT disabled FROM users WHERE username=?1",
                        [user],
                        |r| r.get(0),
                    )
                    .optional()?;
                anyhow::ensure!(enabled == Some(0), "account unavailable");
                tx.execute(
                    "DELETE FROM chat_spool WHERE username=?1 AND created_at_ms<?2",
                    params![user, cutoff],
                )?;
                let (count,bytes):(i64,i64)=tx.query_row("SELECT COUNT(*),COALESCE(SUM(LENGTH(CAST(envelope AS BLOB))),0) FROM chat_spool WHERE username=?1",[user],|r|Ok((r.get(0)?,r.get(1)?)))?;
                anyhow::ensure!(
                    count < max_rows && bytes.saturating_add(envelope.len() as i64) <= max_bytes,
                    "chat spool full"
                );
                tx.execute(
                    "INSERT INTO chat_spool(username,envelope,created_at_ms) VALUES(?1,?2,?3)",
                    params![user, envelope, now],
                )?;
                let id = tx.last_insert_rowid();
                tx.commit()?;
                Ok(id)
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                let row = tx.query_opt(
                    "SELECT disabled FROM users WHERE username=$1 FOR UPDATE",
                    &[&user],
                )?;
                anyhow::ensure!(
                    row.is_some_and(|r| !r.get::<_, bool>(0)),
                    "account unavailable"
                );
                tx.execute(
                    "DELETE FROM chat_spool WHERE username=$1 AND created_at_ms<$2",
                    &[&user, &cutoff],
                )?;
                let r=tx.query_one("SELECT COUNT(*),COALESCE(SUM(OCTET_LENGTH(envelope)),0)::BIGINT FROM chat_spool WHERE username=$1",&[&user])?;
                let count: i64 = r.get(0);
                let bytes: i64 = r.get(1);
                anyhow::ensure!(
                    count < max_rows && bytes.saturating_add(envelope.len() as i64) <= max_bytes,
                    "chat spool full"
                );
                let id=tx.query_one("INSERT INTO chat_spool(username,envelope,created_at_ms) VALUES($1,$2,$3) RETURNING id",&[&user,&envelope,&now])?.get(0);
                tx.commit()?;
                Ok(id)
            }
        }
    }

    /// Append one chat envelope to the recipient's spool and return its id.
    #[cfg(test)]
    pub(super) fn insert_chat_spool(&self, username: &str, envelope: &str) -> Result<i64> {
        let now = now_ms();
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                conn.execute(
                    "INSERT INTO chat_spool(username, envelope, created_at_ms) VALUES (?1, ?2, ?3)",
                    params![username, envelope, now],
                )?;
                Ok(conn.last_insert_rowid())
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let row = conn.query_one(
                    "INSERT INTO chat_spool(username, envelope, created_at_ms) VALUES ($1, $2, $3) RETURNING id",
                    &[&username, &envelope, &now],
                )?;
                Ok(row.get(0))
            }
        }
    }

    pub(super) fn chat_spool_after(
        &self,
        username: &str,
        after_id: i64,
        limit: i64,
    ) -> Result<Vec<(i64, String)>> {
        let limit = limit.clamp(1, 500);
        self.query(
            "SELECT id, envelope FROM chat_spool WHERE username = ?1 AND id > ?2 ORDER BY id ASC LIMIT ?3",
            &[&username, &after_id, &limit],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// Drop spool rows older than the retention window.
    pub(super) fn prune_chat_spool(&self, cutoff_ms: i64) -> Result<()> {
        self.execute(
            "DELETE FROM chat_spool WHERE created_at_ms < ?1",
            &[&cutoff_ms],
        )?;
        Ok(())
    }

    /// Drop the presence envelopes stored by earlier versions. Quotes inside JSON
    /// strings are escaped, so the pattern can only match the envelope's own field.
    pub(super) fn purge_spooled_presence(&self) -> Result<u64> {
        let pattern = format!("%\"thread_id\":\"{PRESENCE_THREAD_PREFIX}%");
        self.execute("DELETE FROM chat_spool WHERE envelope LIKE ?1", &[&pattern])
    }

    /// Keep only the newest `keep` spool rows of one account.
    #[cfg(test)]
    pub(super) fn trim_chat_spool(&self, username: &str, keep: i64) -> Result<()> {
        let keep = keep.max(1);
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                conn.execute(
                    "DELETE FROM chat_spool WHERE username = ?1 AND id IN (SELECT id FROM chat_spool WHERE username = ?1 ORDER BY id DESC LIMIT -1 OFFSET ?2)",
                    params![username, keep],
                )?;
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                conn.execute(
                    "DELETE FROM chat_spool WHERE username = $1 AND id IN (SELECT id FROM chat_spool WHERE username = $1 ORDER BY id DESC OFFSET $2)",
                    &[&username, &keep],
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn set_user_move(&self, username: &str, moved_to_actor: &str) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO user_moves(username, moved_to_actor, moved_at_ms) VALUES (?1, ?2, ?3)\n             ON CONFLICT(username) DO UPDATE SET moved_to_actor=EXCLUDED.moved_to_actor, moved_at_ms=EXCLUDED.moved_at_ms",
            &[&username, &moved_to_actor, &now],
        )?;
        Ok(())
    }

    pub(super) fn clear_user_move(&self, username: &str) -> Result<()> {
        let _ = self.execute("DELETE FROM user_moves WHERE username=?1", &[&username])?;
        Ok(())
    }

    pub(super) fn get_user_move(&self, username: &str) -> Result<Option<(String, i64)>> {
        self.query_opt(
            "SELECT moved_to_actor, moved_at_ms FROM user_moves WHERE username=?1",
            &[&username],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    pub(super) fn has_move_notice(&self, notice_id: &str) -> Result<bool> {
        self.exists(
            "SELECT notice_id FROM move_notices WHERE notice_id=?1",
            &[&notice_id],
        )
    }

    pub(super) fn upsert_move_notice(&self, notice_id: &str, notice_json: &str) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO move_notices(notice_id, notice_json, created_at_ms) VALUES (?1, ?2, ?3)\n             ON CONFLICT(notice_id) DO UPDATE SET notice_json=EXCLUDED.notice_json, created_at_ms=EXCLUDED.created_at_ms",
            &[&notice_id, &notice_json, &now],
        )?;
        Ok(())
    }

    pub(super) fn list_recent_move_notices(
        &self,
        cutoff_ms: i64,
        limit: u32,
    ) -> Result<Vec<(String, String, i64)>> {
        let limit = limit.clamp(1, 1000) as i64;
        self.query(
            "SELECT notice_id, notice_json, created_at_ms FROM move_notices WHERE created_at_ms >= ?1 ORDER BY created_at_ms DESC LIMIT ?2",
            &[&cutoff_ms, &limit],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    pub(super) fn get_fanout_status(
        &self,
        notice_id: &str,
        relay_url: &str,
    ) -> Result<Option<(i64, i64, i64)>> {
        // returns (tries, last_try_ms, sent_ok)
        self.query_opt(
            "SELECT tries, last_try_ms, sent_ok FROM move_notice_fanout WHERE notice_id=?1 AND relay_url=?2",
            &[&notice_id, &relay_url],
            |r| Ok((r.get(0)?, r.get(1)?, i64::from(r.get::<bool>(2)?))),
        )
    }

    pub(super) fn record_fanout_attempt(
        &self,
        notice_id: &str,
        relay_url: &str,
        sent_ok: bool,
    ) -> Result<()> {
        let relay_url = relay_url.trim_end_matches('/');
        let now = now_ms();
        self.execute(
            "INSERT INTO move_notice_fanout(notice_id, relay_url, tries, last_try_ms, sent_ok) VALUES (?1, ?2, 1, ?3, ?4)\n             ON CONFLICT(notice_id, relay_url) DO UPDATE SET tries=move_notice_fanout.tries+1, last_try_ms=EXCLUDED.last_try_ms, sent_ok=EXCLUDED.sent_ok",
            &[&notice_id, &relay_url, &now, &sent_ok],
        )?;
        Ok(())
    }

    pub(super) fn count_users(&self) -> Result<u64> {
        self.count("SELECT COUNT(*) FROM users", &[])
    }

    pub(super) fn list_users(&self, limit: u32, offset: u32) -> Result<Vec<(String, i64, i64)>> {
        let limit = limit.clamp(1, 500) as i64;
        let offset = offset as i64;
        self.query(
            // Order by the unique username: OFFSET pagination over a shared creation time
            // would skip or repeat accounts. Each row still carries created_at_ms, so a
            // client that wants newest first can order the page itself.
            "SELECT username, created_at_ms, disabled FROM users ORDER BY username ASC LIMIT ?1 OFFSET ?2",
            &[&limit, &offset],
            |row| { let disabled: bool = row.get(2)?;  Ok((row.get(0)?, row.get(1)?, if disabled { 1 } else { 0 })) },
        )
    }

    pub(super) fn set_disabled(&self, username: &str, disabled: bool) -> Result<()> {
        self.execute(
            "UPDATE users SET disabled=?2 WHERE username=?1",
            &[&username, &disabled],
        )?;
        Ok(())
    }

    pub(super) fn rotate_token(&self, username: &str, new_token: &str) -> Result<()> {
        let hash = token_hash_hex(new_token);
        self.execute(
            "UPDATE users SET token_sha256=?2 WHERE username=?1",
            &[&username, &hash],
        )?;
        Ok(())
    }

    pub(super) fn get_user(&self, username: &str) -> Result<Option<(i64, i64)>> {
        self.query_opt(
            "SELECT created_at_ms, disabled FROM users WHERE username=?1",
            &[&username],
            |r| {
                Ok({
                    let disabled: bool = r.get(1)?;
                    (r.get(0)?, if disabled { 1 } else { 0 })
                })
            },
        )
    }

    pub(super) fn delete_user(&self, username: &str) -> Result<bool> {
        // Blob deletion is performed first by the handler while the account is
        // disabled. Never discard the remaining retry metadata on storage error.
        let actors = "SELECT actor_id FROM user_cache WHERE username=?1 UNION SELECT actor_url FROM user_cache WHERE username=?1 UNION SELECT actor_url FROM peer_directory WHERE username=?1";
        let mut statements = vec![
            "UPDATE forward_receipts SET username='',envelope_json='' WHERE username=?1".to_string(),
            "DELETE FROM reports WHERE reporter=?1".to_string(),
            "DELETE FROM relay_meta WHERE key='push:' || ?1 OR key='pushv2:' || ?1".to_string(),
            format!("DELETE FROM webrtc_signals WHERE from_actor IN ({actors}) OR to_peer_id IN (SELECT peer_id FROM peer_directory WHERE username=?1)"),
            format!("DELETE FROM relay_note_tags WHERE note_id IN (SELECT note_id FROM relay_notes WHERE actor_id IN ({actors}))"),
            format!("DELETE FROM relay_notes WHERE actor_id IN ({actors})"),
            format!("DELETE FROM relay_user_directory WHERE actor_url IN ({actors})"),
        ];
        for table in [
            "account_tunnel_nonces",
            "account_state",
            "account_keys",
            "user_identity",
            "pair_sessions",
            "chat_spool",
            "inbox_spool",
            "user_collection_cache",
            "user_blocks",
            "user_moves",
            "relay_outbox_index",
            "peer_directory",
            "user_cache",
        ] {
            statements.push(format!("DELETE FROM {table} WHERE username=?1"));
        }
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let remaining: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM media_items WHERE username=?1",
                    [username],
                    |r| r.get(0),
                )?;
                anyhow::ensure!(remaining == 0, "media cleanup pending");
                for sql in statements {
                    tx.execute(&sql, [username])?;
                }
                let changed = tx.execute("DELETE FROM users WHERE username=?1", [username])?;
                tx.commit()?;
                Ok(changed > 0)
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                // Serialize deletion before any late journal append for this account.
                tx.query(
                    "SELECT username FROM users WHERE username=$1 FOR UPDATE",
                    &[&username],
                )?;
                let remaining: i64 = tx
                    .query_one(
                        "SELECT COUNT(*) FROM media_items WHERE username=$1",
                        &[&username],
                    )?
                    .get(0);
                anyhow::ensure!(remaining == 0, "media cleanup pending");
                for sql in statements {
                    tx.execute(&sql.replace("?1", "$1"), &[&username])?;
                }
                let changed = tx.execute("DELETE FROM users WHERE username=$1", &[&username])?;
                tx.commit()?;
                Ok(changed > 0)
            }
        }
    }

    pub(super) fn list_user_media(&self, username: &str) -> Result<Vec<MediaItem>> {
        self.query(
            "SELECT id,username,backend,storage_key,media_type,size,created_at_ms FROM media_items WHERE username=?1 ORDER BY id LIMIT 500",
            &[&username],
            |r| Ok(MediaItem{id:r.get(0)?,username:r.get(1)?,backend:r.get(2)?,storage_key:r.get(3)?,media_type:r.get(4)?,size:r.get(5)?,created_at_ms:r.get(6)?}),
        )
    }

    pub(super) fn expired_media_reservations(
        &self,
        backend: &str,
        cutoff: i64,
    ) -> Result<Vec<MediaItem>> {
        let pending = format!("pending:{backend}");
        self.query(
            "SELECT id,username,backend,storage_key,media_type,size,created_at_ms FROM media_items WHERE backend=?1 AND created_at_ms<?2 LIMIT 500",
            &[&pending,&cutoff],
            |r| Ok(MediaItem{id:r.get(0)?,username:r.get(1)?,backend:r.get(2)?,storage_key:r.get(3)?,media_type:r.get(4)?,size:r.get(5)?,created_at_ms:r.get(6)?}),
        )
    }

    pub(super) fn reserve_media_item(
        &self,
        item: &MediaItem,
        quota: u64,
    ) -> Result<MediaReservation> {
        anyhow::ensure!(item.size >= 0, "invalid media size");
        let pending_backend = format!("pending:{}", item.backend);
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let enabled: Option<i64> = tx
                    .query_row(
                        "SELECT disabled FROM users WHERE username=?1",
                        [&item.username],
                        |r| r.get(0),
                    )
                    .optional()?;
                if enabled != Some(0) {
                    return Ok(MediaReservation::UserUnavailable);
                }
                let used: i64 = tx.query_row(
                    "SELECT COALESCE(SUM(size),0) FROM media_items WHERE username=?1",
                    [&item.username],
                    |r| r.get(0),
                )?;
                if quota > 0 && (used.max(0) as u64).saturating_add(item.size as u64) > quota {
                    return Ok(MediaReservation::QuotaExceeded);
                }
                tx.execute("INSERT INTO media_items(id,username,backend,storage_key,media_type,size,created_at_ms) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![item.id,item.username,pending_backend,item.storage_key,item.media_type,item.size,item.created_at_ms])?;
                tx.commit()?;
                Ok(MediaReservation::Reserved)
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                let row = tx.query_opt(
                    "SELECT disabled FROM users WHERE username=$1 FOR UPDATE",
                    &[&item.username],
                )?;
                if row.map(|r| r.get::<_, bool>(0)) != Some(false) {
                    return Ok(MediaReservation::UserUnavailable);
                }
                let used: i64 = tx
                    .query_one(
                        "SELECT COALESCE(SUM(size),0)::BIGINT FROM media_items WHERE username=$1",
                        &[&item.username],
                    )?
                    .get(0);
                if quota > 0 && (used.max(0) as u64).saturating_add(item.size as u64) > quota {
                    return Ok(MediaReservation::QuotaExceeded);
                }
                tx.execute("INSERT INTO media_items(id,username,backend,storage_key,media_type,size,created_at_ms) VALUES ($1,$2,$3,$4,$5,$6,$7)", &[&item.id,&item.username,&pending_backend,&item.storage_key,&item.media_type,&item.size,&item.created_at_ms])?;
                tx.commit()?;
                Ok(MediaReservation::Reserved)
            }
        }
    }

    pub(super) fn finish_media_upload(&self, item: &MediaItem) -> Result<bool> {
        // Do not resurrect an upload racing with account deletion.
        let sql = "UPDATE media_items SET size=?3, backend=?4 WHERE id=?1 AND username=?2 AND EXISTS(SELECT 1 FROM users WHERE username=?2 AND disabled=0)";
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                Ok(conn.execute(
                    sql,
                    params![item.id, item.username, item.size, item.backend],
                )? > 0)
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                Ok(conn.execute("WITH active AS (SELECT username FROM users WHERE username=$2 AND disabled=false FOR UPDATE) UPDATE media_items SET size=$3, backend=$4 WHERE id=$1 AND username IN (SELECT username FROM active)", &[&item.id,&item.username,&item.size,&item.backend])? > 0)
            }
        }
    }

    pub(super) fn is_user_enabled(&self, username: &str) -> Result<bool> {
        self.query_opt(
            "SELECT disabled FROM users WHERE username=?1",
            &[&username],
            |r| Ok(!r.get::<bool>(0)?),
        )
        .map(|enabled| enabled.unwrap_or(false))
    }

    pub(super) fn cleanup_move_notices(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs.min(30 * 86400) as i64) * 1000);
        let deleted = self.execute(
            "DELETE FROM move_notices WHERE created_at_ms < ?1",
            &[&cutoff],
        )?;
        self.execute(
            "DELETE FROM move_notice_fanout WHERE notice_id NOT IN (SELECT notice_id FROM move_notices)",
            &[],
        )?;
        Ok(deleted)
    }

    pub(super) fn upsert_peer(&self, relay_url: &str) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO relay_peers(relay_url, added_at_ms, last_seen_ms) VALUES (?1, ?2, NULL) ON CONFLICT(relay_url) DO NOTHING",
            &[&relay_url, &now],
        )?;
        Ok(())
    }

    pub(super) fn list_peers(&self) -> Result<Vec<(String, Option<i64>)>> {
        self.query(
            "SELECT relay_url, last_seen_ms FROM relay_peers ORDER BY added_at_ms ASC",
            &[],
            |r| Ok((r.get::<String>(0)?, r.get::<Option<i64>>(1)?)),
        )
    }

    pub(super) fn mark_peer_seen(&self, relay_url: &str) -> Result<()> {
        let now = now_ms();
        self.execute(
            "UPDATE relay_peers SET last_seen_ms=?2 WHERE relay_url=?1",
            &[&relay_url, &now],
        )?;
        Ok(())
    }

    pub(super) fn delete_peer(&self, relay_url: &str) -> Result<()> {
        self.execute("DELETE FROM relay_peers WHERE relay_url=?1", &[&relay_url])?;
        self.execute("DELETE FROM remote_users WHERE relay_url=?1", &[&relay_url])?;
        Ok(())
    }

    pub(super) fn upsert_remote_user(&self, username: &str, relay_url: &str) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO remote_users(username, relay_url, updated_at_ms) VALUES (?1, ?2, ?3)
                     ON CONFLICT(username) DO UPDATE SET relay_url=EXCLUDED.relay_url, updated_at_ms=EXCLUDED.updated_at_ms",
            &[&username, &relay_url, &now],
        )?;
        Ok(())
    }

    pub(super) fn get_remote_user_relay(&self, username: &str) -> Result<Option<String>> {
        self.query_opt(
            "SELECT relay_url FROM remote_users WHERE username=?1",
            &[&username],
            |r| r.get(0),
        )
    }

    pub(super) fn prune_remote_users(&self, older_than_ms: i64) -> Result<()> {
        self.execute(
            "DELETE FROM remote_users WHERE updated_at_ms < ?1",
            &[&older_than_ms],
        )?;
        Ok(())
    }

    pub(super) fn list_local_usernames(&self) -> Result<Vec<String>> {
        self.query(
            "SELECT username FROM users WHERE disabled=FALSE ORDER BY username ASC LIMIT 5000",
            &[],
            |r| r.get::<String>(0),
        )
    }

    pub(super) fn upsert_relay_block(
        &self,
        kind: &str,
        value: &str,
        reason: Option<&str>,
        created_by: Option<&str>,
        expires_at_ms: Option<i64>,
    ) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO relay_blocks(kind, value, reason, created_at_ms, created_by, expires_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(kind, value) DO UPDATE SET reason=EXCLUDED.reason, created_at_ms=EXCLUDED.created_at_ms,
                       created_by=EXCLUDED.created_by, expires_at_ms=EXCLUDED.expires_at_ms",
            &[&kind, &value, &reason, &now, &created_by, &expires_at_ms],
        )?;
        Ok(())
    }

    pub(super) fn delete_relay_block(&self, kind: &str, value: &str) -> Result<()> {
        self.execute(
            "DELETE FROM relay_blocks WHERE kind=?1 AND value=?2",
            &[&kind, &value],
        )?;
        Ok(())
    }

    pub(super) fn list_relay_blocks(&self) -> Result<Vec<RelayBlockRow>> {
        self.query(
            "SELECT kind, value, reason, expires_at_ms, created_at_ms FROM relay_blocks ORDER BY created_at_ms DESC LIMIT 5000",
            &[],
            |r| Ok(RelayBlockRow { kind: r.get::<String>(0)?, value: r.get::<String>(1)?, reason: r.get::<Option<String>>(2)?, expires_at_ms: r.get::<Option<i64>>(3)?, created_at_ms: r.get(4)? }),
        )
    }

    pub(super) fn replace_user_blocks(
        &self,
        username: &str,
        actors: &[String],
        domains: &[String],
    ) -> Result<()> {
        let now = now_ms();
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx = conn.transaction()?;
                tx.execute(
                    "DELETE FROM user_blocks WHERE username=?1",
                    params![username],
                )?;
                for a in actors {
                    tx.execute(
                        "INSERT INTO user_blocks(username, kind, value, updated_at_ms) VALUES (?1, 'actor', ?2, ?3) ON CONFLICT DO NOTHING",
                        params![username, a, now],
                    )?;
                }
                for d in domains {
                    tx.execute(
                        "INSERT INTO user_blocks(username, kind, value, updated_at_ms) VALUES (?1, 'domain', ?2, ?3) ON CONFLICT DO NOTHING",
                        params![username, d, now],
                    )?;
                }
                tx.commit()?;
                Ok(())
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                tx.execute("DELETE FROM user_blocks WHERE username=$1", &[&username])?;
                for a in actors {
                    tx.execute(
                        "INSERT INTO user_blocks(username, kind, value, updated_at_ms) VALUES ($1, 'actor', $2, $3) ON CONFLICT DO NOTHING",
                        &[&username, &a, &now],
                    )?;
                }
                for d in domains {
                    tx.execute(
                        "INSERT INTO user_blocks(username, kind, value, updated_at_ms) VALUES ($1, 'domain', $2, $3) ON CONFLICT DO NOTHING",
                        &[&username, &d, &now],
                    )?;
                }
                tx.commit()?;
                Ok(())
            }
        }
    }

    pub(super) fn list_user_blocks(&self, username: &str) -> Result<Vec<(String, String)>> {
        self.query(
            "SELECT kind, value FROM user_blocks WHERE username=?1",
            &[&username],
            |r| Ok((r.get::<String>(0)?, r.get::<String>(1)?)),
        )
    }

    /// Relay-wide or per-user block match (actor exact, domain exact/suffix), honoring expiry.
    pub(super) fn is_blocked(&self, username: &str, sender_actor: &str) -> Result<bool> {
        let now = now_ms();
        let domain = origin_host(sender_actor).unwrap_or_default();
        let mut rules: Vec<(String, String, Option<i64>)> = Vec::new();
        for row in self.list_relay_blocks()? {
            rules.push((row.kind, row.value, row.expires_at_ms));
        }
        for (kind, value) in self.list_user_blocks(username)? {
            rules.push((kind, value, None));
        }
        for (kind, value, expires) in rules {
            if expires.map(|e| e <= now).unwrap_or(false) {
                continue;
            }
            let value = value.trim().trim_end_matches('/');
            if value.is_empty() {
                continue;
            }
            match kind.as_str() {
                "actor" if value == sender_actor.trim().trim_end_matches('/') => return Ok(true),
                "domain" if value == domain || domain.ends_with(&format!(".{value}")) => {
                    return Ok(true)
                }
                _ => {}
            }
        }
        Ok(false)
    }

    pub(super) fn upsert_actor_cache(&self, username: &str, actor_json: &str) -> Result<()> {
        if let Some((actor, pem)) = self.account_key(username)? {
            let value: serde_json::Value = serde_json::from_str(actor_json)?;
            anyhow::ensure!(
                value["id"] == actor
                    && value["publicKey"]["publicKeyPem"]
                        .as_str()
                        .is_some_and(|p| p.split_whitespace().collect::<String>()
                            == pem.split_whitespace().collect::<String>()),
                "account key substitution rejected"
            );
        }
        if self.account_key(username)?.is_none() && self.is_user_enabled(username).unwrap_or(false)
        {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(actor_json) {
                if let (Some(actor), Some(pem)) = (
                    value["id"].as_str(),
                    value["publicKey"]["publicKeyPem"].as_str(),
                ) {
                    self.bind_account_key(username, actor, pem)?;
                }
            }
        }
        let now = now_ms();
        let (actor_id, actor_url) = extract_actor_ids_from_json(actor_json);
        self.execute(
            "INSERT INTO user_cache(username, actor_json, updated_at_ms, actor_id, actor_url) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(username) DO UPDATE SET actor_json=EXCLUDED.actor_json, updated_at_ms=EXCLUDED.updated_at_ms, actor_id=EXCLUDED.actor_id, actor_url=EXCLUDED.actor_url",
            &[&username, &actor_json, &now, &actor_id, &actor_url],
        )?;
        Ok(())
    }

    pub(super) fn get_actor_cache(&self, username: &str) -> Result<Option<String>> {
        self.query_opt(
            "SELECT actor_json FROM user_cache WHERE username=?1",
            &[&username],
            |r| r.get(0),
        )
    }

    pub(super) fn upsert_collection_cache(
        &self,
        username: &str,
        kind: &str,
        json: &str,
    ) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO user_collection_cache(username, kind, json, updated_at_ms) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(username, kind) DO UPDATE SET json=EXCLUDED.json, updated_at_ms=EXCLUDED.updated_at_ms",
            &[&username, &kind, &json, &now],
        )?;
        Ok(())
    }

    pub(super) fn get_collection_cache(
        &self,
        username: &str,
        kind: &str,
    ) -> Result<Option<String>> {
        self.query_opt(
            "SELECT json FROM user_collection_cache WHERE username=?1 AND kind=?2",
            &[&username, &kind],
            |r| r.get(0),
        )
    }

    pub(super) fn cleanup_peer_directory(&self, ttl_days: u32) -> Result<u64> {
        if ttl_days == 0 {
            return Ok(0);
        }
        let cutoff = now_ms().saturating_sub((ttl_days as i64) * 24 * 60 * 60 * 1000);
        self.execute(
            "DELETE FROM peer_directory WHERE updated_at_ms < ?1",
            &[&cutoff],
        )
    }

    pub(super) fn cleanup_webrtc_signals(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs as i64) * 1000);
        self.execute(
            "DELETE FROM webrtc_signals WHERE created_at_ms < ?1",
            &[&cutoff],
        )
    }

    /// Retention for append-only tables that used to grow forever (M-02 / RD-05).
    pub(super) fn cleanup_admin_audit(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs as i64) * 1000);
        self.execute(
            "DELETE FROM admin_audit WHERE created_at_ms < ?1",
            &[&cutoff],
        )
    }

    pub(super) fn cleanup_relay_notes(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs as i64) * 1000);
        self.execute(
            "DELETE FROM relay_note_tags WHERE note_id IN (SELECT note_id FROM relay_notes WHERE created_at_ms < ?1)",
            &[&cutoff],
        )?;
        self.execute(
            "DELETE FROM relay_notes WHERE created_at_ms < ?1",
            &[&cutoff],
        )
    }

    pub(super) fn cleanup_peer_registry(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs as i64) * 1000);
        self.execute(
            "DELETE FROM peer_registry WHERE last_seen_ms < ?1",
            &[&cutoff],
        )
    }

    pub(super) fn cleanup_relay_registry(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs as i64) * 1000);
        self.execute(
            "DELETE FROM relay_registry WHERE last_seen_ms < ?1",
            &[&cutoff],
        )
    }

    pub(super) fn cleanup_relay_user_directory(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs as i64) * 1000);
        self.execute(
            "DELETE FROM relay_user_directory WHERE updated_at_ms < ?1",
            &[&cutoff],
        )
    }

    /// Dedupe activities per (activity_id, recipient) with a short TTL (H-20 / RI-06).
    pub(super) fn insert_inbox_dedupe(&self, activity_id: &str, recipient: &str) -> Result<bool> {
        let changed = self.execute(
            "INSERT INTO inbox_dedupe(activity_id, recipient, created_at_ms) VALUES (?1, ?2, ?3) ON CONFLICT(activity_id, recipient) DO NOTHING",
            &[&activity_id, &recipient, &now_ms()],
        )?;
        Ok(changed > 0)
    }

    pub(super) fn delete_inbox_dedupe(&self, activity_id: &str, recipient: &str) -> Result<()> {
        self.execute(
            "DELETE FROM inbox_dedupe WHERE activity_id = ?1 AND recipient = ?2",
            &[&activity_id, &recipient],
        )?;
        Ok(())
    }

    pub(super) fn cleanup_inbox_dedupe(&self, ttl_secs: u64) -> Result<u64> {
        let cutoff = now_ms().saturating_sub((ttl_secs as i64) * 1000);
        self.execute(
            "DELETE FROM inbox_dedupe WHERE created_at_ms < ?1",
            &[&cutoff],
        )
    }

    #[cfg(test)]
    pub(super) fn user_media_bytes(&self, username: &str) -> Result<u64> {
        self.count(
            "SELECT CAST(COALESCE(SUM(size), 0) AS BIGINT) FROM media_items WHERE username=?1",
            &[&username],
        )
    }

    pub(super) fn delete_media_item(&self, username: &str, id: &str) -> Result<bool> {
        let changed = self.execute(
            "DELETE FROM media_items WHERE username=?1 AND id=?2",
            &[&username, &id],
        )?;
        Ok(changed > 0)
    }

    pub(super) fn get_media_item(&self, username: &str, id: &str) -> Result<Option<MediaItem>> {
        self.query_opt(
            "SELECT id, username, backend, storage_key, media_type, size, created_at_ms FROM media_items WHERE username=?1 AND id=?2",
            &[&username, &id],
            |r| Ok(MediaItem { id: r.get(0)?, username: r.get(1)?, backend: r.get(2)?, storage_key: r.get(3)?, media_type: r.get(4)?, size: r.get(5)?, created_at_ms: r.get(6)?, }),
        )
    }

    /// Stores a public note unless it was deleted. `from_author` is true when the note
    /// comes from its author or home server: it can then lift a deletion that was only
    /// inferred, never one the author signed. From anybody else a note is only stored when
    /// it is new. Returns whether the note was stored.
    pub(super) fn upsert_relay_note(
        &self,
        note: &RelayNoteIndex,
        from_author: bool,
    ) -> Result<bool> {
        let published_ms = note.published_ms.unwrap_or(note.created_at_ms);
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                if from_author {
                    tx.execute(
                        "DELETE FROM relay_note_tombstones WHERE note_id=?1 AND signed=0",
                        params![note.note_id],
                    )?;
                }
                if tx
                    .prepare("SELECT 1 FROM relay_note_tombstones WHERE note_id=?1")?
                    .exists(params![note.note_id])?
                    || (!from_author
                        && tx
                            .prepare("SELECT 1 FROM relay_notes WHERE note_id=?1")?
                            .exists(params![note.note_id])?)
                {
                    return Ok(false);
                }
                tx.execute(
                    "INSERT INTO relay_notes(note_id, actor_id, published_ms, content_text, content_html, note_json, created_at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)\n             ON CONFLICT(note_id) DO UPDATE SET\n               actor_id=excluded.actor_id,\n               published_ms=excluded.published_ms,\n               content_text=excluded.content_text,\n               content_html=excluded.content_html,\n               note_json=excluded.note_json",
                    params![
                        note.note_id,
                        note.actor_id,
                        published_ms,
                        note.content_text,
                        note.content_html,
                        note.note_json,
                        note.created_at_ms
                    ],
                )?;
                tx.execute(
                    "DELETE FROM relay_note_tags WHERE note_id=?1",
                    params![note.note_id],
                )?;
                for tag in &note.tags {
                    tx.execute(
                        "INSERT OR IGNORE INTO relay_note_tags(note_id, tag) VALUES (?1, ?2)",
                        params![note.note_id, tag],
                    )?;
                }
                tx.commit()?;
                Ok(true)
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                if from_author {
                    tx.execute(
                        "DELETE FROM relay_note_tombstones WHERE note_id=$1 AND signed=0",
                        &[&note.note_id],
                    )?;
                }
                if tx
                    .query_opt(
                        "SELECT 1 FROM relay_note_tombstones WHERE note_id=$1",
                        &[&note.note_id],
                    )?
                    .is_some()
                    || (!from_author
                        && tx
                            .query_opt(
                                "SELECT 1 FROM relay_notes WHERE note_id=$1",
                                &[&note.note_id],
                            )?
                            .is_some())
                {
                    return Ok(false);
                }
                let params: &[&(dyn ToSql + Sync)] = &[
                    &note.note_id,
                    &note.actor_id,
                    &published_ms,
                    &note.content_text,
                    &note.content_html,
                    &note.note_json,
                    &note.created_at_ms,
                ];
                tx.execute(
                    "INSERT INTO relay_notes(note_id, actor_id, published_ms, content_text, content_html, note_json, created_at_ms) VALUES ($1, $2, $3, $4, $5, $6, $7)\n             ON CONFLICT(note_id) DO UPDATE SET\n               actor_id=EXCLUDED.actor_id,\n               published_ms=EXCLUDED.published_ms,\n               content_text=EXCLUDED.content_text,\n               content_html=EXCLUDED.content_html,\n               note_json=EXCLUDED.note_json",
                    params,
                )?;
                tx.execute(
                    "DELETE FROM relay_note_tags WHERE note_id=$1",
                    &[&note.note_id],
                )?;
                for tag in &note.tags {
                    tx.execute(
                        "INSERT INTO relay_note_tags(note_id, tag) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                        &[&note.note_id, &tag],
                    )?;
                }
                tx.commit()?;
                Ok(true)
            }
        }
    }

    /// Newest public notes that `query` asks for. The database narrows the notes down with
    /// what it can index, then each one is compared with the whole query.
    pub(super) fn search_relay_notes(
        &self,
        query: &SearchQuery,
        limit: u32,
        cursor: Option<i64>,
        since: Option<i64>,
        total_mode: SearchTotalMode,
    ) -> Result<CollectionPage<String>> {
        /// When a note was published, never after it was stored here: a note that claims
        /// a date in the future would stay on top of every search.
        const PUBLISHED: &str = "CASE WHEN n.published_ms IS NOT NULL AND n.published_ms < n.created_at_ms THEN n.published_ms ELSE n.created_at_ms END";
        /// Pages read to fill one answer, when the database finds notes the query refuses.
        const MAX_ROUNDS: usize = 8;

        let limit = limit.clamp(1, 200) as i64;
        let postgres = self.driver == DbDriver::Postgres;
        let mut conditions = Vec::new();
        let mut texts = Vec::<String>::new();
        let mut text = |conditions: &mut Vec<String>, condition: &str, value: String| {
            texts.push(value);
            conditions.push(condition.replace('?', &format!("?{}", texts.len())));
        };
        for term in &query.terms {
            // PostgreSQL finds through its index the notes with words that begin like those
            // of the term. A term without letters or digits is looked for in the text.
            let words: Vec<String> = term
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(|word| format!("{word}:*"))
                .collect();
            if postgres && !words.is_empty() {
                text(
                    &mut conditions,
                    "n.search_tsv @@ to_tsquery('simple', ?)",
                    words.join(" & "),
                );
            } else {
                text(
                    &mut conditions,
                    "lower(n.content_text) LIKE ? ESCAPE '\\'",
                    like_contains(term),
                );
            }
        }
        for tag in &query.tags {
            text(
                &mut conditions,
                "n.note_id IN (SELECT t.note_id FROM relay_note_tags t WHERE lower(t.tag) = ?)",
                tag.clone(),
            );
        }
        if let Some(author) = &query.from {
            text(
                &mut conditions,
                "lower(n.actor_id) LIKE ? ESCAPE '\\'",
                format!("%{}", escape_like(&author.user)),
            );
            if let Some(host) = &author.host {
                text(
                    &mut conditions,
                    "lower(n.actor_id) LIKE ? ESCAPE '\\'",
                    format!("%://{}/%", escape_like(host)),
                );
            }
        }
        let mut times = Vec::<i64>::new();
        for (time, compare) in [(query.after_ms, ">="), (query.before_ms, "<")] {
            if let Some(time) = time {
                times.push(time);
                conditions.push(format!(
                    "{PUBLISHED} {compare} ?{}",
                    texts.len() + times.len()
                ));
            }
        }
        let mut args: Vec<&dyn sql::SqlValue> = Vec::new();
        args.extend(texts.iter().map(|text| text as &dyn sql::SqlValue));
        args.extend(times.iter().map(|time| time as &dyn sql::SqlValue));
        let filter = |conditions: &[String]| {
            if conditions.is_empty() {
                String::new()
            } else {
                format!("WHERE {}", conditions.join(" AND "))
            }
        };
        let total_exact = if total_mode == SearchTotalMode::Exact {
            let sql = format!("SELECT COUNT(*) FROM relay_notes n {}", filter(&conditions));
            self.count(&sql, &args)?
        } else {
            0
        };

        // `since` asks for what was stored after a moment, the cursor for what was
        // published before the last note of the previous page.
        let (order, compare) = if since.is_some() {
            ("n.created_at_ms", ">")
        } else {
            (PUBLISHED, "<")
        };
        let bound = args.len() + 1;
        let page = format!(
            "SELECT n.note_json, {order}, n.created_at_ms FROM relay_notes n {} ORDER BY 2 DESC LIMIT ?{}",
            filter(&[conditions.clone(), vec![format!("{order} {compare} ?{bound}")]].concat()),
            bound + 1
        );
        let first_page = format!(
            "SELECT n.note_json, {order}, n.created_at_ms FROM relay_notes n {} ORDER BY 2 DESC LIMIT ?{bound}",
            filter(&conditions)
        );
        let mut items = Vec::new();
        let mut from = since.or(cursor);
        let mut next = None;
        for _ in 0..MAX_ROUNDS {
            let rows: Vec<(String, i64, i64)> = match from.as_ref() {
                Some(from) => {
                    let mut args = args.clone();
                    args.push(from);
                    args.push(&limit);
                    self.query(&page, &args, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                }
                None => {
                    let mut args = args.clone();
                    args.push(&limit);
                    self.query(&first_page, &args, |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?
                }
            };
            next = next_cursor(rows.len(), limit, rows.last().map(|row| row.1));
            for (note_json, sort_ms, created_at_ms) in rows {
                if items.len() as i64 == limit {
                    // The rest of this page is read again with the next one.
                    next = from.map(|from| from.to_string());
                    break;
                }
                from = Some(sort_ms);
                let asked_for = serde_json::from_str::<serde_json::Value>(&note_json)
                    .is_ok_and(|note| query.matches(&note, created_at_ms));
                if asked_for {
                    items.push(note_json);
                }
            }
            // With `since` the newest notes come first: there is no page after them.
            if next.is_none() || items.len() as i64 == limit || since.is_some() {
                break;
            }
        }

        let total = match total_mode {
            SearchTotalMode::Exact => total_exact,
            SearchTotalMode::Approx => items.len() as u64,
            SearchTotalMode::None => 0,
        };
        Ok(CollectionPage { total, items, next })
    }

    pub(super) fn list_relay_notes_sync(
        &self,
        limit: u32,
        since: Option<i64>,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<(String, i64)>> {
        let limit = limit.clamp(1, 200) as i64;
        let read = |r: sql::SqlRow<'_>| Ok((r.get(0)?, r.get(1)?));
        let items: Vec<(String, i64)> = if let Some(since) = since {
            self.query(
                "SELECT note_json, created_at_ms FROM relay_notes WHERE created_at_ms > ?1 ORDER BY created_at_ms DESC LIMIT ?2",
                &[&since, &limit],
                read,
            )?
        } else if let Some(cursor) = cursor {
            self.query(
                "SELECT note_json, created_at_ms FROM relay_notes WHERE created_at_ms < ?1 ORDER BY created_at_ms DESC LIMIT ?2",
                &[&cursor, &limit],
                read,
            )?
        } else {
            self.query(
                "SELECT note_json, created_at_ms FROM relay_notes ORDER BY created_at_ms DESC LIMIT ?1",
                &[&limit],
                read,
            )?
        };
        Ok(CollectionPage {
            total: items.len() as u64,
            next: next_cursor(items.len(), limit, items.last().map(|item| item.1)),
            items,
        })
    }

    fn add_actor(&self, found: &mut ActorResults, username: &str, stub: serde_json::Value) {
        let cached = self.get_actor_cache(username).unwrap_or(None);
        if cached.is_none_or(|actor_json| found.add(actor_json).is_err()) {
            // A stub always has an id.
            let _ = found.add(stub.to_string());
        }
    }

    pub(super) fn search_relay_users(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
        base_template: &str,
        total_mode: SearchTotalMode,
    ) -> Result<CollectionPage<String>> {
        let limit = limit.clamp(1, 200) as i64;
        let q_like = like_pattern(&q.trim().to_lowercase());
        const IN_CACHE: &str = "(lower(username) LIKE ?1 ESCAPE '\\' OR lower(actor_id) LIKE ?1 ESCAPE '\\' OR lower(actor_url) LIKE ?1 ESCAPE '\\')";
        const IN_USERS: &str = "disabled=FALSE AND lower(username) LIKE ?1 ESCAPE '\\'";
        const IN_DIRECTORY: &str =
            "lower(username) LIKE ?1 ESCAPE '\\' OR lower(actor_url) LIKE ?1 ESCAPE '\\'";

        let mut total_exact = 0u64;
        if total_mode == SearchTotalMode::Exact {
            for (table, condition) in [
                ("user_cache", IN_CACHE),
                ("users", IN_USERS),
                ("peer_directory", IN_DIRECTORY),
                ("relay_user_directory", IN_DIRECTORY),
            ] {
                let sql = format!("SELECT COUNT(*) FROM {table} WHERE {condition}");
                total_exact = total_exact.saturating_add(self.count(&sql, &[&q_like])?);
            }
        }

        let mut found = ActorResults::default();
        let read = |r: sql::SqlRow<'_>| Ok((r.get(0)?, r.get(1)?));
        let cached: Vec<(String, i64)> = if let Some(cursor) = cursor {
            self.query(
                &format!("SELECT actor_json, updated_at_ms FROM user_cache WHERE {IN_CACHE} AND updated_at_ms < ?2 ORDER BY updated_at_ms DESC LIMIT ?3"),
                &[&q_like, &cursor, &limit],
                read,
            )?
        } else {
            self.query(
                &format!("SELECT actor_json, updated_at_ms FROM user_cache WHERE {IN_CACHE} ORDER BY updated_at_ms DESC LIMIT ?2"),
                &[&q_like, &limit],
                read,
            )?
        };
        let last_updated = cached.last().map(|row| row.1);
        for (actor_json, _) in cached {
            if let Err(without_id) = found.add(actor_json) {
                if serde_json::from_str::<serde_json::Value>(&without_id).is_ok() {
                    found.items.push(without_id);
                }
            }
        }

        // The name a person shows is only inside the profile: whoever holds the text
        // anywhere is read, and kept when it is in the name.
        let wanted = q.trim().to_lowercase();
        if cursor.is_none() && !wanted.is_empty() {
            let named: Vec<String> = self.query(
                "SELECT actor_json FROM user_cache WHERE lower(actor_json) LIKE ?1 ESCAPE '\\' ORDER BY updated_at_ms DESC LIMIT 500",
                &[&q_like],
                |r| r.get(0),
            )?;
            let named = named.into_iter().filter(|json| {
                serde_json::from_str::<serde_json::Value>(json).is_ok_and(|actor| {
                    actor["name"]
                        .as_str()
                        .is_some_and(|name| name.to_lowercase().contains(&wanted))
                })
            });
            for actor_json in named.take(limit as usize) {
                let _ = found.add(actor_json);
            }
        }

        // Accounts known only by name or address: the cached profile, or a stub.
        let users = self.query(
            &format!(
                "SELECT username FROM users WHERE {IN_USERS} ORDER BY created_at_ms DESC LIMIT ?2"
            ),
            &[&q_like, &limit],
            |r| r.get::<String>(0),
        )?;
        for username in users {
            let stub = actor_stub_json(&username, base_template);
            self.add_actor(&mut found, &username, stub);
        }
        for table in ["peer_directory", "relay_user_directory"] {
            let accounts: Vec<(String, String)> = self.query(
                &format!("SELECT username, actor_url FROM {table} WHERE {IN_DIRECTORY} ORDER BY updated_at_ms DESC LIMIT ?2"),
                &[&q_like, &limit],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            for (username, actor_url) in accounts {
                let stub = actor_stub_from_actor_url(&username, &actor_url, base_template);
                self.add_actor(&mut found, &username, stub);
            }
        }

        let items = found.items;
        let total = match total_mode {
            SearchTotalMode::Exact => total_exact,
            SearchTotalMode::Approx => items.len() as u64,
            SearchTotalMode::None => 0,
        };
        let next = next_cursor(items.len(), limit, last_updated);
        Ok(CollectionPage { total, items, next })
    }

    pub(super) fn search_relay_tags(&self, q: &str, limit: u32) -> Result<Vec<(String, u64)>> {
        let limit = limit.clamp(1, 200) as i64;
        let q_norm = q.trim().trim_start_matches('#').to_lowercase();
        let q_like = if q_norm.is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", escape_like(&q_norm))
        };
        self.query(
            r#"
            SELECT tag, count
            FROM relay_tag_counts
            WHERE lower(tag) LIKE ?1 ESCAPE '\'
            ORDER BY count DESC
            LIMIT ?2
            "#,
            &[&q_like, &limit],
            |row| {
                let tag: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                Ok((tag, count.max(0) as u64))
            },
        )
    }

    pub(super) fn upsert_peer_directory(
        &self,
        peer_id: &str,
        username: &str,
        actor_url: &str,
    ) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO peer_directory(peer_id, username, actor_url, updated_at_ms) VALUES (?1, ?2, ?3, ?4)\n             ON CONFLICT(peer_id) DO UPDATE SET username=EXCLUDED.username, actor_url=EXCLUDED.actor_url, updated_at_ms=EXCLUDED.updated_at_ms",
            &[&peer_id, &username, &actor_url, &now],
        )?;
        Ok(())
    }

    pub(super) fn list_peer_directory(
        &self,
        q: &str,
        limit: u32,
    ) -> Result<Vec<(String, String, String)>> {
        let limit = limit.clamp(1, 200) as i64;
        let q_norm = q.trim().to_lowercase();
        let q_like = if q_norm.is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", escape_like(&q_norm))
        };
        self.query(
            "SELECT peer_id, username, actor_url FROM peer_directory WHERE lower(username) LIKE ?1 ESCAPE '\\' OR lower(actor_url) LIKE ?1 ESCAPE '\\' ORDER BY updated_at_ms DESC LIMIT ?2",
            &[&q_like, &limit],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    /// The devices seen since `since_ms`, the latest first.
    pub(super) fn list_recent_peer_directory(
        &self,
        q: &str,
        limit: u32,
        since_ms: i64,
    ) -> Result<Vec<(String, String, String)>> {
        let limit = limit.clamp(1, 200) as i64;
        let q_norm = q.trim().to_lowercase();
        let q_like = if q_norm.is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", escape_like(&q_norm))
        };
        self.query(
            "SELECT peer_id, username, actor_url FROM peer_directory WHERE updated_at_ms >= ?3 AND (lower(username) LIKE ?1 ESCAPE '\\' OR lower(actor_url) LIKE ?1 ESCAPE '\\') ORDER BY updated_at_ms DESC LIMIT ?2",
            &[&q_like, &limit, &since_ms],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    /// Marks the devices that are connected now as seen now: a device that stays connected
    /// for weeks would otherwise look as old as its last connection.
    pub(super) fn touch_peer_directory(&self, peer_ids: &[String]) -> Result<()> {
        let now = now_ms();
        for peer_id in peer_ids {
            self.execute(
                "UPDATE peer_directory SET updated_at_ms=?2 WHERE peer_id=?1",
                &[peer_id, &now],
            )?;
        }
        Ok(())
    }

    pub(super) fn upsert_relay_user_directory(
        &self,
        username: &str,
        actor_url: &str,
        relay_url: &str,
    ) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO relay_user_directory(actor_url, username, relay_url, updated_at_ms) VALUES (?1, ?2, ?3, ?4)\n             ON CONFLICT(actor_url) DO UPDATE SET username=EXCLUDED.username, relay_url=EXCLUDED.relay_url, updated_at_ms=EXCLUDED.updated_at_ms",
            &[&actor_url, &username, &relay_url, &now],
        )?;
        Ok(())
    }

    #[allow(dead_code)]
    pub(super) fn list_relay_user_directory(
        &self,
        q: &str,
        limit: u32,
    ) -> Result<Vec<(String, String, String)>> {
        let limit = limit.clamp(1, 200) as i64;
        let q_norm = q.trim().to_lowercase();
        let q_like = if q_norm.is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", escape_like(&q_norm))
        };
        self.query(
            "SELECT username, actor_url, relay_url FROM relay_user_directory WHERE lower(username) LIKE ?1 ESCAPE '\\' OR lower(actor_url) LIKE ?1 ESCAPE '\\' ORDER BY updated_at_ms DESC LIMIT ?2",
            &[&q_like, &limit],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    pub(super) fn upsert_outbox_index_state(&self, username: &str, ok: bool) -> Result<()> {
        let now = now_ms();
        self.execute(
            "INSERT INTO relay_outbox_index(username, last_index_ms, last_ok) VALUES (?1, ?2, ?3)\n             ON CONFLICT(username) DO UPDATE SET last_index_ms=EXCLUDED.last_index_ms, last_ok=EXCLUDED.last_ok",
            &[&username, &now, &ok],
        )?;
        Ok(())
    }

    pub(super) fn count_outbox_indexed_since(&self, cutoff_ms: i64) -> Result<u64> {
        self.count(
            "SELECT COUNT(*) FROM relay_outbox_index WHERE last_index_ms >= ?1 AND last_ok=true",
            &[&cutoff_ms],
        )
    }

    pub(super) fn get_outbox_index_state(&self, username: &str) -> Result<Option<(i64, bool)>> {
        self.query_opt(
            "SELECT last_index_ms, last_ok FROM relay_outbox_index WHERE username=?1",
            &[&username],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// Signals waiting for a device: all of them, and the ones from `from_actor`.
    pub(super) fn count_webrtc_signals(
        &self,
        to_peer_id: &str,
        from_actor: &str,
    ) -> Result<(u64, u64)> {
        let all = self.count(
            "SELECT COUNT(*) FROM webrtc_signals WHERE to_peer_id=?1",
            &[&to_peer_id],
        )?;
        let own = self.count(
            "SELECT COUNT(*) FROM webrtc_signals WHERE to_peer_id=?1 AND from_actor=?2",
            &[&to_peer_id, &from_actor],
        )?;
        Ok((all, own))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn insert_webrtc_signal(
        &self,
        signal_id: &str,
        to_peer_id: &str,
        to_actor: Option<&str>,
        from_actor: &str,
        session_id: &str,
        kind: &str,
        payload_json: &str,
    ) -> Result<()> {
        self.execute(
            r#"
            INSERT INTO webrtc_signals(
              signal_id, to_peer_id, from_actor, session_id, kind, payload_json, created_at_ms, to_actor
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(signal_id) DO UPDATE SET
              to_peer_id=excluded.to_peer_id,
              to_actor=excluded.to_actor,
              from_actor=excluded.from_actor,
              session_id=excluded.session_id,
              kind=excluded.kind,
              payload_json=excluded.payload_json,
              created_at_ms=excluded.created_at_ms
            "#,
            &[
                &signal_id,
                &to_peer_id,
                &from_actor,
                &session_id,
                &kind,
                &payload_json,
                &now_ms(),
                &to_actor,
            ],
        )?;
        Ok(())
    }

    /// Signals for a device of `actor`. The device id comes from the profile, where
    /// anybody can write any id, so a signal that names its recipient goes only to them.
    #[allow(clippy::type_complexity)]
    pub(super) fn list_webrtc_signals(
        &self,
        to_peer_id: &str,
        actor: &str,
        limit: u32,
    ) -> Result<Vec<(String, String, String, String, String)>> {
        let limit = limit.clamp(1, 200) as i64;
        self.query(
            r#"
            SELECT signal_id, from_actor, session_id, kind, payload_json
            FROM webrtc_signals
            WHERE to_peer_id=?1 AND (to_actor IS NULL OR to_actor=?2)
            ORDER BY created_at_ms ASC
            LIMIT ?3
            "#,
            &[&to_peer_id, &actor, &limit],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
    }

    pub(super) fn delete_webrtc_signals(
        &self,
        to_peer_id: &str,
        actor: &str,
        ids: &[String],
    ) -> Result<u64> {
        if ids.is_empty() {
            return Ok(0);
        }
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx = conn.transaction()?;
                let mut deleted: u64 = 0;
                for chunk in ids.chunks(DB_BATCH_DELETE_MAX) {
                    let placeholders = std::iter::repeat_n("?", chunk.len())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let sql = format!(
                        "DELETE FROM webrtc_signals WHERE to_peer_id=?1 AND (to_actor IS NULL OR to_actor=?2) AND signal_id IN ({placeholders})"
                    );
                    let mut params: Vec<&dyn rusqlite::ToSql> = Vec::with_capacity(chunk.len() + 2);
                    params.push(&to_peer_id);
                    params.push(&actor);
                    params.extend(chunk.iter().map(|id| id as &dyn rusqlite::ToSql));
                    let n = tx.execute(&sql, rusqlite::params_from_iter(params))?;
                    deleted = deleted.saturating_add(n as u64);
                }
                tx.commit()?;
                Ok(deleted)
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut deleted: u64 = 0;
                for chunk in ids.chunks(DB_BATCH_DELETE_MAX) {
                    let params: &[&(dyn ToSql + Sync)] = &[&to_peer_id, &actor, &chunk];
                    let n = conn.execute(
                        "DELETE FROM webrtc_signals WHERE to_peer_id=$1 AND (to_actor IS NULL OR to_actor=$2) AND signal_id = ANY($3)",
                        params,
                    )?;
                    deleted = deleted.saturating_add(n);
                }
                Ok(deleted)
            }
        }
    }
}

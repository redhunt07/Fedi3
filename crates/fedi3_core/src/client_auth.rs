/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Remote access to the client API.
//!
//! The local app talks to the core with the internal token (`X-Fedi3-Internal`). That
//! token is full authority over the core and must never leave the device. A remote
//! client (a web client, a second device, a script) instead uses a **client token**:
//!
//! - `Authorization: Bearer f3c_<id>_<secret>`;
//! - scoped (`read`, or `read` + `write`), optionally expiring;
//! - stored as a SHA-256 hash, shown once at creation or rotation;
//! - revocable and rotatable at any time by the owner (internal token only);
//! - valid only on the client API allowlist ([`client_route`]): identity export,
//!   pairing snapshots, power, metrics, migration, relay configuration and token
//!   management stay internal-only, so a leaked client token cannot mint new tokens
//!   or exfiltrate the identity key.
//!
//! Browsers reach the API cross-origin only from origins on the CORS allowlist, which
//! is also managed with the internal token. `X-Fedi3-Internal` is never listed in
//! `Access-Control-Allow-Headers`, so a web page cannot use the internal token.

use anyhow::{bail, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64URL, Engine as _};
use rand::Rng as _;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::social_db::SocialDb;

/// Prefix of every client token; lets the core tell client tokens apart from other bearers.
pub const TOKEN_PREFIX: &str = "f3c_";
/// Upper bound on live (not revoked, not expired) tokens per core.
pub const MAX_ACTIVE_TOKENS: usize = 32;
/// Upper bound on CORS allowlist entries.
pub const MAX_CORS_ORIGINS: usize = 32;
/// Longest accepted token lifetime (one year). `None` means no expiry.
pub const MAX_EXPIRES_IN_SECS: u64 = 366 * 24 * 3600;
/// `last_used_at_ms` is written at most once per this interval per token.
const LAST_USED_WRITE_INTERVAL_MS: i64 = 60_000;
const CORS_META_KEY: &str = "client_api_cors_origins";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Read,
    Write,
}

impl Scope {
    fn as_str(self) -> &'static str {
        match self {
            Scope::Read => "read",
            Scope::Write => "write",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "read" => Some(Scope::Read),
            "write" => Some(Scope::Write),
            _ => None,
        }
    }
}

/// Public metadata of a client token. The secret is never part of it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct TokenInfo {
    pub id: String,
    pub name: String,
    pub scopes: Vec<Scope>,
    pub created_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    pub expires_at_ms: Option<i64>,
    pub revoked_at_ms: Option<i64>,
    pub rotated_at_ms: Option<i64>,
}

impl TokenInfo {
    pub fn is_active(&self, now_ms: i64) -> bool {
        self.revoked_at_ms.is_none() && self.expires_at_ms.is_none_or(|exp| exp > now_ms)
    }
    pub fn has_scope(&self, scope: Scope) -> bool {
        self.scopes.contains(&scope)
    }
}

/// A newly issued (or rotated) token: the only time the secret is returned.
#[derive(Clone, Debug, Serialize)]
pub struct IssuedToken {
    pub token: String,
    #[serde(flatten)]
    pub info: TokenInfo,
}

#[derive(Debug, Deserialize)]
pub struct CreateTokenRequest {
    pub name: String,
    #[serde(default)]
    pub scopes: Option<Vec<String>>,
    #[serde(default)]
    pub expires_in_secs: Option<u64>,
}

/// Why a presented bearer token was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum AuthError {
    Malformed,
    Unknown,
    Revoked,
    Expired,
}

impl AuthError {
    pub fn description(&self) -> &'static str {
        match self {
            AuthError::Malformed => "malformed client token",
            AuthError::Unknown => "unknown client token",
            AuthError::Revoked => "client token revoked",
            AuthError::Expired => "client token expired",
        }
    }
}

/// Route class of a request on the client API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientRoute {
    /// Reachable with a client token holding the given scope.
    Scoped(Scope),
    /// Reachable with any valid client token (session introspection and self-revoke).
    AnyToken,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn hash_secret(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

fn random_b64(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut buf);
    B64URL.encode(buf)
}

fn random_id() -> String {
    let mut buf = [0u8; 8];
    rand::rng().fill_bytes(&mut buf);
    hex::encode(buf)
}

/// Split `f3c_<id>_<secret>` into its id and secret.
pub fn parse_token(token: &str) -> Option<(&str, &str)> {
    let rest = token.strip_prefix(TOKEN_PREFIX)?;
    let (id, secret) = rest.split_once('_')?;
    let id_ok = id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
    let secret_ok = secret.len() >= 32
        && secret.len() <= 128
        && secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (id_ok && secret_ok).then_some((id, secret))
}

/// Return the client token carried by `Authorization: Bearer f3c_…`, if any.
/// Other bearer values are ignored: they belong to other schemes.
pub fn bearer_client_token(headers: &http::HeaderMap) -> Option<&str> {
    let value = headers.get(http::header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.trim().split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    token.starts_with(TOKEN_PREFIX).then_some(token)
}

/// Classify a path for client-token access. `None` means internal-only (or not an API route).
///
/// Read-only methods (`GET`, `HEAD`) need `read`; every other method needs `write`.
pub fn client_route(method: &http::Method, path: &str, username: &str) -> Option<ClientRoute> {
    if path == "/_fedi3/client/session" && method == http::Method::GET {
        return Some(ClientRoute::AnyToken);
    }
    if path == "/_fedi3/client/session/revoke" && method == http::Method::POST {
        return Some(ClientRoute::AnyToken);
    }
    let read = matches!(*method, http::Method::GET | http::Method::HEAD);
    // `GET /_fedi3/conference/poll` sends pending ICE candidates: it acts, so it needs `write`.
    if read && path == "/_fedi3/conference/poll" {
        return Some(ClientRoute::Scoped(Scope::Write));
    }
    let scope = if read { Scope::Read } else { Scope::Write };
    let allowed = if let Some(rest) = path.strip_prefix("/_fedi3/") {
        client_api_path(rest, read)
    } else if let Some(rest) = path
        .strip_prefix("/users/")
        .and_then(|p| p.strip_prefix(username))
    {
        // Publishing and media upload are the only actor routes that need the internal token.
        !read
            && (rest == "/outbox"
                || rest == "/media"
                || (rest.starts_with("/media/") && rest.ends_with("/poster")))
    } else {
        false
    };
    allowed.then_some(ClientRoute::Scoped(scope))
}

fn client_api_path(rest: &str, read: bool) -> bool {
    // Exact read-only resources.
    const READ_ONLY: &[&str] = &[
        "object",
        "feeds",
        "hello",
        "relays",
        "notifications",
        "global/timeline",
        "stream",
        "reactions",
        "reactions/me",
        "reactions/actors",
        "note/replies",
        "profile/activities",
        "suggested/actors",
        "social/status",
        "p2p/resolve",
        "p2p/resolve_did",
        "chat/threads",
        "chat/search",
        "chat/thread/search",
        "chat/call/signals",
        "chat/contact_keys",
        "conference/state",
        "private/feed",
        "private/replies",
        "private/unread",
    ];
    // Exact write resources.
    const WRITE_ONLY: &[&str] = &[
        "profile/refresh",
        "polls/vote",
        "polls/refresh",
        "posts/refresh",
        "scheduled/update",
        "scheduled/delete",
        "scheduled/publish",
        "p2p/follow",
        "p2p/unfollow",
        "social/follow",
        "social/unfollow",
        "report",
        "feeds/tags",
        "feeds/lists",
        "timeline/catchup/seen",
        "chat/send",
        "chat/media",
        "chat/thread/create",
        "chat/react",
        "chat/reactions",
        "chat/edit",
        "chat/delete",
        "chat/seen",
        "chat/status",
        "chat/thread/update",
        "chat/thread/delete",
        "chat/thread/leave",
        "chat/thread/join",
        "chat/thread/invite",
        "chat/thread/clear",
        "chat/call/signal",
        "conference/start",
        "conference/join",
        "conference/answer",
        "conference/candidate",
        "conference/leave",
        "private/friends/leave",
        "private/post",
        "private/seen",
    ];
    // Read and write on the same resource.
    const READ_WRITE: &[&str] = &[
        "blocks",
        "mutes",
        "muted_words",
        "scheduled",
        "presence",
        "feeds/lists/members",
        "chat/thread/members",
        "chat/thread/pin",
        "private/friends",
        "private/communities",
        "profile/pinned",
    ];
    // Read-only prefixes (collections addressed by suffix).
    const READ_PREFIXES: &[&str] = &[
        "timeline/",
        "search/",
        "trending/",
        "chat/threads/",
        "chat/media/",
    ];

    if READ_WRITE.contains(&rest) {
        return true;
    }
    if read {
        if READ_ONLY.contains(&rest) || rest == "follow_requests" {
            return true;
        }
        return READ_PREFIXES
            .iter()
            .any(|p| rest.strip_prefix(p).is_some_and(|s| !s.is_empty()));
    }
    if WRITE_ONLY.contains(&rest) {
        return true;
    }
    rest.strip_prefix("follow_requests/")
        .is_some_and(|s| s.ends_with("/approve") || s.ends_with("/reject"))
}

fn ensure_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS client_tokens (
           id TEXT PRIMARY KEY,
           name TEXT NOT NULL,
           secret_sha256 TEXT NOT NULL,
           scopes TEXT NOT NULL,
           created_at_ms INTEGER NOT NULL,
           last_used_at_ms INTEGER NULL,
           expires_at_ms INTEGER NULL,
           revoked_at_ms INTEGER NULL,
           rotated_at_ms INTEGER NULL
         );",
    )?;
    Ok(())
}

fn conn(db: &SocialDb) -> Result<crate::social_db::PooledConnection> {
    let conn = db.connect()?;
    ensure_schema(&conn)?;
    Ok(conn)
}

fn row_to_info(row: &rusqlite::Row<'_>) -> rusqlite::Result<(TokenInfo, String)> {
    let scopes: String = row.get(3)?;
    Ok((
        TokenInfo {
            id: row.get(0)?,
            name: row.get(1)?,
            scopes: scopes.split(',').filter_map(Scope::parse).collect(),
            created_at_ms: row.get(4)?,
            last_used_at_ms: row.get(5)?,
            expires_at_ms: row.get(6)?,
            revoked_at_ms: row.get(7)?,
            rotated_at_ms: row.get(8)?,
        },
        row.get(2)?,
    ))
}

const SELECT_COLS: &str = "id, name, secret_sha256, scopes, created_at_ms, last_used_at_ms, expires_at_ms, revoked_at_ms, rotated_at_ms";

fn get_row(conn: &Connection, id: &str) -> Result<Option<(TokenInfo, String)>> {
    Ok(conn
        .query_row(
            &format!("SELECT {SELECT_COLS} FROM client_tokens WHERE id=?1"),
            params![id],
            row_to_info,
        )
        .optional()?)
}

fn normalize_scopes(scopes: Option<Vec<String>>) -> Result<Vec<Scope>> {
    let raw = scopes.unwrap_or_else(|| vec!["read".to_string()]);
    let mut out = Vec::new();
    for s in raw {
        let Some(scope) = Scope::parse(s.trim()) else {
            bail!("unknown scope: {s}");
        };
        if !out.contains(&scope) {
            out.push(scope);
        }
    }
    // A client that can change state must be able to read what it changed.
    if out.contains(&Scope::Write) && !out.contains(&Scope::Read) {
        out.insert(0, Scope::Read);
    }
    if out.is_empty() {
        bail!("at least one scope is required");
    }
    out.sort_by_key(|s| *s as u8);
    Ok(out)
}

fn new_secret() -> String {
    random_b64(32)
}

/// Create a token. Returns the secret once; only its hash is stored.
pub fn create_token(db: &SocialDb, req: CreateTokenRequest) -> Result<IssuedToken> {
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        bail!("name must be 1-64 printable characters");
    }
    let scopes = normalize_scopes(req.scopes)?;
    if let Some(secs) = req.expires_in_secs {
        if secs == 0 || secs > MAX_EXPIRES_IN_SECS {
            bail!("expires_in_secs must be between 1 and {MAX_EXPIRES_IN_SECS}");
        }
    }
    let now = now_ms();
    let conn = conn(db)?;
    let active: i64 = conn.query_row(
        "SELECT COUNT(*) FROM client_tokens WHERE revoked_at_ms IS NULL AND (expires_at_ms IS NULL OR expires_at_ms > ?1)",
        params![now],
        |r| r.get(0),
    )?;
    if active as usize >= MAX_ACTIVE_TOKENS {
        bail!("too many active client tokens (max {MAX_ACTIVE_TOKENS}); revoke one first");
    }
    let id = random_id();
    let secret = new_secret();
    let expires_at_ms = req
        .expires_in_secs
        .map(|s| now.saturating_add((s as i64).saturating_mul(1000)));
    let scopes_str = scopes
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(",");
    conn.execute(
        "INSERT INTO client_tokens(id, name, secret_sha256, scopes, created_at_ms, expires_at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, name, hash_secret(&secret), scopes_str, now, expires_at_ms],
    )?;
    Ok(IssuedToken {
        token: format!("{TOKEN_PREFIX}{id}_{secret}"),
        info: TokenInfo {
            id,
            name: name.to_string(),
            scopes,
            created_at_ms: now,
            last_used_at_ms: None,
            expires_at_ms,
            revoked_at_ms: None,
            rotated_at_ms: None,
        },
    })
}

pub fn list_tokens(db: &SocialDb) -> Result<Vec<TokenInfo>> {
    let conn = conn(db)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLS} FROM client_tokens ORDER BY created_at_ms DESC, id"
    ))?;
    let rows = stmt.query_map([], row_to_info)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?.0);
    }
    Ok(out)
}

pub fn get_token(db: &SocialDb, id: &str) -> Result<Option<TokenInfo>> {
    Ok(get_row(&*conn(db)?, id)?.map(|(info, _)| info))
}

/// Revoke a token. Idempotent: revoking twice keeps the first revocation time.
pub fn revoke_token(db: &SocialDb, id: &str) -> Result<Option<TokenInfo>> {
    let conn = conn(db)?;
    conn.execute(
        "UPDATE client_tokens SET revoked_at_ms=?2 WHERE id=?1 AND revoked_at_ms IS NULL",
        params![id, now_ms()],
    )?;
    Ok(get_row(&conn, id)?.map(|(info, _)| info))
}

/// Replace the secret of a live token. The old secret stops working immediately;
/// name, scopes and expiry are kept.
pub fn rotate_token(db: &SocialDb, id: &str) -> Result<Option<IssuedToken>> {
    let conn = conn(db)?;
    let Some((info, _)) = get_row(&conn, id)? else {
        return Ok(None);
    };
    let now = now_ms();
    if !info.is_active(now) {
        bail!("token is revoked or expired");
    }
    let secret = new_secret();
    conn.execute(
        "UPDATE client_tokens SET secret_sha256=?2, rotated_at_ms=?3 WHERE id=?1",
        params![id, hash_secret(&secret), now],
    )?;
    let info = get_row(&conn, id)?.map(|(i, _)| i).unwrap_or(info);
    Ok(Some(IssuedToken {
        token: format!("{TOKEN_PREFIX}{id}_{secret}"),
        info,
    }))
}

/// Verify a presented token. On success, records the use (throttled).
pub fn authenticate(
    db: &SocialDb,
    token: &str,
) -> Result<std::result::Result<TokenInfo, AuthError>> {
    let Some((id, secret)) = parse_token(token) else {
        return Ok(Err(AuthError::Malformed));
    };
    let conn = conn(db)?;
    let presented = hash_secret(secret);
    // Hash a fixed value when the id is unknown so both branches cost the same.
    let (info, stored) = match get_row(&conn, id)? {
        Some(row) => row,
        None => {
            let _ = subtle::ConstantTimeEq::ct_eq(presented.as_bytes(), hash_secret("").as_bytes());
            return Ok(Err(AuthError::Unknown));
        }
    };
    if !bool::from(subtle::ConstantTimeEq::ct_eq(
        presented.as_bytes(),
        stored.as_bytes(),
    )) {
        return Ok(Err(AuthError::Unknown));
    }
    let now = now_ms();
    if info.revoked_at_ms.is_some() {
        return Ok(Err(AuthError::Revoked));
    }
    if info.expires_at_ms.is_some_and(|exp| exp <= now) {
        return Ok(Err(AuthError::Expired));
    }
    if info
        .last_used_at_ms
        .is_none_or(|t| now.saturating_sub(t) >= LAST_USED_WRITE_INTERVAL_MS)
    {
        let _ = conn.execute(
            "UPDATE client_tokens SET last_used_at_ms=?2 WHERE id=?1",
            params![info.id, now],
        );
    }
    Ok(Ok(info))
}

/// Normalize a browser origin (`scheme://host[:port]`). Rejects paths, wildcards and
/// non-HTTP(S) schemes; `http` is accepted only for loopback development origins.
pub fn normalize_origin(origin: &str) -> Option<String> {
    let origin = origin.trim().trim_end_matches('/');
    let (scheme, host) = origin.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if host.is_empty()
        || host.contains(['/', '?', '#', '@', '*', ' '])
        || host.chars().any(|c| c.is_control())
    {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let hostname = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]"))?
    } else {
        host.split(':').next()?.to_string()
    };
    let loopback = hostname == "localhost" || hostname == "127.0.0.1" || hostname == "[::1]";
    match scheme.as_str() {
        "https" => {}
        "http" if loopback => {}
        _ => return None,
    }
    // Drop default ports so `https://a.example:443` matches the browser's `https://a.example`.
    let host = match (
        scheme.as_str(),
        host.strip_suffix(":443"),
        host.strip_suffix(":80"),
    ) {
        ("https", Some(h), _) => h.to_string(),
        ("http", _, Some(h)) => h.to_string(),
        _ => host,
    };
    Some(format!("{scheme}://{host}"))
}

pub fn cors_origins(db: &SocialDb) -> Result<Vec<String>> {
    let raw = db.get_local_meta(CORS_META_KEY)?;
    Ok(raw
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default())
}

pub fn set_cors_origins(db: &SocialDb, origins: &[String]) -> Result<Vec<String>> {
    if origins.len() > MAX_CORS_ORIGINS {
        bail!("too many origins (max {MAX_CORS_ORIGINS})");
    }
    let mut out = Vec::new();
    for o in origins {
        let Some(n) = normalize_origin(o) else {
            bail!("invalid origin: {o} (use https://host[:port]; http only for localhost)");
        };
        if !out.contains(&n) {
            out.push(n);
        }
    }
    db.set_local_meta(CORS_META_KEY, &serde_json::to_string(&out)?)?;
    Ok(out)
}

/// Return the request origin when it is on the allowlist.
pub fn allowed_origin(db: &SocialDb, headers: &http::HeaderMap) -> Option<String> {
    let origin = headers.get(http::header::ORIGIN)?.to_str().ok()?;
    let normalized = normalize_origin(origin)?;
    let list = cors_origins(db).ok()?;
    list.contains(&normalized)
        .then(|| origin.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::Method;

    fn db() -> (crate::test_support::TempDir, SocialDb) {
        let dir = crate::test_support::TempDir::new("client-auth");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        (dir, db)
    }

    fn req(name: &str, scopes: &[&str]) -> CreateTokenRequest {
        CreateTokenRequest {
            name: name.into(),
            scopes: Some(scopes.iter().map(|s| s.to_string()).collect()),
            expires_in_secs: None,
        }
    }

    #[test]
    fn issued_token_authenticates_and_secret_is_not_stored() {
        let (_d, db) = db();
        let issued = create_token(&db, req("web", &["write"])).unwrap();
        assert_eq!(issued.info.scopes, vec![Scope::Read, Scope::Write]);
        let info = authenticate(&db, &issued.token).unwrap().unwrap();
        assert_eq!(info.id, issued.info.id);
        assert!(get_token(&db, &info.id)
            .unwrap()
            .unwrap()
            .last_used_at_ms
            .is_some());
        // The secret is base64url and may itself hold an underscore.
        let (_, secret) = parse_token(&issued.token).unwrap();
        let c = conn(&db).unwrap();
        let stored: String = c
            .query_row("SELECT secret_sha256 FROM client_tokens", [], |r| r.get(0))
            .unwrap();
        assert_ne!(stored, secret);
        assert!(!stored.contains(secret));
    }

    #[test]
    fn wrong_secret_revoked_and_expired_tokens_are_refused() {
        let (_d, db) = db();
        let issued = create_token(&db, req("cli", &["read"])).unwrap();
        let (id, _) = parse_token(&issued.token).unwrap();
        let forged = format!("{TOKEN_PREFIX}{id}_{}", "A".repeat(43));
        assert_eq!(authenticate(&db, &forged).unwrap(), Err(AuthError::Unknown));
        assert_eq!(
            authenticate(&db, "f3c_nope").unwrap(),
            Err(AuthError::Malformed)
        );

        revoke_token(&db, id).unwrap();
        assert_eq!(
            authenticate(&db, &issued.token).unwrap(),
            Err(AuthError::Revoked)
        );
        assert!(rotate_token(&db, id).is_err());

        let short = create_token(
            &db,
            CreateTokenRequest {
                name: "short".into(),
                scopes: None,
                expires_in_secs: Some(1),
            },
        )
        .unwrap();
        conn(&db)
            .unwrap()
            .execute(
                "UPDATE client_tokens SET expires_at_ms=1 WHERE id=?1",
                params![short.info.id],
            )
            .unwrap();
        assert_eq!(
            authenticate(&db, &short.token).unwrap(),
            Err(AuthError::Expired)
        );
    }

    #[test]
    fn rotation_invalidates_old_secret_and_keeps_metadata() {
        let (_d, db) = db();
        let issued = create_token(&db, req("phone", &["read", "write"])).unwrap();
        let rotated = rotate_token(&db, &issued.info.id).unwrap().unwrap();
        assert_ne!(rotated.token, issued.token);
        assert_eq!(rotated.info.scopes, issued.info.scopes);
        assert!(rotated.info.rotated_at_ms.is_some());
        assert_eq!(
            authenticate(&db, &issued.token).unwrap(),
            Err(AuthError::Unknown)
        );
        assert!(authenticate(&db, &rotated.token).unwrap().is_ok());
    }

    #[test]
    fn invalid_requests_are_rejected() {
        let (_d, db) = db();
        assert!(create_token(&db, req("", &["read"])).is_err());
        assert!(create_token(&db, req("x", &["admin"])).is_err());
        assert!(create_token(&db, req("x", &[])).is_err());
        assert!(create_token(
            &db,
            CreateTokenRequest {
                name: "x".into(),
                scopes: None,
                expires_in_secs: Some(0)
            }
        )
        .is_err());
        for i in 0..MAX_ACTIVE_TOKENS {
            create_token(&db, req(&format!("t{i}"), &["read"])).unwrap();
        }
        assert!(create_token(&db, req("one-too-many", &["read"])).is_err());
    }

    #[test]
    fn route_allowlist_keeps_sensitive_endpoints_internal() {
        let get = Method::GET;
        let post = Method::POST;
        let r = |m: &Method, p: &str| client_route(m, p, "alice");
        assert_eq!(
            r(&get, "/_fedi3/timeline/home"),
            Some(ClientRoute::Scoped(Scope::Read))
        );
        assert_eq!(
            r(&post, "/_fedi3/chat/send"),
            Some(ClientRoute::Scoped(Scope::Write))
        );
        assert_eq!(
            r(&post, "/users/alice/outbox"),
            Some(ClientRoute::Scoped(Scope::Write))
        );
        assert_eq!(
            r(&post, "/users/alice/media/abc/poster"),
            Some(ClientRoute::Scoped(Scope::Write))
        );
        assert_eq!(
            r(&get, "/_fedi3/chat/threads/t1"),
            Some(ClientRoute::Scoped(Scope::Read))
        );
        assert_eq!(
            r(&post, "/_fedi3/follow_requests/x/approve"),
            Some(ClientRoute::Scoped(Scope::Write))
        );
        assert_eq!(
            r(&get, "/_fedi3/client/session"),
            Some(ClientRoute::AnyToken)
        );
        assert_eq!(
            r(&get, "/_fedi3/conference/poll"),
            Some(ClientRoute::Scoped(Scope::Write))
        );
        // GET on a write resource and POST on a read resource are not client routes.
        assert_eq!(r(&get, "/_fedi3/chat/send"), None);
        assert_eq!(r(&post, "/_fedi3/timeline/home"), None);
        assert_eq!(r(&post, "/_fedi3/relays"), None);
        for p in [
            "/_fedi3/identity/export",
            "/_fedi3/identity/recovery",
            "/_fedi3/chat/snapshot",
            "/_fedi3/client/tokens",
            "/_fedi3/client/cors",
            "/_fedi3/net/metrics",
            "/_fedi3/health",
            "/_fedi3/audit/recent",
            "/_fedi3/migration/status",
            "/_fedi3/account/profile",
            "/_fedi3/timeline/",
            "/users/bob/outbox",
        ] {
            assert_eq!(r(&get, p), None, "{p}");
            assert_eq!(r(&post, p), None, "{p}");
        }
        for p in [
            "/_fedi3/power",
            "/_fedi3/notifications/claim",
            "/_fedi3/sync/initial",
            "/_fedi3/sync/legacy",
            "/_fedi3/global/ingest",
        ] {
            assert_eq!(r(&post, p), None, "{p}");
        }
    }

    #[test]
    fn origins_are_normalized_and_restricted() {
        assert_eq!(
            normalize_origin("https://App.Example/"),
            Some("https://app.example".into())
        );
        assert_eq!(
            normalize_origin("https://a.example:443"),
            Some("https://a.example".into())
        );
        assert_eq!(
            normalize_origin("https://a.example:8443"),
            Some("https://a.example:8443".into())
        );
        assert_eq!(
            normalize_origin("http://localhost:5173"),
            Some("http://localhost:5173".into())
        );
        assert_eq!(
            normalize_origin("http://[::1]:3000"),
            Some("http://[::1]:3000".into())
        );
        assert_eq!(normalize_origin("http://evil.example"), None);
        assert_eq!(normalize_origin("https://*.example"), None);
        assert_eq!(normalize_origin("https://a.example/path"), None);
        assert_eq!(normalize_origin("null"), None);
        assert_eq!(normalize_origin("file://x"), None);
    }

    #[test]
    fn cors_allowlist_round_trips() {
        let (_d, db) = db();
        let saved = set_cors_origins(
            &db,
            &["https://web.example/".into(), "https://web.example".into()],
        )
        .unwrap();
        assert_eq!(saved, vec!["https://web.example".to_string()]);
        let mut h = http::HeaderMap::new();
        h.insert(http::header::ORIGIN, "https://web.example".parse().unwrap());
        assert_eq!(
            allowed_origin(&db, &h).as_deref(),
            Some("https://web.example")
        );
        h.insert(
            http::header::ORIGIN,
            "https://other.example".parse().unwrap(),
        );
        assert_eq!(allowed_origin(&db, &h), None);
        assert!(set_cors_origins(&db, &["*".into()]).is_err());
    }

    #[test]
    fn bearer_extraction_ignores_other_schemes() {
        let mut h = http::HeaderMap::new();
        h.insert(
            http::header::AUTHORIZATION,
            "Bearer f3c_abc".parse().unwrap(),
        );
        assert_eq!(bearer_client_token(&h), Some("f3c_abc"));
        h.insert(
            http::header::AUTHORIZATION,
            "bearer   f3c_abc ".parse().unwrap(),
        );
        assert_eq!(bearer_client_token(&h), Some("f3c_abc"));
        h.insert(
            http::header::AUTHORIZATION,
            "Bearer relaytoken".parse().unwrap(),
        );
        assert_eq!(bearer_client_token(&h), None);
        h.insert(
            http::header::AUTHORIZATION,
            "Basic f3c_abc".parse().unwrap(),
        );
        assert_eq!(bearer_client_token(&h), None);
    }
}

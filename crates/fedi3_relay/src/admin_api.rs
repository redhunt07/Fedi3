/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What the administration panel and `relayctl` read and change, besides `admin.rs`.
use super::*;

const TOTAL: HeaderName = HeaderName::from_static("x-total-count");
/// Accepted requests examined to rank the servers that write here.
const INSTANCE_SAMPLE: i64 = 50_000;

type Params = Query<HashMap<String, String>>;

fn text<'a>(q: &'a HashMap<String, String>, key: &str) -> &'a str {
    q.get(key).map(|v| v.trim()).unwrap_or("")
}

fn page(q: &HashMap<String, String>, default: i64) -> (i64, i64) {
    let number = |key: &str| q.get(key).and_then(|v| v.parse::<i64>().ok());
    (
        number("limit").unwrap_or(default).clamp(1, 500),
        number("offset").unwrap_or(0).max(0),
    )
}

/// A `LIKE` pattern for statements that end in `ESCAPE '!'`.
fn containing(words: &str) -> String {
    let words = words
        .to_lowercase()
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    format!("%{words}%")
}

/// A page of rows, with the number of all of them in `X-Total-Count`.
fn rows<T: Serialize>(result: Result<(u64, Vec<T>)>) -> Response {
    match result {
        Ok((total, items)) => ([(TOTAL, total.to_string())], axum::Json(items)).into_response(),
        Err(e) => db_unavailable(&e),
    }
}

// ---- Accounts ----

#[derive(Serialize)]
pub(super) struct Account {
    username: String,
    created_at_ms: i64,
    disabled: bool,
    online: bool,
    queue_pending: i64,
    media_bytes: i64,
}

pub(super) struct AccountFilter {
    search: String,
    status: String,
    sort: String,
    online: Vec<String>,
    limit: i64,
    offset: i64,
}

impl AccountFilter {
    pub(super) async fn new(state: &AppState, q: &HashMap<String, String>) -> Self {
        let (limit, offset) = page(q, 100);
        Self {
            search: containing(text(q, "q")),
            status: text(q, "status").to_string(),
            sort: text(q, "sort").to_string(),
            online: state.tunnels.read().await.keys().cloned().collect(),
            limit,
            offset,
        }
    }
}

/// `GET /admin/users?q=&status=online|offline|disabled&sort=queue|media|name`
pub(super) fn accounts_response(result: Result<(u64, Vec<Account>)>) -> Response {
    rows(result)
}

impl Db {
    pub(super) fn admin_accounts(&self, filter: &AccountFilter) -> Result<(u64, Vec<Account>)> {
        // Only valid user names reach the statement.
        let online = filter
            .online
            .iter()
            .filter(|user| is_valid_username(user))
            .map(|user| format!("'{user}'"))
            .chain(["''".to_string()])
            .collect::<Vec<_>>()
            .join(",");
        let status = match filter.status.as_str() {
            "online" => format!(" AND u.username IN ({online})"),
            "offline" => format!(" AND u.username NOT IN ({online})"),
            "disabled" => " AND u.disabled = TRUE".to_string(),
            _ => String::new(),
        };
        let order = match filter.sort.as_str() {
            "queue" => "COALESCE(q.pending,0) DESC, u.username",
            "media" => "COALESCE(m.bytes,0) DESC, u.username",
            "name" => "u.username",
            _ => "u.created_at_ms DESC, u.username",
        };
        let found = format!("FROM users u WHERE u.username LIKE ?1 ESCAPE '!'{status}");
        let total = self.count(&format!("SELECT COUNT(*) {found}"), &[&filter.search])?;
        let items = self.query(
            &format!(
                "SELECT u.username, u.created_at_ms, u.disabled,
                   CAST(COALESCE(q.pending,0) AS BIGINT), CAST(COALESCE(m.bytes,0) AS BIGINT)
                 FROM users u
                 LEFT JOIN (SELECT s.username, COUNT(*) AS pending FROM inbox_spool s
                   LEFT JOIN inbox_spool_delivery d ON d.id=s.id
                   WHERE d.delivered_at_ms IS NULL GROUP BY s.username) q ON q.username=u.username
                 LEFT JOIN (SELECT username, SUM(size) AS bytes FROM media_items
                   GROUP BY username) m ON m.username=u.username
                 WHERE u.username LIKE ?1 ESCAPE '!'{status}
                 ORDER BY {order} LIMIT ?2 OFFSET ?3"
            ),
            &[&filter.search, &filter.limit, &filter.offset],
            |r| {
                let username: String = r.get(0)?;
                Ok(Account {
                    online: filter.online.contains(&username),
                    username,
                    created_at_ms: r.get(1)?,
                    disabled: r.get(2)?,
                    queue_pending: r.get(3)?,
                    media_bytes: r.get(4)?,
                })
            },
        )?;
        Ok((total, items))
    }

    pub(super) fn admin_media_usage(&self, user: &str) -> Result<(i64, i64)> {
        self.query_one(
            "SELECT COUNT(*), CAST(COALESCE(SUM(size),0) AS BIGINT) FROM media_items WHERE username=?1",
            &[&user],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }
}

#[derive(Deserialize)]
pub(super) struct NewAccount {
    username: String,
}

/// `POST /admin/users`: the token is chosen here and shown only in this answer.
pub(super) async fn create_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<NewAccount>,
) -> Response {
    let user = req.username.trim().to_string();
    let audit = match admin_guard(&state, &peer, &headers, "admin_create_user", Some(&user)).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid username").into_response();
    }
    let token = generate_token();
    let (name, secret) = (user.clone(), token.clone());
    match state.db.run(move |db| db.create_user(&name, &secret)).await {
        Ok(true) => {
            audit
                .done(&state, "admin_create_user", Some(&user), None)
                .await;
            let body = serde_json::json!({ "username": user, "token": token });
            (StatusCode::CREATED, axum::Json(body)).into_response()
        }
        Ok(false) => (StatusCode::CONFLICT, "username already taken").into_response(),
        Err(e) => db_unavailable(&e),
    }
}

/// `POST /admin/users/:user/disconnect`: the devices connect again by themselves.
pub(super) async fn disconnect_user(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
) -> Response {
    let action = "admin_disconnect_user";
    let audit = match admin_guard(&state, &peer, &headers, action, Some(&user)).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    if !state.tunnels.read().await.contains_key(&user) {
        return (StatusCode::NOT_FOUND, "user not connected").into_response();
    }
    disconnect_user_tunnels(&state, &user).await;
    audit.done(&state, action, Some(&user), None).await;
    (StatusCode::OK, "ok").into_response()
}

/// Devices connected now, for the details of an account.
pub(super) async fn connection_of(state: &AppState, user: &str) -> serde_json::Value {
    let connections = state
        .tunnel_connections
        .read()
        .await
        .values()
        .filter(|t| t.user == user && !t.closed.is_cancelled())
        .count();
    let hello = state.peer_hello.read().await.get(user).cloned();
    serde_json::json!({
        "connections": connections,
        "core_version": hello.as_ref().map(|h| h.core_version.clone()),
        "peer_id": hello.and_then(|h| h.p2p).and_then(|p| p.peer_id),
    })
}

// ---- Waiting deliveries ----

#[derive(Serialize)]
struct Queue {
    username: String,
    online: bool,
    pending: i64,
    bytes: i64,
    oldest_ms: i64,
    attempts: i64,
    last_attempt_ms: Option<i64>,
}

#[derive(Serialize)]
pub(super) struct QueueError {
    username: String,
    status: Option<i64>,
    error: Option<String>,
    count: i64,
}

/// `GET /admin/queues`
pub(super) async fn queues(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_queues", None).await {
        return resp;
    }
    let online: Vec<String> = state.tunnels.read().await.keys().cloned().collect();
    let found = state
        .db
        .run(move |db| Ok((db.admin_queues(&online)?, db.admin_queue_errors("")?)))
        .await;
    match found {
        Ok((queues, errors)) => axum::Json(serde_json::json!({
            "max_rows": state.cfg.spool_max_rows_per_user,
            "max_bytes": state.cfg.spool_max_bytes_per_user,
            "queues": queues,
            "errors": errors,
        }))
        .into_response(),
        Err(e) => db_unavailable(&e),
    }
}

/// `POST /admin/users/:user/queue/retry`: everything that waits is due now. The devices
/// take it when they ask, so nothing is lost and nothing is deleted.
pub(super) async fn retry_queue(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
) -> Response {
    let action = "admin_retry_queue";
    let audit = match admin_guard(&state, &peer, &headers, action, Some(&user)).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let name = user.clone();
    match state.db.run(move |db| db.admin_retry_queue(&name)).await {
        Ok(rearmed) => {
            let detail = rearmed.to_string();
            audit.done(&state, action, Some(&user), Some(&detail)).await;
            axum::Json(serde_json::json!({ "rearmed": rearmed })).into_response()
        }
        Err(e) => db_unavailable(&e),
    }
}

impl Db {
    fn admin_queues(&self, online: &[String]) -> Result<Vec<Queue>> {
        self.query(
            "SELECT s.username, COUNT(*), CAST(SUM(s.body_len) AS BIGINT), MIN(s.created_at_ms),
               CAST(COALESCE(MAX(d.attempts),0) AS BIGINT), MAX(d.last_attempt_ms)
             FROM inbox_spool s LEFT JOIN inbox_spool_delivery d ON d.id=s.id
             WHERE d.delivered_at_ms IS NULL
             GROUP BY s.username ORDER BY 2 DESC, 1 LIMIT 200",
            &[],
            |r| {
                let username: String = r.get(0)?;
                Ok(Queue {
                    online: online.contains(&username),
                    username,
                    pending: r.get(1)?,
                    bytes: r.get(2)?,
                    oldest_ms: r.get(3)?,
                    attempts: r.get(4)?,
                    last_attempt_ms: r.get(5)?,
                })
            },
        )
    }

    /// Why deliveries fail, for one account or, with an empty name, for all.
    pub(super) fn admin_queue_errors(&self, user: &str) -> Result<Vec<QueueError>> {
        self.query(
            "SELECT s.username, d.last_status, d.last_error, COUNT(*)
             FROM inbox_spool s JOIN inbox_spool_delivery d ON d.id=s.id
             WHERE d.delivered_at_ms IS NULL AND d.attempts > 0
               AND (d.last_error IS NOT NULL OR d.last_status IS NOT NULL)
               AND (CAST(?1 AS TEXT) = '' OR s.username = CAST(?1 AS TEXT))
             GROUP BY s.username, d.last_status, d.last_error
             ORDER BY 4 DESC, 1 LIMIT 100",
            &[&user],
            |r| {
                Ok(QueueError {
                    username: r.get(0)?,
                    status: r.get(1)?,
                    error: r.get(2)?,
                    count: r.get(3)?,
                })
            },
        )
    }

    fn admin_retry_queue(&self, user: &str) -> Result<u64> {
        self.execute(
            "UPDATE inbox_spool_delivery SET next_attempt_ms=0
             WHERE delivered_at_ms IS NULL AND next_attempt_ms > 0
               AND id IN (SELECT id FROM inbox_spool WHERE username=?1)",
            &[&user],
        )
    }
}

// ---- Media ----

#[derive(Serialize)]
struct Media {
    id: String,
    username: String,
    media_type: String,
    size: i64,
    created_at_ms: i64,
    url: String,
}

/// `GET /admin/media?user=&sort=size`
pub(super) async fn list_media(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Params,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_media", None).await {
        return resp;
    }
    let base = relay_self_base(&state.cfg);
    rows(state.db.run(move |db| db.admin_media(&q, &base)).await)
}

/// `DELETE /admin/media/:user/:id`
pub(super) async fn delete_media(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((user, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let action = "admin_delete_media";
    let audit = match admin_guard(&state, &peer, &headers, action, Some(&user)).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let item = match state.db.get_media_item(&user, &id).await {
        Ok(Some(item)) => item,
        Ok(None) => return (StatusCode::NOT_FOUND, "not found").into_response(),
        Err(e) => return db_unavailable(&e),
    };
    if item.backend != state.media_cfg.backend {
        return (
            StatusCode::CONFLICT,
            "the file is on another media backend, or its upload has not finished",
        )
            .into_response();
    }
    if let Err(e) = delete_media_blobs(&state, &item.storage_key).await {
        return (StatusCode::BAD_GATEWAY, format!("delete failed: {e:#}")).into_response();
    }
    if let Err(e) = state.db.delete_media_item(&user, &id).await {
        return db_unavailable(&e);
    }
    audit.done(&state, action, Some(&user), Some(&id)).await;
    (StatusCode::OK, "deleted").into_response()
}

impl Db {
    fn admin_media(&self, q: &HashMap<String, String>, base: &str) -> Result<(u64, Vec<Media>)> {
        let user = text(q, "user");
        let (limit, offset) = page(q, 50);
        let order = match text(q, "sort") {
            "size" => "size DESC, id",
            _ => "created_at_ms DESC, id",
        };
        const FOUND: &str =
            "FROM media_items WHERE (CAST(?1 AS TEXT) = '' OR username = CAST(?1 AS TEXT))";
        let total = self.count(&format!("SELECT COUNT(*) {FOUND}"), &[&user])?;
        let items = self.query(
            &format!(
                "SELECT id, username, media_type, size, created_at_ms {FOUND}
                 ORDER BY {order} LIMIT ?2 OFFSET ?3"
            ),
            &[&user, &limit, &offset],
            |r| {
                let (id, username): (String, String) = (r.get(0)?, r.get(1)?);
                Ok(Media {
                    url: format!("{base}/users/{username}/media/{id}"),
                    id,
                    username,
                    media_type: r.get(2)?,
                    size: r.get(3)?,
                    created_at_ms: r.get(4)?,
                })
            },
        )?;
        Ok((total, items))
    }
}

// ---- Posts of the search index ----

#[derive(Serialize)]
struct Post {
    id: String,
    actor: Option<String>,
    text: String,
    published_ms: i64,
}

/// `GET /admin/notes?q=&actor=`
pub(super) async fn list_notes(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Params,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_notes", None).await {
        return resp;
    }
    rows(state.db.run(move |db| db.admin_notes(&q)).await)
}

/// `DELETE /admin/notes?id=`: removes a post from search and timelines of this relay, and
/// keeps it from coming back. The copy on the device of its author stays.
pub(super) async fn delete_note(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Params,
) -> Response {
    let action = "admin_delete_note";
    let audit = match admin_guard(&state, &peer, &headers, action, None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let id = text(&q, "id").to_string();
    if id.is_empty() {
        return (StatusCode::BAD_REQUEST, "missing id").into_response();
    }
    match note_visibility::remove_notes(&state, vec![id.clone()], true).await {
        Ok(0) => (StatusCode::NOT_FOUND, "not found").into_response(),
        Ok(_) => {
            audit.done(&state, action, None, Some(&id)).await;
            (StatusCode::OK, "deleted").into_response()
        }
        Err(e) => db_unavailable(&e),
    }
}

impl Db {
    fn admin_notes(&self, q: &HashMap<String, String>) -> Result<(u64, Vec<Post>)> {
        let words = containing(text(q, "q"));
        let actor = text(q, "actor").trim_end_matches('/');
        let (limit, offset) = page(q, 50);
        const FOUND: &str = "FROM relay_notes
             WHERE (lower(content_text) LIKE ?1 ESCAPE '!' OR lower(note_id) LIKE ?1 ESCAPE '!')
               AND (CAST(?2 AS TEXT) = '' OR actor_id = CAST(?2 AS TEXT))";
        let total = self.count(&format!("SELECT COUNT(*) {FOUND}"), &[&words, &actor])?;
        let items = self.query(
            &format!(
                "SELECT note_id, actor_id, content_text, COALESCE(published_ms, created_at_ms)
                 {FOUND} ORDER BY 4 DESC, note_id LIMIT ?3 OFFSET ?4"
            ),
            &[&words, &actor, &limit, &offset],
            |r| {
                Ok(Post {
                    id: r.get(0)?,
                    actor: r.get(1)?,
                    text: r.get::<String>(2)?.chars().take(500).collect(),
                    published_ms: r.get(3)?,
                })
            },
        )?;
        Ok((total, items))
    }
}

/// `POST /admin/reindex`
pub(super) async fn reindex(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let audit = match admin_guard(&state, &peer, &headers, "admin_reindex", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    audit.done(&state, "admin_reindex", None, None).await;
    start_reindex(&state);
    (StatusCode::ACCEPTED, "reindex started").into_response()
}

// ---- Other servers ----

#[derive(Serialize)]
struct Instance {
    domain: String,
    activities: u64,
    last_ms: i64,
    blocked: bool,
}

/// `GET /admin/federation`: the relays of the mesh and the servers that write most.
pub(super) async fn federation(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_federation", None).await {
        return resp;
    }
    let found = state
        .db
        .run(|db| {
            Ok((
                db.admin_instances()?,
                db.list_peers()?,
                db.list_relays(500)?,
            ))
        })
        .await;
    let (instances, peers, relays) = match found {
        Ok(found) => found,
        Err(e) => return db_unavailable(&e),
    };
    let own = relay_self_base(&state.cfg);
    let clean = |url: &str| url.trim_end_matches('/').to_string();
    let added: HashMap<String, Option<i64>> = peers
        .into_iter()
        .map(|(url, seen)| (clean(&url), seen))
        .collect();
    let seeds: Vec<String> = state.cfg.seed_relays.iter().map(|url| clean(url)).collect();
    let mut known: std::collections::BTreeMap<String, serde_json::Value> = relays
        .into_iter()
        .filter(|(url, ..)| clean(url) != own)
        .map(|(url, _, seen, telemetry, _)| {
            let telemetry: Option<RelayTelemetry> =
                telemetry.and_then(|t| serde_json::from_str(&t).ok());
            let row = relay_row(
                &state,
                telemetry.as_ref().map(|_| seen),
                telemetry.map(|t| (t.online_users, t.total_users)),
            );
            (clean(&url), row)
        })
        .collect();
    for (url, seen) in &added {
        known
            .entry(url.clone())
            .or_insert_with(|| relay_row(&state, *seen, None));
    }
    let relays: Vec<_> = known
        .into_iter()
        .map(|(url, mut row)| {
            row["added"] = added.contains_key(&url).into();
            row["seed"] = seeds.contains(&url).into();
            row["url"] = url.into();
            row
        })
        .collect();
    axum::Json(serde_json::json!({
        "relays": relays,
        "instances": instances,
        "window_secs": state.cfg.inbox_dedupe_ttl_secs,
    }))
    .into_response()
}

/// The same rule as the public live page.
fn relay_is_online(state: &AppState, seen_ms: i64) -> bool {
    let window = state.cfg.peer_sync_secs.saturating_mul(3).max(300) as i64 * 1000;
    seen_ms > 0 && seen_ms >= now_ms() - window
}

fn relay_row(state: &AppState, seen: Option<i64>, users: Option<(u64, u64)>) -> serde_json::Value {
    serde_json::json!({
        "last_seen_ms": seen,
        "online": seen.is_some_and(|seen| relay_is_online(state, seen)),
        "online_users": users.map(|u| u.0),
        "total_users": users.map(|u| u.1),
    })
}

impl Db {
    /// Counts the accepted activities still remembered to discard repetitions.
    fn admin_instances(&self) -> Result<Vec<Instance>> {
        let seen: Vec<(String, i64)> = self.query(
            "SELECT activity_id, MAX(created_at_ms) FROM inbox_dedupe
             GROUP BY activity_id ORDER BY 2 DESC LIMIT ?1",
            &[&INSTANCE_SAMPLE],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let now = now_ms();
        let blocked: Vec<String> = self
            .list_relay_blocks()?
            .into_iter()
            .filter(|b| b.kind == "domain" && b.expires_at_ms.is_none_or(|e| e > now))
            .map(|b| b.value)
            .collect();
        let mut domains: HashMap<String, (u64, i64)> = HashMap::new();
        for (id, at) in seen {
            if let Some(host) = origin_host(&id) {
                let entry = domains.entry(host).or_default();
                entry.0 += 1;
                entry.1 = entry.1.max(at);
            }
        }
        let mut instances: Vec<Instance> = domains
            .into_iter()
            .map(|(domain, (activities, last_ms))| Instance {
                blocked: blocked
                    .iter()
                    .any(|b| *b == domain || domain.ends_with(&format!(".{b}"))),
                domain,
                activities,
                last_ms,
            })
            .collect();
        instances.sort_by(|a, b| (b.activities, &a.domain).cmp(&(a.activities, &b.domain)));
        instances.truncate(200);
        Ok(instances)
    }
}

// ---- Log of what administrators did ----

/// Reads, which the panel makes all the time and which change nothing.
const CHANGES_ONLY: &str =
    "action NOT LIKE 'admin!_list!_%' ESCAPE '!' AND action NOT LIKE 'admin!_get!_%' ESCAPE '!'
     AND action NOT LIKE 'admin!_metrics!_%' ESCAPE '!' AND action <> 'admin_audit_list'";

#[derive(Serialize)]
pub(super) struct Change {
    id: i64,
    action: String,
    username: Option<String>,
    ip: Option<String>,
    ok: bool,
    detail: Option<String>,
    created_at_ms: i64,
    user_agent: Option<String>,
}

/// `GET /admin/audit?changes=true`
pub(super) async fn changes(state: &AppState, limit: u32, offset: u32) -> Response {
    rows(
        state
            .db
            .run(move |db| db.admin_changes(limit.into(), offset.into()))
            .await,
    )
}

impl Db {
    fn admin_changes(&self, limit: i64, offset: i64) -> Result<(u64, Vec<Change>)> {
        let total = self.count(
            &format!("SELECT COUNT(*) FROM admin_audit WHERE {CHANGES_ONLY}"),
            &[],
        )?;
        let items = self.query(
            &format!(
                "SELECT id, action, username, ip, ok, detail, created_at_ms, user_agent
                 FROM admin_audit WHERE {CHANGES_ONLY}
                 ORDER BY created_at_ms DESC, id DESC LIMIT ?1 OFFSET ?2"
            ),
            &[&limit, &offset],
            |r| {
                Ok(Change {
                    id: r.get(0)?,
                    action: r.get(1)?,
                    username: r.get(2)?,
                    ip: r.get(3)?,
                    ok: r.get(4)?,
                    detail: r.get(5)?,
                    created_at_ms: r.get(6)?,
                    user_agent: r.get(7)?,
                })
            },
        )?;
        Ok((total, items))
    }
}

// ---- Overview ----

struct Totals {
    values: Vec<(&'static str, u64)>,
    disabled: u64,
    new_week: u64,
    open_reports: u64,
    blocks: usize,
    db_bytes: u64,
    relays: Vec<i64>,
}

/// `GET /admin/overview`
pub(super) async fn overview(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_get_overview", None).await {
        return resp;
    }
    let own = relay_self_base(&state.cfg);
    let totals = match state.db.run(move |db| db.admin_totals(&own)).await {
        Ok(totals) => totals,
        Err(e) => return db_unavailable(&e),
    };
    let disk = disk_space(&state).await;
    let online_relays = totals
        .relays
        .iter()
        .filter(|seen| relay_is_online(&state, **seen))
        .count();
    axum::Json(serde_json::json!({
        "url": relay_self_base(&state.cfg),
        "version": env!("CARGO_PKG_VERSION"),
        "time_ms": now_ms(),
        "uptime_secs": STARTED_AT.get().map(|at| at.elapsed().as_secs()).unwrap_or(0),
        "registrations_open": state.cfg.allow_self_register.get(),
        "db_driver": admin_settings::driver_name(state.cfg.db_driver),
        "media_backend": state.cfg.media_backend,
        "online_users": state.tunnels.read().await.len(),
        "online_devices": online_peer_sessions(&*state.peer_sessions.read().await, now_ms()).len(),
        "totals": totals.values.into_iter().map(|(k, v)| (k.to_string(), v.into()))
            .collect::<serde_json::Map<_, _>>(),
        "disabled_users": totals.disabled,
        "new_users_7d": totals.new_week,
        "open_reports": totals.open_reports,
        "blocks": totals.blocks,
        "relays": { "online": online_relays, "total": totals.relays.len() },
        "since_start": admin_stats::counters(),
        "system": {
            "memory_bytes": admin_stats::memory_bytes(),
            "db_bytes": totals.db_bytes,
            "disk_free_bytes": disk.map(|d| d.0),
            "disk_total_bytes": disk.map(|d| d.1),
        },
    }))
    .into_response()
}

impl Db {
    fn admin_totals(&self, own: &str) -> Result<Totals> {
        let week_ago = now_ms() - 7 * 86_400_000;
        let db_bytes = match self.driver {
            DbDriver::Sqlite => std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0),
            DbDriver::Postgres => self.count("SELECT pg_database_size(current_database())", &[])?,
        };
        Ok(Totals {
            values: self.stats_totals()?,
            disabled: self.count("SELECT COUNT(*) FROM users WHERE disabled = TRUE", &[])?,
            new_week: self.count(
                "SELECT COUNT(*) FROM users WHERE created_at_ms >= ?1",
                &[&week_ago],
            )?,
            open_reports: self.count(
                "SELECT COUNT(*) FROM reports WHERE resolved_at_ms IS NULL",
                &[],
            )?,
            blocks: self.list_relay_blocks()?.len(),
            db_bytes,
            relays: self
                .list_relays(500)?
                .into_iter()
                .filter(|(url, _, _, telemetry, _)| {
                    url.trim_end_matches('/') != own && telemetry.is_some()
                })
                .map(|(_, _, seen, _, _)| seen)
                .collect(),
        })
    }
}

/// Free and total bytes of the disk of the media, or of the SQLite database.
async fn disk_space(state: &AppState) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        let dir = if state.cfg.media_backend == "local" {
            state.cfg.media_dir.clone()
        } else {
            PathBuf::from(".")
        };
        tokio::task::spawn_blocking(move || {
            let disk = rustix::fs::statvfs(&dir).ok()?;
            Some((disk.f_bavail * disk.f_frsize, disk.f_blocks * disk.f_frsize))
        })
        .await
        .ok()?
    }
    #[cfg(not(unix))]
    {
        let _ = state;
        None
    }
}

// ---- Diagnosis ----

#[derive(Serialize)]
struct Check {
    id: &'static str,
    /// `ok`, `info` (not used), `warn` or `fail`.
    status: &'static str,
    title: String,
    detail: String,
}

struct Checks {
    italian: bool,
    list: Vec<Check>,
}

impl Checks {
    /// Texts are in English and Italian.
    fn add(
        &mut self,
        id: &'static str,
        status: &'static str,
        title: (&str, &str),
        detail: (String, String),
    ) {
        self.list.push(Check {
            id,
            status,
            title: if self.italian { title.1 } else { title.0 }.to_string(),
            detail: if self.italian { detail.1 } else { detail.0 },
        });
    }
}

fn both(english: impl Into<String>, italian: impl Into<String>) -> (String, String) {
    (english.into(), italian.into())
}

async fn in_time<T>(check: impl Future<Output = Result<T>>) -> Result<(T, u128)> {
    let started = Instant::now();
    let value = tokio::time::timeout(Duration::from_secs(5), check)
        .await
        .map_err(|_| anyhow::anyhow!("no answer in 5 seconds"))??;
    Ok((value, started.elapsed().as_millis()))
}

/// `GET /admin/diagnostics?lang=it`
pub(super) async fn diagnostics(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Params,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_get_diagnostics", None).await {
        return resp;
    }
    let mut checks = Checks {
        italian: text(&q, "lang") == "it",
        list: Vec::new(),
    };
    check_storage(&state, &mut checks).await;
    check_services(&state, &mut checks).await;
    check_address(&state, &mut checks).await;
    check_deliveries(&state, &mut checks).await;
    axum::Json(serde_json::json!({ "checks": checks.list })).into_response()
}

async fn check_storage(state: &AppState, checks: &mut Checks) {
    let title = ("Database", "Database");
    match in_time(state.db.health_check()).await {
        Ok((_, ms)) if ms > 250 => checks.add(
            "database",
            "warn",
            title,
            both(
                format!("Slow: it answers in {ms} ms. Check the disk and the load of the server."),
                format!("Lento: risponde in {ms} ms. Controlla il disco e il carico del server."),
            ),
        ),
        Ok((_, ms)) => checks.add(
            "database",
            "ok",
            title,
            both(
                format!("Answers in {ms} ms."),
                format!("Risponde in {ms} ms."),
            ),
        ),
        Err(e) => checks.add(
            "database",
            "fail",
            title,
            both(
                format!("Not available: {e:#}"),
                format!("Non disponibile: {e:#}"),
            ),
        ),
    }

    let backend = &state.cfg.media_backend;
    match in_time(state.media_backend.health_check()).await {
        Ok(_) => checks.add(
            "media",
            "ok",
            ("Media storage", "Archivio dei media"),
            both(
                format!("{backend}: available."),
                format!("{backend}: disponibile."),
            ),
        ),
        Err(e) => checks.add(
            "media",
            "fail",
            ("Media storage", "Archivio dei media"),
            both(
                format!("{backend}: pictures and videos cannot be uploaded. {e:#}"),
                format!("{backend}: foto e video non si possono caricare. {e:#}"),
            ),
        ),
    }

    if let Some((free, total)) = disk_space(state).await.filter(|(_, total)| *total > 0) {
        let percent = free * 100 / total;
        let gib = free as f64 / (1u64 << 30) as f64;
        let status = match percent {
            0..=4 => "fail",
            5..=14 => "warn",
            _ => "ok",
        };
        checks.add(
            "disk",
            status,
            ("Free disk space", "Spazio libero sul disco"),
            both(
                format!("{gib:.1} GiB, {percent}%."),
                format!("{gib:.1} GiB, {percent}%."),
            ),
        );
    }
}

async fn check_services(state: &AppState, checks: &mut Checks) {
    let title = ("Request limits", "Limiti delle richieste");
    let ping = match state.limiter.redis_handle() {
        // Since the rate limiter moved to a connection manager, the handle is an owned,
        // cloneable connection that needs no lock.
        Some(mut redis) => Some(
            in_time(async move {
                redis::cmd("PING")
                    .query_async::<String>(&mut redis)
                    .await
                    .map_err(anyhow::Error::from)
            })
            .await,
        ),
        None => None,
    };
    match (ping, &state.cfg.redis_url) {
        (Some(Ok((_, ms))), _) => checks.add(
            "redis",
            "ok",
            title,
            both(
                format!("Shared through Redis, which answers in {ms} ms."),
                format!("Condivisi con Redis, che risponde in {ms} ms."),
            ),
        ),
        (Some(Err(_)), _) | (None, Some(_)) => checks.add(
            "redis",
            "warn",
            title,
            both(
                "Redis is configured but does not answer: the limits are only in memory.",
                "Redis è configurato ma non risponde: i limiti sono solo in memoria.",
            ),
        ),
        (None, None) => checks.add(
            "redis",
            "info",
            title,
            both(
                "In memory. Enough for a single relay process.",
                "In memoria. Bastano per un solo processo del relay.",
            ),
        ),
    }

    let title = ("Search", "Ricerca");
    if state.cfg.search_backend != "meili" {
        checks.add(
            "search",
            "ok",
            title,
            both("Uses the database.", "Usa il database."),
        );
    } else {
        let healthy = match state.search.as_ref() {
            Some(search) => in_time(search.is_healthy()).await.is_ok(),
            None => false,
        };
        if healthy {
            checks.add(
                "search",
                "ok",
                title,
                both("Meilisearch answers.", "Meilisearch risponde."),
            );
        } else {
            checks.add(
                "search",
                "warn",
                title,
                both(
                    "Meilisearch does not answer. Check its container and FEDI3_RELAY_MEILI_API_KEY.",
                    "Meilisearch non risponde. Controlla il suo container e FEDI3_RELAY_MEILI_API_KEY.",
                ),
            );
        }
    }

    let optional = [
        (
            "push",
            !push::providers().is_empty(),
            ("Mobile notifications", "Notifiche sui telefoni"),
            both(
                "Push is turned off: a phone gets its notifications only while the app keeps running.",
                "Il push è disattivato: un telefono riceve le notifiche solo finché l'app resta in funzione.",
            ),
        ),
        (
            "turn",
            operations::turn_is_configured(&state.cfg),
            ("Calls (TURN)", "Chiamate (TURN)"),
            both(
                "No TURN server: calls between some networks do not connect.",
                "Nessun server TURN: tra alcune reti le chiamate non si collegano.",
            ),
        ),
        (
            "p2p",
            state.cfg.p2p_infra_peer_id.is_some(),
            ("P2P service", "Servizio P2P"),
            both(
                "Peer id unknown: check the p2p_infra container.",
                "Peer id sconosciuto: controlla il container p2p_infra.",
            ),
        ),
    ];
    for (id, configured, title, missing) in optional {
        if configured {
            checks.add(id, "ok", title, both("Configured.", "Configurato."));
        } else {
            checks.add(id, "info", title, missing);
        }
    }
}

async fn check_address(state: &AppState, checks: &mut Checks) {
    let title = ("Public address", "Indirizzo pubblico");
    match &state.cfg.public_url {
        None => checks.add(
            "public_url",
            "fail",
            title,
            both(
                "FEDI3_RELAY_PUBLIC_URL is missing: other servers cannot reach the accounts.",
                "Manca FEDI3_RELAY_PUBLIC_URL: gli altri server non raggiungono gli account.",
            ),
        ),
        Some(url) if !url.starts_with("https://") => checks.add(
            "public_url",
            "warn",
            title,
            both(
                format!("{url} has no HTTPS: the fediverse and the app expect it."),
                format!("{url} è senza HTTPS: il fediverso e l'app lo richiedono."),
            ),
        ),
        Some(url) => {
            let probe = async {
                let resp = state.http.get(format!("{url}/healthz")).send().await?;
                resp.error_for_status()?;
                Ok(())
            };
            match in_time(probe).await {
                Ok((_, ms)) => checks.add(
                    "public_url",
                    "ok",
                    title,
                    both(
                        format!("{url} answers in {ms} ms."),
                        format!("{url} risponde in {ms} ms."),
                    ),
                ),
                Err(_) => checks.add(
                    "public_url",
                    "warn",
                    title,
                    both(
                        format!("The relay cannot reach itself at {url}. Some routers prevent it: try from another network."),
                        format!("Il relay non raggiunge sé stesso su {url}. Alcuni router lo impediscono: prova da un'altra rete."),
                    ),
                ),
            }
        }
    }

    let title = ("Registrations", "Registrazioni");
    if state.cfg.allow_self_register.get() {
        checks.add(
            "registrations",
            "info",
            title,
            both(
                "Open: anyone can create an account.",
                "Aperte: chiunque può creare un account.",
            ),
        );
    } else {
        checks.add(
            "registrations",
            "ok",
            title,
            both(
                "Closed: only an administrator creates accounts.",
                "Chiuse: solo un amministratore crea gli account.",
            ),
        );
    }
}

async fn check_deliveries(state: &AppState, checks: &mut Checks) {
    let title = ("Delivery queues", "Code di consegna");
    match state.db.run(|db| db.admin_queues(&[])).await {
        Err(e) => checks.add(
            "queues",
            "fail",
            title,
            both(format!("{e:#}"), format!("{e:#}")),
        ),
        Ok(queues) => {
            let rows = state.cfg.spool_max_rows_per_user as u64;
            let bytes = state.cfg.spool_max_bytes_per_user;
            // Percent of the limit that is closer.
            let filled = |queue: &Queue| {
                let part = |used: i64, max: u64| match max {
                    0 => 0,
                    max => (used.max(0) as u64).saturating_mul(100) / max,
                };
                part(queue.pending, rows).max(part(queue.bytes, bytes))
            };
            let full: Vec<String> = queues
                .iter()
                .filter(|queue| filled(queue) >= 80)
                .map(|queue| format!("{} ({}%)", queue.username, filled(queue).min(100)))
                .collect();
            if full.is_empty() {
                let pending: i64 = queues.iter().map(|queue| queue.pending).sum();
                checks.add(
                    "queues",
                    "ok",
                    title,
                    both(
                        format!("{pending} messages wait for {} accounts.", queues.len()),
                        format!("{pending} messaggi in attesa per {} account.", queues.len()),
                    ),
                );
            } else {
                let names = full.join(", ");
                let status = if queues.iter().any(|queue| filled(queue) >= 100) {
                    "fail"
                } else {
                    "warn"
                };
                checks.add(
                    "queues",
                    status,
                    title,
                    both(
                        format!("Almost full or full: {names}. A full queue refuses new messages until the device of that account connects."),
                        format!("Quasi piene o piene: {names}. Una coda piena rifiuta i nuovi messaggi finché il dispositivo di quell'account non si collega."),
                    ),
                );
            }
        }
    }

    let errors = admin_logs::errors_since(now_ms() - 3_600_000);
    let title = ("Errors in the last hour", "Errori nell'ultima ora");
    if errors == 0 {
        checks.add("errors", "ok", title, both("None.", "Nessuno."));
    } else {
        checks.add(
            "errors",
            "warn",
            title,
            both(
                format!("{errors}. Read them in the logs."),
                format!("{errors}. Leggili nei log."),
            ),
        );
    }
}

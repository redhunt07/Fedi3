/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reports sent by the users of this relay to its administrators.
use super::*;

const MAX_TARGET_BYTES: usize = 2048;
const MAX_COMMENT_CHARS: usize = 2000;
const MAX_OBJECTS: usize = 20;
/// Open reports kept per reporter: a flood cannot hide the others.
const MAX_OPEN_PER_REPORTER: i64 = 50;

#[derive(Debug, Clone, serde::Serialize)]
pub(super) struct Report {
    id: String,
    created_at_ms: i64,
    reporter: String,
    target: String,
    objects: Vec<String>,
    comment: String,
    resolved_at_ms: Option<i64>,
}

#[derive(serde::Deserialize)]
pub(super) struct ReportReq {
    target: String,
    #[serde(default)]
    objects: Vec<String>,
    #[serde(default)]
    comment: String,
}

fn is_web_url(value: &str) -> bool {
    value.len() <= MAX_TARGET_BYTES
        && (value.starts_with("https://") || value.starts_with("http://"))
}

/// `POST /_fedi3/relay/reports/:user`, authenticated with the user's relay token.
pub(super) async fn create(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<ReportReq>,
) -> Response {
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "report",
            state.cfg.rate_limit_register_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    let token = headers
        .get("x-fedi3-relay-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if token.is_empty()
        || !state
            .db
            .user_token_matches(&user, token)
            .await
            .unwrap_or(false)
    {
        return (StatusCode::UNAUTHORIZED, "invalid relay token").into_response();
    }
    let target = req.target.trim().trim_end_matches('/').to_string();
    if !is_web_url(&target) {
        return (StatusCode::BAD_REQUEST, "invalid target").into_response();
    }
    let report = Report {
        id: receipts::random_nonce(),
        created_at_ms: now_ms(),
        reporter: user,
        target,
        objects: req
            .objects
            .into_iter()
            .filter(|o| is_web_url(o))
            .take(MAX_OBJECTS)
            .collect(),
        comment: req.comment.trim().chars().take(MAX_COMMENT_CHARS).collect(),
        resolved_at_ms: None,
    };
    match state.db.run(move |db| db.insert_report(&report)).await {
        Ok(true) => (StatusCode::OK, "ok").into_response(),
        Ok(false) => (StatusCode::TOO_MANY_REQUESTS, "too many open reports").into_response(),
        Err(e) => {
            error!("report not stored: {e:#}");
            (StatusCode::INTERNAL_SERVER_ERROR, "report not stored").into_response()
        }
    }
}

/// `GET /admin/reports?resolved=true`
pub(super) async fn admin_list(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_reports", None).await {
        return resp.into_response();
    }
    let resolved = q.get("resolved").is_some_and(|v| v == "true");
    match state.db.run(move |db| db.list_reports(resolved)).await {
        Ok(reports) => axum::Json(serde_json::json!({ "reports": reports })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

/// `POST /admin/reports/:id/resolve`
pub(super) async fn admin_resolve(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_resolve_report", None).await {
        return resp.into_response();
    }
    match state.db.run(move |db| db.resolve_report(&id)).await {
        Ok(true) => (StatusCode::OK, "ok").into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "report not found").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    }
}

impl Db {
    /// Returns `false` when the reporter already has too many open reports.
    fn insert_report(&self, report: &Report) -> Result<bool> {
        let objects = serde_json::to_string(&report.objects)?;
        let changed = match self.driver {
            DbDriver::Sqlite => self.open_sqlite_conn()?.execute(
                "INSERT INTO reports(id,created_at_ms,reporter,target,objects_json,comment)
                 SELECT ?1,?2,?3,?4,?5,?6
                 WHERE (SELECT COUNT(*) FROM reports WHERE reporter=?3 AND resolved_at_ms IS NULL) < ?7",
                params![
                    report.id,
                    report.created_at_ms,
                    report.reporter,
                    report.target,
                    objects,
                    report.comment,
                    MAX_OPEN_PER_REPORTER
                ],
            )? as u64,
            DbDriver::Postgres => self.open_pg_conn()?.execute(
                "INSERT INTO reports(id,created_at_ms,reporter,target,objects_json,comment)
                 SELECT $1::TEXT,$2::BIGINT,$3::TEXT,$4::TEXT,$5::TEXT,$6::TEXT
                 WHERE (SELECT COUNT(*) FROM reports WHERE reporter=$3::TEXT AND resolved_at_ms IS NULL) < $7::BIGINT",
                &[
                    &report.id,
                    &report.created_at_ms,
                    &report.reporter,
                    &report.target,
                    &objects,
                    &report.comment,
                    &MAX_OPEN_PER_REPORTER,
                ],
            )?,
        };
        Ok(changed > 0)
    }

    fn list_reports(&self, resolved: bool) -> Result<Vec<Report>> {
        let sql = format!(
            "SELECT id,created_at_ms,reporter,target,objects_json,comment,resolved_at_ms
             FROM reports WHERE resolved_at_ms IS {} NULL
             ORDER BY created_at_ms DESC LIMIT 200",
            if resolved { "NOT" } else { "" }
        );
        let objects = |json: String| serde_json::from_str(&json).unwrap_or_default();
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                let mut statement = conn.prepare(&sql)?;
                let rows = statement.query_map([], |r| {
                    Ok(Report {
                        id: r.get(0)?,
                        created_at_ms: r.get(1)?,
                        reporter: r.get(2)?,
                        target: r.get(3)?,
                        objects: objects(r.get(4)?),
                        comment: r.get(5)?,
                        resolved_at_ms: r.get(6)?,
                    })
                })?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            }
            DbDriver::Postgres => Ok(self
                .open_pg_conn()?
                .query(&sql, &[])?
                .iter()
                .map(|r| Report {
                    id: r.get(0),
                    created_at_ms: r.get(1),
                    reporter: r.get(2),
                    target: r.get(3),
                    objects: objects(r.get(4)),
                    comment: r.get(5),
                    resolved_at_ms: r.get(6),
                })
                .collect()),
        }
    }

    fn resolve_report(&self, id: &str) -> Result<bool> {
        let now = now_ms();
        let changed = match self.driver {
            DbDriver::Sqlite => self.open_sqlite_conn()?.execute(
                "UPDATE reports SET resolved_at_ms=?2 WHERE id=?1 AND resolved_at_ms IS NULL",
                params![id, now],
            )? as u64,
            DbDriver::Postgres => self.open_pg_conn()?.execute(
                "UPDATE reports SET resolved_at_ms=$2 WHERE id=$1 AND resolved_at_ms IS NULL",
                &[&id, &now],
            )?,
        };
        Ok(changed > 0)
    }
}

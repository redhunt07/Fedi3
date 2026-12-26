/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Hourly history of the relay: what the analytics of the panel show.
//!
//! Only totals of the whole relay are stored, nothing about an account.
use super::*;
use std::collections::BTreeMap;

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;
const KEEP_DAYS: i64 = 400;
/// Up to a week each point is one hour, then one day.
const HOURLY_UP_TO_HOURS: i64 = 7 * 24;

static REQUESTS: AtomicU64 = AtomicU64::new(0);
static ERRORS: AtomicU64 = AtomicU64::new(0);
static LIMITED: AtomicU64 = AtomicU64::new(0);
static LATENCY_MS: AtomicU64 = AtomicU64::new(0);
static INBOX: AtomicU64 = AtomicU64::new(0);

/// How the values of one metric add up over time.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Sum,
    Max,
    Last,
}

const COUNTERS: &[(&str, &AtomicU64)] = &[
    ("requests", &REQUESTS),
    ("errors", &ERRORS),
    ("limited", &LIMITED),
    ("latency_ms", &LATENCY_MS),
    ("inbox", &INBOX),
    ("forward_requests", &FORWARD_REQUESTS),
    ("to_devices_bytes", &TUNNEL_REQUEST_BYTES),
    ("from_devices_bytes", &TUNNEL_RESPONSE_BYTES),
    ("fetch_requests", &FETCH_REQUESTS),
    ("fetch_bytes", &FETCH_BYTES),
    // Reliability counters added by the solidity work (also in metrics.prom).
    ("spool_queued", &SPOOL_QUEUED),
    ("spool_delivered", &SPOOL_DELIVERED),
    ("spool_refused", &SPOOL_REFUSED),
    ("uploads_refused", &UPLOADS_REFUSED),
    ("db_busy", &DB_BUSY),
    ("redis_failures", &REDIS_FAILURES),
];
const GAUGES: &[(&str, Kind)] = &[
    ("online_users", Kind::Max),
    ("online_devices", Kind::Max),
    ("memory_bytes", Kind::Max),
    ("queue_pending", Kind::Max),
    ("users", Kind::Last),
    ("notes", Kind::Last),
    ("media_items", Kind::Last),
    ("media_bytes", Kind::Last),
];

fn kind_of(metric: &str) -> Option<Kind> {
    if COUNTERS.iter().any(|(name, _)| *name == metric) {
        return Some(Kind::Sum);
    }
    GAUGES
        .iter()
        .find(|(name, _)| *name == metric)
        .map(|(_, kind)| *kind)
}

/// Counts every request except the health probes and the administration itself.
pub(super) async fn count_requests(
    req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let path = req.uri().path();
    if matches!(path, "/healthz" | "/readyz") || path.starts_with("/admin") {
        return next.run(req).await;
    }
    let inbox = req.method() == Method::POST && path.ends_with("/inbox");
    let started = Instant::now();
    let resp = next.run(req).await;
    REQUESTS.fetch_add(1, Ordering::Relaxed);
    LATENCY_MS.fetch_add(started.elapsed().as_millis() as u64, Ordering::Relaxed);
    if inbox {
        INBOX.fetch_add(1, Ordering::Relaxed);
    }
    if resp.status().is_server_error() {
        ERRORS.fetch_add(1, Ordering::Relaxed);
    } else if resp.status() == StatusCode::TOO_MANY_REQUESTS {
        LIMITED.fetch_add(1, Ordering::Relaxed);
    }
    resp
}

/// Totals since the start of the process.
pub(super) fn counters() -> serde_json::Value {
    COUNTERS
        .iter()
        .map(|(name, value)| (name.to_string(), value.load(Ordering::Relaxed).into()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Resident memory of the relay. Zero where the system does not say it.
pub(super) fn memory_bytes() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .unwrap_or(0)
        * 1024
}

#[derive(Default)]
struct Sampler {
    /// Counter values already stored.
    stored: HashMap<&'static str, u64>,
    samples: u64,
}

impl Sampler {
    async fn sample(&mut self, state: &AppState) -> Result<()> {
        let now = now_ms();
        let mut values: Vec<(&'static str, Kind, i64)> = Vec::new();
        let mut read = Vec::new();
        for (name, counter) in COUNTERS {
            let total = counter.load(Ordering::Relaxed);
            let new = total - self.stored.get(name).copied().unwrap_or(0);
            read.push((*name, total));
            if new > 0 {
                values.push((name, Kind::Sum, new as i64));
            }
        }
        let online_users = state.tunnels.read().await.len();
        let online_devices = online_peer_sessions(&*state.peer_sessions.read().await, now).len();
        values.push(("online_users", Kind::Max, online_users as i64));
        values.push(("online_devices", Kind::Max, online_devices as i64));
        values.push(("memory_bytes", Kind::Max, memory_bytes() as i64));
        // These read whole tables: every five minutes is enough for an hourly history.
        if self.samples.is_multiple_of(5) {
            let totals = state.db.run(|db| db.stats_totals()).await?;
            for (name, value) in totals {
                let kind = kind_of(name).unwrap_or(Kind::Last);
                values.push((name, kind, value as i64));
            }
        }
        let first_of_day = self.samples.is_multiple_of(24 * 60);
        self.samples += 1;
        state
            .db
            .run(move |db| {
                db.store_stats(now - now.rem_euclid(HOUR_MS), &values)?;
                if first_of_day {
                    db.prune_stats(now - KEEP_DAYS * DAY_MS)?;
                }
                Ok(())
            })
            .await?;
        // Only now: a failed write is tried again with the next sample.
        self.stored.extend(read);
        Ok(())
    }
}

/// Samples the counters into the hourly history once a minute, and reloads the runtime
/// settings. Uses the shared `background::every`, so it stops cleanly with the relay; the
/// per-sample state (last counter totals, the sample count) lives in the shared sampler.
pub(super) fn start_sampler(state: &AppState) {
    let sampler = Arc::new(tokio::sync::Mutex::new(Sampler::default()));
    background::every(state, "analytics", Duration::from_secs(60), move |state| {
        let sampler = sampler.clone();
        async move {
            if let Err(e) = sampler.lock().await.sample(&state).await {
                warn!("analytics not stored: {e:#}");
            }
            admin_settings::load(&state).await;
        }
    });
}

#[derive(Deserialize)]
pub(super) struct AnalyticsQuery {
    hours: Option<i64>,
}

/// `GET /admin/analytics?hours=24`: one value for each hour or, over a week, each UTC day.
/// `null` marks a time without data.
pub(super) async fn analytics(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_get_analytics", None).await {
        return resp;
    }
    let hours = q.hours.unwrap_or(24).clamp(1, KEEP_DAYS * 24);
    let step = if hours <= HOURLY_UP_TO_HOURS {
        HOUR_MS
    } else {
        DAY_MS
    };
    let now = now_ms();
    let count = (hours * HOUR_MS + step - 1) / step;
    let first = now - now.rem_euclid(step) - (count - 1) * step;
    match state.db.run(move |db| db.stats_since(first)).await {
        Ok(rows) => axum::Json(serde_json::json!({
            "step_ms": step,
            "times_ms": (0..count).map(|i| first + i * step).collect::<Vec<_>>(),
            "series": group(&rows, first, step, count as usize),
        }))
        .into_response(),
        Err(e) => db_unavailable(&e),
    }
}

/// Rows are `(hour, metric, value)`, oldest first.
fn group(
    rows: &[(i64, String, i64)],
    first: i64,
    step: i64,
    count: usize,
) -> BTreeMap<String, Vec<Option<i64>>> {
    let mut series: BTreeMap<String, Vec<Option<i64>>> = COUNTERS
        .iter()
        .map(|(name, _)| *name)
        .chain(GAUGES.iter().map(|(name, _)| *name))
        .map(|name| (name.to_string(), vec![None; count]))
        .collect();
    for (hour, metric, value) in rows {
        let (Some(kind), Some(points)) = (kind_of(metric), series.get_mut(metric)) else {
            continue;
        };
        let Some(point) = points.get_mut(((hour - first) / step) as usize) else {
            continue;
        };
        *point = Some(match (kind, *point) {
            (Kind::Sum, Some(old)) => old + value,
            (Kind::Max, Some(old)) => old.max(*value),
            _ => *value,
        });
    }
    series
}

impl Db {
    pub(super) fn init_stats(&self) -> Result<()> {
        self.execute(
            "CREATE TABLE IF NOT EXISTS relay_stats_hourly (
               hour_ms BIGINT NOT NULL,
               metric TEXT NOT NULL,
               value BIGINT NOT NULL,
               PRIMARY KEY (hour_ms, metric)
             )",
            &[],
        )?;
        Ok(())
    }

    /// Totals that need the database, named as in the history.
    pub(super) fn stats_totals(&self) -> Result<Vec<(&'static str, u64)>> {
        Ok(vec![
            ("users", self.count("SELECT COUNT(*) FROM users", &[])?),
            (
                "notes",
                self.count("SELECT COUNT(*) FROM relay_notes", &[])?,
            ),
            (
                "media_items",
                self.count("SELECT COUNT(*) FROM media_items", &[])?,
            ),
            (
                "media_bytes",
                self.count(
                    "SELECT CAST(COALESCE(SUM(size),0) AS BIGINT) FROM media_items",
                    &[],
                )?,
            ),
            (
                "queue_pending",
                self.count(
                    "SELECT COUNT(*) FROM inbox_spool s
                     LEFT JOIN inbox_spool_delivery d ON d.id=s.id
                     WHERE d.delivered_at_ms IS NULL",
                    &[],
                )?,
            ),
        ])
    }

    /// Several relay processes on one database add up in the same rows.
    fn store_stats(&self, hour_ms: i64, values: &[(&'static str, Kind, i64)]) -> Result<()> {
        for (metric, kind, value) in values {
            let merged = match kind {
                Kind::Sum => "relay_stats_hourly.value + excluded.value",
                Kind::Max => {
                    "CASE WHEN excluded.value > relay_stats_hourly.value
                     THEN excluded.value ELSE relay_stats_hourly.value END"
                }
                Kind::Last => "excluded.value",
            };
            self.execute(
                &format!(
                    "INSERT INTO relay_stats_hourly(hour_ms, metric, value) VALUES (?1, ?2, ?3)
                     ON CONFLICT(hour_ms, metric) DO UPDATE SET value = {merged}"
                ),
                &[&hour_ms, metric, value],
            )?;
        }
        Ok(())
    }

    fn stats_since(&self, first_ms: i64) -> Result<Vec<(i64, String, i64)>> {
        self.query(
            "SELECT hour_ms, metric, value FROM relay_stats_hourly
             WHERE hour_ms >= ?1 ORDER BY hour_ms",
            &[&first_ms],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    fn prune_stats(&self, before_ms: i64) -> Result<u64> {
        self.execute(
            "DELETE FROM relay_stats_hourly WHERE hour_ms < ?1",
            &[&before_ms],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_add_up_by_the_kind_of_metric() {
        let (db, _dir) = super::super::tests::test_db();
        for value in [5, 3] {
            db.store_stats(
                HOUR_MS,
                &[
                    ("requests", Kind::Sum, value),
                    ("online_users", Kind::Max, value),
                    ("users", Kind::Last, value),
                ],
            )
            .unwrap();
        }
        db.store_stats(2 * HOUR_MS, &[("requests", Kind::Sum, 1)])
            .unwrap();
        let rows = db.stats_since(0).unwrap();
        let hourly = group(&rows, 0, HOUR_MS, 4);
        assert_eq!(hourly["requests"], [None, Some(8), Some(1), None]);
        assert_eq!(hourly["online_users"][1], Some(5));
        assert_eq!(hourly["users"][1], Some(3));
        assert_eq!(group(&rows, 0, DAY_MS, 1)["requests"], [Some(9)]);
        assert_eq!(db.prune_stats(2 * HOUR_MS).unwrap(), 3);
    }

    #[test]
    fn totals_are_known_metrics() {
        let (db, _dir) = super::super::tests::test_db();
        for (name, _) in db.stats_totals().unwrap() {
            assert!(kind_of(name).is_some(), "{name}");
        }
    }

    /// The hourly table uses `ON CONFLICT ... DO UPDATE` and `CAST(... AS BIGINT)`,
    /// which PostgreSQL and SQLite spell differently; the counters must add up the
    /// same way on both so two relay processes sharing one PostgreSQL database agree.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
    async fn postgres_stats_match_sqlite() {
        let compare = |db: &Db| -> (std::collections::BTreeMap<String, Vec<Option<i64>>>, u64) {
            db.init().unwrap();
            for value in [5, 3] {
                db.store_stats(
                    HOUR_MS,
                    &[
                        ("requests", Kind::Sum, value),
                        ("online_users", Kind::Max, value),
                        ("users", Kind::Last, value),
                    ],
                )
                .unwrap();
            }
            db.store_stats(2 * HOUR_MS, &[("requests", Kind::Sum, 1)])
                .unwrap();
            let rows = db.stats_since(0).unwrap();
            (
                group(&rows, 0, HOUR_MS, 4),
                db.prune_stats(2 * HOUR_MS).unwrap(),
            )
        };
        let (postgres, sqlite) = tokio::task::spawn_blocking(move || {
            let (sqlite, _dir) = super::super::tests::test_db();
            let (mut postgres, _pg_dir) = super::super::tests::test_db();
            postgres.driver = DbDriver::Postgres;
            postgres.db_url = Some(std::env::var("FEDI3_TEST_POSTGRES_URL").unwrap());
            postgres.pg_pool = OnceLock::new();
            (compare(&postgres), compare(&sqlite))
        })
        .await
        .unwrap();
        assert_eq!(postgres, sqlite);
        assert_eq!(postgres.0["requests"], [None, Some(8), Some(1), None]);
    }
}

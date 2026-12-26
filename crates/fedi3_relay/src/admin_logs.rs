/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Recent log lines kept in memory, for the panel and `relayctl logs`.
use super::*;
use std::collections::VecDeque;
use tracing::field::{Field, Visit};
use tracing_subscriber::{layer::SubscriberExt, reload, util::SubscriberInitExt, EnvFilter};

const KEPT_LINES: usize = 2000;
const MAX_LINE_CHARS: usize = 2000;
const MAX_LEVEL_MINUTES: u64 = 120;

#[derive(Clone, Serialize)]
struct LogLine {
    seq: u64,
    time_ms: i64,
    level: &'static str,
    target: String,
    message: String,
}

#[derive(Default)]
struct Kept {
    next: u64,
    lines: VecDeque<LogLine>,
}

static KEPT: std::sync::Mutex<Kept> = std::sync::Mutex::new(Kept {
    next: 1,
    lines: VecDeque::new(),
});
static FILTER: OnceLock<reload::Handle<EnvFilter, tracing_subscriber::Registry>> = OnceLock::new();
/// Raised level and when it ends; a later change replaces an earlier one.
static RAISED: std::sync::Mutex<Option<(String, i64)>> = std::sync::Mutex::new(None);

fn default_filter() -> EnvFilter {
    EnvFilter::from_default_env().add_directive("info".parse().unwrap())
}

pub(super) fn init() {
    let (filter, handle) = reload::Layer::new(default_filter());
    let _ = FILTER.set(handle);
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(KeepLines)
        .init();
}

struct KeepLines;

#[derive(Default)]
struct Text {
    message: String,
    fields: String,
}

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write as _;
        let _ = if field.name() == "message" {
            write!(self.message, "{value:?}")
        } else {
            write!(self.fields, " {}={value:?}", field.name())
        };
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for KeepLines {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        let mut text = Text::default();
        event.record(&mut text);
        let message = format!("{}{}", text.message, text.fields);
        keep(
            event.metadata().level().as_str(),
            event.metadata().target(),
            message.trim().chars().take(MAX_LINE_CHARS).collect(),
        );
    }
}

fn keep(level: &'static str, target: &str, message: String) {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let seq = kept.next;
    kept.next += 1;
    if kept.lines.len() >= KEPT_LINES {
        kept.lines.pop_front();
    }
    kept.lines.push_back(LogLine {
        seq,
        time_ms: now_ms(),
        level,
        target: target.to_string(),
        message,
    });
}

fn severity(level: &str) -> u8 {
    match level {
        "ERROR" => 1,
        "WARN" => 2,
        "INFO" => 3,
        "DEBUG" => 4,
        _ => 5,
    }
}

/// Errors written since `since_ms`, among the lines still kept.
pub(super) fn errors_since(since_ms: i64) -> usize {
    let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    kept.lines
        .iter()
        .filter(|line| line.level == "ERROR" && line.time_ms >= since_ms)
        .count()
}

fn select(after: u64, level: &str, search: &str, limit: usize) -> (u64, Vec<LogLine>) {
    let most = severity(&level.to_ascii_uppercase());
    let search = search.to_lowercase();
    let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let mut lines: Vec<LogLine> = kept
        .lines
        .iter()
        .rev()
        .take_while(|line| line.seq > after)
        .filter(|line| severity(line.level) <= most)
        .filter(|line| {
            search.is_empty()
                || line.message.to_lowercase().contains(&search)
                || line.target.to_lowercase().contains(&search)
        })
        .take(limit)
        .cloned()
        .collect();
    lines.reverse();
    (kept.next - 1, lines)
}

#[derive(Deserialize)]
pub(super) struct LogsQuery {
    #[serde(default)]
    after: u64,
    #[serde(default)]
    level: String,
    #[serde(default)]
    q: String,
    limit: Option<usize>,
}

/// `GET /admin/logs?after=&level=&q=&limit=`: oldest first. `last` goes in `after` to
/// read only what is new.
pub(super) async fn list(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<LogsQuery>,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_list_logs", None).await {
        return resp;
    }
    let limit = q.limit.unwrap_or(200).clamp(1, KEPT_LINES);
    let (last, lines) = select(q.after, &q.level, &q.q, limit);
    let raised = RAISED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    axum::Json(serde_json::json!({
        "last": last,
        "lines": lines,
        "raised": raised.map(|(level, until_ms)| serde_json::json!({
            "level": level, "until_ms": until_ms,
        })),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(super) struct LevelReq {
    level: String,
    #[serde(default)]
    minutes: Option<u64>,
}

/// `PUT /admin/logs/level`: more detail from the relay for some minutes, without a restart.
/// `info` goes back to the configured level at once.
pub(super) async fn set_level(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<LevelReq>,
) -> Response {
    let audit = match admin_guard(&state, &peer, &headers, "admin_set_log_level", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let level = req.level.trim().to_ascii_lowercase();
    if !matches!(level.as_str(), "info" | "debug" | "trace") {
        return (
            StatusCode::BAD_REQUEST,
            "level must be info, debug or trace",
        )
            .into_response();
    }
    let minutes = req.minutes.unwrap_or(15).clamp(1, MAX_LEVEL_MINUTES);
    let until_ms = now_ms() + minutes as i64 * 60_000;
    let raised = (level != "info").then(|| (level.clone(), until_ms));
    let mut filter = default_filter();
    if raised.is_some() {
        match format!("fedi3_relay={level}").parse() {
            Ok(directive) => filter = filter.add_directive(directive),
            Err(e) => return (StatusCode::BAD_REQUEST, format!("{e}")).into_response(),
        }
    }
    let Some(handle) = FILTER.get() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "log level is fixed").into_response();
    };
    if let Err(e) = handle.reload(filter) {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response();
    }
    *RAISED.lock().unwrap_or_else(|e| e.into_inner()) = raised.clone();
    if let Some(mine) = raised {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(minutes * 60)).await;
            let mut current = RAISED.lock().unwrap_or_else(|e| e.into_inner());
            if current.as_ref() == Some(&mine) {
                *current = None;
                let _ = handle.reload(default_filter());
            }
        });
    }
    let detail = format!("{level}, {minutes} min");
    audit
        .done(&state, "admin_set_log_level", None, Some(&detail))
        .await;
    (StatusCode::OK, "ok").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_selected_by_level_text_and_position() {
        keep("ERROR", "admin_logs_test", "queue broken".into());
        keep("INFO", "admin_logs_test", "queue fine".into());
        let texts = |after, level: &str, search: &str| {
            let (_, lines) = select(after, level, search, 10);
            lines.into_iter().map(|l| l.message).collect::<Vec<_>>()
        };
        assert_eq!(
            texts(0, "", "admin_logs_test"),
            ["queue broken", "queue fine"]
        );
        assert_eq!(texts(0, "warn", "admin_logs_test"), ["queue broken"]);
        assert_eq!(texts(0, "", "QUEUE FINE"), ["queue fine"]);
        let first = select(0, "", "queue broken", 10).1[0].seq;
        assert_eq!(texts(first, "", "admin_logs_test"), ["queue fine"]);
    }
}

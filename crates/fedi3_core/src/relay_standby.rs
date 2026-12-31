/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What keeps the account alive when its relay disappears: a second relay where
//! the name is kept ready, how long the current relay has been out of reach, and
//! the notice the old relay still has to receive after a move it missed.
//!
//! Nothing here changes relay by itself. A move changes the address of an account
//! that has no domain of its own, so the app asks the person first and then applies
//! the same configuration change as a guided move.

use crate::ap::ApState;
use axum::body::Body;
use axum::response::IntoResponse;
use http::{Request, Response, StatusCode};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::time::Duration;

/// The relay to fall back to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRelay {
    pub public_base_url: String,
    #[serde(default)]
    pub relay_ws: String,
    pub relay_token: String,
}

impl BackupRelay {
    /// Trimmed copy, or `None` when it cannot be used (no URL, short token, or
    /// the same relay as the current one).
    pub fn usable(&self, current_base: &str) -> Option<Self> {
        let base = self.public_base_url.trim().trim_end_matches('/');
        let token = self.relay_token.trim();
        if !(base.starts_with("https://") || base.starts_with("http://")) || token.len() < 16 {
            return None;
        }
        if base.eq_ignore_ascii_case(current_base.trim().trim_end_matches('/')) {
            return None;
        }
        Some(Self {
            public_base_url: base.to_string(),
            relay_ws: self.relay_ws.trim().trim_end_matches('/').to_string(),
            relay_token: token.to_string(),
        })
    }
}

/// How the backup relay answered the last time the name was reserved there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupStatus {
    pub base: String,
    /// `reserved`, `taken` (the name belongs to someone else there), `closed`
    /// (the relay does not accept new accounts), `unreachable`.
    pub state: String,
    pub checked_ms: i64,
    /// Last time the name was confirmed as reserved, kept across failures.
    #[serde(default)]
    pub reserved_ms: Option<i64>,
}

/// A move the previous relay has not been told about yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingOldRelay {
    pub old_base: String,
    pub token: String,
    pub username: String,
    pub moved_to_actor: String,
    pub since_ms: i64,
}

const BACKUP_STATUS_META: &str = "backup_relay_status_json";
pub(crate) const PENDING_OLD_RELAY_META: &str = "relay_move_pending_old_json";
const RESERVE_EVERY: Duration = Duration::from_secs(6 * 3600);
const RETRY_UNREACHABLE_EVERY: Duration = Duration::from_secs(15 * 60);
const OLD_RELAY_RETRY_EVERY: Duration = Duration::from_secs(30 * 60);
/// After this long the old relay is considered gone for good.
const OLD_RELAY_GIVE_UP_MS: i64 = 60 * 24 * 3600 * 1000;
const TICK: Duration = Duration::from_secs(60);

fn last_connected_key(base: &str) -> String {
    format!("relay_last_connected_ms:{}", base.trim_end_matches('/'))
}

fn down_since_key(base: &str) -> String {
    format!("relay_down_since_ms:{}", base.trim_end_matches('/'))
}

fn stored_ms(state: &ApState, key: &str) -> Option<i64> {
    state.social.get_local_meta(key).ok()??.parse().ok()
}

/// How long the relay has failed to answer this device while the core was running.
/// The time since the last connection would also count the hours in which the device
/// was off, and call a healthy relay dead every morning.
fn down_for_secs(connected: bool, down_since_ms: Option<i64>, now: i64) -> Option<i64> {
    down_since_ms
        .filter(|_| !connected)
        .map(|since| ((now - since) / 1000).max(0))
}

/// Reads the answer of `POST /register`.
pub(crate) fn classify_register(status: u16, body: &str) -> &'static str {
    match status {
        200 | 201 => "reserved",
        401 | 403 if body.contains("admin token") => "closed",
        401 | 403 => "taken",
        _ => "unreachable",
    }
}

fn stored_backup_status(state: &ApState) -> Option<BackupStatus> {
    let raw = state.social.get_local_meta(BACKUP_STATUS_META).ok()??;
    serde_json::from_str(&raw).ok()
}

/// Registers the account name with its token on the backup relay. The relay
/// answers `exists` when it is already ours, so repeating it is harmless.
pub async fn reserve_on_backup(state: &ApState) -> Option<BackupStatus> {
    let backup = state.cfg.backup_relay.as_ref()?;
    let url = format!("{}/register", backup.public_base_url);
    let body = serde_json::json!({
        "username": state.cfg.username,
        "token": backup.relay_token,
    });
    let answer = state
        .http
        .post(url)
        .header("Authorization", format!("Bearer {}", backup.relay_token))
        .timeout(Duration::from_secs(15))
        .json(&body)
        .send()
        .await;
    let outcome = match answer {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            classify_register(status, &text)
        }
        Err(_) => "unreachable",
    };
    let now = crate::ap::now_ms();
    let previous = stored_backup_status(state).filter(|s| s.base == backup.public_base_url);
    let status = BackupStatus {
        base: backup.public_base_url.clone(),
        state: outcome.to_string(),
        checked_ms: now,
        reserved_ms: if outcome == "reserved" {
            Some(now)
        } else {
            previous.and_then(|p| p.reserved_ms)
        },
    };
    if let Ok(json) = serde_json::to_string(&status) {
        let _ = state.social.set_local_meta(BACKUP_STATUS_META, &json);
    }
    Some(status)
}

/// Tells the previous relay where the account went, so that it answers with
/// `movedTo` and redirects instead of an empty profile.
pub(crate) async fn notify_old_relay(http: &reqwest::Client, pending: &PendingOldRelay) -> bool {
    let url = format!(
        "{}/_fedi3/relay/move",
        pending.old_base.trim_end_matches('/')
    );
    let body = serde_json::json!({
        "username": pending.username,
        "moved_to_actor": pending.moved_to_actor,
    });
    matches!(
        http.post(url)
            .header("Authorization", format!("Bearer {}", pending.token))
            .timeout(Duration::from_secs(15))
            .json(&body)
            .send()
            .await,
        Ok(resp) if resp.status().is_success()
    )
}

pub(crate) fn stored_pending_old_relay(state: &ApState) -> Option<PendingOldRelay> {
    let raw = state.social.get_local_meta(PENDING_OLD_RELAY_META).ok()??;
    serde_json::from_str(&raw).ok()
}

pub(crate) fn store_pending_old_relay(state: &ApState, pending: Option<&PendingOldRelay>) {
    let json = pending
        .and_then(|p| serde_json::to_string(p).ok())
        .unwrap_or_default();
    let _ = state.social.set_local_meta(PENDING_OLD_RELAY_META, &json);
}

/// Whether a pending notice is still worth sending.
pub(crate) fn pending_is_current(pending: &PendingOldRelay, current_base: &str, now: i64) -> bool {
    // Back on the old relay: there is nothing to announce any more.
    !pending
        .old_base
        .trim_end_matches('/')
        .eq_ignore_ascii_case(current_base.trim_end_matches('/'))
        && now - pending.since_ms < OLD_RELAY_GIVE_UP_MS
}

async fn retry_old_relay(state: &ApState) {
    let Some(pending) = stored_pending_old_relay(state) else {
        return;
    };
    if !pending_is_current(&pending, &state.cfg.public_base_url, crate::ap::now_ms()) {
        store_pending_old_relay(state, None);
        return;
    }
    if notify_old_relay(&state.http, &pending).await {
        tracing::info!(old = %pending.old_base, "previous relay now knows where the account moved");
        store_pending_old_relay(state, None);
    }
}

/// Background worker: keeps the backup reservation fresh, remembers when the
/// current relay last answered, re-checks the published identity and retries
/// the notice to a previous relay that was down during the move.
pub async fn run(state: ApState, mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let key = last_connected_key(&state.cfg.public_base_url);
    let mut next_reserve = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut next_anchor = tokio::time::Instant::now() + Duration::from_secs(30);
    let mut next_old_relay = tokio::time::Instant::now() + Duration::from_secs(45);
    let down_key = down_since_key(&state.cfg.public_base_url);
    let mut down_since = stored_ms(&state, &down_key);
    let mut last_saved_ms = 0i64;
    loop {
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(15)) => {}
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    return;
                }
            }
        }
        if *shutdown.borrow() {
            return;
        }
        let now = crate::ap::now_ms();
        let connected = state.net.relay_connected.load(Ordering::Relaxed);
        if connected == down_since.is_some() {
            down_since = (!connected).then_some(now);
            let value = down_since.map(|ms| ms.to_string()).unwrap_or_default();
            let _ = state.social.set_local_meta(&down_key, &value);
        }
        if connected && now - last_saved_ms >= TICK.as_millis() as i64 {
            let _ = state.social.set_local_meta(&key, &now.to_string());
            last_saved_ms = now;
        }
        let instant = tokio::time::Instant::now();
        if instant >= next_reserve {
            let pause = match reserve_on_backup(&state).await {
                Some(s) if s.state == "unreachable" => RETRY_UNREACHABLE_EVERY,
                _ => RESERVE_EVERY,
            };
            next_reserve = instant + pause;
        }
        if instant >= next_anchor {
            let pause = match crate::ap::verify_configured_anchor(&state).await {
                Some(r) if !r.ok => RETRY_UNREACHABLE_EVERY,
                _ => RESERVE_EVERY,
            };
            next_anchor = instant + pause;
        }
        if instant >= next_old_relay {
            retry_old_relay(&state).await;
            next_old_relay = instant + OLD_RELAY_RETRY_EVERY;
        }
    }
}

async fn reachable(http: &reqwest::Client, base: &str) -> bool {
    matches!(
        http.get(format!("{}/healthz", base.trim_end_matches('/')))
            .timeout(Duration::from_secs(6))
            .send()
            .await,
        Ok(resp) if resp.status().is_success()
    )
}

/// `GET /_fedi3/resilience[?probe=1]` (internal): one answer for the screen
/// that shows how exposed the account is to the loss of its relay. With
/// `probe=1` and the current relay not connected, the relays are contacted now, which
/// tells a dead relay apart from a connection still being opened or a device offline.
pub async fn status_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if !crate::ap::is_internal_request(state, req.headers()) {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    let probe = req
        .uri()
        .query()
        .is_some_and(|q| q.split('&').any(|p| p == "probe=1"));
    let now = crate::ap::now_ms();
    let base = state.cfg.public_base_url.trim_end_matches('/').to_string();
    let connected = state.net.relay_connected.load(Ordering::Relaxed);
    let last_connected_ms = if connected {
        Some(now)
    } else {
        stored_ms(state, &last_connected_key(&base))
    };
    let down_since_ms = stored_ms(state, &down_since_key(&base));
    let mut primary = serde_json::json!({
        "base": base,
        "connected": connected,
        "last_connected_ms": last_connected_ms,
        "down_for_secs": down_for_secs(connected, down_since_ms, now),
    });

    let backup_base = state
        .cfg
        .backup_relay
        .as_ref()
        .map(|b| b.public_base_url.as_str());
    let (primary_up, backup_up) = if probe && !connected {
        let backup_up = async {
            match backup_base {
                Some(base) => Some(reachable(&state.http, base).await),
                None => None,
            }
        };
        let (primary_up, backup_up) = tokio::join!(reachable(&state.http, &base), backup_up);
        (Some(primary_up), backup_up)
    } else {
        (None, None)
    };
    if let Some(up) = primary_up {
        primary["reachable_now"] = up.into();
    }
    let backup = match state.cfg.backup_relay.as_ref() {
        Some(backup) => {
            let stored = stored_backup_status(state).filter(|s| s.base == backup.public_base_url);
            let mut v = serde_json::json!({
                "base": backup.public_base_url,
                "state": stored.as_ref().map(|s| s.state.clone()).unwrap_or_else(|| "unknown".to_string()),
                "checked_ms": stored.as_ref().map(|s| s.checked_ms),
                "reserved_ms": stored.as_ref().and_then(|s| s.reserved_ms),
            });
            if let Some(up) = backup_up {
                v["reachable_now"] = up.into();
            }
            v
        }
        None => serde_json::Value::Null,
    };

    let anchor = match state.cfg.anchor_actor_url.as_deref() {
        Some(a) if !a.trim().is_empty() => serde_json::json!({
            "base": a.trim().trim_end_matches('/'),
            "check": crate::ap::stored_anchor_report(state),
        }),
        _ => serde_json::Value::Null,
    };

    let pending = stored_pending_old_relay(state)
        .filter(|p| pending_is_current(p, &base, now))
        .map(|p| serde_json::json!({ "old_base": p.old_base, "since_ms": p.since_ms }));

    axum::Json(serde_json::json!({
        "primary": primary,
        "backup": backup,
        "anchor": anchor,
        "old_relay_pending": pending,
        "actor": crate::ap::canonical_actor_url(&state.cfg),
    }))
    .into_response()
}

/// Which former identity, if any, still has to announce a `Move` to the
/// followers. `stored` is the identity of the previous start, `unfinished` a
/// move that an earlier start could not complete, `configured_old` the actor on
/// the relay named by `previous_public_base_url` (installs older than `stored`).
pub(crate) fn identity_to_move_from(
    stored: Option<&str>,
    unfinished: Option<&str>,
    configured_old: Option<&str>,
    anchored: bool,
    canonical: &str,
) -> Option<String> {
    let differs = |v: &&str| !v.is_empty() && v.trim_end_matches('/') != canonical;
    match stored.filter(|v| !v.is_empty()) {
        Some(stored) if stored.trim_end_matches('/') != canonical => Some(stored.to_string()),
        Some(_) => unfinished.filter(differs).map(str::to_string),
        // Without a stored identity an anchored account cannot tell what the
        // followers know, and an anchor keeps the identity across relays anyway.
        None if anchored => None,
        None => unfinished
            .filter(differs)
            .or(configured_old.filter(differs))
            .map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_announced_only_when_the_identity_changed() {
        let a = "https://a.test/users/alice";
        let b = "https://b.test/users/alice";
        let own = "https://alice.test/users/alice";
        // Relay change without a domain of its own: the address changed.
        assert_eq!(
            identity_to_move_from(Some(a), None, Some(a), false, b).as_deref(),
            Some(a)
        );
        // Relay change with an anchor: same identity, nothing to announce.
        assert_eq!(
            identity_to_move_from(Some(own), None, Some(a), true, own),
            None
        );
        // The anchor was just turned on: followers knew the relay address.
        assert_eq!(
            identity_to_move_from(Some(a), None, None, true, own).as_deref(),
            Some(a)
        );
        // A move that did not complete is picked up again.
        assert_eq!(
            identity_to_move_from(Some(b), Some(a), None, false, b).as_deref(),
            Some(a)
        );
        // Older installs: only the configured previous relay is known.
        assert_eq!(
            identity_to_move_from(None, None, Some(a), false, b).as_deref(),
            Some(a)
        );
        assert_eq!(identity_to_move_from(None, None, Some(a), true, own), None);
        assert_eq!(identity_to_move_from(None, None, None, false, b), None);
        assert_eq!(
            identity_to_move_from(Some(b), Some(b), Some(b), false, b),
            None
        );
    }

    #[test]
    fn an_outage_counts_only_the_time_this_device_was_trying() {
        // The device was off for nine hours: nothing was seen failing.
        assert_eq!(down_for_secs(false, None, 32_400_000), None);
        assert_eq!(down_for_secs(false, Some(1_000), 61_000), Some(60));
        assert_eq!(down_for_secs(true, Some(1_000), 61_000), None);
        // The clock was set back meanwhile.
        assert_eq!(down_for_secs(false, Some(61_000), 1_000), Some(0));
    }

    #[test]
    fn register_answers_are_told_apart() {
        assert_eq!(classify_register(201, "created"), "reserved");
        assert_eq!(classify_register(200, "exists"), "reserved");
        assert_eq!(classify_register(401, "invalid token"), "taken");
        assert_eq!(classify_register(401, "admin token required"), "closed");
        assert_eq!(classify_register(429, "rate limited"), "unreachable");
        assert_eq!(classify_register(503, ""), "unreachable");
    }

    #[test]
    fn backup_must_be_another_relay_with_a_real_token() {
        let b = BackupRelay {
            public_base_url: " https://b.test/ ".into(),
            relay_ws: "wss://b.test/".into(),
            relay_token: " 0123456789abcdef ".into(),
        };
        let u = b.usable("https://a.test").unwrap();
        assert_eq!(u.public_base_url, "https://b.test");
        assert_eq!(u.relay_ws, "wss://b.test");
        assert_eq!(u.relay_token, "0123456789abcdef");
        assert!(b.usable("https://B.test/").is_none());
        let short = BackupRelay {
            relay_token: "short".into(),
            ..b.clone()
        };
        assert!(short.usable("https://a.test").is_none());
        let no_scheme = BackupRelay {
            public_base_url: "b.test".into(),
            ..b
        };
        assert!(no_scheme.usable("https://a.test").is_none());
    }

    #[test]
    fn a_pending_notice_expires_or_ends_when_back_home() {
        let p = PendingOldRelay {
            old_base: "https://a.test".into(),
            token: "t".into(),
            username: "alice".into(),
            moved_to_actor: "https://b.test/users/alice".into(),
            since_ms: 1_000,
        };
        assert!(pending_is_current(&p, "https://b.test", 2_000));
        assert!(!pending_is_current(&p, "https://a.test/", 2_000));
        assert!(!pending_is_current(
            &p,
            "https://b.test",
            1_000 + OLD_RELAY_GIVE_UP_MS
        ));
    }
}

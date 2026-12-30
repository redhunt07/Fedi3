/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Process-wide power profile for the local core.
//!
//! Mobile clients tell the core whether their UI is in the foreground,
//! backgrounded or in a doze-like state. Background workers stretch their
//! polling intervals accordingly: on a phone every avoided wakeup is radio and
//! battery time, while a foreground client keeps the latency-sensitive
//! cadence it always had.
//!
//! The profile is process-wide on purpose: a mobile process runs exactly one
//! core, and both the UI isolate and the Android keep-alive isolate address
//! the same instance.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

pub const FOREGROUND: u8 = 0;
pub const BACKGROUND: u8 = 1;
pub const DOZE: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(FOREGROUND);
static CHANGED: OnceLock<tokio::sync::Notify> = OnceLock::new();
/// Whether a relay tunnel can carry traffic while the UI is away. A P2P-only
/// account has no relay fallback and must keep its swarm running.
static RELAY_AVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn changed_notify() -> &'static tokio::sync::Notify {
    CHANGED.get_or_init(tokio::sync::Notify::new)
}

pub fn mode() -> u8 {
    MODE.load(Ordering::Relaxed)
}

pub fn is_foreground() -> bool {
    mode() == FOREGROUND
}

/// Records whether a relay tunnel is configured (and therefore whether the
/// P2P swarm may be suspended while backgrounded).
pub fn set_relay_available(available: bool) {
    RELAY_AVAILABLE.store(available, Ordering::Relaxed);
}

pub fn relay_available() -> bool {
    RELAY_AVAILABLE.load(Ordering::Relaxed)
}

/// Sets the profile. Returns `false` for an unknown mode.
pub fn set_mode(mode: u8) -> bool {
    if mode > DOZE {
        return false;
    }
    // Wake every worker that is currently sleeping in a slow cadence so a
    // returning foreground client is served immediately. Saying the same mode
    // again, as the Android service does at every start of the core, wakes nobody.
    if MODE.swap(mode, Ordering::Relaxed) != mode {
        changed_notify().notify_waiters();
    }
    true
}

/// Parses the public mode names used by the internal HTTP endpoint.
pub fn parse_mode(value: &str) -> Option<u8> {
    match value.trim().to_ascii_lowercase().as_str() {
        "foreground" | "fg" => Some(FOREGROUND),
        "background" | "bg" => Some(BACKGROUND),
        "doze" | "idle" => Some(DOZE),
        _ => None,
    }
}

/// Polling cadence for a worker under the current profile.
pub fn interval_secs(foreground: u64, background: u64, doze: u64) -> u64 {
    interval_for(mode(), foreground, background, doze)
}

fn interval_for(mode: u8, foreground: u64, background: u64, doze: u64) -> u64 {
    match mode {
        FOREGROUND => foreground,
        BACKGROUND => background,
        _ => doze,
    }
    .max(1)
}

/// Completes when the profile changes, so sleeping workers can re-evaluate.
pub async fn changed() {
    changed_notify().notified().await;
}

/// Sleeps for the current cadence, returning early when the UI comes back.
/// Leaving the foreground only makes the wait longer: a phone must not start
/// a round of requests each time the app is put away.
pub async fn sleep(foreground: u64, background: u64, doze: u64) {
    let started = tokio::time::Instant::now();
    loop {
        let changed = changed_notify().notified();
        let secs = interval_secs(foreground, background, doze);
        tokio::select! {
            _ = tokio::time::sleep_until(started + Duration::from_secs(secs)) => return,
            _ = changed => {
                if is_foreground() {
                    return;
                }
            }
        }
    }
}

/// On a phone with a relay, the core is started in the background only to deliver
/// what the relay announced, many times a day and for a minute or two. Reading the
/// feeds of everyone again each time cost far more traffic than the delivery.
const MOBILE_CATCH_UP: Duration = Duration::from_secs(6 * 60 * 60);

/// Whether the feeds may be read again, `last_ms` being the previous time.
/// Always true with the UI in view, and on a computer.
pub fn catch_up_due(last_ms: i64, now_ms: i64) -> bool {
    let restrained = cfg!(any(target_os = "android", target_os = "ios"))
        && !is_foreground()
        && relay_available();
    !restrained || elapsed(last_ms, now_ms, MOBILE_CATCH_UP)
}

/// A mark in the future, left by a wrong clock, counts as elapsed.
pub fn elapsed(last_ms: i64, now_ms: i64, pause: Duration) -> bool {
    !(0..pause.as_millis() as i64).contains(&(now_ms - last_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_is_over_after_its_time_or_with_a_wrong_clock() {
        let pause = Duration::from_secs(1);
        assert!(!elapsed(5_000, 5_999, pause));
        assert!(elapsed(5_000, 6_000, pause));
        assert!(elapsed(9_000, 5_000, pause));
    }

    #[test]
    fn cadence_follows_the_profile() {
        // The profile itself is process-wide: changing it here would suspend the P2P
        // swarm of the tests that run at the same time.
        assert_eq!(interval_for(FOREGROUND, 3, 30, 120), 3);
        assert_eq!(interval_for(BACKGROUND, 3, 30, 120), 30);
        assert_eq!(interval_for(DOZE, 3, 30, 120), 120);
        assert_eq!(interval_for(FOREGROUND, 0, 30, 120), 1);
        assert!(!set_mode(9));
        assert_eq!(parse_mode("background"), Some(BACKGROUND));
        assert_eq!(parse_mode(" nope "), None);
    }
}

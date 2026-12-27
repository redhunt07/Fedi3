/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! How far this device is in copying the account.
//!
//! A device that was just linked downloads the account state and the chat envelopes from
//! the relay, and the chat history from the other devices. The app shows this progress
//! until the copy is complete, and only then opens.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::ap::ApState;

/// The other devices may be switched off: nobody waits for them longer than this.
const HISTORY_GRACE: Duration = Duration::from_secs(20);

#[derive(Debug, Default, Clone, Copy)]
struct Phase {
    first: Option<i64>,
    at: i64,
    last: i64,
    items: u64,
    done: bool,
}

impl Phase {
    /// `first` is where the received page starts, `at` where it ends. Positions on the
    /// relay are shared by all its accounts, so only the distance from the first counts.
    fn advance(&mut self, first: i64, at: i64, items: usize) {
        self.first.get_or_insert(first);
        self.at = self.at.max(at);
        self.items += items as u64;
    }

    fn fraction(&self) -> f64 {
        if self.done {
            return 1.0;
        }
        match self.first {
            Some(first) if self.last > first => {
                ((self.at - first) as f64 / (self.last - first) as f64).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "done": self.done,
            "items": self.items,
            "percent": (self.fraction() * 100.0) as u32,
        })
    }
}

#[derive(Debug, Default)]
struct Inner {
    account: Phase,
    chat: Phase,
    history: Phase,
    /// Other devices can be asked for the history.
    history_expected: bool,
    /// One of them is sending it.
    history_running: bool,
    /// When only the history was missing.
    waiting_since: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct SyncProgress(Mutex<Inner>);

impl SyncProgress {
    fn with<T>(&self, change: impl FnOnce(&mut Inner) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Newest account record on the relay.
    pub(crate) fn account_target(&self, last: i64) {
        self.with(|s| s.account.last = last);
    }

    pub(crate) fn account_page(&self, first: i64, at: i64, items: usize) {
        self.with(|s| s.account.advance(first, at, items));
    }

    pub(crate) fn account_done(&self) {
        self.with(|s| s.account.done = true);
    }

    /// Envelopes come in order of arrival, so their dates tell how much is missing.
    pub(crate) fn chat_page(&self, first_ms: i64, at_ms: i64, now_ms: i64, items: usize) {
        self.with(|s| {
            s.chat.last = now_ms;
            s.chat.advance(first_ms, at_ms, items);
        });
    }

    pub(crate) fn chat_done(&self) {
        self.with(|s| s.chat.done = true);
    }

    pub(crate) fn expect_history(&self) {
        self.with(|s| s.history_expected = true);
    }

    pub(crate) fn history_page(&self, after: i64, next: i64, last: i64, items: usize) {
        self.with(|s| {
            s.history_running = true;
            s.history.last = last;
            s.history.advance(after, next, items);
        });
    }

    /// The device that was asked sent everything, or stopped answering.
    pub(crate) fn history_finished(&self, complete: bool) {
        self.with(|s| {
            s.history_running = false;
            s.history.done |= complete;
        });
    }

    fn json(&self) -> serde_json::Value {
        self.with(|s| {
            let relay_done = s.account.done && s.chat.done;
            if relay_done && s.waiting_since.is_none() {
                s.waiting_since = Some(Instant::now());
            }
            let gave_up = !s.history_running
                && s.waiting_since
                    .is_some_and(|since| since.elapsed() >= HISTORY_GRACE);
            let done = relay_done && (s.history.done || !s.history_expected || gave_up);
            let (relay, history) = if s.history_expected {
                (45.0, 10.0)
            } else {
                (50.0, 0.0)
            };
            let percent =
                relay * (s.account.fraction() + s.chat.fraction()) + history * s.history.fraction();
            serde_json::json!({
                "done": done,
                // The last step is only taken when everything is here.
                "percent": if done { 100 } else { (percent as u32).min(99) },
                "account": s.account.json(),
                "chat": s.chat.json(),
                "history": s.history_expected.then(|| s.history.json()),
            })
        })
    }
}

pub(crate) fn status(state: &ApState) -> serde_json::Value {
    let mut status = state.sync.json();
    let error = state.social.get_local_meta("account_sync_error");
    status["error"] = match error {
        Ok(Some(error)) if !error.is_empty() && status["account"]["done"] == false => error.into(),
        _ => serde_json::Value::Null,
    };
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_from_the_first_record_and_ends_only_when_complete() {
        let sync = SyncProgress::default();
        assert_eq!(sync.json()["percent"], 0);
        // The account starts at a high position, because the relay hosts others too.
        sync.account_target(600);
        sync.account_page(500, 550, 50);
        assert_eq!(sync.json()["account"]["percent"], 50);
        assert_eq!(sync.json()["percent"], 25);
        sync.account_done();
        sync.chat_page(1_000, 2_000, 2_000, 10);
        let status = sync.json();
        assert_eq!(
            (&status["percent"], &status["done"]),
            (&99.into(), &false.into())
        );
        sync.chat_done();
        let status = sync.json();
        assert_eq!(
            (&status["percent"], &status["done"]),
            (&100.into(), &true.into())
        );
    }

    #[test]
    fn a_device_that_is_off_is_not_awaited_for_ever() {
        let sync = SyncProgress::default();
        sync.expect_history();
        sync.account_done();
        sync.chat_done();
        assert_eq!(sync.json()["done"], false);
        let past = Instant::now().checked_sub(HISTORY_GRACE).unwrap();
        sync.with(|s| s.waiting_since = Some(past));
        assert_eq!(sync.json()["done"], true);
        // It answered in the meantime: its history is worth the wait.
        sync.history_page(0, 10, 100, 10);
        assert_eq!(sync.json()["done"], false);
        assert_eq!(sync.json()["percent"], 91);
        sync.history_finished(true);
        assert_eq!(sync.json()["done"], true);
    }
}

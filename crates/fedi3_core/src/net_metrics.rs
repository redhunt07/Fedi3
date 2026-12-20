/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Default)]
pub struct NetMetrics {
    pub relay_connected: AtomicBool,
    pub relay_rx_bytes: AtomicU64,
    pub relay_tx_bytes: AtomicU64,
    pub relay_last_change_ms: AtomicU64,
    pub relay_rtt_ema_ms: AtomicU64,
    relay_last_error: Mutex<Option<String>>,

    pub p2p_enabled: AtomicBool,
    pub p2p_connected_peers: AtomicU64,
    pub p2p_public_discovery_ready: AtomicBool,
    pub p2p_known_peers: AtomicU64,
    pub p2p_peer_exchange_contacts: AtomicU64,
    pub p2p_active_peers: AtomicU64,
    pub p2p_rx_bytes: AtomicU64,
    pub p2p_tx_bytes: AtomicU64,
    pub p2p_rtt_ema_ms: AtomicU64,

    pub mailbox_active_peers: AtomicU64,
    pub mailbox_rx_bytes: AtomicU64,
    pub mailbox_tx_bytes: AtomicU64,
    pub mailbox_rtt_ema_ms: AtomicU64,

    /// Chat and call envelopes by delivery route, so the relay-free share is
    /// measurable (F2 acceptance criterion).
    pub chat_direct_total: AtomicU64,
    pub chat_relay_total: AtomicU64,
    pub chat_queued_total: AtomicU64,

    pub webrtc_sessions: AtomicU64,
    pub webrtc_active_peers: AtomicU64,
    pub webrtc_rx_bytes: AtomicU64,
    pub webrtc_tx_bytes: AtomicU64,

    pub auth_failures: AtomicU64,
    pub rate_limit_hits: AtomicU64,
    pub http_timeouts: AtomicU64,
    pub http_errors: AtomicU64,

    p2p_seen: Mutex<HashMap<String, u64>>,
    mailbox_seen: Mutex<HashMap<String, u64>>,
    webrtc_seen: Mutex<HashMap<String, u64>>,
}

/// H-48: hard cap on the peer maps so a flood of unique peer ids cannot grow memory without bound.
const MAX_SEEN_ENTRIES: usize = 10_000;

fn insert_capped(map: &mut HashMap<String, u64>, peer_id: &str) {
    let now = now_ms();
    map.insert(peer_id.to_string(), now);
    if map.len() > MAX_SEEN_ENTRIES {
        map.retain(|_, t| now.saturating_sub(*t) < 60_000);
        if map.len() > MAX_SEEN_ENTRIES {
            let overflow = map.len() - MAX_SEEN_ENTRIES;
            let victims: Vec<String> = map.keys().take(overflow).cloned().collect();
            for k in victims {
                map.remove(&k);
            }
        }
    }
}

impl NetMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_relay_connected(&self, v: bool) {
        self.relay_connected.store(v, Ordering::Relaxed);
        self.relay_last_change_ms.store(now_ms(), Ordering::Relaxed);
        if v {
            let mut g = self
                .relay_last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            *g = None;
        }
    }

    pub fn set_relay_error(&self, err: String) {
        self.set_relay_connected(false);
        let mut g = self
            .relay_last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *g = Some(err);
    }

    pub fn relay_rx_add(&self, n: u64) {
        self.relay_rx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn relay_tx_add(&self, n: u64) {
        self.relay_tx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn relay_rtt_update(&self, ms: u64) {
        // Zero is the "not measured" sentinel. Loopback and fast LAN round trips
        // can legitimately take less than one millisecond, so round them up.
        let ms = ms.max(1);
        let prev = self.relay_rtt_ema_ms.load(Ordering::Relaxed);
        let next = if prev == 0 {
            ms
        } else {
            (prev.saturating_mul(7).saturating_add(ms)) / 8
        };
        self.relay_rtt_ema_ms.store(next, Ordering::Relaxed);
    }

    pub fn set_p2p_enabled(&self, v: bool) {
        self.p2p_enabled.store(v, Ordering::Relaxed);
    }

    pub fn p2p_connected_peers_set(&self, n: u64) {
        self.p2p_connected_peers.store(n, Ordering::Relaxed);
    }

    pub fn p2p_peer_seen(&self, peer_id: &str) {
        let mut g = self.p2p_seen.lock().unwrap_or_else(|e| e.into_inner());
        insert_capped(&mut g, peer_id);
        self.p2p_active_peers
            .store(g.len() as u64, Ordering::Relaxed);
    }

    pub fn p2p_rx_add(&self, n: u64) {
        self.p2p_rx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn p2p_tx_add(&self, n: u64) {
        self.p2p_tx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn p2p_rtt_update(&self, ms: u64) {
        if ms == 0 {
            return;
        }
        let prev = self.p2p_rtt_ema_ms.load(Ordering::Relaxed);
        let next = if prev == 0 {
            ms
        } else {
            (prev.saturating_mul(7).saturating_add(ms)) / 8
        };
        self.p2p_rtt_ema_ms.store(next, Ordering::Relaxed);
    }

    pub fn mailbox_peer_seen(&self, peer_id: &str) {
        let mut g = self.mailbox_seen.lock().unwrap_or_else(|e| e.into_inner());
        insert_capped(&mut g, peer_id);
        self.mailbox_active_peers
            .store(g.len() as u64, Ordering::Relaxed);
    }

    pub fn mailbox_rx_add(&self, n: u64) {
        self.mailbox_rx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn mailbox_tx_add(&self, n: u64) {
        self.mailbox_tx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn mailbox_rtt_update(&self, ms: u64) {
        if ms == 0 {
            return;
        }
        let prev = self.mailbox_rtt_ema_ms.load(Ordering::Relaxed);
        let next = if prev == 0 {
            ms
        } else {
            (prev.saturating_mul(7).saturating_add(ms)) / 8
        };
        self.mailbox_rtt_ema_ms.store(next, Ordering::Relaxed);
    }

    pub fn webrtc_sessions_set(&self, n: u64) {
        self.webrtc_sessions.store(n, Ordering::Relaxed);
    }

    pub fn webrtc_peer_seen(&self, peer_id: &str) {
        let mut g = self.webrtc_seen.lock().unwrap_or_else(|e| e.into_inner());
        insert_capped(&mut g, peer_id);
        self.webrtc_active_peers
            .store(g.len() as u64, Ordering::Relaxed);
    }

    pub fn webrtc_rx_add(&self, n: u64) {
        self.webrtc_rx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn webrtc_tx_add(&self, n: u64) {
        self.webrtc_tx_bytes.fetch_add(n, Ordering::Relaxed);
    }

    pub fn auth_failure(&self) {
        self.auth_failures.fetch_add(1, Ordering::Relaxed);
    }

    pub fn rate_limit_hit(&self) {
        self.rate_limit_hits.fetch_add(1, Ordering::Relaxed);
    }

    pub fn http_timeout(&self) {
        self.http_timeouts.fetch_add(1, Ordering::Relaxed);
    }

    pub fn http_error(&self) {
        self.http_errors.fetch_add(1, Ordering::Relaxed);
    }

    pub fn prune_seen(&self, window_ms: u64) {
        let cutoff = now_ms().saturating_sub(window_ms);
        {
            let mut g = self.p2p_seen.lock().unwrap_or_else(|e| e.into_inner());
            g.retain(|_, t| *t >= cutoff);
            self.p2p_active_peers
                .store(g.len() as u64, Ordering::Relaxed);
        }
        {
            let mut g = self.mailbox_seen.lock().unwrap_or_else(|e| e.into_inner());
            g.retain(|_, t| *t >= cutoff);
            self.mailbox_active_peers
                .store(g.len() as u64, Ordering::Relaxed);
        }
        {
            let mut g = self.webrtc_seen.lock().unwrap_or_else(|e| e.into_inner());
            g.retain(|_, t| *t >= cutoff);
            self.webrtc_active_peers
                .store(g.len() as u64, Ordering::Relaxed);
        }
    }

    pub fn snapshot_json(&self) -> serde_json::Value {
        let last_error = self
            .relay_last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        self.prune_seen(60_000);
        serde_json::json!({
            "ts_ms": now_ms(),
            "relay": {
                "connected": self.relay_connected.load(Ordering::Relaxed),
                "rx_bytes": self.relay_rx_bytes.load(Ordering::Relaxed),
                "tx_bytes": self.relay_tx_bytes.load(Ordering::Relaxed),
                "last_change_ms": self.relay_last_change_ms.load(Ordering::Relaxed),
                "rtt_ms": self.relay_rtt_ema_ms.load(Ordering::Relaxed),
                "last_error": last_error,
            },
            "p2p": {
                "enabled": self.p2p_enabled.load(Ordering::Relaxed),
                "connected_peers": self.p2p_connected_peers.load(Ordering::Relaxed),
                "public_discovery_ready": self.p2p_public_discovery_ready.load(Ordering::Relaxed),
                "known_peers": self.p2p_known_peers.load(Ordering::Relaxed),
                "peer_exchange_contacts": self.p2p_peer_exchange_contacts.load(Ordering::Relaxed),
                "active_peers": self.p2p_active_peers.load(Ordering::Relaxed),
                "rx_bytes": self.p2p_rx_bytes.load(Ordering::Relaxed),
                "tx_bytes": self.p2p_tx_bytes.load(Ordering::Relaxed),
                "rtt_ms": self.p2p_rtt_ema_ms.load(Ordering::Relaxed),
            },
            "mailbox": {
                "active_peers": self.mailbox_active_peers.load(Ordering::Relaxed),
                "rx_bytes": self.mailbox_rx_bytes.load(Ordering::Relaxed),
                "tx_bytes": self.mailbox_tx_bytes.load(Ordering::Relaxed),
                "rtt_ms": self.mailbox_rtt_ema_ms.load(Ordering::Relaxed),
            },
            "webrtc": {
                "sessions": self.webrtc_sessions.load(Ordering::Relaxed),
                "active_peers": self.webrtc_active_peers.load(Ordering::Relaxed),
                "rx_bytes": self.webrtc_rx_bytes.load(Ordering::Relaxed),
                "tx_bytes": self.webrtc_tx_bytes.load(Ordering::Relaxed),
            },
            "chat": {
                "direct_total": self.chat_direct_total.load(Ordering::Relaxed),
                "relay_total": self.chat_relay_total.load(Ordering::Relaxed),
                "queued_total": self.chat_queued_total.load(Ordering::Relaxed),
            },
            "errors": {
                "auth_failures": self.auth_failures.load(Ordering::Relaxed),
                "rate_limit_hits": self.rate_limit_hits.load(Ordering::Relaxed),
                "http_timeouts": self.http_timeouts.load(Ordering::Relaxed),
                "http_errors": self.http_errors.load(Ordering::Relaxed),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn submillisecond_relay_rtt_is_recorded() {
        let metrics = super::NetMetrics::new();
        metrics.relay_rtt_update(0);
        assert_eq!(
            metrics
                .relay_rtt_ema_ms
                .load(std::sync::atomic::Ordering::Relaxed),
            1
        );
        metrics.relay_rtt_update(8);
        assert!(
            metrics
                .relay_rtt_ema_ms
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0
        );
    }

    use super::*;

    #[test]
    fn snapshot_contains_expected_fields() {
        let m = NetMetrics::new();
        m.set_relay_connected(true);
        m.relay_rx_add(10);
        let v = m.snapshot_json();
        assert!(v["relay"]["connected"].as_bool().unwrap());
        assert_eq!(v["relay"]["rx_bytes"].as_u64().unwrap(), 10);
        assert!(v.get("p2p").is_some());
        assert!(v.get("errors").is_some());
    }

    #[test]
    fn prune_removes_old_entries() {
        let m = NetMetrics::new();
        m.p2p_peer_seen("peer-a");
        {
            let mut g = m.p2p_seen.lock().unwrap_or_else(|e| e.into_inner());
            g.insert("peer-old".to_string(), 0);
        }
        m.prune_seen(60_000);
        let g = m.p2p_seen.lock().unwrap_or_else(|e| e.into_inner());
        assert!(g.contains_key("peer-a"));
        assert!(!g.contains_key("peer-old"));
    }

    #[test]
    fn poisoned_mutex_does_not_panic() {
        let m = std::sync::Arc::new(NetMetrics::new());
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _g = m2.p2p_seen.lock().unwrap();
            panic!("poison");
        })
        .join();
        m.p2p_peer_seen("peer-b");
        let v = m.snapshot_json();
        assert!(v["p2p"]["active_peers"].as_u64().unwrap() >= 1);
    }
}

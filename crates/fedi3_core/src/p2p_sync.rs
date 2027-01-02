/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::{Context as _, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::RelayHttpRequest;
use futures_util::stream::{self, StreamExt as _};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tracing::{info, warn};

use crate::ap::ApState;
use crate::delivery::is_public_activity;
use crate::p2p::P2pConfig;

#[derive(Debug, serde::Deserialize)]
struct SyncOutboxResp {
    items: Vec<serde_json::Value>,
    latest_ms: i64,
}

/// Followed peers asked at the same time.
const MAX_PARALLEL_PULLS: usize = 4;
/// How long the peer found in an actor document stays valid.
const PEER_TTL: Duration = Duration::from_secs(10 * 60);
/// Actors of other software have no peer: look again only now and then.
const NO_PEER_TTL: Duration = Duration::from_secs(3600);
const MAX_FAILURE_PAUSE: Duration = Duration::from_secs(10 * 60);

/// Peer ID and address hints of an actor.
type PeerHint = (String, Vec<String>);

/// What is known about a followed actor between two rounds. Without it every
/// round would download the actor document of every followed account.
#[derive(Default)]
struct Followed {
    /// The peer, when there is one, with the time to look it up again.
    peer: Option<(Option<PeerHint>, Instant)>,
    failures: u32,
    not_before: Option<Instant>,
}

impl Followed {
    fn due(&self, now: Instant) -> bool {
        self.not_before.is_none_or(|at| at <= now)
    }

    fn settle(&mut self, result: Result<()>, now: Instant) {
        match result {
            Ok(()) => {
                self.failures = 0;
                self.not_before = None;
            }
            Err(error) => {
                tracing::debug!(%error, "p2p sync skipped");
                self.failures = self.failures.saturating_add(1);
                let pause = Duration::from_secs(30u64 << self.failures.min(8));
                self.not_before = Some(now + pause.min(MAX_FAILURE_PAUSE));
            }
        }
    }
}

pub fn start_p2p_sync_worker(
    state: ApState,
    cfg: P2pConfig,
    mut shutdown: watch::Receiver<bool>,
) -> Option<tokio::task::JoinHandle<()>> {
    if !cfg.enable || !cfg.sync_enable.unwrap_or(true) {
        return None;
    }
    let interval_secs = cfg.sync_poll_secs.unwrap_or(30).clamp(5, 3600);
    // Outbox pulls are a network round-trip per followed peer. A backgrounded
    // client can let them wait without losing anything: the next foreground
    // sync catches up.
    let background_secs = interval_secs.saturating_mul(4).min(1800);
    let doze_secs = interval_secs.saturating_mul(10).min(3600);
    let batch_limit = cfg.sync_batch_limit.unwrap_or(50).clamp(1, 200);

    Some(tokio::spawn(async move {
        let mut known = HashMap::new();
        loop {
            tokio::select! {
                _ = crate::power::sleep(interval_secs, background_secs, doze_secs) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() { break; }
                    continue;
                }
            }
            if *shutdown.borrow() {
                break;
            }
            // A stop drops the round: cursors move only after a page is stored.
            tokio::select! {
                _ = sync_round(&state, &mut known, batch_limit) => {}
                _ = shutdown.changed() => {}
            }
        }
    }))
}

async fn sync_round(state: &ApState, known: &mut HashMap<String, Followed>, batch_limit: u32) {
    let Ok(following) = state.social.list_following_accepted_ids(1000) else {
        return;
    };
    // Keeps only who is still followed.
    let mut previous = std::mem::take(known);
    let (due, waiting): (Vec<_>, Vec<_>) = following
        .into_iter()
        .map(|actor_url| {
            let followed = previous.remove(&actor_url).unwrap_or_default();
            (actor_url, followed)
        })
        .partition(|(_, followed)| followed.due(Instant::now()));
    known.extend(waiting);
    let done: Vec<_> = stream::iter(due)
        .map(|(actor_url, mut followed)| async move {
            let result = sync_actor(state, &actor_url, &mut followed, batch_limit).await;
            followed.settle(result, Instant::now());
            (actor_url, followed)
        })
        .buffer_unordered(MAX_PARALLEL_PULLS)
        .collect()
        .await;
    known.extend(done);
}

/// Pulls the next page of an actor's public activities from its device.
async fn sync_actor(
    state: &ApState,
    actor_url: &str,
    followed: &mut Followed,
    batch_limit: u32,
) -> Result<()> {
    if followed
        .peer
        .as_ref()
        .is_none_or(|(_, until)| *until <= Instant::now())
    {
        let info = state.delivery.resolve_actor_info(actor_url).await?;
        let peer = info.p2p_peer_id.map(|id| (id, info.p2p_peer_addrs));
        let ttl = if peer.is_some() {
            PEER_TTL
        } else {
            NO_PEER_TTL
        };
        followed.peer = Some((peer, Instant::now() + ttl));
    }
    let Some((Some((peer_id, addrs)), _)) = &followed.peer else {
        return Ok(());
    };
    if !addrs.is_empty() {
        let _ = state
            .delivery
            .p2p_add_peer_addrs(peer_id, addrs.clone())
            .await;
    }

    let since = state.social.get_p2p_sync_since(actor_url).unwrap_or(0);
    let req = RelayHttpRequest {
        id: format!("sync-{}-{}", short_hash(actor_url), now_ms()),
        method: "GET".to_string(),
        path: "/.fedi3/sync/outbox".to_string(),
        query: format!("?since={since}&limit={batch_limit}"),
        headers: vec![("accept".to_string(), "application/json".to_string())],
        body_b64: String::new(),
    };
    let resp = state.delivery.p2p_request(peer_id, req).await?;
    anyhow::ensure!(
        (200..300).contains(&resp.status),
        "peer answered {}",
        resp.status
    );
    let page: SyncOutboxResp = serde_json::from_slice(&B64.decode(resp.body_b64)?)?;

    let mut stored: u32 = 0;
    for activity in page.items {
        let activity = crate::ap::without_boosted_content(&activity);
        if !is_public_activity(&activity)
            || !crate::ap::p2p_activity_allowed(state, &activity, actor_url).await
        {
            continue;
        }
        let ty = activity.get("type").and_then(|v| v.as_str());
        let activity_id = activity_dedup_id(&activity);
        let bytes = canonical_json_bytes(&activity);
        let new = state
            .social
            .store_synced_activity(&activity_id, actor_url, ty, &bytes)
            .context("P2P sync storage failed; retaining cursor")
            .inspect_err(|error| warn!("{error:#}"))?;
        if !new {
            continue;
        }
        // Apply Create/Update/Delete semantics so edits and deletions
        // received from Fedi3 peers also update feeds and objects.
        let _ = crate::ap::apply_activity_object_semantics(state, &activity).await;
        let _ = state.social.upsert_actor_meta(actor_url, true);
        stored = stored.saturating_add(1);
    }

    if page.latest_ms > since {
        let _ = state.social.set_p2p_sync_since(actor_url, page.latest_ms);
    }
    if stored > 0 {
        info!(peer=%peer_id, actor=%actor_url, stored, "p2p sync stored");
    }
    Ok(())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn short_hash(s: &str) -> String {
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(s.as_bytes());
    hex::encode(&h.finalize()[..8])
}

fn activity_dedup_id(activity: &serde_json::Value) -> String {
    if let Some(id) = activity.get("id").and_then(|v| v.as_str()) {
        let id = id.trim();
        if !id.is_empty() {
            return id.to_string();
        }
    }
    let bytes = canonical_json_bytes(activity);
    format!(
        "urn:fedi3:sync:{}",
        short_hash(&String::from_utf8_lossy(&bytes))
    )
}

fn canonical_json_bytes(v: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&canonicalize_json(v)).unwrap_or_else(|_| b"null".to_vec())
}

fn canonicalize_json(v: &serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(map) => {
            let mut keys = map.keys().cloned().collect::<Vec<_>>();
            keys.sort();
            let mut out = serde_json::Map::new();
            for k in keys {
                if let Some(val) = map.get(&k) {
                    out.insert(k, canonicalize_json(val));
                }
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(canonicalize_json).collect())
        }
        _ => v.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreachable_peer_is_asked_less_and_less_often() {
        let now = Instant::now();
        let mut followed = Followed::default();
        assert!(followed.due(now));
        let failed = || Err(anyhow::anyhow!("offline"));
        followed.settle(failed(), now);
        assert!(!followed.due(now + Duration::from_secs(59)));
        assert!(followed.due(now + Duration::from_secs(60)));
        for _ in 0..100 {
            followed.settle(failed(), now);
        }
        assert!(!followed.due(now + MAX_FAILURE_PAUSE - Duration::from_secs(1)));
        assert!(followed.due(now + MAX_FAILURE_PAUSE));
        followed.settle(Ok(()), now);
        assert!(followed.due(now));
    }
}

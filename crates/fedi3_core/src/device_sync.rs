/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::RelayHttpRequest;
use http::{HeaderMap, Method, Uri};
use tokio::sync::watch;
use tracing::info;

use crate::ap::ApState;
use crate::http_sig::sign_request_rsa_sha256;
use crate::p2p::{DidDiscoveryRecord, P2pConfig};

#[derive(Debug, serde::Deserialize)]
struct DeviceOutboxItem {
    id: String,
    created_at_ms: i64,
    activity: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
struct DeviceOutboxResp {
    did: Option<String>,
    items: Vec<DeviceOutboxItem>,
    latest_ms: i64,
}

#[derive(Debug, serde::Deserialize)]
struct DeviceInboxItem {
    id: String,
    created_at_ms: i64,
    activity: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
struct DeviceInboxResp {
    did: Option<String>,
    items: Vec<DeviceInboxItem>,
    latest_ms: i64,
}

pub fn start_device_sync_worker(
    state: ApState,
    cfg: P2pConfig,
    mut shutdown: watch::Receiver<bool>,
) -> Option<tokio::task::JoinHandle<()>> {
    if !cfg.enable || !cfg.device_sync_enable.unwrap_or(false) {
        return None;
    }
    // Foreground cadence is configurable (linked clients want prompt chat
    // replication); background and doze devices poll much more slowly so a
    // phone does not keep the radio awake for a sync that can wait.
    let interval_secs = cfg.device_sync_poll_secs.unwrap_or(5).max(2).min(300);
    // Chat already replicates through the spool poll; device sync can wait a
    // minute in the background without losing anything.
    let background_secs = (interval_secs * 12).clamp(60, 1200);
    let doze_secs = (interval_secs * 24).clamp(120, 3600);
    let batch_limit = cfg.sync_batch_limit.unwrap_or(50).max(1).min(200);

    let did = state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
        .cloned();
    let did = did?;

    state.sync.expect_history();
    Some(tokio::spawn(async move {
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

            let Ok(Some(rec)) = state.delivery.p2p_resolve_did(&did).await else {
                continue;
            };
            if let Err(e) = sync_with_did_record(&state, &did, &rec, batch_limit).await {
                info!("device sync failed: {e:#}");
            }
        }
    }))
}

/// Minimum time between two full account-state pulls from the same linked device.
///
/// The device outbox below stays on the fast cadence because it carries chat; the account
/// state (settings, bookmarks, read markers) pages through every record each time, and doing
/// that every five seconds kept both devices busy decrypting and verifying unchanged data.
const ACCOUNT_PULL_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

fn account_pull_due(self_peer: &str, peer_id: &str) -> bool {
    static LAST: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(String, String), std::time::Instant>>,
    > = std::sync::OnceLock::new();
    let Ok(mut last) = LAST.get_or_init(Default::default).lock() else {
        return true;
    };
    let now = std::time::Instant::now();
    // A process may run more than one core.
    let key = (self_peer.to_string(), peer_id.to_string());
    match last.get(&key) {
        Some(at) if now.duration_since(*at) < ACCOUNT_PULL_MIN_INTERVAL => false,
        _ => {
            last.insert(key, now);
            true
        }
    }
}

/// Minimum time between two full account-state pulls while the relay copies the state.
const ACCOUNT_PULL_WITH_RELAY: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

fn account_pull_key(peer_id: &str) -> String {
    format!("account_peer_pull_ms:{peer_id}")
}

/// The relay sends only the records that changed, a linked device all of them, several
/// megabytes each time. While the relay works, the device is only a second source.
fn full_account_pull_due(state: &ApState, peer_id: &str) -> bool {
    let meta = |key: &str| state.social.get_local_meta(key).ok().flatten();
    let relay_copies = state.cfg.relay_base_url.is_some()
        && state.cfg.relay_token.is_some()
        && meta("account_sync_last_ok").is_some()
        && meta("account_sync_error").is_none_or(|error| error.is_empty());
    if relay_copies && !crate::power::catch_up_allowed() {
        return false;
    }
    let last = meta(&account_pull_key(peer_id))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    pull_due(relay_copies, last, now_ms())
}

fn pull_due(relay_copies: bool, last_ms: i64, now_ms: i64) -> bool {
    !relay_copies || crate::power::elapsed(last_ms, now_ms, ACCOUNT_PULL_WITH_RELAY)
}

async fn sync_with_did_record(
    state: &ApState,
    did: &str,
    rec: &DidDiscoveryRecord,
    limit: u32,
) -> Result<()> {
    let self_peer = state.cfg.p2p_peer_id.as_deref().unwrap_or("");
    let mut peers = rec.peers.clone();
    peers.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
    peers.dedup_by(|a, b| a.peer_id == b.peer_id);

    for p in peers {
        if p.peer_id == self_peer || p.peer_id.trim().is_empty() {
            continue;
        }
        if !p.addrs.is_empty() {
            let _ = state
                .delivery
                .p2p_add_peer_addrs(&p.peer_id, p.addrs.clone())
                .await;
        }

        if account_pull_due(self_peer, &p.peer_id) {
            // The conversations first: a device that was just linked waits for them.
            let history = crate::chat_history::pull_peer(state, &p.peer_id, did).await;
            state.sync.history_finished(history.is_ok());
            if let Err(e) = history {
                tracing::debug!(peer=%p.peer_id, error=%e, "chat history not synced");
            }
            if full_account_pull_due(state, &p.peer_id)
                && crate::account_sync::pull_peer(state, &p.peer_id, did)
                    .await
                    .is_ok()
            {
                let _ = state
                    .social
                    .set_local_meta(&account_pull_key(&p.peer_id), &now_ms().to_string());
            }
        }

        let since_key = format!("device_sync_since:{}", p.peer_id);
        let since = state
            .social
            .get_local_meta(&since_key)
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);

        let query = format!("?since={since}&limit={limit}");
        let path = "/.fedi3/device/outbox".to_string();
        let uri: Uri = format!("http://localhost{path}{query}").parse()?;

        let mut headers = HeaderMap::new();
        headers.insert("Accept", "application/json".parse()?);
        headers.insert("Host", "localhost".parse()?);
        headers.insert("X-Fedi3-Did", did.parse()?);

        let key_id = format!(
            "{}/users/{}#main-key",
            state.cfg.public_base_url.trim_end_matches('/'),
            state.cfg.username
        );
        sign_request_rsa_sha256(
            &state.private_key_pem,
            &key_id,
            &Method::GET,
            &uri,
            &mut headers,
            &[],
            &["(request-target)", "host", "date", "digest"],
        )?;

        let req = RelayHttpRequest {
            id: format!("devsync-{}-{}", p.peer_id, now_ms()),
            method: "GET".to_string(),
            path,
            query,
            headers: headers_to_vec(&headers),
            body_b64: "".to_string(),
        };

        let resp = match state.delivery.p2p_request(&p.peer_id, req).await {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !(200..300).contains(&resp.status) {
            continue;
        }
        let body = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
        let out: DeviceOutboxResp = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if out.did.as_deref().filter(|v| *v == did).is_none() {
            continue;
        }

        let mut stored: u32 = 0;
        for it in out.items {
            let id = it.id.trim().to_string();
            if id.is_empty() {
                continue;
            }
            let bytes = serde_json::to_vec(&it.activity).unwrap_or_default();
            if bytes.is_empty() {
                continue;
            }
            let _ = state.social.store_outbox_at(&id, it.created_at_ms, bytes);
            // Keep the local object/feed view consistent when another device of
            // the same identity edited or deleted one of our posts.
            let _ = crate::ap::apply_activity_object_semantics(state, &it.activity).await;
            stored = stored.saturating_add(1);
        }

        if out.latest_ms > since {
            let _ = state
                .social
                .set_local_meta(&since_key, &out.latest_ms.to_string());
        }
        if stored > 0 {
            info!(peer=%p.peer_id, stored, "device sync stored");
        }

        // Inbox sync (same DID).
        let since_key = format!("device_sync_inbox_since:{}", p.peer_id);
        let since = state
            .social
            .get_local_meta(&since_key)
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);

        let query = format!("?since={since}&limit={limit}");
        let path = "/.fedi3/device/inbox".to_string();
        let uri: Uri = format!("http://localhost{path}{query}").parse()?;

        let mut headers = HeaderMap::new();
        headers.insert("Accept", "application/json".parse()?);
        headers.insert("Host", "localhost".parse()?);
        headers.insert("X-Fedi3-Did", did.parse()?);

        let key_id = format!(
            "{}/users/{}#main-key",
            state.cfg.public_base_url.trim_end_matches('/'),
            state.cfg.username
        );
        sign_request_rsa_sha256(
            &state.private_key_pem,
            &key_id,
            &Method::GET,
            &uri,
            &mut headers,
            &[],
            &["(request-target)", "host", "date", "digest"],
        )?;

        let req = RelayHttpRequest {
            id: format!("devsync-inbox-{}-{}", p.peer_id, now_ms()),
            method: "GET".to_string(),
            path,
            query,
            headers: headers_to_vec(&headers),
            body_b64: "".to_string(),
        };

        let resp = match state.delivery.p2p_request(&p.peer_id, req).await {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !(200..300).contains(&resp.status) {
            continue;
        }
        let body = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
        let inbox: DeviceInboxResp = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if inbox.did.as_deref().filter(|v| *v == did).is_none() {
            continue;
        }

        let mut stored_inbox: u32 = 0;
        for it in inbox.items {
            let id = it.id.trim().to_string();
            if id.is_empty() {
                continue;
            }
            // Dedup using the shared inbox_seen table.
            if !state.social.mark_inbox_seen(&id).unwrap_or(false) {
                continue;
            }
            let bytes = serde_json::to_vec(&it.activity).unwrap_or_default();
            if bytes.is_empty() {
                continue;
            }
            let actor = it.activity.get("actor").and_then(|v| v.as_str());
            let ty = it.activity.get("type").and_then(|v| v.as_str());
            let _ = state.social.store_inbox_activity_at(
                &id,
                it.created_at_ms,
                actor,
                ty,
                bytes.clone(),
            );
            // Only Create/Announce belong to the timeline. Update/Delete are applied
            // to the existing rows so edits/deletions sync correctly across devices.
            if matches!(ty, Some("Create") | Some("Announce")) {
                let already_present = if ty == Some("Create") {
                    crate::ap::activity_object_ref_id(&it.activity)
                        .map(|obj_id| {
                            state
                                .social
                                .feed_has_create_for_object(&obj_id)
                                .unwrap_or(false)
                        })
                        .unwrap_or(false)
                } else {
                    false
                };
                if !already_present {
                    let _ = state.social.insert_federated_feed_item(&id, actor, bytes);
                }
            }
            let _ = crate::ap::apply_activity_object_semantics(state, &it.activity).await;
            stored_inbox = stored_inbox.saturating_add(1);
        }

        if inbox.latest_ms > since {
            let _ = state
                .social
                .set_local_meta(&since_key, &inbox.latest_ms.to_string());
        }
        if stored_inbox > 0 {
            info!(peer=%p.peer_id, stored=stored_inbox, "device inbox sync stored");
        }
    }
    Ok(())
}

/// A GET request that proves this device holds the account key.
pub(crate) fn signed_get(
    state: &ApState,
    did: &str,
    path: &str,
    query: String,
) -> Result<RelayHttpRequest> {
    let uri: Uri = format!("http://localhost{path}{query}").parse()?;
    let mut headers = HeaderMap::new();
    headers.insert("Accept", "application/json".parse()?);
    headers.insert("Host", "localhost".parse()?);
    headers.insert("X-Fedi3-Did", did.parse()?);
    sign_request_rsa_sha256(
        &state.private_key_pem,
        &format!("{}#main-key", crate::ap::canonical_actor_url(&state.cfg)),
        &Method::GET,
        &uri,
        &mut headers,
        &[],
        &["(request-target)", "host", "date", "digest"],
    )?;
    Ok(RelayHttpRequest {
        id: format!("device-{}", crate::chat::random_id()),
        method: "GET".to_string(),
        path: path.to_string(),
        query,
        headers: headers_to_vec(&headers),
        body_b64: String::new(),
    })
}

fn headers_to_vec(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|vs| (k.to_string(), vs.to_string())))
        .collect()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_account_is_pulled_often_only_without_a_relay() {
        let day = 24 * 60 * 60 * 1000;
        assert!(pull_due(true, 0, day), "a device never read before");
        assert!(!pull_due(true, day, day + 60_000));
        assert!(pull_due(true, day, 2 * day));
        assert!(pull_due(false, day, day + 60_000));
    }
}

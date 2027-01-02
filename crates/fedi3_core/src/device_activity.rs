/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What this account is doing right now on each of its linked devices.
//!
//! A device that broadcasts a live or is in a call tells the account's other
//! devices through the encrypted chat spool: once when it starts, every
//! [`HEARTBEAT`] while it lasts and once when it ends. A device that crashes
//! stops refreshing, so its activity disappears on the others after
//! [`REMOTE_TTL`] instead of staying on screen for hours.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use crate::ap::ApState;
use crate::chat::{ChatEnvelope, ChatPayload};
use crate::ui_events::UiEvent;

/// Operation of the self-addressed chat payload that carries an activity.
pub const OP: &str = "device_activity";
pub const KIND_LIVE: &str = "live";
pub const KIND_CALL: &str = "call";

/// How often a running activity is announced again. The relay keeps every
/// envelope for months in a bounded queue shared with chat, so not too often.
const HEARTBEAT: Duration = Duration::from_secs(60);
/// Another device is believed for this long after its last announcement.
const REMOTE_TTL: Duration = Duration::from_secs(150);
/// The local app refreshes its activity while it lasts (a live is polled every
/// second, a call every few seconds); past this it crashed or was killed.
const LOCAL_TTL: Duration = Duration::from_secs(60);
const WORKER_TICK: Duration = Duration::from_secs(5);
/// Set while this device hosts a live, so a restart can clean up after it.
const HOSTED_LIVE_META: &str = "live_hosted";

/// One activity, as announced to the other devices.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceActivity {
    pub kind: String,
    /// Live id or call id.
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub started_at_ms: i64,
    pub active: bool,
}

struct Local {
    activity: DeviceActivity,
    refreshed: Instant,
    announced: Option<Instant>,
}

struct Remote {
    activity: DeviceActivity,
    /// Clock of the sending device: orders its own announcements.
    sent_at_ms: i64,
    seen: Instant,
}

/// Activities of this device and of the account's other devices.
#[derive(Default)]
pub struct DeviceActivities {
    local: Mutex<HashMap<String, Local>>,
    remote: Mutex<HashMap<(String, String), Remote>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl DeviceActivities {
    /// Starts or refreshes an activity of this device. Returns true when it
    /// is new and the other devices should hear about it at once.
    pub fn refresh_local(&self, kind: &str, id: &str, title: &str) -> bool {
        let mut local = self.local.lock().unwrap();
        if let Some(entry) = local.get_mut(kind).filter(|e| e.activity.id == id) {
            entry.refreshed = Instant::now();
            return false;
        }
        local.insert(
            kind.to_string(),
            Local {
                activity: DeviceActivity {
                    kind: kind.to_string(),
                    id: id.to_string(),
                    title: title.to_string(),
                    started_at_ms: now_ms(),
                    active: true,
                },
                refreshed: Instant::now(),
                announced: Some(Instant::now()),
            },
        );
        true
    }

    /// Keeps a running activity alive without starting one.
    pub fn touch_local(&self, kind: &str) {
        if let Some(entry) = self.local.lock().unwrap().get_mut(kind) {
            entry.refreshed = Instant::now();
        }
    }

    /// Ends an activity of this device; returns the final announcement.
    pub fn end_local(&self, kind: &str, id: &str) -> Option<DeviceActivity> {
        let mut local = self.local.lock().unwrap();
        if !local.get(kind).is_some_and(|e| e.activity.id == id) {
            return None;
        }
        local.remove(kind).map(|e| DeviceActivity {
            active: false,
            ..e.activity
        })
    }

    pub fn local(&self) -> Vec<DeviceActivity> {
        let local = self.local.lock().unwrap();
        local.values().map(|e| e.activity.clone()).collect()
    }

    fn local_expired(&self, ttl: Duration) -> Vec<DeviceActivity> {
        let local = self.local.lock().unwrap();
        local
            .values()
            .filter(|e| e.refreshed.elapsed() >= ttl)
            .map(|e| e.activity.clone())
            .collect()
    }

    fn local_due(&self, every: Duration) -> Vec<DeviceActivity> {
        let mut local = self.local.lock().unwrap();
        local
            .values_mut()
            .filter(|e| e.announced.is_none_or(|at| at.elapsed() >= every))
            .map(|e| {
                e.announced = Some(Instant::now());
                e.activity.clone()
            })
            .collect()
    }

    /// Applies an announcement of another device. Old ones (the spool keeps
    /// them for weeks) are ignored. Returns true when something changed.
    pub fn apply_remote(&self, device: &str, sent_at_ms: i64, activity: DeviceActivity) -> bool {
        if now_ms().saturating_sub(sent_at_ms) > REMOTE_TTL.as_millis() as i64 {
            return false;
        }
        let mut remote = self.remote.lock().unwrap();
        remote.retain(|_, r| r.seen.elapsed() < REMOTE_TTL);
        let key = (device.to_string(), activity.kind.clone());
        let old = remote.get(&key);
        if old.is_some_and(|r| r.sent_at_ms >= sent_at_ms) {
            return false;
        }
        // The end of an earlier activity must not hide the current one.
        if !activity.active && old.is_some_and(|r| r.activity.id != activity.id) {
            return false;
        }
        let changed = old.map(|r| &r.activity) != Some(&activity);
        // Ended activities stay until they expire: they outrank a late
        // heartbeat of the same activity.
        remote.insert(
            key,
            Remote {
                activity,
                sent_at_ms,
                seen: Instant::now(),
            },
        );
        changed
    }

    /// Running activities of the account's other devices.
    pub fn remote(&self) -> Vec<(String, DeviceActivity)> {
        let remote = self.remote.lock().unwrap();
        remote
            .iter()
            .filter(|(_, r)| r.activity.active && r.seen.elapsed() < REMOTE_TTL)
            .map(|((device, _), r)| (device.clone(), r.activity.clone()))
            .collect()
    }

    /// True while another device of the account broadcasts `live_id`.
    pub fn remote_live(&self, live_id: &str) -> bool {
        self.remote()
            .iter()
            .any(|(_, a)| a.kind == KIND_LIVE && a.id == live_id)
    }
}

/// Tells the account's other devices about an activity of this one.
pub async fn announce(state: &ApState, activity: &DeviceActivity) {
    let actor = crate::ap::local_actor(state);
    let thread_id = crate::ap::chat_dm_thread_id(std::slice::from_ref(&actor));
    let payload = ChatPayload {
        op: OP.to_string(),
        text: serde_json::to_string(activity).ok(),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.clone()),
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    };
    let envelope_id = format!("urn:fedi3:chat:device:{}", crate::chat::random_id());
    crate::chat::self_sync_chat_payload(state, &thread_id, &payload, &envelope_id).await;
}

/// Handles an announcement received through the spool.
pub fn handle_inbound(state: &ApState, env: &ChatEnvelope, payload: &ChatPayload) -> Result<()> {
    // Only the account itself speaks for its devices; the envelope signature
    // already proved the sender.
    if !crate::chat::is_local_actor(state, &env.sender_actor)
        || env.sender_device == crate::chat::device_id(&state.social)?
    {
        return Ok(());
    }
    let activity: DeviceActivity = serde_json::from_str(payload.text.as_deref().unwrap_or(""))?;
    let (kind, id) = (activity.kind.clone(), activity.id.clone());
    if state
        .devices
        .apply_remote(&env.sender_device, env.created_at_ms, activity)
    {
        let _ = state.ui_events.send(UiEvent::new(OP, Some(kind), Some(id)));
    }
    Ok(())
}

/// Marks `live_id` as broadcast from this device, before the app announces
/// it. Returns the earlier live whose app died without ending it, if any.
pub fn live_started(state: &ApState, live_id: &str, title: &str) -> Option<String> {
    let stale = hosted_live(state).filter(|id| id != live_id);
    let _ = state.social.set_local_meta(HOSTED_LIVE_META, live_id);
    state.devices.refresh_local(KIND_LIVE, live_id, title);
    stale
}

/// Tells the other devices about a live marked by [`live_started`].
pub async fn announce_live(state: &ApState, stale: Option<String>) {
    if let Some(stale) = stale {
        crate::ap::retract_live_announcement(state, &stale).await;
    }
    if let Some(activity) = state.devices.local().iter().find(|a| a.kind == KIND_LIVE) {
        announce(state, activity).await;
    }
}

/// Ends the broadcast of this device, if any: viewers, followers and the
/// account's other devices all learn about it here, whether the app asked for
/// it, crashed or was killed.
pub async fn end_live(state: &ApState) {
    let live_id = state.live.hosting_id().await.or_else(|| hosted_live(state));
    let outbound = state.live.stop().await;
    let retract = async {
        if let Some(live_id) = live_id {
            crate::ap::retract_live_announcement(state, &live_id).await;
            let _ = state.social.set_local_meta(HOSTED_LIVE_META, "");
            if let Some(ended) = state.devices.end_local(KIND_LIVE, &live_id) {
                announce(state, &ended).await;
            }
        }
    };
    // The viewers learn it at once, not after the announcement is gone.
    tokio::join!(crate::ap::send_live_signals(state, outbound), retract);
}

fn hosted_live(state: &ApState) -> Option<String> {
    state
        .social
        .get_local_meta(HOSTED_LIVE_META)
        .ok()
        .flatten()
        .filter(|id| !id.is_empty())
}

pub fn start_worker(
    state: ApState,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // A live left over from a previous run died with it.
        if hosted_live(&state).is_some() && state.live.hosting_id().await.is_none() {
            info!("ending a live interrupted by the last shutdown");
            end_live(&state).await;
        }
        loop {
            tokio::select! {
                _ = tokio::time::sleep(WORKER_TICK) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
            }
            for activity in state.devices.local_expired(LOCAL_TTL) {
                debug!(kind = %activity.kind, id = %activity.id, "abandoned activity ended");
                if activity.kind == KIND_LIVE {
                    end_live(&state).await;
                } else if let Some(ended) = state.devices.end_local(&activity.kind, &activity.id) {
                    announce(&state, &ended).await;
                }
            }
            for activity in state.devices.local_due(HEARTBEAT) {
                announce(&state, &activity).await;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(id: &str, active: bool) -> DeviceActivity {
        DeviceActivity {
            kind: KIND_LIVE.into(),
            id: id.into(),
            title: String::new(),
            started_at_ms: 1,
            active,
        }
    }

    #[test]
    fn remote_activity_follows_the_newest_announcement() {
        let devices = DeviceActivities::default();
        let now = now_ms();
        assert!(devices.apply_remote("phone", now, live("a", true)));
        assert!(devices.remote_live("a"));
        // A heartbeat changes nothing on screen.
        assert!(!devices.apply_remote("phone", now + 1, live("a", true)));
        assert!(devices.apply_remote("phone", now + 3, live("a", false)));
        assert!(!devices.remote_live("a"));
        // A heartbeat delivered after the end does not bring it back.
        assert!(!devices.apply_remote("phone", now + 2, live("a", true)));
        assert!(devices.remote().is_empty());
        // The late end of an older live does not hide the new one.
        assert!(devices.apply_remote("phone", now + 5, live("b", true)));
        assert!(!devices.apply_remote("phone", now + 6, live("a", false)));
        assert!(devices.remote_live("b"));
    }

    #[test]
    fn spooled_history_does_not_resurrect_an_old_activity() {
        let devices = DeviceActivities::default();
        assert!(!devices.apply_remote("phone", now_ms() - 200_000, live("a", true)));
        assert!(devices.remote().is_empty());
    }

    #[test]
    fn local_activity_expires_without_refresh_and_repeats_while_running() {
        let devices = DeviceActivities::default();
        assert!(devices.refresh_local(KIND_CALL, "c1", "Bob"));
        assert!(!devices.refresh_local(KIND_CALL, "c1", "Bob"));
        assert!(devices.local_due(HEARTBEAT).is_empty());
        assert_eq!(devices.local_due(Duration::ZERO).len(), 1);
        assert!(devices.local_expired(LOCAL_TTL).is_empty());
        assert_eq!(devices.local_expired(Duration::ZERO).len(), 1);
        assert!(devices.end_local(KIND_CALL, "other").is_none());
        assert!(!devices.end_local(KIND_CALL, "c1").unwrap().active);
        assert!(devices.local().is_empty());
    }
}

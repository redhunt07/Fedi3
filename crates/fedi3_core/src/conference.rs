/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Conference signalling on top of the SFU: the state machine that turns the
//! signed chat envelope into conference start/join/offer/answer/candidate and
//! end signals, and that runs the forwarding host when the local account is the
//! conference host.
//!
//! The signals travel in the existing signed chat envelope (`op == "call"`) as
//! `conference_*` actions, so no new wire protocol is introduced and the app
//! keeps polling the same call signal endpoint. Media never goes through the
//! chat envelope: the SFU host exchanges SDP and ICE with each participant and
//! forwards RTP, and the app talks to its local core through the conference
//! HTTP endpoints.

use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex as AsyncMutex;
use tracing::debug;

use crate::sfu::{SfuConfig, SfuHost};

/// Normalizes an ICE candidate produced by the app (snake_case) or by a peer so
/// serde always sees the camelCase field names of `RTCIceCandidateInit`
/// (`sdpMid`, `sdpMLineIndex`).
fn normalize_candidate(mut value: serde_json::Value) -> serde_json::Value {
    if let Some(object) = value.as_object_mut() {
        if !object.contains_key("sdpMid") {
            if let Some(mid) = object.remove("sdp_mid") {
                object.insert("sdpMid".into(), mid);
            }
        }
        if !object.contains_key("sdpMLineIndex") {
            if let Some(index) = object.remove("sdp_mline_index") {
                object.insert("sdpMLineIndex".into(), index);
            }
        }
        object.remove("sdp_mid");
        object.remove("sdp_mline_index");
    }
    value
}

/// A guest gives up on the host after this long without host signals and
/// promotes the first participant in the roster (deterministic election).
pub const DEFAULT_HOST_TIMEOUT: Duration = Duration::from_secs(15);
/// Hosts announce themselves this often so guests can tell a dead host apart
/// from a quiet conference.
const HOST_HEARTBEAT: Duration = Duration::from_secs(5);

/// Signal actions of a conference; carried as the `action` field of a call
/// signal, so a client that ignores them keeps working.
pub const ACTION_START: &str = "conference_start";
pub const ACTION_JOIN: &str = "conference_join";
pub const ACTION_OFFER: &str = "conference_offer";
pub const ACTION_ANSWER: &str = "conference_answer";
pub const ACTION_CANDIDATE: &str = "conference_candidate";
pub const ACTION_ROSTER: &str = "conference_roster";
pub const ACTION_HOST: &str = "conference_host";
pub const ACTION_END: &str = "conference_end";

/// Conference signal body, serialized into the call signal data.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConferenceWire {
    pub action: String,
    pub room_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_peer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl ConferenceWire {
    /// True when a call-signal action belongs to the conference state machine.
    pub fn is_conference(action: &str) -> bool {
        action.starts_with("conference_")
    }

    fn new(action: &str, room_id: &str) -> Self {
        Self {
            action: action.to_string(),
            room_id: room_id.to_string(),
            ..Default::default()
        }
    }
}

/// A signal the caller must deliver to `to_actor` over the chat envelope.
#[derive(Debug, Clone)]
pub struct Outbound {
    pub to_actor: String,
    pub wire: ConferenceWire,
}

/// Result of starting a conference as host: the offer for the local client and
/// the signals to send to the room members.
#[derive(Debug, Clone)]
pub struct HostStart {
    pub room_id: String,
    pub self_offer: String,
    pub outbound: Vec<Outbound>,
}

/// Role of the local account in the active conference.
enum Role {
    Host {
        sfu: SfuHost,
        host_peer_id: String,
    },
    Guest {
        host_actor: String,
        host_peer_id: String,
    },
}

struct Room {
    room_id: String,
    thread_id: String,
    role: Role,
    participants: Vec<String>,
    /// Offer the local client must apply (guest role).
    app_offer: Option<String>,
    /// ICE candidates the local client must add.
    app_candidates: Vec<serde_json::Value>,
    generation: u64,
    ended: bool,
    /// Guest: when the host was last heard from.
    last_host_seen: Option<Instant>,
    /// Host: when the last heartbeat was sent.
    last_heartbeat: Option<Instant>,
}

/// Conference state machine and SFU host for the local account.
pub struct ConferenceManager {
    local_actor: String,
    sfu_cfg: SfuConfig,
    enabled: bool,
    host_timeout: Duration,
    inner: AsyncMutex<Option<Room>>,
}

impl ConferenceManager {
    pub fn new(local_actor: String, sfu_cfg: SfuConfig, enabled: bool) -> Self {
        Self {
            local_actor,
            sfu_cfg,
            enabled,
            host_timeout: DEFAULT_HOST_TIMEOUT,
            inner: AsyncMutex::new(None),
        }
    }

    /// Overrides how long a guest waits for the host before promoting itself.
    pub fn with_host_timeout(mut self, timeout: Duration) -> Self {
        self.host_timeout = timeout;
        self
    }

    /// True when `p2p.conference_enable` is on.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Starts a conference as host: creates the SFU, reserves the local client
    /// as a participant and announces the conference to `members`.
    pub async fn start_host(
        &self,
        thread_id: &str,
        room_id: &str,
        host_peer_id: &str,
        members: Vec<String>,
    ) -> Result<HostStart> {
        if !self.enabled {
            return Err(anyhow!("conference is disabled (p2p.conference_enable)"));
        }
        let mut guard = self.inner.lock().await;
        if guard.is_some() {
            return Err(anyhow!("a conference is already active"));
        }
        let sfu = SfuHost::new(self.sfu_cfg.clone());
        let joined = sfu.join(&self.local_actor).await?;
        let mut participants = vec![self.local_actor.clone()];
        for member in &members {
            let member = member.trim_end_matches('/').to_string();
            if member != self.local_actor && !participants.contains(&member) {
                participants.push(member);
            }
        }

        let mut outbound = Vec::new();
        let mut start = ConferenceWire::new(ACTION_START, room_id);
        start.host_actor = Some(self.local_actor.clone());
        start.host_peer_id = Some(host_peer_id.to_string());
        start.participants = participants.clone();
        start.generation = Some(1);
        for member in &participants {
            if member != &self.local_actor {
                outbound.push(Outbound {
                    to_actor: member.clone(),
                    wire: start.clone(),
                });
            }
        }

        *guard = Some(Room {
            room_id: room_id.to_string(),
            thread_id: thread_id.to_string(),
            role: Role::Host {
                sfu,
                host_peer_id: host_peer_id.to_string(),
            },
            participants,
            app_offer: None,
            app_candidates: Vec::new(),
            generation: 1,
            ended: false,
            last_host_seen: None,
            last_heartbeat: None,
        });
        drop(guard);

        debug!(room = %room_id, "conference started as host");
        Ok(HostStart {
            room_id: room_id.to_string(),
            self_offer: joined.offer,
            outbound,
        })
    }

    /// Joins a conference announced by `host_actor` as a guest.
    pub async fn join(
        &self,
        thread_id: &str,
        room_id: &str,
        host_actor: &str,
        host_peer_id: &str,
    ) -> Result<Vec<Outbound>> {
        // Joining is not gated by `p2p.conference_enable`: the flag opts a device
        // into hosting an SFU, while any client can join a room it is invited to.
        let mut guard = self.inner.lock().await;
        if let Some(room) = guard.as_ref() {
            if room.room_id == room_id && !room.ended && room.app_offer.is_some() {
                // Already joined and waiting for the client to apply the offer.
                return Ok(Vec::new());
            }
        }
        *guard = Some(Room {
            room_id: room_id.to_string(),
            thread_id: thread_id.to_string(),
            role: Role::Guest {
                host_actor: host_actor.to_string(),
                host_peer_id: host_peer_id.to_string(),
            },
            participants: vec![self.local_actor.clone()],
            app_offer: None,
            app_candidates: Vec::new(),
            generation: 1,
            ended: false,
            last_host_seen: Some(Instant::now()),
            last_heartbeat: None,
        });
        drop(guard);

        let mut join = ConferenceWire::new(ACTION_JOIN, room_id);
        join.actor = Some(self.local_actor.clone());
        Ok(vec![Outbound {
            to_actor: host_actor.to_string(),
            wire: join,
        }])
    }

    /// Handles an inbound conference signal from `from_actor`.
    pub async fn on_inbound(
        &self,
        from_actor: &str,
        wire: &ConferenceWire,
    ) -> Result<Vec<Outbound>> {
        // Self-sync copies of our own signals come back through the spool: the
        // local manager already applied them, so they must not be re-processed.
        if from_actor.trim_end_matches('/') == self.local_actor.trim_end_matches('/') {
            return Ok(Vec::new());
        }
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            debug!(room = %wire.room_id, action = %wire.action, "conference signal with no active room");
            return Ok(Vec::new());
        };
        if wire.room_id != room.room_id || room.ended {
            return Ok(Vec::new());
        }
        if let Role::Guest { host_actor, .. } = &room.role {
            if from_actor.trim_end_matches('/') == host_actor.trim_end_matches('/')
                || wire
                    .host_actor
                    .as_deref()
                    .map(|actor| actor.trim_end_matches('/'))
                    == Some(host_actor.trim_end_matches('/'))
            {
                room.last_host_seen = Some(Instant::now());
            }
        }

        match wire.action.as_str() {
            ACTION_START => {
                if let Role::Guest {
                    host_actor,
                    host_peer_id,
                } = &mut room.role
                {
                    *host_actor = from_actor.trim_end_matches('/').to_string();
                    if let Some(peer) = &wire.host_peer_id {
                        *host_peer_id = peer.clone();
                    }
                }
                if !wire.participants.is_empty() {
                    room.participants = wire.participants.clone();
                }
                Ok(Vec::new())
            }
            ACTION_JOIN => {
                let actor = wire
                    .actor
                    .clone()
                    .unwrap_or_else(|| from_actor.trim_end_matches('/').to_string());
                let (sfu, host_peer_id) = match &room.role {
                    Role::Host { sfu, host_peer_id } => (sfu.clone(), host_peer_id.clone()),
                    Role::Guest { .. } => return Ok(Vec::new()),
                };
                let joined = sfu.join(&actor).await?;
                if !room.participants.contains(&actor) {
                    room.participants.push(actor.clone());
                }
                let mut outbound = Vec::new();
                let mut offer = ConferenceWire::new(ACTION_OFFER, &room.room_id);
                offer.host_actor = Some(self.local_actor.clone());
                offer.host_peer_id = Some(host_peer_id);
                offer.sdp = Some(joined.offer.clone());
                outbound.push(Outbound {
                    to_actor: actor.clone(),
                    wire: offer,
                });
                for (other, sdp) in joined.renegotiate {
                    // The host's own client is not reachable through the chat
                    // envelope it sends to itself: it picks the renegotiation
                    // offer up from the poll, so the host can receive the new
                    // participant's media.
                    if other.trim_end_matches('/') == self.local_actor.trim_end_matches('/') {
                        room.app_offer = Some(sdp);
                        continue;
                    }
                    let mut re_offer = ConferenceWire::new(ACTION_OFFER, &room.room_id);
                    re_offer.host_actor = Some(self.local_actor.clone());
                    re_offer.sdp = Some(sdp);
                    outbound.push(Outbound {
                        to_actor: other,
                        wire: re_offer,
                    });
                }
                let mut roster = ConferenceWire::new(ACTION_ROSTER, &room.room_id);
                roster.participants = room.participants.clone();
                roster.generation = Some(room.generation);
                for participant in room.participants.clone() {
                    if participant != self.local_actor {
                        outbound.push(Outbound {
                            to_actor: participant,
                            wire: roster.clone(),
                        });
                    }
                }
                Ok(outbound)
            }
            ACTION_ANSWER => {
                let actor = wire
                    .actor
                    .clone()
                    .unwrap_or_else(|| from_actor.trim_end_matches('/').to_string());
                let Role::Host { sfu, .. } = &room.role else {
                    return Ok(Vec::new());
                };
                let Some(sdp) = wire.sdp.clone() else {
                    return Ok(Vec::new());
                };
                sfu.apply_answer(&actor, sdp).await?;
                Ok(Vec::new())
            }
            ACTION_CANDIDATE => {
                let Some(candidate) = wire.candidate.clone() else {
                    return Ok(Vec::new());
                };
                match &room.role {
                    Role::Host { sfu, .. } => {
                        let Ok(init) = serde_json::from_value(normalize_candidate(candidate))
                        else {
                            return Ok(Vec::new());
                        };
                        sfu.add_ice_candidate(from_actor.trim_end_matches('/'), init)
                            .await?;
                    }
                    Role::Guest { .. } => room.app_candidates.push(candidate),
                }
                Ok(Vec::new())
            }
            ACTION_OFFER => {
                if let Some(sdp) = &wire.sdp {
                    room.app_offer = Some(sdp.clone());
                }
                Ok(Vec::new())
            }
            ACTION_ROSTER => {
                if !wire.participants.is_empty() {
                    room.participants = wire.participants.clone();
                }
                Ok(Vec::new())
            }
            ACTION_HOST => {
                if let Role::Guest {
                    host_actor,
                    host_peer_id,
                } = &mut room.role
                {
                    if let Some(actor) = &wire.host_actor {
                        *host_actor = actor.clone();
                    }
                    if let Some(peer) = &wire.host_peer_id {
                        *host_peer_id = peer.clone();
                    }
                    if let Some(generation) = wire.generation {
                        room.generation = generation;
                    }
                }
                Ok(Vec::new())
            }
            ACTION_END => {
                room.ended = true;
                if let Role::Host { sfu, .. } = &room.role {
                    for participant in room.participants.clone() {
                        if participant != self.local_actor {
                            sfu.leave(&participant).await;
                        }
                    }
                }
                debug!(room = %room.room_id, "conference ended");
                Ok(Vec::new())
            }
            other => {
                debug!(action = %other, "unknown conference action");
                Ok(Vec::new())
            }
        }
    }

    /// Applies the answer produced by the local client.
    pub async fn app_answer(&self, sdp: &str) -> Result<Vec<Outbound>> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            return Err(anyhow!("no active conference"));
        };
        match &room.role {
            Role::Host { sfu, .. } => {
                sfu.apply_answer(&self.local_actor, sdp.to_string()).await?;
                Ok(Vec::new())
            }
            Role::Guest {
                host_actor,
                host_peer_id,
            } => {
                let mut answer = ConferenceWire::new(ACTION_ANSWER, &room.room_id);
                answer.actor = Some(self.local_actor.clone());
                answer.host_peer_id = Some(host_peer_id.clone());
                answer.sdp = Some(sdp.to_string());
                Ok(vec![Outbound {
                    to_actor: host_actor.clone(),
                    wire: answer,
                }])
            }
        }
    }

    /// Forwards a candidate produced by the local client.
    pub async fn app_candidate(&self, candidate: serde_json::Value) -> Result<Vec<Outbound>> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            return Err(anyhow!("no active conference"));
        };
        match &room.role {
            Role::Host { sfu, .. } => {
                let init = serde_json::from_value(normalize_candidate(candidate))?;
                sfu.add_ice_candidate(&self.local_actor, init).await?;
                Ok(Vec::new())
            }
            Role::Guest { host_actor, .. } => {
                let mut wire = ConferenceWire::new(ACTION_CANDIDATE, &room.room_id);
                wire.actor = Some(self.local_actor.clone());
                wire.candidate = Some(normalize_candidate(candidate));
                Ok(vec![Outbound {
                    to_actor: host_actor.clone(),
                    wire,
                }])
            }
        }
    }

    /// Collects the ICE candidates the SFU gathered: the ones for the local
    /// client are queued for the app, the others become outbound signals.
    pub async fn poll_candidates(&self) -> Vec<Outbound> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            return Vec::new();
        };
        let Role::Host { sfu, .. } = &room.role else {
            return Vec::new();
        };
        let participants = room.participants.clone();
        let mut outbound = Vec::new();
        let mut local = Vec::new();
        for participant in participants {
            for candidate in sfu.take_candidates(&participant) {
                let Ok(value) = serde_json::to_value(&candidate) else {
                    continue;
                };
                if participant == self.local_actor {
                    local.push(value);
                    continue;
                }
                let mut wire = ConferenceWire::new(ACTION_CANDIDATE, &room.room_id);
                wire.host_actor = Some(self.local_actor.clone());
                wire.candidate = Some(value);
                outbound.push(Outbound {
                    to_actor: participant.clone(),
                    wire,
                });
            }
        }
        room.app_candidates.extend(local);
        outbound
    }

    /// Leaves the conference, announcing the end when the local account hosts it.
    pub async fn leave(&self) -> Vec<Outbound> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.take() else {
            return Vec::new();
        };
        match room.role {
            Role::Host { sfu, .. } => {
                let mut outbound = Vec::new();
                let mut end = ConferenceWire::new(ACTION_END, &room.room_id);
                end.host_actor = Some(self.local_actor.clone());
                end.reason = Some("host_left".to_string());
                for participant in room.participants.clone() {
                    if participant != self.local_actor {
                        sfu.leave(&participant).await;
                        outbound.push(Outbound {
                            to_actor: participant,
                            wire: end.clone(),
                        });
                    }
                }
                outbound
            }
            Role::Guest { host_actor, .. } => {
                let mut leave = ConferenceWire::new(ACTION_END, &room.room_id);
                leave.actor = Some(self.local_actor.clone());
                leave.reason = Some("left".to_string());
                vec![Outbound {
                    to_actor: host_actor,
                    wire: leave,
                }]
            }
        }
    }

    /// Host heartbeat: tells guests the host is alive. Returns the signals to
    /// send, at most one every five seconds.
    pub async fn heartbeat(&self) -> Vec<Outbound> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            return Vec::new();
        };
        let (host_peer_id, generation) = match &room.role {
            Role::Host { host_peer_id, .. } => (host_peer_id.clone(), room.generation),
            Role::Guest { .. } => return Vec::new(),
        };
        if room
            .last_heartbeat
            .is_some_and(|last| last.elapsed() < HOST_HEARTBEAT)
        {
            return Vec::new();
        }
        room.last_heartbeat = Some(Instant::now());
        let mut wire = ConferenceWire::new(ACTION_HOST, &room.room_id);
        wire.host_actor = Some(self.local_actor.clone());
        wire.host_peer_id = Some(host_peer_id);
        wire.generation = Some(generation);
        let Role::Host { sfu, .. } = &room.role else {
            return Vec::new();
        };
        room.participants
            .iter()
            .filter(|participant| {
                participant.trim_end_matches('/') != self.local_actor && sfu.connected(participant)
            })
            .map(|participant| Outbound {
                to_actor: participant.clone(),
                wire: wire.clone(),
            })
            .collect()
    }

    /// Promotes this guest to host when the host has been silent for too long
    /// and the local account is the first participant in the roster, which makes
    /// the election deterministic without extra consensus traffic.
    pub async fn evaluate_host_loss(&self) -> Vec<Outbound> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            return Vec::new();
        };
        if !matches!(room.role, Role::Guest { .. }) {
            return Vec::new();
        }
        let Some(last_seen) = room.last_host_seen else {
            return Vec::new();
        };
        if last_seen.elapsed() < self.host_timeout {
            return Vec::new();
        }
        let host_actor = match &room.role {
            Role::Guest { host_actor, .. } => host_actor.clone(),
            Role::Host { .. } => return Vec::new(),
        };
        // The dead host is not a candidate: the lowest remaining participant
        // takes over, so exactly one guest promotes itself.
        let mut roster: Vec<String> = room
            .participants
            .iter()
            .filter(|participant| {
                participant.trim_end_matches('/') != host_actor.trim_end_matches('/')
            })
            .cloned()
            .collect();
        roster.sort();
        let local = self.local_actor.trim_end_matches('/').to_string();
        if roster
            .first()
            .map(|actor| actor.trim_end_matches('/') != local)
            .unwrap_or(true)
        {
            return Vec::new();
        }

        let sfu = SfuHost::new(self.sfu_cfg.clone());
        let Ok(joined) = sfu.join(&self.local_actor).await else {
            return Vec::new();
        };
        let mut wire = ConferenceWire::new(ACTION_HOST, &room.room_id);
        wire.host_actor = Some(self.local_actor.clone());
        wire.generation = Some(room.generation + 1);
        room.generation += 1;
        room.app_offer = Some(joined.offer);
        room.role = Role::Host {
            sfu,
            host_peer_id: String::new(),
        };
        room.last_heartbeat = Some(Instant::now());
        debug!(room = %room.room_id, generation = room.generation, "guest promoted to conference host");
        room.participants
            .iter()
            .filter(|participant| participant.trim_end_matches('/') != self.local_actor)
            .map(|participant| Outbound {
                to_actor: participant.clone(),
                wire: wire.clone(),
            })
            .collect()
    }

    /// Drains the ICE candidates the local client must add.
    pub async fn take_app_candidates(&self) -> Vec<serde_json::Value> {
        let mut guard = self.inner.lock().await;
        match guard.as_mut() {
            Some(room) => std::mem::take(&mut room.app_candidates),
            None => Vec::new(),
        }
    }

    /// Snapshot for the app: role, room, roster and what the client must apply.
    pub async fn state_json(&self) -> serde_json::Value {
        let guard = self.inner.lock().await;
        let Some(room) = guard.as_ref() else {
            return serde_json::json!({ "active": false });
        };
        let connected: Vec<String> = match &room.role {
            Role::Host { sfu, .. } => room
                .participants
                .iter()
                .filter(|participant| sfu.connected(participant))
                .cloned()
                .collect(),
            Role::Guest { .. } => Vec::new(),
        };
        let (role, host_peer_id, forwarded) = match &room.role {
            Role::Host { sfu, host_peer_id } => {
                let (packets, bytes) = sfu.stats().snapshot();
                ("host", host_peer_id.clone(), Some((packets, bytes)))
            }
            Role::Guest { host_peer_id, .. } => ("guest", host_peer_id.clone(), None),
        };
        serde_json::json!({
            "active": !room.ended,
            "room_id": room.room_id,
            "thread_id": room.thread_id,
            "role": role,
            "host_peer_id": host_peer_id,
            "participants": room.participants,
            "connected": connected,
            "generation": room.generation,
            "offer": room.app_offer,
            "candidates": room.app_candidates,
            "forwarded": forwarded.map(|(packets, bytes)| serde_json::json!({
                "packets": packets,
                "bytes": bytes,
            })),
            "e2e": false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex as StdMutex};
    use std::time::Duration;

    use bytes::Bytes;
    use rtc::interceptor::Registry;
    use rtc::media_stream::MediaStreamTrack;
    use rtc::peer_connection::configuration::interceptor_registry::register_default_interceptors;
    use rtc::peer_connection::configuration::media_engine::MediaEngine;
    use rtc::peer_connection::configuration::RTCConfigurationBuilder;
    use rtc::peer_connection::sdp::RTCSessionDescription;
    use rtc::peer_connection::transport::RTCIceCandidateInit;
    use rtc::rtp;
    use rtc::rtp_transceiver::rtp_sender::{
        RTCRtpCodingParameters, RTCRtpEncodingParameters, RtpCodecKind,
    };
    use webrtc::media_stream::track_local::static_rtp::TrackLocalStaticRTP;
    use webrtc::media_stream::track_local::TrackLocal;
    use webrtc::media_stream::track_remote::{TrackRemote, TrackRemoteEvent};
    use webrtc::peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler,
        RTCPeerConnectionIceEvent, RTCPeerConnectionState,
    };

    use crate::sfu::{forward_payload_type, register_forward_codecs};

    const HOST_ACTOR: &str = "https://pc.example/users/host";
    const GUEST_ACTOR: &str = "https://android.example/users/guest";
    const ROOM: &str = "room-1";
    const VIDEO_SSRC: u32 = 0x2222_3333;

    struct ClientHandler {
        received: Arc<AtomicU64>,
        candidates: Arc<StdMutex<Vec<RTCIceCandidateInit>>>,
        connected: Arc<AtomicBool>,
    }

    #[async_trait::async_trait]
    impl PeerConnectionEventHandler for ClientHandler {
        async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
            if let Ok(init) = event.candidate.to_json() {
                if !init.candidate.is_empty() {
                    self.candidates.lock().unwrap().push(init);
                }
            }
        }

        async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
            if state == RTCPeerConnectionState::Connected {
                self.connected.store(true, Ordering::Release);
            }
        }

        async fn on_track(&self, track: Arc<dyn TrackRemote>) {
            let received = self.received.clone();
            tokio::spawn(async move {
                while let Some(event) = track.poll().await {
                    if let TrackRemoteEvent::OnRtpPacket(_) = event {
                        received.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    }

    struct Client {
        pc: Arc<dyn PeerConnection>,
        track: Arc<TrackLocalStaticRTP>,
        received: Arc<AtomicU64>,
        candidates: Arc<StdMutex<Vec<RTCIceCandidateInit>>>,
        connected: Arc<AtomicBool>,
    }

    async fn make_client() -> Result<Client> {
        let mut media_engine = MediaEngine::default();
        register_forward_codecs(&mut media_engine)?;
        let registry = register_default_interceptors(Registry::new(), &mut media_engine)?;
        let received = Arc::new(AtomicU64::new(0));
        let candidates = Arc::new(StdMutex::new(Vec::new()));
        let connected = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(ClientHandler {
            received: received.clone(),
            candidates: candidates.clone(),
            connected: connected.clone(),
        });
        let pc: Arc<dyn PeerConnection> = Arc::new(
            PeerConnectionBuilder::new()
                .with_configuration(RTCConfigurationBuilder::new().build())
                .with_media_engine(media_engine)
                .with_interceptor_registry(registry)
                .with_handler(handler as Arc<dyn PeerConnectionEventHandler>)
                .with_udp_addrs(vec!["127.0.0.1:0".to_string()])
                .build()
                .await?,
        );
        let media_track = MediaStreamTrack::new(
            "client-stream".to_string(),
            "client-video".to_string(),
            "client video".to_string(),
            RtpCodecKind::Video,
            vec![RTCRtpEncodingParameters {
                rtp_coding_parameters: RTCRtpCodingParameters {
                    ssrc: Some(VIDEO_SSRC),
                    ..Default::default()
                },
                codec: rtc::rtp_transceiver::rtp_sender::RTCRtpCodec {
                    mime_type: "video/VP8".to_string(),
                    clock_rate: 90_000,
                    channels: 0,
                    sdp_fmtp_line: String::new(),
                    rtcp_feedback: Vec::new(),
                },
                ..Default::default()
            }],
        );
        let track = Arc::new(TrackLocalStaticRTP::new(media_track));
        pc.add_track(track.clone()).await?;
        Ok(Client {
            pc,
            track,
            received,
            candidates,
            connected,
        })
    }

    async fn answer_offer(client: &Client, offer: &str) -> Result<String> {
        client
            .pc
            .set_remote_description(RTCSessionDescription::offer(offer.to_string())?)
            .await?;
        let answer = client.pc.create_answer(None).await?;
        client.pc.set_local_description(answer.clone()).await?;
        Ok(answer.sdp)
    }

    async fn add_candidates(client: &Client, values: Vec<serde_json::Value>) {
        for value in values {
            if let Ok(init) = serde_json::from_value::<RTCIceCandidateInit>(value) {
                let _ = client.pc.add_ice_candidate(init).await;
            }
        }
    }

    /// Runs the signalling until both clients are connected.
    async fn connect(
        host: &ConferenceManager,
        guest: &ConferenceManager,
        host_client: &Client,
        guest_client: &Client,
    ) -> Result<()> {
        for _ in 0..200 {
            let host_out = host.poll_candidates().await;
            add_candidates(host_client, host.take_app_candidates().await).await;
            for outbound in host_out {
                if outbound.to_actor == GUEST_ACTOR {
                    guest.on_inbound(HOST_ACTOR, &outbound.wire).await?;
                }
            }
            add_candidates(guest_client, guest.take_app_candidates().await).await;

            let guest_candidates = std::mem::take(&mut *guest_client.candidates.lock().unwrap());
            for candidate in guest_candidates {
                let wire = guest
                    .app_candidate(serde_json::to_value(&candidate)?)
                    .await?;
                for outbound in wire {
                    host.on_inbound(GUEST_ACTOR, &outbound.wire).await?;
                }
            }
            let host_candidates = std::mem::take(&mut *host_client.candidates.lock().unwrap());
            for candidate in host_candidates {
                host.app_candidate(serde_json::to_value(&candidate)?)
                    .await?;
            }

            if host_client.connected.load(Ordering::Acquire)
                && guest_client.connected.load(Ordering::Acquire)
            {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(anyhow!("conference clients did not connect"))
    }

    fn video_packet(seq: u16) -> rtp::Packet {
        rtp::Packet {
            header: rtp::Header {
                version: 2,
                payload_type: forward_payload_type(RtpCodecKind::Video),
                sequence_number: seq,
                timestamp: seq as u32 * 3000,
                ssrc: VIDEO_SSRC,
                ..Default::default()
            },
            payload: Bytes::from(vec![0u8; 200]),
        }
    }

    fn manager(local_actor: &str) -> ConferenceManager {
        ConferenceManager::new(
            local_actor.to_string(),
            SfuConfig {
                ice_servers: Vec::new(),
                bind_addrs: vec!["127.0.0.1:0".to_string()],
            },
            true,
        )
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn host_connects_guest_and_forwards_media() -> Result<()> {
        let host = manager(HOST_ACTOR);
        let guest = manager(GUEST_ACTOR);

        let started = host
            .start_host("thread-1", ROOM, "peer-host", vec![GUEST_ACTOR.to_string()])
            .await?;
        assert!(!started.self_offer.is_empty());
        assert_eq!(started.outbound.len(), 1);
        assert_eq!(started.outbound[0].wire.action, ACTION_START);

        let host_client = make_client().await?;
        let host_answer = answer_offer(&host_client, &started.self_offer).await?;
        host.app_answer(&host_answer).await?;

        let joins = guest
            .join("thread-1", ROOM, HOST_ACTOR, "peer-host")
            .await?;
        assert_eq!(joins.len(), 1);
        assert_eq!(joins[0].wire.action, ACTION_JOIN);
        let out = host.on_inbound(GUEST_ACTOR, &joins[0].wire).await?;
        let offer = out
            .iter()
            .find(|o| o.wire.action == ACTION_OFFER && o.to_actor == GUEST_ACTOR)
            .expect("host must offer media to the guest")
            .clone();
        assert!(
            out.iter().any(|o| o.wire.action == ACTION_ROSTER),
            "the host must announce the roster"
        );
        guest.on_inbound(HOST_ACTOR, &offer.wire).await?;

        // The host's own client cannot receive a chat envelope from itself, so
        // the renegotiation offer that carries the new participant's media is
        // exposed through the poll: the host must see a new offer here, or it
        // would never render the guest's camera.
        let host_state = host.state_json().await;
        let host_renegotiation = host_state["offer"]
            .as_str()
            .expect("the host must poll the renegotiation offer")
            .to_string();
        assert_ne!(
            host_renegotiation, started.self_offer,
            "the host offer must be replaced by the renegotiation offer"
        );

        let state = guest.state_json().await;
        let guest_offer = state["offer"].as_str().expect("guest offer").to_string();
        assert_eq!(state["role"], "guest");
        assert_eq!(state["e2e"], false);
        let guest_client = make_client().await?;
        let guest_answer = answer_offer(&guest_client, &guest_offer).await?;
        let answers = guest.app_answer(&guest_answer).await?;
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0].wire.action, ACTION_ANSWER);
        host.on_inbound(GUEST_ACTOR, &answers[0].wire).await?;

        connect(&host, &guest, &host_client, &guest_client).await?;

        // The host's client applies the renegotiation offer and answers it, so
        // the guest's upload reaches the host's own leg as well.
        let host_client_answer = answer_offer(&host_client, &host_renegotiation).await?;
        host.app_answer(&host_client_answer).await?;

        // The guest's upload must reach the host's own leg as well.
        for seq in 0..20u16 {
            guest_client.track.write_rtp(video_packet(seq)).await?;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let mut host_received = 0;
        for _ in 0..100 {
            host_received = host_client.received.load(Ordering::Relaxed);
            if host_received > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(
            host_received > 0,
            "the host must receive the guest's media after the renegotiation"
        );

        for seq in 0..20u16 {
            host_client.track.write_rtp(video_packet(seq)).await?;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let mut received = 0;
        for _ in 0..100 {
            received = guest_client.received.load(Ordering::Relaxed);
            if received > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let state = host.state_json().await;
        let forwarded = &state["forwarded"];
        println!(
            "conference test: guest received {received} packets, host forwarded {}",
            forwarded["packets"]
        );
        assert!(received > 0, "the guest must receive the forwarded video");
        assert!(forwarded["packets"].as_u64().unwrap_or(0) > 0);

        let ended = host.leave().await;
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].wire.action, ACTION_END);
        guest.on_inbound(HOST_ACTOR, &ended[0].wire).await?;
        assert_eq!(guest.state_json().await["active"], false);
        assert_eq!(host.state_json().await["active"], false);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn guest_promotes_itself_when_the_host_disappears() -> Result<()> {
        let host = manager(HOST_ACTOR);
        let guest = manager(GUEST_ACTOR).with_host_timeout(Duration::from_millis(40));

        host.start_host("thread-1", ROOM, "peer-host", vec![GUEST_ACTOR.to_string()])
            .await?;
        let joins = guest
            .join("thread-1", ROOM, HOST_ACTOR, "peer-host")
            .await?;
        let out = host.on_inbound(GUEST_ACTOR, &joins[0].wire).await?;
        for signal in &out {
            if signal.to_actor == GUEST_ACTOR {
                guest.on_inbound(HOST_ACTOR, &signal.wire).await?;
            }
        }
        let state = guest.state_json().await;
        assert_eq!(state["role"], "guest");
        assert!(state["offer"].as_str().is_some());

        // The host stops sending signals: after the timeout the guest promotes
        // itself and announces the new generation.
        tokio::time::sleep(Duration::from_millis(80)).await;
        let promoted = guest.evaluate_host_loss().await;
        assert!(
            promoted.iter().any(|o| o.wire.action == ACTION_HOST),
            "the guest must announce itself as the new host"
        );
        assert!(
            promoted.iter().all(|o| o.wire.generation == Some(2)),
            "the election must bump the generation"
        );
        let state = guest.state_json().await;
        assert_eq!(state["role"], "host");
        assert!(
            state["offer"].as_str().is_some(),
            "the promoted host must offer media to its own client"
        );
        assert_eq!(state["generation"], 2);
        Ok(())
    }

    #[test]
    fn candidate_json_accepts_both_key_spellings() {
        let legacy = serde_json::json!({
            "candidate": "candidate:1 1 udp 1 127.0.0.1 5000 typ host",
            "sdp_mid": "0",
            "sdp_mline_index": 0,
        });
        let normalized = normalize_candidate(legacy);
        assert_eq!(normalized["sdpMLineIndex"], 0);
        assert_eq!(normalized["sdpMid"], "0");
        assert!(normalized.get("sdp_mid").is_none());
        let init: crate::sfu::RTCIceCandidateInit =
            serde_json::from_value(normalized).expect("legacy keys must deserialize");
        assert_eq!(init.sdp_mline_index, Some(0));
        assert_eq!(init.sdp_mid.as_deref(), Some("0"));

        let current = serde_json::json!({
            "candidate": "candidate:2 1 udp 2 127.0.0.1 5001 typ host",
            "sdp_mid": "1",
            "sdpMLineIndex": 1,
        });
        let init: crate::sfu::RTCIceCandidateInit =
            serde_json::from_value(normalize_candidate(current)).expect("camelCase must work");
        assert_eq!(init.sdp_mline_index, Some(1));
        assert_eq!(init.sdp_mid.as_deref(), Some("1"));
    }

    #[tokio::test]
    async fn signals_ignore_unknown_rooms_and_actions() -> Result<()> {
        let host = manager(HOST_ACTOR);
        host.start_host("thread-1", ROOM, "peer-host", Vec::new())
            .await?;
        let mut wire = ConferenceWire::new(ACTION_JOIN, "other-room");
        wire.actor = Some(GUEST_ACTOR.to_string());
        assert!(host.on_inbound(GUEST_ACTOR, &wire).await?.is_empty());

        let mut unknown = ConferenceWire::new("conference_unknown", ROOM);
        unknown.actor = Some(GUEST_ACTOR.to_string());
        assert!(host.on_inbound(GUEST_ACTOR, &unknown).await?.is_empty());
        assert_eq!(host.state_json().await["role"], "host");
        Ok(())
    }
}

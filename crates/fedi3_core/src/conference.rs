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
//! `conference_*` actions, so no new wire protocol is introduced. Media never
//! goes through the chat envelope: the SFU host exchanges SDP and ICE with each
//! participant and forwards RTP, and the app talks to its local core through the
//! conference HTTP endpoints.
//!
//! Who may do what follows from the signature of the envelope, never from the
//! fields inside: only invited people join, only the host makes offers, and a
//! participant can end nothing but its own presence. When the host leaves or
//! disappears another participant takes over and the others join it.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex as AsyncMutex;
use tracing::debug;

use crate::sfu::{SfuConfig, SfuHost, SfuOffer};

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

/// A guest gives up on the host after this long without host signals or media,
/// and the first participant in the roster takes over.
pub const DEFAULT_HOST_TIMEOUT: Duration = Duration::from_secs(15);
/// Hosts announce themselves this often so guests can tell a dead host apart
/// from a quiet conference.
const HOST_HEARTBEAT: Duration = Duration::from_secs(5);
/// An offer or a join without an answer is sent again after this long.
const SIGNAL_RETRY: Duration = Duration::from_secs(5);
/// A participant without a connection for this long is taken out of the room.
const PARTICIPANT_TIMEOUT: Duration = Duration::from_secs(45);
/// A new host looks for the participants of the old one for this long.
const TAKEOVER_WINDOW: Duration = Duration::from_secs(60);
/// The app polls every few seconds; a room it left behind does not block the
/// next conference.
const APP_TIMEOUT: Duration = Duration::from_secs(30);
/// Envelopes remembered to recognize copies that came by another route.
const DELIVERY_HISTORY: usize = 512;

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
    /// `audio` or `video`: what the call was started with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    /// Connection of the host that an offer, answer or candidate belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<u64>,
    /// Number of an offer in its session, repeated by the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<u64>,
    /// Participant that goes on as host when the host leaves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor: Option<String>,
}

impl ConferenceWire {
    /// True when a call-signal action belongs to the conference state machine.
    pub fn is_conference(action: &str) -> bool {
        action.starts_with("conference_")
    }

    /// True for the signals that say whether a conference rings, was answered
    /// or is over. The others only matter to the room and are not stored.
    pub fn is_call_state(action: &str) -> bool {
        matches!(action, ACTION_START | ACTION_JOIN | ACTION_END)
    }

    fn new(action: &str, room_id: &str) -> Self {
        Self {
            action: action.to_string(),
            room_id: room_id.to_string(),
            ..Default::default()
        }
    }

    fn offer(room_id: &str, host_actor: &str, offer: SfuOffer) -> Self {
        Self {
            host_actor: Some(host_actor.to_string()),
            sdp: Some(offer.sdp),
            session: Some(offer.session),
            sequence: Some(offer.sequence),
            ..Self::new(ACTION_OFFER, room_id)
        }
    }

    fn offer_key(&self) -> Option<(u64, u64)> {
        Some((self.session?, self.sequence?))
    }
}

/// A signal the caller must deliver to `to_actor` over the chat envelope of
/// `thread_id`.
#[derive(Debug, Clone)]
pub struct Outbound {
    pub thread_id: String,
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
    Host(Hosting),
    Guest(Guest),
}

struct Hosting {
    sfu: SfuHost,
    host_peer_id: String,
    last_heartbeat: Option<Instant>,
    /// Participants of the host this one took over from, told about the change
    /// until they join or the window closes.
    takeover: Option<(Instant, Vec<String>)>,
}

struct Guest {
    host_actor: String,
    host_peer_id: String,
    last_join: Instant,
    last_host_seen: Instant,
    /// The host answered at least once.
    contacted: bool,
    /// The host said that it is leaving.
    host_left: bool,
}

/// Offer the local client has to answer.
#[derive(Clone)]
struct AppOffer {
    /// Changes when the client has to start from a new connection.
    connection: String,
    /// Session and sequence; hosts before 0.12.13 do not number their offers.
    key: Option<(u64, u64)>,
    sdp: String,
    answer: Option<String>,
}

struct Room {
    room_id: String,
    thread_id: String,
    media: Option<String>,
    role: Role,
    /// People who may join: the members the conference was announced to.
    invited: Vec<String>,
    /// People in the room, as far as the local account knows.
    participants: Vec<String>,
    app_offer: Option<AppOffer>,
    /// ICE candidates the local client must add.
    app_candidates: Vec<serde_json::Value>,
    generation: u64,
    ended: Option<String>,
    last_poll: Instant,
}

fn same_actor(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

fn contains_actor(list: &[String], actor: &str) -> bool {
    list.iter().any(|known| same_actor(known, actor))
}

fn push_actor(list: &mut Vec<String>, actor: &str) {
    if !contains_actor(list, actor) {
        list.push(actor.trim_end_matches('/').to_string());
    }
}

impl Room {
    fn outbound(&self, to_actor: &str, wire: ConferenceWire) -> Outbound {
        Outbound {
            thread_id: self.thread_id.clone(),
            to_actor: to_actor.trim_end_matches('/').to_string(),
            wire,
        }
    }

    fn set_offer(&mut self, host: &str, key: Option<(u64, u64)>, sdp: String) {
        let connection = match key {
            Some((session, _)) => format!("{host} {} {session}", self.generation),
            None => format!("{host} {}", self.generation),
        };
        if self
            .app_offer
            .as_ref()
            .is_some_and(|old| old.connection != connection)
        {
            self.app_candidates.clear();
        }
        self.app_offer = Some(AppOffer {
            connection,
            key,
            sdp,
            answer: None,
        });
    }

    /// Offers of the SFU: the local client gets its own from the poll, because
    /// nobody sends a chat envelope to itself.
    fn deliver_offers(&mut self, local: &str, offers: Vec<(String, SfuOffer)>) -> Vec<Outbound> {
        let mut outbound = Vec::new();
        for (actor, offer) in offers {
            if same_actor(&actor, local) {
                self.set_offer(local, Some((offer.session, offer.sequence)), offer.sdp);
            } else {
                let wire = ConferenceWire::offer(&self.room_id, local, offer);
                outbound.push(self.outbound(&actor, wire));
            }
        }
        outbound
    }

    /// Tells everybody in the room who is there. Host only.
    fn announce_roster(&mut self, local: &str) -> Vec<Outbound> {
        let Role::Host(hosting) = &self.role else {
            return Vec::new();
        };
        self.participants = hosting.sfu.participants();
        self.participants.sort();
        let mut roster = ConferenceWire::new(ACTION_ROSTER, &self.room_id);
        roster.participants = self.participants.clone();
        roster.generation = Some(self.generation);
        self.participants
            .iter()
            .filter(|actor| !same_actor(actor, local))
            .map(|actor| self.outbound(actor, roster.clone()))
            .collect()
    }

    /// Joins `host` as a guest, forgetting the connection to an earlier one.
    fn join_host(&mut self, local: &str, host: &str, host_peer_id: Option<String>) -> Outbound {
        self.role = Role::Guest(Guest {
            host_actor: host.trim_end_matches('/').to_string(),
            host_peer_id: host_peer_id.unwrap_or_default(),
            last_join: Instant::now(),
            last_host_seen: Instant::now(),
            contacted: false,
            host_left: false,
        });
        self.app_offer = None;
        self.app_candidates.clear();
        self.join_signal(local, host)
    }

    fn join_signal(&self, local: &str, host: &str) -> Outbound {
        let mut join = ConferenceWire::new(ACTION_JOIN, &self.room_id);
        join.actor = Some(local.to_string());
        self.outbound(host, join)
    }
}

/// Conference state machine and SFU host for the local account.
pub struct ConferenceManager {
    local_actor: String,
    sfu_cfg: SfuConfig,
    enabled: bool,
    host_timeout: Duration,
    inner: AsyncMutex<Option<Room>>,
    delivered: Mutex<VecDeque<String>>,
}

impl ConferenceManager {
    pub fn new(local_actor: String, sfu_cfg: SfuConfig, enabled: bool) -> Self {
        Self {
            local_actor: local_actor.trim_end_matches('/').to_string(),
            sfu_cfg,
            enabled,
            host_timeout: DEFAULT_HOST_TIMEOUT,
            inner: AsyncMutex::new(None),
            delivered: Mutex::default(),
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

    /// False when an envelope with this id was already handled: the same one
    /// arrives directly, through the tunnel and from the spool, and a repeated
    /// join would replace a connection that is being set up.
    pub fn first_delivery(&self, message_id: &str) -> bool {
        crate::live::remember(
            &mut self.delivered.lock().unwrap(),
            message_id,
            DELIVERY_HISTORY,
        )
    }

    /// Starts a conference as host: creates the SFU, reserves the local client
    /// as a participant and announces the conference to `members`.
    pub async fn start_host(
        &self,
        thread_id: &str,
        room_id: &str,
        host_peer_id: &str,
        members: Vec<String>,
        media: Option<String>,
    ) -> Result<HostStart> {
        if !self.enabled {
            return Err(anyhow!("conference is disabled (p2p.conference_enable)"));
        }
        let mut guard = self.inner.lock().await;
        if guard
            .as_ref()
            .is_some_and(|room| room.ended.is_none() && room.last_poll.elapsed() < APP_TIMEOUT)
        {
            return Err(anyhow!("a conference is already active"));
        }
        let mut outbound = self.close_room(guard.take()).await;

        let sfu = SfuHost::new(self.sfu_cfg.clone());
        let joined = sfu.join(&self.local_actor).await?;
        let self_offer = joined.offer.sdp.clone();
        let mut invited = vec![self.local_actor.clone()];
        for member in &members {
            push_actor(&mut invited, member);
        }
        let mut room = Room {
            room_id: room_id.to_string(),
            thread_id: thread_id.to_string(),
            media: media.clone(),
            role: Role::Host(Hosting {
                sfu,
                host_peer_id: host_peer_id.to_string(),
                last_heartbeat: None,
                takeover: None,
            }),
            invited,
            participants: vec![self.local_actor.clone()],
            app_offer: None,
            app_candidates: Vec::new(),
            generation: 1,
            ended: None,
            last_poll: Instant::now(),
        };
        room.deliver_offers(
            &self.local_actor,
            vec![(self.local_actor.clone(), joined.offer)],
        );

        let mut start = ConferenceWire::new(ACTION_START, room_id);
        start.host_actor = Some(self.local_actor.clone());
        start.host_peer_id = Some(host_peer_id.to_string());
        start.participants = room.invited.clone();
        start.generation = Some(room.generation);
        start.media = media;
        outbound.extend(
            room.invited
                .iter()
                .filter(|member| !same_actor(member, &self.local_actor))
                .map(|member| room.outbound(member, start.clone())),
        );
        *guard = Some(room);
        debug!(room = %room_id, "conference started as host");
        Ok(HostStart {
            room_id: room_id.to_string(),
            self_offer,
            outbound,
        })
    }

    /// Joins a conference announced by `host_actor` as a guest. For the room the
    /// local client is already in, it starts over with a new connection.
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
        if let Some(room) = guard
            .as_mut()
            .filter(|room| room.room_id == room_id && room.ended.is_none())
        {
            if let Role::Guest(guest) = &room.role {
                let (host, peer) = (guest.host_actor.clone(), guest.host_peer_id.clone());
                return Ok(vec![room.join_host(&self.local_actor, &host, Some(peer))]);
            }
            return self.connect_locally(room).await;
        }
        let mut outbound = self.close_room(guard.take()).await;
        let mut room = Room {
            room_id: room_id.to_string(),
            thread_id: thread_id.to_string(),
            media: None,
            role: Role::Guest(Guest {
                host_actor: String::new(),
                host_peer_id: String::new(),
                last_join: Instant::now(),
                last_host_seen: Instant::now(),
                contacted: false,
                host_left: false,
            }),
            invited: Vec::new(),
            participants: vec![self.local_actor.clone()],
            app_offer: None,
            app_candidates: Vec::new(),
            generation: 1,
            ended: None,
            last_poll: Instant::now(),
        };
        outbound.push(room.join_host(
            &self.local_actor,
            host_actor,
            Some(host_peer_id.to_string()),
        ));
        *guard = Some(room);
        Ok(outbound)
    }

    /// Gives the local client of the host a new connection to its own SFU.
    async fn connect_locally(&self, room: &mut Room) -> Result<Vec<Outbound>> {
        let Role::Host(hosting) = &room.role else {
            return Ok(Vec::new());
        };
        hosting.sfu.leave(&self.local_actor).await;
        let joined = hosting.sfu.join(&self.local_actor).await?;
        let mut offers = joined.renegotiate;
        offers.push((self.local_actor.clone(), joined.offer));
        Ok(room.deliver_offers(&self.local_actor, offers))
    }

    /// Handles an inbound conference signal. `from_actor` is the verified sender
    /// of the envelope: names inside the signal are not trusted.
    pub async fn on_inbound(
        &self,
        from_actor: &str,
        wire: &ConferenceWire,
    ) -> Result<Vec<Outbound>> {
        let from = from_actor.trim_end_matches('/');
        // Self-sync copies of our own signals come back through the spool: the
        // local manager already applied them, so they must not be re-processed.
        if same_actor(from, &self.local_actor) {
            return Ok(Vec::new());
        }
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            debug!(room = %wire.room_id, action = %wire.action, "conference signal with no active room");
            return Ok(Vec::new());
        };
        if wire.room_id != room.room_id || room.ended.is_some() {
            return Ok(Vec::new());
        }
        match &mut room.role {
            Role::Host(_) => self.on_guest_signal(room, from, wire).await,
            Role::Guest(guest) if same_actor(from, &guest.host_actor) => {
                guest.last_host_seen = Instant::now();
                self.on_host_signal(room, from, wire).await
            }
            Role::Guest(_) if wire.action == ACTION_HOST => {
                Ok(self.on_takeover(room, from, wire).into_iter().collect())
            }
            Role::Guest(_) => {
                debug!(from = %from, action = %wire.action, "conference signal not from the host");
                Ok(Vec::new())
            }
        }
    }

    /// Signals a host gets from the other participants.
    async fn on_guest_signal(
        &self,
        room: &mut Room,
        from: &str,
        wire: &ConferenceWire,
    ) -> Result<Vec<Outbound>> {
        let Role::Host(hosting) = &room.role else {
            return Ok(Vec::new());
        };
        let sfu = hosting.sfu.clone();
        match wire.action.as_str() {
            ACTION_JOIN => {
                if !contains_actor(&room.invited, from) {
                    debug!(from = %from, "conference join refused: not invited");
                    return Ok(Vec::new());
                }
                if let Some(offer) = sfu.first_offer(from).await {
                    // Its offer or the answer is still on the way: a new
                    // connection would make both useless.
                    return Ok(
                        room.deliver_offers(&self.local_actor, vec![(from.to_string(), offer)])
                    );
                }
                sfu.leave(from).await;
                let joined = sfu.join(from).await?;
                let mut offers = vec![(from.to_string(), joined.offer)];
                offers.extend(joined.renegotiate);
                let mut outbound = room.deliver_offers(&self.local_actor, offers);
                outbound.extend(room.announce_roster(&self.local_actor));
                Ok(outbound)
            }
            ACTION_ANSWER => {
                let Some(sdp) = wire.sdp.clone() else {
                    return Ok(Vec::new());
                };
                let next = sfu.apply_answer(from, sdp, wire.offer_key()).await?;
                let offers = next.map(|offer| (from.to_string(), offer));
                Ok(room.deliver_offers(&self.local_actor, offers.into_iter().collect()))
            }
            ACTION_CANDIDATE => {
                let Some(candidate) = wire.candidate.clone() else {
                    return Ok(Vec::new());
                };
                if wire.session.is_some() && wire.session != sfu.session(from) {
                    return Ok(Vec::new());
                }
                if let Ok(init) = serde_json::from_value(normalize_candidate(candidate)) {
                    sfu.add_ice_candidate(from, init).await?;
                }
                Ok(Vec::new())
            }
            ACTION_END => {
                sfu.leave(from).await;
                Ok(room.announce_roster(&self.local_actor))
            }
            ACTION_HOST => {
                // Both sides of a network split have a host. The later election
                // wins, and this one gives way unless people are with it.
                let theirs = (wire.generation.unwrap_or(0), from);
                let wins = theirs.0 > room.generation
                    || (theirs.0 == room.generation && theirs.1 < self.local_actor.as_str());
                let alone = !room
                    .participants
                    .iter()
                    .any(|actor| !same_actor(actor, &self.local_actor) && sfu.connected(actor));
                if !wins || !alone || !contains_actor(&room.invited, from) {
                    return Ok(Vec::new());
                }
                sfu.close().await;
                room.generation = theirs.0;
                Ok(vec![room.join_host(
                    &self.local_actor,
                    from,
                    wire.host_peer_id.clone(),
                )])
            }
            other => {
                debug!(action = %other, "conference action not for a host");
                Ok(Vec::new())
            }
        }
    }

    /// Signals a guest gets from its host.
    async fn on_host_signal(
        &self,
        room: &mut Room,
        from: &str,
        wire: &ConferenceWire,
    ) -> Result<Vec<Outbound>> {
        let Role::Guest(guest) = &mut room.role else {
            return Ok(Vec::new());
        };
        match wire.action.as_str() {
            ACTION_START | ACTION_HOST => {
                if let Some(peer) = &wire.host_peer_id {
                    guest.host_peer_id = peer.clone();
                }
                if wire.media.is_some() {
                    room.media = wire.media.clone();
                }
            }
            ACTION_ROSTER => {
                guest.contacted = true;
                if !wire.participants.is_empty() {
                    room.participants = wire.participants.clone();
                }
            }
            ACTION_CANDIDATE => {
                let session = room.app_offer.as_ref().and_then(|offer| offer.key);
                let current = match (wire.session, session) {
                    (Some(theirs), Some((ours, _))) => theirs == ours,
                    _ => true,
                };
                if let Some(candidate) = wire.candidate.clone().filter(|_| current) {
                    room.app_candidates.push(candidate);
                }
            }
            ACTION_OFFER => {
                guest.contacted = true;
                let Some(sdp) = &wire.sdp else {
                    return Ok(Vec::new());
                };
                let key = wire.offer_key();
                if let (Some(old), Some(new)) = (&room.app_offer, key) {
                    if old.key.is_some_and(|old| new < old) {
                        return Ok(Vec::new());
                    }
                    if old.key == Some(new) {
                        // The host did not get the answer: send it again.
                        let answer = old.answer.clone();
                        return Ok(answer
                            .map(|sdp| self.answer_signal(room, sdp))
                            .into_iter()
                            .collect());
                    }
                }
                room.set_offer(from, key, sdp.clone());
            }
            ACTION_END => {
                room.participants.retain(|actor| !same_actor(actor, from));
                match &wire.successor {
                    Some(next) if same_actor(next, &self.local_actor) => {
                        return self.promote(room).await;
                    }
                    Some(next) if contains_actor(&room.participants, next) => {
                        guest.host_left = true;
                    }
                    _ => {
                        room.ended = Some("ended".to_string());
                        debug!(room = %room.room_id, "conference ended");
                    }
                }
            }
            other => debug!(action = %other, "unknown conference action"),
        }
        Ok(Vec::new())
    }

    /// Another participant says that it is the host now. A guest believes it
    /// only when its own host is gone, or anybody could take a room over.
    fn on_takeover(&self, room: &mut Room, from: &str, wire: &ConferenceWire) -> Option<Outbound> {
        let Role::Guest(guest) = &room.role else {
            return None;
        };
        let lost = guest.host_left || guest.last_host_seen.elapsed() >= self.host_timeout / 2;
        let generation = wire.generation.unwrap_or(0);
        if !lost || generation <= room.generation || !contains_actor(&room.participants, from) {
            return None;
        }
        room.generation = generation;
        Some(room.join_host(&self.local_actor, from, wire.host_peer_id.clone()))
    }

    fn answer_signal(&self, room: &Room, sdp: String) -> Outbound {
        let mut answer = ConferenceWire::new(ACTION_ANSWER, &room.room_id);
        answer.actor = Some(self.local_actor.clone());
        answer.sdp = Some(sdp);
        if let Some((session, sequence)) = room.app_offer.as_ref().and_then(|offer| offer.key) {
            answer.session = Some(session);
            answer.sequence = Some(sequence);
        }
        let host = match &room.role {
            Role::Guest(guest) => {
                answer.host_peer_id = Some(guest.host_peer_id.clone());
                guest.host_actor.clone()
            }
            Role::Host(_) => self.local_actor.clone(),
        };
        room.outbound(&host, answer)
    }

    /// Applies the answer produced by the local client for the offer `offer_id`
    /// (`None` stands for the newest one).
    pub async fn app_answer(&self, sdp: &str, offer_id: Option<&str>) -> Result<Vec<Outbound>> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            return Err(anyhow!("no active conference"));
        };
        let Some(offer) = &mut room.app_offer else {
            return Ok(Vec::new());
        };
        if offer_id.is_some_and(|id| id != offer.id()) {
            // A newer offer is waiting: the answer to it replaces this one.
            return Ok(Vec::new());
        }
        offer.answer = Some(sdp.to_string());
        let key = offer.key;
        if let Role::Host(hosting) = &room.role {
            let sfu = hosting.sfu.clone();
            let next = sfu
                .apply_answer(&self.local_actor, sdp.to_string(), key)
                .await?;
            let offers = next.map(|offer| (self.local_actor.clone(), offer));
            return Ok(room.deliver_offers(&self.local_actor, offers.into_iter().collect()));
        }
        Ok(vec![self.answer_signal(room, sdp.to_string())])
    }

    /// Forwards a candidate produced by the local client.
    pub async fn app_candidate(&self, candidate: serde_json::Value) -> Result<Vec<Outbound>> {
        let guard = self.inner.lock().await;
        let Some(room) = guard.as_ref() else {
            return Err(anyhow!("no active conference"));
        };
        let candidate = normalize_candidate(candidate);
        match &room.role {
            Role::Host(hosting) => {
                let init = serde_json::from_value(candidate)?;
                hosting
                    .sfu
                    .add_ice_candidate(&self.local_actor, init)
                    .await?;
                Ok(Vec::new())
            }
            Role::Guest(guest) => {
                let mut wire = ConferenceWire::new(ACTION_CANDIDATE, &room.room_id);
                wire.actor = Some(self.local_actor.clone());
                wire.candidate = Some(candidate);
                wire.session = room
                    .app_offer
                    .as_ref()
                    .and_then(|offer| offer.key)
                    .map(|key| key.0);
                Ok(vec![room.outbound(&guest.host_actor, wire)])
            }
        }
    }

    /// Periodic work of the room, driven by the poll of the app. `connected`
    /// says whether the local client has media, when the app reports it.
    pub async fn tick(&self, connected: bool) -> Vec<Outbound> {
        let mut outbound = Vec::new();
        {
            let mut guard = self.inner.lock().await;
            let Some(room) = guard.as_mut() else {
                return outbound;
            };
            room.last_poll = Instant::now();
            if room.ended.is_some() {
                return outbound;
            }
            match &mut room.role {
                Role::Host(_) => outbound.extend(self.tick_host(room).await),
                Role::Guest(guest) => {
                    if connected && !guest.host_left {
                        // Media still flows: only the signals are late.
                        guest.last_host_seen = Instant::now();
                    } else if room.app_offer.is_none() && guest.last_join.elapsed() >= SIGNAL_RETRY
                    {
                        guest.last_join = Instant::now();
                        let host = guest.host_actor.clone();
                        outbound.push(room.join_signal(&self.local_actor, &host));
                    }
                }
            }
        }
        outbound.extend(self.poll_candidates().await);
        outbound.extend(self.evaluate_host_loss().await);
        outbound
    }

    async fn tick_host(&self, room: &mut Room) -> Vec<Outbound> {
        let Role::Host(hosting) = &mut room.role else {
            return Vec::new();
        };
        let sfu = hosting.sfu.clone();
        let mut targets = Vec::new();
        if hosting
            .last_heartbeat
            .is_none_or(|last| last.elapsed() >= HOST_HEARTBEAT)
        {
            hosting.last_heartbeat = Some(Instant::now());
            targets = sfu.participants();
            if let Some((since, old)) = &hosting.takeover {
                if since.elapsed() < TAKEOVER_WINDOW {
                    for actor in old {
                        push_actor(&mut targets, actor);
                    }
                }
            }
            targets.retain(|actor| !same_actor(actor, &self.local_actor));
        }
        let mut heartbeat = ConferenceWire::new(ACTION_HOST, &room.room_id);
        heartbeat.host_actor = Some(self.local_actor.clone());
        heartbeat.host_peer_id = Some(hosting.host_peer_id.clone());
        heartbeat.generation = Some(room.generation);
        let mut outbound: Vec<Outbound> = targets
            .iter()
            .map(|actor| room.outbound(actor, heartbeat.clone()))
            .collect();

        for (actor, offer) in sfu.overdue_offers(SIGNAL_RETRY).await {
            // The local client reads its offer from every poll.
            if !same_actor(&actor, &self.local_actor) {
                outbound.extend(room.deliver_offers(&self.local_actor, vec![(actor, offer)]));
            }
        }

        let mut lost = sfu.lost(PARTICIPANT_TIMEOUT);
        lost.retain(|actor| !same_actor(actor, &self.local_actor));
        if !lost.is_empty() {
            for actor in &lost {
                debug!(participant = %actor, "conference participant lost");
                sfu.leave(actor).await;
            }
            outbound.extend(room.announce_roster(&self.local_actor));
        }
        outbound
    }

    /// Collects the ICE candidates the SFU gathered: the ones for the local
    /// client are queued for the app, the others become outbound signals.
    pub async fn poll_candidates(&self) -> Vec<Outbound> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut() else {
            return Vec::new();
        };
        let Role::Host(hosting) = &room.role else {
            return Vec::new();
        };
        let sfu = hosting.sfu.clone();
        let mut outbound = Vec::new();
        for participant in sfu.participants() {
            for candidate in sfu.take_candidates(&participant) {
                let Ok(value) = serde_json::to_value(&candidate) else {
                    continue;
                };
                if same_actor(&participant, &self.local_actor) {
                    room.app_candidates.push(value);
                    continue;
                }
                let mut wire = ConferenceWire::new(ACTION_CANDIDATE, &room.room_id);
                wire.host_actor = Some(self.local_actor.clone());
                wire.candidate = Some(value);
                wire.session = sfu.session(&participant);
                outbound.push(room.outbound(&participant, wire));
            }
        }
        outbound
    }

    /// Leaves the conference. When the local account hosts it and others are
    /// still talking, one of them goes on as host.
    pub async fn leave(&self) -> Vec<Outbound> {
        let room = self.inner.lock().await.take();
        self.close_room(room).await
    }

    async fn close_room(&self, room: Option<Room>) -> Vec<Outbound> {
        let Some(room) = room else {
            return Vec::new();
        };
        let mut end = ConferenceWire::new(ACTION_END, &room.room_id);
        match &room.role {
            Role::Host(hosting) => {
                let mut others: Vec<String> = room
                    .participants
                    .iter()
                    .filter(|actor| {
                        !same_actor(actor, &self.local_actor) && hosting.sfu.connected(actor)
                    })
                    .cloned()
                    .collect();
                others.sort();
                end.host_actor = Some(self.local_actor.clone());
                end.reason = Some("host_left".to_string());
                if others.len() > 1 {
                    end.successor = others.first().cloned();
                }
                hosting.sfu.close().await;
                // Also to who has not answered: the phone must stop ringing.
                room.invited
                    .iter()
                    .filter(|actor| !same_actor(actor, &self.local_actor))
                    .map(|actor| room.outbound(actor, end.clone()))
                    .collect()
            }
            Role::Guest(_) if room.ended.is_some() => Vec::new(),
            Role::Guest(guest) => {
                end.actor = Some(self.local_actor.clone());
                end.reason = Some("left".to_string());
                vec![room.outbound(&guest.host_actor, end)]
            }
        }
    }

    /// Promotes this guest to host when the host has been silent for too long.
    /// The roster gives the order, which makes the election deterministic
    /// without extra consensus traffic: the first takes over at once, the next
    /// one only when the first did not.
    pub async fn evaluate_host_loss(&self) -> Vec<Outbound> {
        let mut guard = self.inner.lock().await;
        let Some(room) = guard.as_mut().filter(|room| room.ended.is_none()) else {
            return Vec::new();
        };
        let Role::Guest(guest) = &room.role else {
            return Vec::new();
        };
        let silence = guest.last_host_seen.elapsed();
        if silence < self.host_timeout {
            return Vec::new();
        }
        if !guest.contacted {
            // It never answered: there is no room to save.
            if silence >= self.host_timeout * 2 {
                room.ended = Some("unreachable".to_string());
            }
            return Vec::new();
        }
        let mut roster: Vec<&String> = room
            .participants
            .iter()
            .filter(|actor| !same_actor(actor, &guest.host_actor))
            .collect();
        roster.sort();
        let Some(rank) = roster
            .iter()
            .position(|actor| same_actor(actor, &self.local_actor))
        else {
            return Vec::new();
        };
        if silence < self.host_timeout * (rank as u32 + 1) {
            return Vec::new();
        }
        self.promote(room).await.unwrap_or_else(|error| {
            debug!(%error, "conference takeover failed");
            Vec::new()
        })
    }

    /// Makes the local account the host of the room.
    async fn promote(&self, room: &mut Room) -> Result<Vec<Outbound>> {
        let sfu = SfuHost::new(self.sfu_cfg.clone());
        let joined = sfu.join(&self.local_actor).await?;
        let mut old = std::mem::replace(&mut room.participants, vec![self.local_actor.clone()]);
        if let Role::Guest(guest) = &room.role {
            // It may only have lost its network, and then it joins again.
            if !guest.host_left {
                push_actor(&mut old, &guest.host_actor);
            }
        }
        for actor in &old {
            push_actor(&mut room.invited, actor);
        }
        old.retain(|actor| !same_actor(actor, &self.local_actor));
        room.generation += 1;
        room.app_candidates.clear();
        room.role = Role::Host(Hosting {
            sfu,
            host_peer_id: String::new(),
            last_heartbeat: Some(Instant::now()),
            takeover: Some((Instant::now(), old.clone())),
        });
        room.deliver_offers(
            &self.local_actor,
            vec![(self.local_actor.clone(), joined.offer)],
        );
        debug!(room = %room.room_id, generation = room.generation, "guest promoted to conference host");
        let mut wire = ConferenceWire::new(ACTION_HOST, &room.room_id);
        wire.host_actor = Some(self.local_actor.clone());
        wire.generation = Some(room.generation);
        Ok(old
            .iter()
            .map(|actor| room.outbound(actor, wire.clone()))
            .collect())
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
        let (role, host_actor, host_peer_id) = match &room.role {
            Role::Host(hosting) => ("host", &self.local_actor, &hosting.host_peer_id),
            Role::Guest(guest) => ("guest", &guest.host_actor, &guest.host_peer_id),
        };
        let (connected, forwarded) = match &room.role {
            Role::Host(hosting) => {
                let connected: Vec<&String> = room
                    .participants
                    .iter()
                    .filter(|participant| hosting.sfu.connected(participant))
                    .collect();
                let (packets, bytes) = hosting.sfu.stats().snapshot();
                (
                    serde_json::json!(connected),
                    serde_json::json!({ "packets": packets, "bytes": bytes }),
                )
            }
            Role::Guest(_) => (serde_json::json!([]), serde_json::Value::Null),
        };
        serde_json::json!({
            "active": room.ended.is_none(),
            "ended_reason": room.ended,
            "room_id": room.room_id,
            "thread_id": room.thread_id,
            "media": room.media,
            "role": role,
            "host_actor": host_actor,
            "host_peer_id": host_peer_id,
            "participants": room.participants,
            "connected": connected,
            "generation": room.generation,
            "offer": room.app_offer.as_ref().map(|offer| &offer.sdp),
            "offer_id": room.app_offer.as_ref().map(AppOffer::id),
            "connection": room.app_offer.as_ref().map(|offer| &offer.connection),
            "candidates": room.app_candidates,
            "forwarded": forwarded,
            "e2e": false,
        })
    }
}

impl AppOffer {
    /// Name of this offer for the app, which repeats it with the answer.
    fn id(&self) -> String {
        match self.key {
            Some((_, sequence)) => format!("{} {sequence}", self.connection),
            None => self.connection.clone(),
        }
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
            .start_host(
                "thread-1",
                ROOM,
                "peer-host",
                vec![GUEST_ACTOR.to_string()],
                None,
            )
            .await?;
        assert!(!started.self_offer.is_empty());
        assert_eq!(started.outbound.len(), 1);
        assert_eq!(started.outbound[0].wire.action, ACTION_START);

        let host_client = make_client().await?;
        let host_answer = answer_offer(&host_client, &started.self_offer).await?;
        host.app_answer(&host_answer, None).await?;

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
        let answers = guest.app_answer(&guest_answer, None).await?;
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0].wire.action, ACTION_ANSWER);
        host.on_inbound(GUEST_ACTOR, &answers[0].wire).await?;

        connect(&host, &guest, &host_client, &guest_client).await?;

        // The host's client applies the renegotiation offer and answers it, so
        // the guest's upload reaches the host's own leg as well.
        let host_client_answer = answer_offer(&host_client, &host_renegotiation).await?;
        host.app_answer(&host_client_answer, None).await?;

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

        host.start_host(
            "thread-1",
            ROOM,
            "peer-host",
            vec![GUEST_ACTOR.to_string()],
            None,
        )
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

    const OTHER_ACTOR: &str = "https://web.example/users/other";

    /// Delivers signals between the managers until none is left.
    async fn deliver(
        managers: &[(&str, &ConferenceManager)],
        from: &str,
        signals: Vec<Outbound>,
    ) -> Result<()> {
        let mut queue: VecDeque<(String, Outbound)> =
            signals.into_iter().map(|s| (from.to_string(), s)).collect();
        while let Some((sender, signal)) = queue.pop_front() {
            for (actor, manager) in managers {
                if *actor == signal.to_actor {
                    let replies = manager.on_inbound(&sender, &signal.wire).await?;
                    queue.extend(replies.into_iter().map(|s| (actor.to_string(), s)));
                }
            }
        }
        Ok(())
    }

    /// Answers the open offer of a manager with a fresh client connection.
    async fn answer(manager: &ConferenceManager) -> Result<(Client, Vec<Outbound>)> {
        let state = manager.state_json().await;
        let client = make_client().await?;
        let sdp = answer_offer(&client, state["offer"].as_str().expect("an offer")).await?;
        let signals = manager.app_answer(&sdp, state["offer_id"].as_str()).await?;
        Ok((client, signals))
    }

    async fn trio() -> Result<(ConferenceManager, ConferenceManager, ConferenceManager)> {
        let host = manager(HOST_ACTOR);
        let guest = manager(GUEST_ACTOR);
        let other = manager(OTHER_ACTOR);
        host.start_host(
            "thread-1",
            ROOM,
            "",
            vec![GUEST_ACTOR.to_string(), OTHER_ACTOR.to_string()],
            Some("audio".to_string()),
        )
        .await?;
        let all = [
            (HOST_ACTOR, &host),
            (GUEST_ACTOR, &guest),
            (OTHER_ACTOR, &other),
        ];
        for (actor, manager) in &all[1..] {
            let join = manager.join("thread-1", ROOM, HOST_ACTOR, "").await?;
            deliver(&all, actor, join).await?;
        }
        Ok((host, guest, other))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_guest_that_leaves_does_not_end_the_conference() -> Result<()> {
        let (host, guest, other) = trio().await?;
        let all = [(HOST_ACTOR, &host), (OTHER_ACTOR, &other)];
        assert_eq!(
            host.state_json().await["participants"],
            serde_json::json!([GUEST_ACTOR, HOST_ACTOR, OTHER_ACTOR])
        );
        deliver(&all, GUEST_ACTOR, guest.leave().await).await?;
        for manager in [&host, &other] {
            let state = manager.state_json().await;
            assert_eq!(state["active"], true);
            assert_eq!(
                state["participants"],
                serde_json::json!([HOST_ACTOR, OTHER_ACTOR])
            );
        }
        // And it may come back.
        let join = guest.join("thread-1", ROOM, HOST_ACTOR, "").await?;
        let all = [(HOST_ACTOR, &host), (GUEST_ACTOR, &guest)];
        deliver(&all, GUEST_ACTOR, join).await?;
        assert!(guest.state_json().await["offer"].is_string());
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn signals_count_for_the_sender_of_the_envelope_only() -> Result<()> {
        let (host, guest, _other) = trio().await?;
        let stranger = "https://evil.example/users/mallory";
        let mut join = ConferenceWire::new(ACTION_JOIN, ROOM);
        join.actor = Some(OTHER_ACTOR.to_string());
        assert!(host.on_inbound(stranger, &join).await?.is_empty());

        let before = guest.state_json().await;
        let mut offer = ConferenceWire::new(ACTION_OFFER, ROOM);
        offer.host_actor = Some(HOST_ACTOR.to_string());
        offer.sdp = Some("v=0".to_string());
        let mut takeover = ConferenceWire::new(ACTION_HOST, ROOM);
        takeover.host_actor = Some(OTHER_ACTOR.to_string());
        takeover.generation = Some(9);
        let end = ConferenceWire::new(ACTION_END, ROOM);
        for wire in [offer, takeover, end] {
            assert!(guest.on_inbound(OTHER_ACTOR, &wire).await?.is_empty());
        }
        assert_eq!(guest.state_json().await, before);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_lost_answer_is_sent_again() -> Result<()> {
        let (host, guest, _other) = trio().await?;
        let (_client, lost) = answer(&guest).await?;
        let sfu = match &host.inner.lock().await.as_ref().unwrap().role {
            Role::Host(hosting) => hosting.sfu.clone(),
            Role::Guest(_) => panic!("host role"),
        };
        let (_, offer) = sfu
            .overdue_offers(Duration::ZERO)
            .await
            .into_iter()
            .find(|(actor, _)| actor == GUEST_ACTOR)
            .expect("the offer is still open");
        let again = guest
            .on_inbound(HOST_ACTOR, &ConferenceWire::offer(ROOM, HOST_ACTOR, offer))
            .await?;
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].wire.sdp, lost[0].wire.sdp);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_conference_goes_on_when_the_host_leaves() -> Result<()> {
        let (host, guest, other) = trio().await?;
        let all = [
            (HOST_ACTOR, &host),
            (GUEST_ACTOR, &guest),
            (OTHER_ACTOR, &other),
        ];
        let mut clients = Vec::new();
        for (actor, manager) in &all[1..] {
            let (client, signals) = answer(manager).await?;
            deliver(&all, actor, signals).await?;
            clients.push((*actor, *manager, client));
        }
        for _ in 0..200 {
            deliver(&all, HOST_ACTOR, host.poll_candidates().await).await?;
            for (actor, manager, client) in &clients {
                add_candidates(client, manager.take_app_candidates().await).await;
                let found = std::mem::take(&mut *client.candidates.lock().unwrap());
                for candidate in found {
                    let signals = manager
                        .app_candidate(serde_json::to_value(&candidate)?)
                        .await?;
                    deliver(&all, actor, signals).await?;
                }
            }
            if host.state_json().await["connected"]
                .as_array()
                .is_some_and(|list| list.len() == 2)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let end = host.leave().await;
        assert!(end
            .iter()
            .all(|s| s.wire.successor.as_deref() == Some(GUEST_ACTOR)));
        deliver(&all[1..], HOST_ACTOR, end).await?;
        let successor = guest.state_json().await;
        assert_eq!(successor["role"], "host");
        assert_eq!(
            successor["participants"],
            serde_json::json!([GUEST_ACTOR, OTHER_ACTOR])
        );
        let state = other.state_json().await;
        assert_eq!(state["role"], "guest");
        assert_eq!(state["host_actor"], GUEST_ACTOR);
        assert!(state["offer"].is_string(), "the new host offers its media");
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_host_that_comes_back_joins_the_new_one() -> Result<()> {
        let host = manager(HOST_ACTOR);
        let guest = manager(GUEST_ACTOR).with_host_timeout(Duration::from_millis(40));
        host.start_host("thread-1", ROOM, "", vec![GUEST_ACTOR.to_string()], None)
            .await?;
        let all = [(HOST_ACTOR, &host), (GUEST_ACTOR, &guest)];
        let join = guest.join("thread-1", ROOM, HOST_ACTOR, "").await?;
        deliver(&all, GUEST_ACTOR, join).await?;
        tokio::time::sleep(Duration::from_millis(60)).await;
        // As long as media flows the host is not lost.
        assert!(guest
            .tick(true)
            .await
            .iter()
            .all(|s| s.wire.action != ACTION_HOST));
        tokio::time::sleep(Duration::from_millis(60)).await;
        deliver(&all, GUEST_ACTOR, guest.tick(false).await).await?;
        assert_eq!(guest.state_json().await["role"], "host");
        let returned = host.state_json().await;
        assert_eq!(returned["role"], "guest");
        assert!(returned["offer"].is_string());
        Ok(())
    }

    #[tokio::test]
    async fn signals_ignore_unknown_rooms_and_actions() -> Result<()> {
        let host = manager(HOST_ACTOR);
        host.start_host("thread-1", ROOM, "peer-host", Vec::new(), None)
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

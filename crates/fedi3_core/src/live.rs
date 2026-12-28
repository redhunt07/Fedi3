/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Live broadcasts on top of the SFU.
//!
//! The broadcaster's core runs an [`SfuHost`] in which the local client is the
//! only sender and every follower who opens the live is a receive-only viewer.
//! Signals travel as `live_*` actions in the signed chat envelope, sent
//! straight to one actor (no thread membership is needed and nothing is stored
//! in the chat history). Chat lines and reactions go from a viewer to the
//! broadcaster, which relays them to the audience in batches together with the
//! viewer count, so each viewer gets at most one envelope per poll.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex as AsyncMutex;
use tracing::debug;

use crate::live_record::{LiveRecorder, MediaTap, Recording};
use crate::sfu::{RTCIceCandidateInit, SfuConfig, SfuHost};

/// Viewers one broadcaster serves: every viewer costs a full copy of the
/// stream on the broadcaster's uplink.
pub const MAX_LIVE_VIEWERS: usize = 20;
/// Events kept for the app (chat lines, reactions, joins).
const EVENT_HISTORY: usize = 300;
/// Longest chat line, in characters.
pub const MAX_CHAT_CHARS: usize = 280;
/// The broadcaster announces itself this often, with the viewer count.
const HEARTBEAT: Duration = Duration::from_secs(5);
/// A viewer gives up on a broadcaster silent for this long.
const HOST_TIMEOUT: Duration = Duration::from_secs(20);
/// Minimum spacing of chat lines and reactions from one viewer.
const CHAT_SPACING: Duration = Duration::from_millis(400);
const REACTION_SPACING: Duration = Duration::from_millis(120);
/// Reactions relayed per batch; bursts above this are dropped.
const MAX_REACTIONS_PER_BATCH: usize = 40;
/// ICE candidates accepted from one signal, and kept for the app.
const MAX_CANDIDATES: usize = 64;
/// How long an offer waits for the broadcaster's local addresses, which are
/// known almost at once, so that the viewer can connect without another
/// round trip. Slower candidates follow in their own signal.
const OFFER_CANDIDATES_WAIT: Duration = Duration::from_millis(200);

pub const ACTION_JOIN: &str = "live_join";
pub const ACTION_OFFER: &str = "live_offer";
pub const ACTION_ANSWER: &str = "live_answer";
pub const ACTION_CANDIDATE: &str = "live_candidate";
pub const ACTION_CHAT: &str = "live_chat";
pub const ACTION_REACTION: &str = "live_reaction";
pub const ACTION_EVENTS: &str = "live_events";
pub const ACTION_LEAVE: &str = "live_leave";
pub const ACTION_END: &str = "live_end";
pub const ACTION_DENY: &str = "live_deny";

/// One thing that happened during a live, shown in the overlay.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LiveEvent {
    pub id: String,
    /// `chat`, `reaction`, `join` or `leave`.
    pub kind: String,
    pub actor: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub at_ms: i64,
}

/// Live signal body, carried as the data of a call signal.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LiveWire {
    pub action: String,
    pub live_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sdp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<serde_json::Value>,
    /// Several candidates at once: the broadcaster sends the ones it already
    /// has with the offer, and later ones together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<LiveEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewers: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Screen layout of the broadcast (see [`clean_layout`]), sent with every
    /// heartbeat so late joiners place the picture-in-picture camera too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<serde_json::Value>,
    /// Device this signal is for, when the recipient is another device of the
    /// broadcaster's own account: every linked device receives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_device: Option<String>,
}

impl LiveWire {
    /// True when a call-signal action belongs to the live state machine.
    pub fn is_live(action: &str) -> bool {
        action.starts_with("live_")
    }

    /// All ICE candidates this signal carries, with normalized names.
    fn ice_candidates(&self) -> impl Iterator<Item = serde_json::Value> + '_ {
        self.candidate
            .iter()
            .chain(&self.candidates)
            .take(MAX_CANDIDATES)
            .cloned()
            .map(normalize_candidate)
    }

    fn new(action: &str, live_id: &str) -> Self {
        Self {
            action: action.to_string(),
            live_id: live_id.to_string(),
            ..Default::default()
        }
    }
}

/// A signal the caller must deliver to `to_actor`.
#[derive(Debug, Clone)]
pub struct LiveOutbound {
    pub to_actor: String,
    /// P2P peer of the device taking part, once it is known: an account can
    /// have several devices and only one of them hosts or watches.
    pub to_peer: Option<String>,
    pub wire: LiveWire,
}

/// Who sent a live signal, as proved by the signed envelope.
#[derive(Debug, Clone, Default)]
pub struct LiveSender {
    pub actor: String,
    pub device: String,
    pub peer: Option<String>,
}

/// Ordered event log with a cursor, deduplicated by event id.
#[derive(Default)]
struct EventLog {
    next: u64,
    items: VecDeque<(u64, LiveEvent)>,
    /// Everything that happened, for the replay (bounded).
    all: Vec<LiveEvent>,
}

/// Events kept for the replay of one live.
const REPLAY_EVENTS: usize = 5_000;

impl EventLog {
    fn push(&mut self, event: LiveEvent) -> bool {
        if self.items.iter().any(|(_, e)| e.id == event.id) {
            return false;
        }
        self.next += 1;
        if self.all.len() < REPLAY_EVENTS && event.kind != "leave" {
            self.all.push(event.clone());
        }
        self.items.push_back((self.next, event));
        while self.items.len() > EVENT_HISTORY {
            self.items.pop_front();
        }
        true
    }

    fn since(&self, cursor: u64) -> Vec<&LiveEvent> {
        self.items
            .iter()
            .filter(|(seq, _)| *seq > cursor)
            .map(|(_, e)| e)
            .collect()
    }
}

struct Viewer {
    actor: String,
    /// Set for the account's own devices, which share one actor.
    device: Option<String>,
    peer: Option<String>,
    last_chat: Option<Instant>,
    last_reaction: Option<Instant>,
}

impl Viewer {
    fn outbound(&self, mut wire: LiveWire) -> LiveOutbound {
        wire.to_device = self.device.clone();
        LiveOutbound {
            to_actor: self.actor.clone(),
            to_peer: self.peer.clone(),
            wire,
        }
    }
}

struct Hosting {
    live_id: String,
    title: String,
    public: bool,
    sfu: SfuHost,
    /// By actor, or by actor and device for the account's own devices.
    viewers: HashMap<String, Viewer>,
    log: EventLog,
    /// Events not yet relayed to the audience, each with the key of the
    /// viewer it came from (empty for the broadcaster).
    pending: Vec<(String, LiveEvent)>,
    app_candidates: Vec<serde_json::Value>,
    last_heartbeat: Option<Instant>,
    /// Last poll from the broadcasting app; the app polls every second.
    last_poll: Instant,
    started: Instant,
    peak_viewers: usize,
    /// What the broadcast shows and where the camera bubble sits.
    layout: serde_json::Value,
    /// Recording for the replay, when the core has somewhere to keep it.
    recorder: Option<Arc<LiveRecorder>>,
}

/// The recording of the last live this account hosted, waiting for the
/// broadcaster to share it to the story or let it go.
#[derive(Debug, Clone)]
pub struct LiveReplay {
    pub live_id: String,
    pub title: String,
    pub peak_viewers: usize,
    pub recording: Recording,
    pub events: Vec<LiveEvent>,
}

impl LiveReplay {
    /// The parts with the events that happened while each was recorded, as
    /// offsets from the start of the part.
    pub fn to_json(&self) -> serde_json::Value {
        let parts: Vec<serde_json::Value> = self
            .recording
            .parts
            .iter()
            .enumerate()
            .map(|(i, part)| {
                let end = self
                    .recording
                    .parts
                    .get(i + 1)
                    .map(|next| next.started_at_ms)
                    .unwrap_or(part.started_at_ms + part.duration_ms as i64);
                let events: Vec<serde_json::Value> = self
                    .events
                    .iter()
                    .filter(|e| {
                        // Whatever came before the first frame opens the replay.
                        (e.at_ms >= part.started_at_ms || i == 0) && e.at_ms < end
                    })
                    .map(|e| {
                        let mut v = serde_json::json!({
                            "t": (e.at_ms - part.started_at_ms).max(0),
                            "k": e.kind,
                            "a": e.actor,
                        });
                        if let Some(text) = &e.text {
                            v["x"] = serde_json::Value::String(text.clone());
                        }
                        v
                    })
                    .collect();
                serde_json::json!({
                    "index": part.index,
                    "duration_ms": part.duration_ms,
                    "bytes": part.bytes,
                    "events": events,
                })
            })
            .collect();
        serde_json::json!({
            "live_id": self.live_id,
            "title": self.title,
            "peak_viewers": self.peak_viewers,
            "truncated": self.recording.truncated,
            "parts": parts,
        })
    }
}

struct Watching {
    live_id: String,
    host_actor: String,
    /// The broadcasting device, learned from its first signal.
    host_peer: Option<String>,
    app_offer: Option<String>,
    app_candidates: Vec<serde_json::Value>,
    log: EventLog,
    viewers: u32,
    ended: Option<String>,
    last_host_seen: Instant,
    layout: Option<serde_json::Value>,
}

impl Watching {
    /// Queues the broadcaster's candidates for the app.
    fn add_candidates(&mut self, wire: &LiveWire) {
        let room = MAX_CANDIDATES.saturating_sub(self.app_candidates.len());
        self.app_candidates.extend(wire.ice_candidates().take(room));
    }

    fn to_host(&self, wire: LiveWire) -> LiveOutbound {
        LiveOutbound {
            to_actor: self.host_actor.clone(),
            to_peer: self.host_peer.clone(),
            wire,
        }
    }
}

/// Lives and envelopes remembered to recognize late joins and duplicates.
const ENDED_HISTORY: usize = 16;
const DELIVERY_HISTORY: usize = 512;

/// Live broadcasts of the local account: the one it hosts and the one it
/// watches (a broadcaster can not watch somebody else at the same time).
pub struct LiveManager {
    local_actor: String,
    /// This installation among the account's linked devices.
    local_device: String,
    sfu_cfg: SfuConfig,
    max_viewers: usize,
    host_timeout: Duration,
    hosting: AsyncMutex<Option<Hosting>>,
    watching: AsyncMutex<Option<Watching>>,
    /// Where replays are recorded; none disables recording.
    replay_dir: Option<PathBuf>,
    replay: AsyncMutex<Option<LiveReplay>>,
    /// Lives this device hosted: only it can tell a late viewer they ended.
    ended: Mutex<VecDeque<String>>,
    delivered: Mutex<VecDeque<String>>,
}

fn same_actor(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// Adds `id` to a bounded history; false when it was already there.
pub(crate) fn remember(history: &mut VecDeque<String>, id: &str, max: usize) -> bool {
    if history.iter().any(|known| known == id) {
        return false;
    }
    history.push_back(id.to_string());
    while history.len() > max {
        history.pop_front();
    }
    true
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Trims a chat line, drops control characters and caps its length.
pub fn clean_chat(text: &str) -> Option<String> {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_CHAT_CHARS)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// A reaction is one short token without spaces (an emoji or a shortcode).
pub fn clean_reaction(text: &str) -> Option<String> {
    let text = text.trim();
    let ok = !text.is_empty()
        && text.len() <= 32
        && text.chars().count() <= 8
        && !text.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then(|| text.to_string())
}

fn event(kind: &str, actor: &str, text: Option<String>) -> LiveEvent {
    LiveEvent {
        id: format!("live-ev-{}", crate::chat::random_id()),
        kind: kind.to_string(),
        actor: actor.trim_end_matches('/').to_string(),
        text,
        at_ms: now_ms(),
    }
}

impl LiveManager {
    pub fn new(local_actor: String, sfu_cfg: SfuConfig) -> Self {
        Self {
            local_actor: local_actor.trim_end_matches('/').to_string(),
            sfu_cfg,
            max_viewers: MAX_LIVE_VIEWERS,
            host_timeout: HOST_TIMEOUT,
            hosting: AsyncMutex::new(None),
            watching: AsyncMutex::new(None),
            replay_dir: None,
            replay: AsyncMutex::new(None),
            local_device: String::new(),
            ended: Mutex::default(),
            delivered: Mutex::default(),
        }
    }

    /// Identifies this installation, so the account can watch its own live
    /// from another linked device.
    pub fn with_device(mut self, device: String) -> Self {
        self.local_device = device;
        self
    }

    /// False when an envelope with this id was already handled.
    pub fn first_delivery(&self, message_id: &str) -> bool {
        remember(
            &mut self.delivered.lock().unwrap(),
            message_id,
            DELIVERY_HISTORY,
        )
    }

    /// Records every live under `dir` so it can be shared to the story.
    pub fn with_replay_dir(mut self, dir: PathBuf) -> Self {
        self.replay_dir = Some(dir);
        self
    }

    /// The recording of the last live, if it was kept.
    pub async fn replay(&self) -> Option<LiveReplay> {
        self.replay.lock().await.clone()
    }

    /// Deletes the recording of the last live.
    pub async fn discard_replay(&self) {
        self.replay.lock().await.take();
        if let Some(dir) = &self.replay_dir {
            crate::live_record::remove_dir(dir);
        }
    }

    /// Closes the recording of `hosting` and keeps it for the broadcaster.
    async fn keep_replay(&self, hosting: &Hosting) {
        let Some(recorder) = hosting.recorder.as_ref() else {
            return;
        };
        hosting.sfu.set_tap(None);
        let recording = recorder.finish();
        if recording.parts.is_empty() {
            return;
        }
        *self.replay.lock().await = Some(LiveReplay {
            live_id: hosting.live_id.clone(),
            title: hosting.title.clone(),
            peak_viewers: hosting.peak_viewers,
            recording,
            events: hosting.log.all.clone(),
        });
    }

    /// Overrides the viewer cap (tests, small devices).
    pub fn with_max_viewers(mut self, max: usize) -> Self {
        self.max_viewers = max;
        self
    }

    /// Overrides how long a viewer waits for a silent broadcaster.
    pub fn with_host_timeout(mut self, timeout: Duration) -> Self {
        self.host_timeout = timeout;
        self
    }

    pub fn local_actor(&self) -> &str {
        &self.local_actor
    }

    /// Starts broadcasting. Returns the live id and the offer the local client
    /// answers with its camera and microphone.
    pub async fn start(&self, title: &str, public: bool) -> Result<(String, String)> {
        self.start_with_screen(title, public, false).await
    }

    /// Starts broadcasting. With `screen` the app sends two video tracks: the
    /// screen as the main video and the camera as a picture-in-picture bubble
    /// (stream id carrying [`crate::sfu::PIP_MARKER`]).
    pub async fn start_with_screen(
        &self,
        title: &str,
        public: bool,
        screen: bool,
    ) -> Result<(String, String)> {
        let mut guard = self.hosting.lock().await;
        if let Some(stale) = guard.as_ref() {
            // An app that crashed or was killed mid-live stops polling; its
            // viewers already saw the host vanish. Do not let it block the
            // next live forever.
            if stale.last_poll.elapsed() < self.host_timeout {
                return Err(anyhow!("a live is already running"));
            }
            if let Some(stale) = guard.take() {
                self.keep_replay(&stale).await;
                stale.sfu.leave(&self.local_actor).await;
                self.remember_ended(&stale.live_id);
                debug!(live = %stale.live_id, "abandoned live replaced");
            }
        }
        let live_id = format!("urn:fedi3:live:{}", crate::chat::random_id());
        let sfu = SfuHost::new(self.sfu_cfg.clone());
        let joined = sfu
            .join_with_video_slots(&self.local_actor, if screen { 2 } else { 1 })
            .await?;
        // A new live replaces the replay of the previous one.
        let recorder = match &self.replay_dir {
            Some(dir) => {
                self.replay.lock().await.take();
                crate::live_record::remove_dir(dir);
                let safe: String = live_id
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                match LiveRecorder::new(dir.join(safe)) {
                    Ok(recorder) => {
                        let recorder = Arc::new(recorder);
                        let tap: Arc<dyn MediaTap> = recorder.clone();
                        sfu.set_tap(Some((self.local_actor.clone(), tap)));
                        Some(recorder)
                    }
                    Err(e) => {
                        debug!(error = %e, "live replay disabled");
                        None
                    }
                }
            }
            None => None,
        };
        *guard = Some(Hosting {
            live_id: live_id.clone(),
            title: clean_chat(title).unwrap_or_default(),
            public,
            sfu,
            viewers: HashMap::new(),
            log: EventLog::default(),
            pending: Vec::new(),
            app_candidates: Vec::new(),
            last_heartbeat: None,
            last_poll: Instant::now(),
            started: Instant::now(),
            peak_viewers: 0,
            layout: default_layout(screen),
            recorder,
        });
        drop(guard);
        // Watching and broadcasting share the camera and the overlay.
        let _ = self.watching.lock().await.take();
        debug!(live = %live_id, "live started");
        Ok((live_id, joined.offer.sdp))
    }

    /// Moves or reshapes the camera bubble (or hides it). Viewers get the new
    /// layout with the next heartbeat, which is sent right away.
    pub async fn set_layout(&self, layout: &serde_json::Value) -> Result<serde_json::Value> {
        let mut guard = self.hosting.lock().await;
        let Some(hosting) = guard.as_mut() else {
            return Err(anyhow!("no live"));
        };
        let mut layout = clean_layout(layout).ok_or_else(|| anyhow!("invalid layout"))?;
        // The mode is fixed when the live starts: it decides the video slots.
        layout["mode"] = hosting.layout["mode"].clone();
        hosting.layout = layout.clone();
        hosting.last_heartbeat = None;
        Ok(layout)
    }

    /// Ends the broadcast and tells every viewer.
    pub async fn stop(&self) -> Vec<LiveOutbound> {
        let Some(hosting) = self.hosting.lock().await.take() else {
            return Vec::new();
        };
        let mut end = LiveWire::new(ACTION_END, &hosting.live_id);
        end.reason = Some("ended".to_string());
        let mut out = Vec::new();
        for (key, viewer) in &hosting.viewers {
            hosting.sfu.leave(key).await;
            out.push(viewer.outbound(end.clone()));
        }
        self.remember_ended(&hosting.live_id);
        self.keep_replay(&hosting).await;
        hosting.sfu.leave(&self.local_actor).await;
        debug!(live = %hosting.live_id, peak = hosting.peak_viewers, "live ended");
        out
    }

    fn remember_ended(&self, live_id: &str) {
        remember(&mut self.ended.lock().unwrap(), live_id, ENDED_HISTORY);
    }

    /// Starts watching `live_id` hosted by `host_actor`, which can be another
    /// device of this account.
    pub async fn watch(&self, host_actor: &str, live_id: &str) -> Result<Vec<LiveOutbound>> {
        if self.hosting.lock().await.is_some() {
            return Err(anyhow!("stop your live before watching another one"));
        }
        let mut out = Vec::new();
        let mut guard = self.watching.lock().await;
        // A viewer that joins the same live again (its connection failed)
        // keeps the events: the app goes on from its cursor.
        let mut log = EventLog::default();
        let mut last_host_seen = Instant::now();
        if let Some(old) = guard.take() {
            if old.live_id == live_id {
                log = old.log;
                if old.ended.is_none() {
                    // Trying again is no sign of life from the broadcaster.
                    last_host_seen = old.last_host_seen;
                }
            } else if old.ended.is_none() {
                out.push(old.to_host(LiveWire::new(ACTION_LEAVE, &old.live_id)));
            }
        }
        *guard = Some(Watching {
            live_id: live_id.to_string(),
            host_actor: host_actor.trim_end_matches('/').to_string(),
            host_peer: None,
            app_offer: None,
            app_candidates: Vec::new(),
            log,
            viewers: 0,
            ended: None,
            last_host_seen,
            layout: None,
        });
        out.push(LiveOutbound {
            to_actor: host_actor.trim_end_matches('/').to_string(),
            to_peer: None,
            wire: LiveWire::new(ACTION_JOIN, live_id),
        });
        Ok(out)
    }

    /// Stops watching and tells the broadcaster.
    pub async fn leave(&self) -> Vec<LiveOutbound> {
        let Some(watching) = self.watching.lock().await.take() else {
            return Vec::new();
        };
        if watching.ended.is_some() {
            return Vec::new();
        }
        vec![watching.to_host(LiveWire::new(ACTION_LEAVE, &watching.live_id))]
    }

    /// [`Self::on_inbound_from`] for a sender known only by its actor.
    pub async fn on_inbound(
        &self,
        from_actor: &str,
        wire: &LiveWire,
        allowed: bool,
    ) -> Result<Vec<LiveOutbound>> {
        let sender = LiveSender {
            actor: from_actor.to_string(),
            ..Default::default()
        };
        self.on_inbound_from(&sender, wire, allowed).await
    }

    /// Handles a live signal from `sender`, whose identity the signed
    /// envelope proved. `allowed` says whether the sender may watch a
    /// followers-only live (it follows the local account).
    pub async fn on_inbound_from(
        &self,
        sender: &LiveSender,
        wire: &LiveWire,
        allowed: bool,
    ) -> Result<Vec<LiveOutbound>> {
        let own = same_actor(&sender.actor, &self.local_actor);
        // Our own signals come back through the account's spool.
        if own && (sender.device.is_empty() || sender.device == self.local_device) {
            return Ok(Vec::new());
        }
        if wire
            .to_device
            .as_ref()
            .is_some_and(|device| *device != self.local_device)
        {
            return Ok(Vec::new());
        }
        let viewer = Viewer {
            actor: sender.actor.trim_end_matches('/').to_string(),
            device: own.then(|| sender.device.clone()),
            peer: sender.peer.clone().filter(|p| !p.is_empty()),
            last_chat: None,
            last_reaction: None,
        };
        match wire.action.as_str() {
            // Both sides send candidates: they are for the one this device
            // is not.
            ACTION_CANDIDATE if !self.is_hosting(&wire.live_id).await => {
                self.on_host_signal(&viewer.actor, viewer.peer, wire).await;
                Ok(Vec::new())
            }
            ACTION_JOIN | ACTION_ANSWER | ACTION_CANDIDATE | ACTION_CHAT | ACTION_REACTION
            | ACTION_LEAVE => self.on_viewer_signal(viewer, wire, allowed || own).await,
            ACTION_OFFER | ACTION_EVENTS | ACTION_END | ACTION_DENY => {
                self.on_host_signal(&viewer.actor, viewer.peer, wire).await;
                Ok(Vec::new())
            }
            other => {
                debug!(action = %other, "unknown live action");
                Ok(Vec::new())
            }
        }
    }

    async fn on_viewer_signal(
        &self,
        sender: Viewer,
        wire: &LiveWire,
        allowed: bool,
    ) -> Result<Vec<LiveOutbound>> {
        let key = match &sender.device {
            Some(device) => format!("{}#{device}", sender.actor),
            None => sender.actor.clone(),
        };
        let from = key.as_str();
        let mut guard = self.hosting.lock().await;
        let Some(hosting) = guard.as_mut() else {
            // Another device of this account may be the one broadcasting: only
            // answer for a live this one hosted.
            if wire.action == ACTION_JOIN && self.ended.lock().unwrap().contains(&wire.live_id) {
                let mut deny = LiveWire::new(ACTION_DENY, &wire.live_id);
                deny.reason = Some("ended".to_string());
                return Ok(vec![sender.outbound(deny)]);
            }
            return Ok(Vec::new());
        };
        if wire.live_id != hosting.live_id {
            return Ok(Vec::new());
        }
        let deny = |reason: &str| {
            let mut deny = LiveWire::new(ACTION_DENY, &wire.live_id);
            deny.reason = Some(reason.to_string());
            Ok(vec![sender.outbound(deny)])
        };
        if wire.action == ACTION_JOIN {
            if !allowed && !hosting.public {
                return deny("forbidden");
            }
            // A viewer that reconnects gets a fresh connection.
            let returning = hosting.viewers.remove(from).is_some();
            if returning {
                hosting.sfu.leave(from).await;
            }
            let offer = match hosting.sfu.join_viewer(from, self.max_viewers).await {
                Ok(offer) => offer,
                Err(e) => {
                    debug!(viewer = %from, error = %e, "live join refused");
                    return deny("full");
                }
            };
            if !returning {
                let joined = event("join", &sender.actor, None);
                hosting.log.push(joined.clone());
                hosting.pending.push((key.clone(), joined));
            }
            let mut offer_wire = LiveWire::new(ACTION_OFFER, &hosting.live_id);
            offer_wire.sdp = Some(offer);
            offer_wire.candidates = first_candidates(&hosting.sfu, from).await;
            offer_wire.viewers = Some(hosting.viewers.len() as u32 + 1);
            // Recent chat, so the newcomer does not land in an empty room.
            let recent: Vec<LiveEvent> = hosting
                .log
                .since(0)
                .into_iter()
                .filter(|e| e.kind == "chat")
                .cloned()
                .collect();
            offer_wire.events = recent[recent.len().saturating_sub(20)..].to_vec();
            let reply = sender.outbound(offer_wire);
            hosting.viewers.insert(key, sender);
            hosting.peak_viewers = hosting.peak_viewers.max(hosting.viewers.len());
            return Ok(vec![reply]);
        }
        let Some(viewer) = hosting.viewers.get_mut(from) else {
            return Ok(Vec::new());
        };
        match wire.action.as_str() {
            ACTION_ANSWER => {
                if let Some(sdp) = wire.sdp.clone() {
                    hosting.sfu.apply_answer(from, sdp, None).await?;
                }
            }
            ACTION_CANDIDATE => {
                for candidate in wire.ice_candidates() {
                    let Ok(init) = serde_json::from_value(candidate) else {
                        continue;
                    };
                    // One unusable address must not stop the others.
                    if let Err(e) = hosting.sfu.add_ice_candidate(from, init).await {
                        debug!(viewer = %from, error = %e, "live candidate refused");
                    }
                }
            }
            ACTION_CHAT => {
                if viewer
                    .last_chat
                    .is_some_and(|last| last.elapsed() < CHAT_SPACING)
                {
                    return Ok(Vec::new());
                }
                viewer.last_chat = Some(Instant::now());
                let text = wire.events.first().and_then(|e| e.text.as_deref());
                if let Some(text) = text.and_then(clean_chat) {
                    let mut line = event("chat", &sender.actor, Some(text));
                    if let Some(id) = wire.events.first().map(|e| e.id.clone()) {
                        if !id.is_empty() && id.len() <= 80 {
                            line.id = id;
                        }
                    }
                    if hosting.log.push(line.clone()) {
                        hosting.pending.push((key.clone(), line));
                    }
                }
            }
            ACTION_REACTION => {
                if viewer
                    .last_reaction
                    .is_some_and(|last| last.elapsed() < REACTION_SPACING)
                {
                    return Ok(Vec::new());
                }
                viewer.last_reaction = Some(Instant::now());
                let text = wire.events.first().and_then(|e| e.text.as_deref());
                if let Some(emoji) = text.and_then(clean_reaction) {
                    let reaction = event("reaction", &sender.actor, Some(emoji));
                    hosting.log.push(reaction.clone());
                    hosting.pending.push((key.clone(), reaction));
                }
            }
            ACTION_LEAVE => {
                hosting.viewers.remove(from);
                hosting.sfu.leave(from).await;
                let left = event("leave", &sender.actor, None);
                hosting.log.push(left.clone());
                hosting.pending.push((key.clone(), left));
            }
            _ => {}
        }
        Ok(Vec::new())
    }

    async fn on_host_signal(&self, from: &str, peer: Option<String>, wire: &LiveWire) {
        let mut guard = self.watching.lock().await;
        let Some(watching) = guard.as_mut() else {
            return;
        };
        // Only the broadcaster speaks for its live.
        if wire.live_id != watching.live_id || !same_actor(from, &watching.host_actor) {
            return;
        }
        watching.last_host_seen = Instant::now();
        if peer.is_some() {
            watching.host_peer = peer;
        }
        if let Some(viewers) = wire.viewers {
            watching.viewers = viewers;
        }
        if let Some(layout) = wire.layout.as_ref().and_then(clean_layout) {
            watching.layout = Some(layout);
        }
        for e in &wire.events {
            watching.log.push(e.clone());
        }
        match wire.action.as_str() {
            ACTION_OFFER => {
                watching.app_offer = wire.sdp.clone();
                watching.add_candidates(wire);
            }
            ACTION_CANDIDATE => watching.add_candidates(wire),
            ACTION_END | ACTION_DENY => {
                watching.ended = Some(wire.reason.clone().unwrap_or_else(|| "ended".into()));
            }
            _ => {}
        }
    }

    /// Host-side candidate relay for the local client.
    pub async fn app_answer(&self, sdp: &str) -> Result<Vec<LiveOutbound>> {
        if let Some(hosting) = self.hosting.lock().await.as_ref() {
            hosting
                .sfu
                .apply_answer(&self.local_actor, sdp.to_string(), None)
                .await?;
            return Ok(Vec::new());
        }
        let mut guard = self.watching.lock().await;
        let Some(watching) = guard.as_mut() else {
            return Err(anyhow!("no live"));
        };
        watching.app_offer = None;
        let mut answer = LiveWire::new(ACTION_ANSWER, &watching.live_id);
        answer.sdp = Some(sdp.to_string());
        Ok(vec![watching.to_host(answer)])
    }

    /// Forwards an ICE candidate of the local client.
    pub async fn app_candidate(&self, candidate: serde_json::Value) -> Result<Vec<LiveOutbound>> {
        let candidate = normalize_candidate(candidate);
        if let Some(hosting) = self.hosting.lock().await.as_ref() {
            let init = serde_json::from_value(candidate)?;
            hosting
                .sfu
                .add_ice_candidate(&self.local_actor, init)
                .await?;
            return Ok(Vec::new());
        }
        let guard = self.watching.lock().await;
        let Some(watching) = guard.as_ref() else {
            return Err(anyhow!("no live"));
        };
        let mut wire = LiveWire::new(ACTION_CANDIDATE, &watching.live_id);
        wire.candidate = Some(candidate);
        Ok(vec![watching.to_host(wire)])
    }

    /// Sends a chat line (`reaction == false`) or a reaction from the local
    /// account. The broadcaster's own lines go straight to the audience.
    /// Sends a chat line or reaction and returns its event id together with the
    /// outbound wire. The app stamps its optimistic line with the id so it can
    /// drop the copy the poll reads back from the log.
    pub async fn send(&self, text: &str, reaction: bool) -> Result<(String, Vec<LiveOutbound>)> {
        let kind = if reaction { "reaction" } else { "chat" };
        let text = if reaction {
            clean_reaction(text)
        } else {
            clean_chat(text)
        }
        .ok_or_else(|| anyhow!("empty {kind}"))?;
        let line = event(kind, &self.local_actor, Some(text));
        let id = line.id.clone();
        if let Some(hosting) = self.hosting.lock().await.as_mut() {
            hosting.log.push(line.clone());
            hosting.pending.push((String::new(), line));
            return Ok((id, Vec::new()));
        }
        let mut guard = self.watching.lock().await;
        let Some(watching) = guard.as_mut() else {
            return Err(anyhow!("no live"));
        };
        if watching.ended.is_some() {
            return Err(anyhow!("the live has ended"));
        }
        // Shown at once; the broadcaster echoes the same id back and the log
        // drops the duplicate.
        watching.log.push(line.clone());
        let action = if reaction {
            ACTION_REACTION
        } else {
            ACTION_CHAT
        };
        let mut wire = LiveWire::new(action, &watching.live_id);
        wire.events = vec![line];
        Ok((id, vec![watching.to_host(wire)]))
    }

    /// Periodic work, driven by the app's poll: relays ICE candidates, sends
    /// the batched events and the heartbeat, and notices a vanished host.
    pub async fn tick(&self) -> Vec<LiveOutbound> {
        let mut out = Vec::new();
        if let Some(hosting) = self.hosting.lock().await.as_mut() {
            let local = hosting.sfu.take_candidates(&self.local_actor);
            hosting.app_candidates.extend(candidates_json(local));
            // Viewers whose connection died without a leave are dropped once
            // the SFU no longer lists them.
            let listed = hosting.sfu.participants();
            hosting.viewers.retain(|v, _| listed.contains(v));
            for (key, viewer) in &hosting.viewers {
                let candidates = candidates_json(hosting.sfu.take_candidates(key));
                if !candidates.is_empty() {
                    let mut wire = LiveWire::new(ACTION_CANDIDATE, &hosting.live_id);
                    wire.candidates = candidates;
                    out.push(viewer.outbound(wire));
                }
            }
            let heartbeat_due = hosting
                .last_heartbeat
                .is_none_or(|last| last.elapsed() >= HEARTBEAT);
            if !hosting.pending.is_empty() || heartbeat_due {
                let mut batch = std::mem::take(&mut hosting.pending);
                let mut reactions = 0;
                batch.retain(|(_, e)| {
                    if e.kind != "reaction" {
                        return true;
                    }
                    reactions += 1;
                    reactions <= MAX_REACTIONS_PER_BATCH
                });
                hosting.last_heartbeat = Some(Instant::now());
                let viewers = hosting.viewers.len() as u32;
                for (key, viewer) in &hosting.viewers {
                    let mut wire = LiveWire::new(ACTION_EVENTS, &hosting.live_id);
                    wire.viewers = Some(viewers);
                    wire.layout = Some(hosting.layout.clone());
                    // A viewer already shows its own lines.
                    wire.events = batch
                        .iter()
                        .filter(|(origin, _)| origin != key)
                        .map(|(_, e)| e.clone())
                        .collect();
                    out.push(viewer.outbound(wire));
                }
            }
        }
        if let Some(watching) = self.watching.lock().await.as_mut() {
            if watching.ended.is_none() && watching.last_host_seen.elapsed() >= self.host_timeout {
                watching.ended = Some("host_lost".to_string());
            }
        }
        out
    }

    /// State for the app, with the events after `cursor`. Drains the ICE
    /// candidates the local client must add.
    pub async fn poll_json(&self, cursor: u64) -> serde_json::Value {
        if let Some(hosting) = self.hosting.lock().await.as_mut() {
            hosting.last_poll = Instant::now();
            let viewers: Vec<&String> = hosting.viewers.values().map(|v| &v.actor).collect();
            let (packets, bytes) = hosting.sfu.stats().snapshot();
            return serde_json::json!({
                "active": true,
                "role": "host",
                "live_id": hosting.live_id,
                "host_actor": self.local_actor,
                "title": hosting.title,
                "public": hosting.public,
                "viewers": viewers.len(),
                "viewer_list": viewers,
                "max_viewers": self.max_viewers,
                "peak_viewers": hosting.peak_viewers,
                "elapsed_ms": hosting.started.elapsed().as_millis() as u64,
                "connected": hosting.sfu.connected(&self.local_actor),
                "events": hosting.log.since(cursor),
                "cursor": hosting.log.next,
                "candidates": std::mem::take(&mut hosting.app_candidates),
                "forwarded": {"packets": packets, "bytes": bytes},
                "layout": hosting.layout,
            });
        }
        if let Some(watching) = self.watching.lock().await.as_mut() {
            return serde_json::json!({
                "active": watching.ended.is_none(),
                "role": "viewer",
                "live_id": watching.live_id,
                "host_actor": watching.host_actor,
                "viewers": watching.viewers,
                "ended": watching.ended,
                "offer": watching.app_offer,
                "events": watching.log.since(cursor),
                "cursor": watching.log.next,
                "candidates": std::mem::take(&mut watching.app_candidates),
                "layout": watching.layout,
            });
        }
        serde_json::json!({ "active": false })
    }

    /// The live this device broadcasts.
    pub async fn hosting_id(&self) -> Option<String> {
        self.hosting
            .lock()
            .await
            .as_ref()
            .map(|h| h.live_id.clone())
    }

    /// True while signals of a live are being exchanged.
    pub async fn active(&self) -> bool {
        self.hosting.lock().await.is_some()
            || self
                .watching
                .lock()
                .await
                .as_ref()
                .is_some_and(|w| w.ended.is_none())
    }

    /// True while this device broadcasts `live_id`.
    pub async fn is_hosting(&self, live_id: &str) -> bool {
        self.hosting
            .lock()
            .await
            .as_ref()
            .is_some_and(|h| h.live_id == live_id)
    }
}

fn candidates_json(candidates: Vec<RTCIceCandidateInit>) -> Vec<serde_json::Value> {
    candidates
        .into_iter()
        .filter_map(|c| serde_json::to_value(c).ok())
        .collect()
}

/// The candidates gathered right after the offer for `participant` was made.
async fn first_candidates(sfu: &SfuHost, participant: &str) -> Vec<serde_json::Value> {
    let deadline = Instant::now() + OFFER_CANDIDATES_WAIT;
    let mut found = Vec::new();
    loop {
        let new = candidates_json(sfu.take_candidates(participant));
        // The interfaces are listed in one go: stop after a quiet round.
        if (new.is_empty() && !found.is_empty()) || Instant::now() >= deadline {
            found.extend(new);
            return found;
        }
        found.extend(new);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Normalizes an ICE candidate to the camelCase field names of
/// `RTCIceCandidateInit` (the app may send snake_case).
fn normalize_candidate(mut value: serde_json::Value) -> serde_json::Value {
    if let Some(object) = value.as_object_mut() {
        for (from, to) in [("sdp_mid", "sdpMid"), ("sdp_mline_index", "sdpMLineIndex")] {
            if let Some(v) = object.remove(from) {
                object.entry(to).or_insert(v);
            }
        }
    }
    value
}

/// Layout of a new live: camera only, or screen with the camera bubble in
/// the top right corner.
fn default_layout(screen: bool) -> serde_json::Value {
    serde_json::json!({
        "mode": if screen { "screen" } else { "camera" },
        "pip": {"x": 0.96, "y": 0.04, "size": 0.28, "shape": "circle", "visible": screen},
    })
}

/// Validates a layout from the broadcaster: `mode` is `camera` or `screen`;
/// `pip.x`/`pip.y` are the bubble's anchor as fractions of the video (0..1),
/// `pip.size` its width as a fraction (0.12..0.5), `pip.shape` `circle` or
/// `square`. Anything else is dropped, so a peer can not inject markup.
pub fn clean_layout(raw: &serde_json::Value) -> Option<serde_json::Value> {
    let obj = raw.as_object()?;
    let mode = match obj.get("mode").and_then(|v| v.as_str()) {
        Some("screen") => "screen",
        _ => "camera",
    };
    let pip = obj.get("pip").and_then(|v| v.as_object());
    let num = |key: &str, default: f64, lo: f64, hi: f64| {
        pip.and_then(|p| p.get(key))
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(default)
            .clamp(lo, hi)
    };
    let shape = match pip.and_then(|p| p.get("shape")).and_then(|v| v.as_str()) {
        Some("square") => "square",
        _ => "circle",
    };
    let visible = pip
        .and_then(|p| p.get("visible"))
        .and_then(|v| v.as_bool())
        .unwrap_or(mode == "screen");
    Some(serde_json::json!({
        "mode": mode,
        "pip": {
            "x": num("x", 0.96, 0.0, 1.0),
            "y": num("y", 0.04, 0.0, 1.0),
            "size": num("size", 0.28, 0.12, 0.5),
            "shape": shape,
            "visible": visible,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "https://phone.example/users/host";
    const FAN: &str = "https://pc.example/users/fan";
    const STRANGER: &str = "https://other.example/users/stranger";

    fn manager(actor: &str) -> LiveManager {
        LiveManager::new(
            actor.to_string(),
            SfuConfig {
                ice_servers: Vec::new(),
                bind_addrs: vec!["127.0.0.1:0".to_string()],
            },
        )
    }

    async fn deliver(to: &LiveManager, from: &str, out: Vec<LiveOutbound>) -> Vec<LiveOutbound> {
        let mut replies = Vec::new();
        for signal in out {
            if same_actor(&signal.to_actor, to.local_actor()) {
                replies.extend(to.on_inbound(from, &signal.wire, true).await.unwrap());
            }
        }
        replies
    }

    #[test]
    fn chat_and_reactions_are_sanitized() {
        assert_eq!(
            clean_chat("  ciao\n\tmondo \u{7}"),
            Some("ciao mondo".into())
        );
        assert_eq!(clean_chat("   "), None);
        assert_eq!(
            clean_chat(&"x".repeat(1000)).unwrap().chars().count(),
            MAX_CHAT_CHARS
        );
        assert_eq!(clean_reaction(" ❤️ "), Some("❤️".into()));
        assert_eq!(clean_reaction("two words"), None);
        assert_eq!(clean_reaction(&"🔥".repeat(20)), None);
    }

    #[test]
    fn layouts_are_clamped_and_cleaned() {
        let clean = clean_layout(&serde_json::json!({
            "mode": "screen",
            "pip": {"x": 3.0, "y": -1, "size": 0.01, "shape": "<b>", "visible": true, "html": "x"},
            "extra": 1,
        }))
        .unwrap();
        assert_eq!(clean["mode"], "screen");
        assert_eq!(clean["pip"]["x"], 1.0);
        assert_eq!(clean["pip"]["y"], 0.0);
        assert_eq!(clean["pip"]["size"], 0.12);
        assert_eq!(clean["pip"]["shape"], "circle");
        assert!(clean.get("extra").is_none());
        assert!(clean["pip"].get("html").is_none());
        assert!(clean_layout(&serde_json::json!("screen")).is_none());
    }

    #[tokio::test]
    async fn screen_live_shares_its_layout_with_viewers() -> Result<()> {
        let host = manager(HOST);
        let fan = manager(FAN);
        let (live_id, offer) = host.start_with_screen("schermo", false, true).await?;
        // Audio plus two video slots: the screen and the camera bubble.
        assert_eq!(offer.matches("m=video").count(), 2);
        let layout = host
            .set_layout(&serde_json::json!({
                "mode": "camera",
                "pip": {"x": 0.1, "y": 0.8, "shape": "square", "visible": true},
            }))
            .await?;
        // The mode can not change mid-live.
        assert_eq!(layout["mode"], "screen");
        assert_eq!(host.poll_json(0).await["layout"]["pip"]["shape"], "square");

        let join = fan.watch(HOST, &live_id).await?;
        let replies = deliver(&host, FAN, join).await;
        assert_eq!(replies[0].wire.action, ACTION_OFFER);
        let viewer_offer = replies[0].wire.sdp.clone().unwrap_or_default();
        assert_eq!(viewer_offer.matches("m=video").count(), 2);
        deliver(&fan, HOST, replies).await;
        // The heartbeat carries the layout to the viewer.
        let batch = host.tick().await;
        deliver(&fan, HOST, batch).await;
        let state = fan.poll_json(0).await;
        assert_eq!(state["layout"]["pip"]["shape"], "square");
        assert_eq!(state["layout"]["pip"]["x"], 0.1);
        Ok(())
    }

    #[tokio::test]
    async fn an_abandoned_live_does_not_block_the_next_one() -> Result<()> {
        let host = manager(HOST).with_host_timeout(Duration::from_millis(50));
        let (first, _) = host.start("one", false).await?;
        // Still polled: a second live is refused.
        host.poll_json(0).await;
        assert!(host.start("two", false).await.is_err());
        // The app stopped polling (crashed or killed): the next start wins.
        tokio::time::sleep(Duration::from_millis(80)).await;
        let (second, _) = host.start("two", false).await?;
        assert_ne!(first, second);
        assert_eq!(host.poll_json(0).await["live_id"], second);
        Ok(())
    }

    #[tokio::test]
    async fn viewer_joins_chats_and_sees_the_end() -> Result<()> {
        let host = manager(HOST);
        let fan = manager(FAN);
        let (live_id, offer) = host.start("prova", false).await?;
        assert!(offer.contains("m=video"));

        // The viewer asks to join and gets a receive-only offer.
        let join = fan.watch(HOST, &live_id).await?;
        let replies = deliver(&host, FAN, join).await;
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].wire.action, ACTION_OFFER);
        assert_eq!(replies[0].wire.viewers, Some(1));
        deliver(&fan, HOST, replies).await;
        let state = fan.poll_json(0).await;
        assert!(state["offer"]
            .as_str()
            .is_some_and(|sdp| sdp.contains("m=video")));
        assert_eq!(state["viewers"], 1);

        // Chat goes to the host and comes back once, with the same id.
        let (_id, chat) = fan.send("ciao a tutti", false).await?;
        deliver(&host, FAN, chat).await;
        host.send("🔥", true).await?;
        let batch = host.tick().await;
        let events: Vec<_> = batch
            .iter()
            .filter(|o| o.wire.action == ACTION_EVENTS)
            .collect();
        assert_eq!(events.len(), 1);
        // The fan's own line is not echoed back to it.
        assert!(events[0].wire.events.iter().all(|e| e.actor != FAN));
        assert!(events[0]
            .wire
            .events
            .iter()
            .any(|e| e.kind == "reaction" && e.text.as_deref() == Some("🔥")));
        deliver(&fan, HOST, batch).await;
        let state = fan.poll_json(0).await;
        let kinds: Vec<_> = state["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["kind"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(kinds.iter().filter(|k| *k == "chat").count(), 1);
        assert!(kinds.contains(&"reaction".to_string()));
        let host_state = host.poll_json(0).await;
        assert_eq!(host_state["viewers"], 1);
        assert!(host_state["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["text"] == "ciao a tutti"));

        // The end reaches the viewer.
        let end = host.stop().await;
        assert_eq!(end.len(), 1);
        deliver(&fan, HOST, end).await;
        let state = fan.poll_json(0).await;
        assert_eq!(state["active"], false);
        assert_eq!(state["ended"], "ended");
        assert!(fan.send("ancora?", false).await.is_err());
        Ok(())
    }

    /// The viewer sits behind a firewall that drops whatever it did not ask
    /// for, so the broadcaster can not reach it first: the viewer needs the
    /// broadcaster's candidates. Its own overtake the answer.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn viewer_connects_with_the_hosts_candidates() -> Result<()> {
        use crate::sfu::tests::{make_client, video_packet};
        use rtc::peer_connection::sdp::RTCSessionDescription;
        use std::sync::atomic::Ordering;
        use webrtc::media_stream::track_local::TrackLocal;

        let host = manager(HOST);
        let fan = manager(FAN);
        let caster = make_client().await?;
        let (live_id, offer) = host.start("prova", false).await?;
        caster
            .pc
            .set_remote_description(RTCSessionDescription::offer(offer)?)
            .await?;
        let answer = caster.pc.create_answer(None).await?;
        caster.pc.set_local_description(answer.clone()).await?;
        host.app_answer(&answer.sdp).await?;

        let join = fan.watch(HOST, &live_id).await?;
        let replies = deliver(&host, FAN, join).await;
        assert!(
            !replies[0].wire.candidates.is_empty(),
            "the offer brings the addresses to connect to"
        );
        deliver(&fan, HOST, replies).await;
        let state = fan.poll_json(0).await;
        let viewer = make_client().await?;
        let sdp = state["offer"].as_str().unwrap().to_string();
        viewer
            .pc
            .set_remote_description(RTCSessionDescription::offer(sdp)?)
            .await?;
        for candidate in state["candidates"].as_array().unwrap() {
            // The app skips candidates without a section index.
            assert!(candidate["sdpMLineIndex"].is_number());
            viewer
                .pc
                .add_ice_candidate(serde_json::from_value(candidate.clone())?)
                .await?;
        }
        let answer = viewer.pc.create_answer(None).await?;
        viewer.pc.set_local_description(answer.clone()).await?;
        // A candidate that arrives before the answer is not an error. This
        // one leads nowhere: only the viewer can open the path.
        let early = fan
            .app_candidate(serde_json::json!({
                "candidate": "candidate:1 1 udp 2130706431 127.0.0.1 9 typ host",
                "sdpMid": "0",
                "sdpMLineIndex": 0,
            }))
            .await?;
        deliver(&host, FAN, early).await;
        let signal = fan.app_answer(&answer.sdp).await?;
        deliver(&host, FAN, signal).await;

        let mut seq = 0;
        while viewer.received.load(Ordering::Relaxed) == 0 {
            assert!(seq < 500, "the viewer never got the video");
            let batch = host.tick().await;
            for candidate in host.poll_json(0).await["candidates"].as_array().unwrap() {
                let init = serde_json::from_value(candidate.clone())?;
                caster.pc.add_ice_candidate(init).await?;
            }
            deliver(&fan, HOST, batch).await;
            caster
                .track
                .write_rtp(video_packet(seq, seq as u32 * 3000))
                .await?;
            seq += 1;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        host.stop().await;
        Ok(())
    }

    #[tokio::test]
    async fn joining_again_keeps_the_chat_and_joins_once() -> Result<()> {
        let host = manager(HOST);
        let fan = manager(FAN).with_host_timeout(Duration::from_millis(80));
        let (live_id, _) = host.start("prova", false).await?;
        let join = fan.watch(HOST, &live_id).await?;
        let replies = deliver(&host, FAN, join).await;
        deliver(&fan, HOST, replies).await;
        fan.send("ciao", false).await?;
        let cursor = fan.poll_json(0).await["cursor"].as_u64().unwrap();

        let join = fan.watch(HOST, &live_id).await?;
        let replies = deliver(&host, FAN, join).await;
        assert_eq!(replies[0].wire.action, ACTION_OFFER);
        assert_eq!(replies[0].wire.viewers, Some(1));
        let state = fan.poll_json(cursor).await;
        assert_eq!(state["cursor"].as_u64(), Some(cursor));
        let joins = host.poll_json(0).await["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "join")
            .count();
        assert_eq!(joins, 1);

        // Trying again does not hide a broadcaster that is gone.
        tokio::time::sleep(Duration::from_millis(100)).await;
        fan.watch(HOST, &live_id).await?;
        fan.tick().await;
        assert_eq!(fan.poll_json(0).await["ended"], "host_lost");
        Ok(())
    }

    #[tokio::test]
    async fn followers_only_live_refuses_strangers_and_caps_viewers() -> Result<()> {
        let host = manager(HOST).with_max_viewers(1);
        let (live_id, _) = host.start("", false).await?;
        let join = LiveWire::new(ACTION_JOIN, &live_id);

        let denied = host.on_inbound(STRANGER, &join, false).await?;
        assert_eq!(denied[0].wire.action, ACTION_DENY);
        assert_eq!(denied[0].wire.reason.as_deref(), Some("forbidden"));

        let ok = host.on_inbound(FAN, &join, true).await?;
        assert_eq!(ok[0].wire.action, ACTION_OFFER);
        let full = host.on_inbound(STRANGER, &join, true).await?;
        assert_eq!(full[0].wire.reason.as_deref(), Some("full"));

        // A stranger can not chat into the live without joining.
        let mut chat = LiveWire::new(ACTION_CHAT, &live_id);
        chat.events = vec![event("chat", STRANGER, Some("spam".into()))];
        host.on_inbound(STRANGER, &chat, true).await?;
        let state = host.poll_json(0).await;
        assert!(state["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["text"] != "spam"));
        host.stop().await;
        Ok(())
    }

    #[tokio::test]
    async fn only_the_broadcaster_can_end_a_watched_live() -> Result<()> {
        let fan = manager(FAN).with_host_timeout(Duration::from_millis(50));
        fan.watch(HOST, "urn:fedi3:live:x").await?;
        let mut end = LiveWire::new(ACTION_END, "urn:fedi3:live:x");
        end.reason = Some("ended".into());
        fan.on_inbound(STRANGER, &end, true).await?;
        assert_eq!(fan.poll_json(0).await["active"], true);

        tokio::time::sleep(Duration::from_millis(80)).await;
        fan.tick().await;
        assert_eq!(fan.poll_json(0).await["ended"], "host_lost");
        Ok(())
    }

    fn sender(actor: &str, device: &str) -> LiveSender {
        LiveSender {
            actor: actor.into(),
            device: device.into(),
            peer: Some(format!("peer-{device}")),
        }
    }

    #[tokio::test]
    async fn an_account_watches_its_own_live_from_another_device() -> Result<()> {
        let phone = manager(HOST).with_device("phone".into());
        let pc = manager(HOST).with_device("pc".into());
        let tablet = manager(HOST).with_device("tablet".into());
        let (live_id, _) = phone.start("prova", false).await?;
        assert!(phone.watch(HOST, &live_id).await.is_err());

        // Every device of the account receives the join: only the
        // broadcaster answers, and it does not answer its own reflections.
        let join = pc.watch(HOST, &live_id).await?.remove(0).wire;
        let from_pc = sender(HOST, "pc");
        assert!(tablet
            .on_inbound_from(&from_pc, &join, true)
            .await?
            .is_empty());
        assert!(pc.on_inbound_from(&from_pc, &join, true).await?.is_empty());
        let offer = phone.on_inbound_from(&from_pc, &join, false).await?;
        assert_eq!(offer.len(), 1);
        assert_eq!(offer[0].to_peer.as_deref(), Some("peer-pc"));
        assert_eq!(offer[0].wire.to_device.as_deref(), Some("pc"));

        // A second own device is a viewer of its own.
        let join = tablet.watch(HOST, &live_id).await?.remove(0).wire;
        let from_tablet = sender(HOST, "tablet");
        phone.on_inbound_from(&from_tablet, &join, true).await?;
        assert_eq!(phone.poll_json(0).await["viewers"], 2);

        let from_phone = sender(HOST, "phone");
        pc.on_inbound_from(&from_phone, &offer[0].wire, true)
            .await?;
        tablet
            .on_inbound_from(&from_phone, &offer[0].wire, true)
            .await?;
        assert!(pc.poll_json(0).await["offer"].is_string());
        assert!(tablet.poll_json(0).await["offer"].is_null());

        // The broadcaster's own lines reach its devices, although the actor
        // is the same; a device does not get its own lines back.
        let line = pc.send("dal pc", false).await?.1.remove(0);
        assert_eq!(line.to_peer.as_deref(), Some("peer-phone"));
        phone.on_inbound_from(&from_pc, &line.wire, true).await?;
        phone.send("dal telefono", false).await?;
        let texts = |device: &str, out: &[LiveOutbound]| -> Vec<String> {
            out.iter()
                .filter(|o| o.wire.to_device.as_deref() == Some(device))
                .flat_map(|o| &o.wire.events)
                .filter_map(|e| e.text.clone())
                .collect()
        };
        let batch = phone.tick().await;
        assert_eq!(texts("pc", &batch), ["dal telefono"]);
        assert_eq!(texts("tablet", &batch), ["dal pc", "dal telefono"]);

        for out in phone.stop().await {
            pc.on_inbound_from(&from_phone, &out.wire, true).await?;
        }
        assert_eq!(pc.poll_json(0).await["ended"], "ended");
        Ok(())
    }

    #[tokio::test]
    async fn only_the_former_host_says_that_a_live_ended() -> Result<()> {
        let phone = manager(HOST).with_device("phone".into());
        let pc = manager(HOST).with_device("pc".into());
        let (live_id, _) = phone.start("", true).await?;
        let join = LiveWire::new(ACTION_JOIN, &live_id);
        assert!(pc.on_inbound(FAN, &join, true).await?.is_empty());
        phone.stop().await;
        assert!(pc.on_inbound(FAN, &join, true).await?.is_empty());
        let denied = phone.on_inbound(FAN, &join, true).await?;
        assert_eq!(denied[0].wire.reason.as_deref(), Some("ended"));
        Ok(())
    }

    #[test]
    fn a_repeated_envelope_is_recognized() {
        let live = manager(HOST);
        assert!(live.first_delivery("a"));
        assert!(live.first_delivery("b"));
        assert!(!live.first_delivery("a"));
    }
}

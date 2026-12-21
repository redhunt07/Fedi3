/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! SFU-lite for group conferences: forwards RTP between participants without
//! transcoding or decoding.
//!
//! The host keeps one peer connection per participant. Every track received
//! from a participant is copied to the participants that subscribed to it
//! through [`TrackLocalStaticRTP`], so the host only touches packet headers and
//! never re-encodes media. The media is decrypted and re-encrypted once per leg
//! (host to participant), which is what makes this cheaper than an E2E mesh but
//! not end-to-end encrypted: the UI must say so.
//!
//! The host is the offerer: [`SfuHost::join`] returns the SDP offer for the new
//! participant and the renegotiation offers for the participants already in the
//! room, and the caller delivers them over the existing signalling channel.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use anyhow::{anyhow, Result};
use rtc::interceptor::Registry;
use rtc::media_stream::MediaStreamTrack;
use rtc::peer_connection::configuration::interceptor_registry::register_default_interceptors;
use rtc::peer_connection::configuration::media_engine::{
    MediaEngine, MIME_TYPE_OPUS, MIME_TYPE_VP8,
};
use rtc::peer_connection::configuration::RTCConfigurationBuilder;
use rtc::peer_connection::sdp::RTCSessionDescription;
pub use rtc::peer_connection::transport::RTCIceCandidateInit;
use rtc::peer_connection::transport::RTCIceServer;
use rtc::rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication;
use rtc::rtp;
use rtc::rtp_transceiver::rtp_sender::{
    RTCRtpCodec, RTCRtpCodingParameters, RTCRtpEncodingParameters, RtpCodecKind,
};
use tokio::task::JoinHandle;
use tracing::debug;

use crate::live_record::MediaTap;
use webrtc::media_stream::track_local::static_rtp::TrackLocalStaticRTP;
use webrtc::media_stream::track_local::TrackLocal;
use webrtc::media_stream::track_remote::{TrackRemote, TrackRemoteEvent};
use webrtc::peer_connection::{
    PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCPeerConnectionIceEvent,
    RTCPeerConnectionState,
};

/// Source participant, media kind and video slot of a forwarded track.
type SenderKey = (String, RtpCodecKind, u8);

/// Video slot of the picture-in-picture camera in a screen live. The sender
/// marks that track with [`PIP_MARKER`] in its stream or track id.
pub const PIP_SLOT: u8 = 1;
/// Marker the app puts in the stream id of the picture-in-picture track.
pub const PIP_MARKER: &str = "fedi3-pip";

/// Media slots a participant with `video_slots` video tracks sends.
fn media_slots(video_slots: u8) -> Vec<(RtpCodecKind, u8)> {
    let mut slots = vec![(RtpCodecKind::Audio, 0)];
    for slot in 0..video_slots.max(1) {
        slots.push((RtpCodecKind::Video, slot));
    }
    slots
}

/// Upper bound on participants; above this a real SFU deployment is needed.
pub const MAX_PARTICIPANTS: usize = 8;
/// Keyframes are requested periodically so a late joiner can start decoding.
const PLI_INTERVAL: Duration = Duration::from_secs(2);
/// Remote candidates kept for a participant that has not answered yet.
const MAX_EARLY_CANDIDATES: usize = 64;

/// Configuration of the SFU host.
#[derive(Clone, Default)]
pub struct SfuConfig {
    /// ICE servers handed to every participant connection (STUN/TURN).
    pub ice_servers: Vec<RTCIceServer>,
    /// UDP addresses the host gathers candidates on.
    pub bind_addrs: Vec<String>,
}

/// Forwarding counters, exposed for the conference diagnostics.
#[derive(Default)]
pub struct SfuStats {
    pub forwarded_packets: AtomicU64,
    pub forwarded_bytes: AtomicU64,
}

impl SfuStats {
    /// Returns `(packets, bytes)` forwarded so far.
    pub fn snapshot(&self) -> (u64, u64) {
        (
            self.forwarded_packets.load(Ordering::Relaxed),
            self.forwarded_bytes.load(Ordering::Relaxed),
        )
    }
}

/// Result of adding a participant: the offer for it and the renegotiation
/// offers for the participants already in the room.
#[derive(Debug, Clone)]
pub struct SfuJoin {
    pub participant_id: String,
    pub offer: String,
    pub renegotiate: Vec<(String, String)>,
}

/// SFU host: one peer connection per participant, RTP forwarded between them.
pub struct SfuHost {
    inner: Arc<SfuInner>,
}

impl Clone for SfuHost {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

struct SfuInner {
    cfg: SfuConfig,
    participants: Mutex<HashMap<String, Arc<Participant>>>,
    stats: SfuStats,
    /// Also gets the main audio and video of one participant (the recording
    /// of a live).
    tap: Mutex<Option<(String, Arc<dyn MediaTap>)>>,
    /// Asks the senders for a keyframe now, for somebody who just connected.
    keyframe: tokio::sync::Notify,
}

struct Participant {
    id: String,
    pc: Arc<dyn PeerConnection>,
    candidates: Mutex<Vec<RTCIceCandidateInit>>,
    /// Remote candidates that overtook the answer; `None` once it is applied.
    early_candidates: Mutex<Option<Vec<RTCIceCandidateInit>>>,
    /// Tracks the host sends to this participant, keyed by source, kind and
    /// video slot, with the SSRC and payload type negotiated for that leg.
    senders: Mutex<HashMap<SenderKey, ForwardSender>>,
    /// Video tracks this participant sends: 1, or 2 for a live that streams
    /// a screen with the camera as picture-in-picture (slot 1).
    video_slots: u8,
    forwarders: Mutex<Vec<JoinHandle<()>>>,
    connected: std::sync::atomic::AtomicBool,
    /// Receive-only participant of a live broadcast: it gets the broadcasters'
    /// media and sends none, so joining it never renegotiates anybody else.
    viewer: bool,
}

impl SfuHost {
    pub fn new(cfg: SfuConfig) -> Self {
        Self {
            inner: Arc::new(SfuInner {
                cfg,
                participants: Mutex::new(HashMap::new()),
                stats: SfuStats::default(),
                tap: Mutex::new(None),
                keyframe: tokio::sync::Notify::new(),
            }),
        }
    }

    /// Hands the main audio and video `participant_id` sends to `tap` too,
    /// for tracks that arrive from now on; `None` stops it.
    pub fn set_tap(&self, tap: Option<(String, Arc<dyn MediaTap>)>) {
        *self.inner.tap.lock().unwrap() = tap;
    }

    pub fn stats(&self) -> &SfuStats {
        &self.inner.stats
    }

    /// Adds a participant and returns the SDP offers the caller must deliver:
    /// one for the new participant and one renegotiation per participant that
    /// is already in the room (they need to receive the new participant's
    /// media).
    pub async fn join(&self, participant_id: &str) -> Result<SfuJoin> {
        self.join_with_video_slots(participant_id, 1).await
    }

    /// Like [`SfuHost::join`] for a participant that sends `video_slots` video
    /// tracks (2 for a screen live with the camera as picture-in-picture).
    pub async fn join_with_video_slots(
        &self,
        participant_id: &str,
        video_slots: u8,
    ) -> Result<SfuJoin> {
        let video_slots = video_slots.clamp(1, 2);
        let id = participant_id.to_string();
        if self.inner.participants.lock().unwrap().contains_key(&id) {
            return Err(anyhow!("participant {id} is already in the conference"));
        }
        if self.count(false) >= MAX_PARTICIPANTS {
            return Err(anyhow!("conference is full"));
        }

        let pc = self.new_peer_connection(&id).await?;
        let participant = Arc::new(Participant::new(&id, pc.clone(), false, video_slots));

        // Slots for the participant's own media: the host receives them and
        // forwards them to the other participants.
        for (kind, _) in media_slots(video_slots) {
            pc.add_transceiver_from_kind(kind, None).await?;
        }

        // Tracks for the media of the participants already in the room.
        // Viewers send nothing and are never renegotiated by a new sender.
        let existing = self.senders_in_room();
        for (other_id, other) in &existing {
            for (kind, slot) in media_slots(other.video_slots) {
                let sender = forward_sender(other_id, &id, kind, slot);
                pc.add_track(sender.track.clone()).await?;
                participant
                    .senders
                    .lock()
                    .unwrap()
                    .insert((other_id.clone(), kind, slot), sender);
            }
        }

        self.inner
            .participants
            .lock()
            .unwrap()
            .insert(id.clone(), participant.clone());

        let offer = pc.create_offer(None).await?;
        pc.set_local_description(offer.clone()).await?;

        // Existing participants get a new track for the new participant and a
        // renegotiation offer.
        let mut renegotiate = Vec::new();
        for (other_id, other) in &existing {
            for (kind, slot) in media_slots(video_slots) {
                let sender = forward_sender(&id, other_id, kind, slot);
                other.pc.add_track(sender.track.clone()).await?;
                other
                    .senders
                    .lock()
                    .unwrap()
                    .insert((id.clone(), kind, slot), sender);
            }
            let re_offer = other.pc.create_offer(None).await?;
            other.pc.set_local_description(re_offer.clone()).await?;
            renegotiate.push((other_id.clone(), re_offer.sdp));
        }

        Ok(SfuJoin {
            participant_id: id,
            offer: offer.sdp,
            renegotiate,
        })
    }

    /// Adds a receive-only viewer to a live broadcast and returns its offer.
    ///
    /// The viewer gets one forwarded track per broadcaster media and no slot
    /// for its own media. Nobody else is renegotiated, so a join costs the
    /// host one peer connection whatever the audience size.
    pub async fn join_viewer(&self, viewer_id: &str, max_viewers: usize) -> Result<String> {
        let id = viewer_id.to_string();
        if self.inner.participants.lock().unwrap().contains_key(&id) {
            return Err(anyhow!("viewer {id} is already watching"));
        }
        if self.count(true) >= max_viewers {
            return Err(anyhow!("live is full"));
        }
        let broadcasters = self.senders_in_room();
        if broadcasters.is_empty() {
            return Err(anyhow!("nobody is broadcasting"));
        }
        let pc = self.new_peer_connection(&id).await?;
        let participant = Arc::new(Participant::new(&id, pc.clone(), true, 1));
        for (source_id, source) in &broadcasters {
            for (kind, slot) in media_slots(source.video_slots) {
                let sender = forward_sender(source_id, &id, kind, slot);
                pc.add_track(sender.track.clone()).await?;
                participant
                    .senders
                    .lock()
                    .unwrap()
                    .insert((source_id.clone(), kind, slot), sender);
            }
        }
        self.inner
            .participants
            .lock()
            .unwrap()
            .insert(id.clone(), participant);
        let offer = match pc.create_offer(None).await {
            Ok(offer) => offer,
            Err(e) => {
                self.leave(&id).await;
                return Err(e.into());
            }
        };
        if let Err(e) = pc.set_local_description(offer.clone()).await {
            self.leave(&id).await;
            return Err(e.into());
        }
        Ok(offer.sdp)
    }

    /// Number of viewers (`true`) or senders (`false`) in the room.
    pub fn count(&self, viewers: bool) -> usize {
        self.inner
            .participants
            .lock()
            .unwrap()
            .values()
            .filter(|p| p.viewer == viewers)
            .count()
    }

    fn senders_in_room(&self) -> Vec<(String, Arc<Participant>)> {
        self.inner
            .participants
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p)| !p.viewer)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Applies the SDP answer of a participant.
    pub async fn apply_answer(&self, participant_id: &str, sdp: String) -> Result<()> {
        let participant = self.participant(participant_id)?;
        participant
            .pc
            .set_remote_description(RTCSessionDescription::answer(sdp)?)
            .await?;
        let early = participant.early_candidates.lock().unwrap().take();
        for candidate in early.unwrap_or_default() {
            if let Err(e) = participant.pc.add_ice_candidate(candidate).await {
                debug!(participant = %participant_id, error = %e, "sfu: early candidate refused");
            }
        }
        Ok(())
    }

    /// Adds a remote ICE candidate for a participant (trickle ICE). Signals
    /// can overtake each other: a candidate that arrives before the answer is
    /// kept until the answer is applied.
    pub async fn add_ice_candidate(
        &self,
        participant_id: &str,
        candidate: RTCIceCandidateInit,
    ) -> Result<()> {
        let participant = self.participant(participant_id)?;
        if let Some(early) = participant.early_candidates.lock().unwrap().as_mut() {
            if early.len() < MAX_EARLY_CANDIDATES {
                early.push(candidate);
            }
            return Ok(());
        }
        participant.pc.add_ice_candidate(candidate).await?;
        Ok(())
    }

    /// Drains the ICE candidates gathered by the host for a participant.
    pub fn take_candidates(&self, participant_id: &str) -> Vec<RTCIceCandidateInit> {
        match self.participant(participant_id) {
            Ok(participant) => std::mem::take(&mut *participant.candidates.lock().unwrap()),
            Err(_) => Vec::new(),
        }
    }

    /// Removes a participant and stops its forwarders.
    pub async fn leave(&self, participant_id: &str) {
        let removed = self
            .inner
            .participants
            .lock()
            .unwrap()
            .remove(participant_id);
        let Some(participant) = removed else {
            return;
        };
        for handle in participant.forwarders.lock().unwrap().drain(..) {
            handle.abort();
        }
        participant.senders.lock().unwrap().clear();
        let _ = participant.pc.close().await;
        // Drop the tracks that were forwarded to the remaining participants.
        for other in self.inner.participants.lock().unwrap().values() {
            other
                .senders
                .lock()
                .unwrap()
                .retain(|(source, _, _), _| source != participant_id);
        }
    }

    /// True when the peer connection of `participant_id` reached Connected.
    pub fn connected(&self, participant_id: &str) -> bool {
        self.inner
            .participants
            .lock()
            .unwrap()
            .get(participant_id)
            .map(|p| p.connected.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    /// Participants currently in the room, in insertion order is not guaranteed.
    pub fn participants(&self) -> Vec<String> {
        self.inner
            .participants
            .lock()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    }

    fn participant(&self, participant_id: &str) -> Result<Arc<Participant>> {
        self.inner
            .participants
            .lock()
            .unwrap()
            .get(participant_id)
            .cloned()
            .ok_or_else(|| anyhow!("participant {participant_id} is not in the conference"))
    }

    async fn new_peer_connection(&self, participant_id: &str) -> Result<Arc<dyn PeerConnection>> {
        let mut media_engine = MediaEngine::default();
        register_forward_codecs(&mut media_engine)?;
        let registry = register_default_interceptors(Registry::new(), &mut media_engine)?;
        let config = RTCConfigurationBuilder::new()
            .with_ice_servers(self.inner.cfg.ice_servers.clone())
            .build();
        let handler = Arc::new(SfuHandler {
            inner: Arc::downgrade(&self.inner),
            participant_id: participant_id.to_string(),
        });
        let pc = PeerConnectionBuilder::new()
            .with_configuration(config)
            .with_media_engine(media_engine)
            .with_interceptor_registry(registry)
            .with_handler(handler as Arc<dyn PeerConnectionEventHandler>)
            .with_udp_addrs(self.inner.cfg.bind_addrs.clone())
            .build()
            .await?;
        let pc: Arc<dyn PeerConnection> = Arc::new(pc);
        Ok(pc)
    }
}

impl Participant {
    fn new(id: &str, pc: Arc<dyn PeerConnection>, viewer: bool, video_slots: u8) -> Self {
        Self {
            video_slots,
            id: id.to_string(),
            pc,
            candidates: Mutex::new(Vec::new()),
            early_candidates: Mutex::new(Some(Vec::new())),
            senders: Mutex::new(HashMap::new()),
            forwarders: Mutex::new(Vec::new()),
            connected: std::sync::atomic::AtomicBool::new(false),
            viewer,
        }
    }
}

/// Event handler of a participant connection: registers inbound tracks and
/// collects ICE candidates.
struct SfuHandler {
    inner: Weak<SfuInner>,
    participant_id: String,
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for SfuHandler {
    async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
        let Ok(init) = event.candidate.to_json() else {
            return;
        };
        if init.candidate.is_empty() {
            return;
        }
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let participant = inner
            .participants
            .lock()
            .unwrap()
            .get(&self.participant_id)
            .cloned();
        if let Some(participant) = participant {
            participant.candidates.lock().unwrap().push(init);
        }
    }

    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        let connected = match state {
            RTCPeerConnectionState::Connected => true,
            RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed => false,
            _ => return,
        };
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let participant = inner
            .participants
            .lock()
            .unwrap()
            .get(&self.participant_id)
            .cloned();
        if let Some(participant) = participant {
            participant.connected.store(connected, Ordering::Relaxed);
            if connected {
                // Nothing can be decoded before the next keyframe.
                inner.keyframe.notify_waiters();
            }
        }
    }

    async fn on_track(&self, track: Arc<dyn TrackRemote>) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let source = self.participant_id.clone();
        let kind = track.kind().await;
        debug!(source = %source, kind = ?kind, "sfu: inbound track");

        let media_ssrc = track.ssrcs().await.first().copied().unwrap_or(0);
        let participant = inner.participants.lock().unwrap().get(&source).cloned();
        let Some(participant) = participant else {
            return;
        };
        if participant.viewer {
            // A viewer answering sendrecv still has nothing to forward to.
            debug!(source = %source, "sfu: ignoring media sent by a viewer");
            return;
        }
        let slot = if kind == RtpCodecKind::Video
            && (track.stream_id().await.contains(PIP_MARKER)
                || track.track_id().await.contains(PIP_MARKER))
        {
            PIP_SLOT
        } else {
            0
        };
        if kind == RtpCodecKind::Video && slot >= participant.video_slots {
            debug!(source = %source, slot, "sfu: ignoring an unexpected video track");
            return;
        }
        // Register tasks under the same lock drained by leave(). A callback
        // racing with removal must not leave a new task running afterwards.
        let mut tasks = participant.forwarders.lock().unwrap();
        if !inner.participants.lock().unwrap().contains_key(&source) {
            return;
        }
        if kind == RtpCodecKind::Video {
            let pli_track = track.clone();
            let pli_inner = Arc::downgrade(&inner);
            let pli_task = tokio::spawn(async move {
                while let Some(inner) = pli_inner.upgrade() {
                    // Periodically, and at once when somebody connects.
                    let _ = tokio::time::timeout(PLI_INTERVAL, inner.keyframe.notified()).await;
                    drop(inner);
                    let pli: Box<dyn rtc::rtcp::Packet> = Box::new(PictureLossIndication {
                        sender_ssrc: 0,
                        media_ssrc,
                    });
                    if pli_track.write_rtcp(vec![pli]).await.is_err() {
                        break;
                    }
                }
            });
            tasks.push(pli_task);
        }

        let forward_inner = inner.clone();
        let forward_source = source.clone();
        let tapped = slot == 0
            && inner
                .tap
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|(id, _)| *id == source);
        let forwarder = tokio::spawn(async move {
            while let Some(event) = track.poll().await {
                if let TrackRemoteEvent::OnRtpPacket(packet) = event {
                    if tapped {
                        // Read on every packet: the tap is removed when the
                        // live stops while the track may still deliver.
                        let tap = forward_inner
                            .tap
                            .lock()
                            .unwrap()
                            .as_ref()
                            .map(|(_, t)| t.clone());
                        if let Some(tap) = tap {
                            tap.on_rtp(kind, &packet);
                        }
                    }
                    forward_inner
                        .forward(&forward_source, kind, slot, &packet)
                        .await;
                }
            }
        });
        tasks.push(forwarder);
    }
}

impl SfuInner {
    /// Copies one RTP packet to every participant subscribed to `source`.
    async fn forward(&self, source: &str, kind: RtpCodecKind, slot: u8, packet: &rtp::Packet) {
        let targets: Vec<Arc<Participant>> = self
            .participants
            .lock()
            .unwrap()
            .values()
            // Media can not be encrypted before the handshake is over.
            .filter(|p| p.id != source && p.connected.load(Ordering::Relaxed))
            .cloned()
            .collect();
        for target in targets {
            let sender = target
                .senders
                .lock()
                .unwrap()
                .get(&(source.to_string(), kind, slot))
                .cloned();
            let Some(sender) = sender else {
                continue;
            };
            // Each leg has its own SSRC and payload type: the packet is
            // re-tagged per receiver, never re-encoded.
            let mut forwarded = packet.clone();
            forwarded.header.ssrc = sender.ssrc;
            forwarded.header.payload_type = sender.payload_type;
            if sender.track.write_rtp(forwarded).await.is_ok() {
                self.stats.forwarded_packets.fetch_add(1, Ordering::Relaxed);
                self.stats
                    .forwarded_bytes
                    .fetch_add(packet.payload.len() as u64, Ordering::Relaxed);
            }
        }
    }
}

/// One forwarding leg: the pass-through track plus the SSRC and payload type
/// that leg negotiated.
#[derive(Clone)]
struct ForwardSender {
    track: Arc<TrackLocalStaticRTP>,
    ssrc: u32,
    payload_type: u8,
}

/// Payload types the SFU forwards; fixed so the packet re-tagging is
/// deterministic and both sides agree without decoding anything.
pub(crate) fn forward_payload_type(kind: RtpCodecKind) -> u8 {
    match kind {
        RtpCodecKind::Audio => 111,
        _ => 96,
    }
}

fn forward_codec(kind: RtpCodecKind) -> RTCRtpCodec {
    match kind {
        RtpCodecKind::Audio => RTCRtpCodec {
            mime_type: MIME_TYPE_OPUS.to_string(),
            clock_rate: 48_000,
            channels: 2,
            sdp_fmtp_line: String::new(),
            rtcp_feedback: Vec::new(),
        },
        _ => RTCRtpCodec {
            mime_type: MIME_TYPE_VP8.to_string(),
            clock_rate: 90_000,
            channels: 0,
            sdp_fmtp_line: String::new(),
            rtcp_feedback: Vec::new(),
        },
    }
}

/// Registers exactly the codecs the SFU can forward: VP8 and Opus. Anything
/// else is not offered, so every leg uses a payload type we control.
pub(crate) fn register_forward_codecs(media_engine: &mut MediaEngine) -> Result<()> {
    for kind in [RtpCodecKind::Audio, RtpCodecKind::Video] {
        media_engine.register_codec(
            rtc::rtp_transceiver::rtp_sender::RTCRtpCodecParameters {
                rtp_codec: forward_codec(kind),
                payload_type: forward_payload_type(kind),
                ..Default::default()
            },
            kind,
        )?;
    }
    Ok(())
}

/// Deterministic SSRC per forwarding leg, so the sender accepts the packet and
/// the receiver knows what to expect from the SDP.
fn leg_ssrc(source_id: &str, target_id: &str, kind: RtpCodecKind, slot: u8) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    // Slot 0 keeps the historical key, so existing legs are unchanged.
    let key = if slot == 0 {
        format!("{source_id}|{target_id}|{kind:?}")
    } else {
        format!("{source_id}|{target_id}|{kind:?}|{slot}")
    };
    for byte in key.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash.max(1)
}

/// Builds the pass-through leg that carries `source_id`'s media to `target_id`.
fn forward_sender(source_id: &str, target_id: &str, kind: RtpCodecKind, slot: u8) -> ForwardSender {
    let ssrc = leg_ssrc(source_id, target_id, kind, slot);
    // The viewer tells the picture-in-picture camera from the main video by
    // the marker in the track id.
    let track_id = if slot == PIP_SLOT {
        format!("{source_id}-{kind:?}-{PIP_MARKER}")
    } else {
        format!("{source_id}-{kind:?}")
    };
    let track = MediaStreamTrack::new(
        format!("conference-{source_id}"),
        track_id,
        format!("{source_id} {kind:?}"),
        kind,
        vec![RTCRtpEncodingParameters {
            rtp_coding_parameters: RTCRtpCodingParameters {
                ssrc: Some(ssrc),
                ..Default::default()
            },
            codec: forward_codec(kind),
            ..Default::default()
        }],
    );
    ForwardSender {
        track: Arc::new(TrackLocalStaticRTP::new(track)),
        ssrc,
        payload_type: forward_payload_type(kind),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bytes::Bytes;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use webrtc::peer_connection::RTCPeerConnectionState;

    const TEST_VIDEO_SSRC: u32 = 0x1234_5678;
    const TEST_VIDEO_PT: u8 = 96;

    struct ClientHandler {
        received: Arc<AtomicU64>,
        candidates: Arc<Mutex<Vec<RTCIceCandidateInit>>>,
        connected: Arc<AtomicBool>,
    }

    #[async_trait::async_trait]
    impl PeerConnectionEventHandler for ClientHandler {
        async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
            let Ok(init) = event.candidate.to_json() else {
                return;
            };
            if !init.candidate.is_empty() {
                self.candidates.lock().unwrap().push(init);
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

    pub(crate) struct Client {
        pub(crate) pc: Arc<dyn PeerConnection>,
        pub(crate) track: Arc<TrackLocalStaticRTP>,
        pub(crate) received: Arc<AtomicU64>,
        candidates: Arc<Mutex<Vec<RTCIceCandidateInit>>>,
        connected: Arc<AtomicBool>,
    }

    pub(crate) async fn make_client() -> Result<Client> {
        let mut media_engine = MediaEngine::default();
        register_forward_codecs(&mut media_engine)?;
        let registry = register_default_interceptors(Registry::new(), &mut media_engine)?;
        let config = RTCConfigurationBuilder::new().build();
        let received = Arc::new(AtomicU64::new(0));
        let candidates = Arc::new(Mutex::new(Vec::new()));
        let connected = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(ClientHandler {
            received: received.clone(),
            candidates: candidates.clone(),
            connected: connected.clone(),
        });
        let pc = PeerConnectionBuilder::new()
            .with_configuration(config)
            .with_media_engine(media_engine)
            .with_interceptor_registry(registry)
            .with_handler(handler as Arc<dyn PeerConnectionEventHandler>)
            .with_udp_addrs(vec!["127.0.0.1:0".to_string()])
            .build()
            .await?;

        let video_codec = forward_codec(RtpCodecKind::Video);
        let media_track = MediaStreamTrack::new(
            "client-stream".to_string(),
            "client-video".to_string(),
            "client video".to_string(),
            RtpCodecKind::Video,
            vec![RTCRtpEncodingParameters {
                rtp_coding_parameters: RTCRtpCodingParameters {
                    ssrc: Some(TEST_VIDEO_SSRC),
                    ..Default::default()
                },
                codec: video_codec,
                ..Default::default()
            }],
        );
        let track = Arc::new(TrackLocalStaticRTP::new(media_track));
        pc.add_track(track.clone()).await?;

        let pc: Arc<dyn PeerConnection> = Arc::new(pc);
        Ok(Client {
            pc,
            track,
            received,
            candidates,
            connected,
        })
    }

    async fn exchange_ice(host: &SfuHost, id: &str, client: &Client) -> Result<()> {
        for _ in 0..100 {
            let host_candidates = host.take_candidates(id);
            for candidate in host_candidates {
                client.pc.add_ice_candidate(candidate).await?;
            }
            let client_candidates: Vec<RTCIceCandidateInit> =
                std::mem::take(&mut *client.candidates.lock().unwrap());
            for candidate in client_candidates {
                host.add_ice_candidate(id, candidate).await?;
            }
            if client.connected.load(Ordering::Acquire) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(anyhow!("ice exchange with {id} timed out"))
    }

    async fn apply_offer(client: &Client, host: &SfuHost, id: &str, offer: &str) -> Result<()> {
        client
            .pc
            .set_remote_description(RTCSessionDescription::offer(offer.to_string())?)
            .await?;
        let answer = client.pc.create_answer(None).await?;
        client.pc.set_local_description(answer.clone()).await?;
        host.apply_answer(id, answer.sdp).await?;
        Ok(())
    }

    pub(crate) fn video_packet(seq: u16, ts: u32) -> rtp::Packet {
        rtp::Packet {
            header: rtp::Header {
                version: 2,
                payload_type: TEST_VIDEO_PT,
                sequence_number: seq,
                timestamp: ts,
                ssrc: TEST_VIDEO_SSRC,
                ..Default::default()
            },
            payload: Bytes::from(vec![0u8; 100]),
        }
    }

    /// Builds a conference with `n` loopback participants and returns it.
    async fn conference(n: usize) -> Result<(SfuHost, Vec<(String, Client)>)> {
        let host = SfuHost::new(SfuConfig {
            ice_servers: Vec::new(),
            bind_addrs: vec!["127.0.0.1:0".to_string()],
        });
        let mut clients: Vec<(String, Client)> = Vec::new();
        for index in 0..n {
            let id = format!("peer-{index}");
            let client = make_client().await?;
            let joined = host.join(&id).await?;
            apply_offer(&client, &host, &id, &joined.offer).await?;
            for (other_id, offer) in &joined.renegotiate {
                let other_index = clients
                    .iter()
                    .position(|(other, _)| other == other_id)
                    .expect("renegotiation target exists");
                apply_offer(&clients[other_index].1, &host, other_id, offer).await?;
            }
            exchange_ice(&host, &id, &client).await?;
            clients.push((id, client));
        }
        Ok((host, clients))
    }

    async fn wait_received(clients: &[(String, Client)]) -> Vec<u64> {
        let mut received = Vec::new();
        for _ in 0..200 {
            received = clients
                .iter()
                .skip(1)
                .map(|(_, c)| c.received.load(Ordering::Relaxed))
                .collect::<Vec<_>>();
            if received.iter().all(|&n| n > 0) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        received
    }

    /// Approximate CPU time of this process, Linux only (clock ticks assumed
    /// at the usual 100 Hz). Used to report the forwarding cost of the spike.
    #[cfg(target_os = "linux")]
    fn process_cpu_secs() -> Option<f64> {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        let fields: Vec<&str> = stat.split_whitespace().collect();
        let utime: f64 = fields.get(13)?.parse().ok()?;
        let stime: f64 = fields.get(14)?.parse().ok()?;
        Some((utime + stime) / 100.0)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn forwarded_offer_names_the_source_actor() -> Result<()> {
        let host = SfuHost::new(SfuConfig {
            ice_servers: Vec::new(),
            bind_addrs: vec!["127.0.0.1:0".to_string()],
        });
        host.join("https://example.test/users/alice").await?;
        let second = host.join("https://example.test/users/bob").await?;
        let msids: Vec<&str> = second
            .offer
            .lines()
            .filter(|line| line.starts_with("a=msid:"))
            .collect();
        println!("forwarded msids: {msids:?}");
        assert!(
            second.offer.contains("users/alice"),
            "the forwarded track must carry the source actor: {msids:?}"
        );
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn forwards_video_to_every_other_participant() -> Result<()> {
        let (host, clients) = conference(3).await?;
        for seq in 0..30u16 {
            clients[0]
                .1
                .track
                .write_rtp(video_packet(seq, seq as u32 * 3000))
                .await?;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let received = wait_received(&clients).await;
        let (packets, bytes) = host.stats().snapshot();
        println!(
            "sfu spike: forwarded {packets} packets / {bytes} bytes, received per peer {received:?}"
        );
        assert!(
            received.iter().all(|&n| n > 0),
            "every other participant must receive the forwarded video: {received:?}"
        );
        assert!(packets > 0, "the host must count forwarded packets");
        let source = host.participant(&clients[0].0)?;
        let tasks: Vec<_> = source
            .forwarders
            .lock()
            .unwrap()
            .iter()
            .map(|task| task.abort_handle())
            .collect();
        assert!(
            tasks.len() >= 2,
            "video owns forwarding and periodic PLI tasks"
        );
        host.leave(&clients[0].0).await;
        tokio::time::timeout(Duration::from_secs(1), async {
            while tasks.iter().any(|task| !task.is_finished()) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("leaving must stop both forwarding and PLI tasks");
        for (id, _) in &clients {
            host.leave(id).await;
        }
        Ok(())
    }

    /// Live broadcast: viewers receive the broadcaster's video, a new viewer
    /// renegotiates nobody, and the viewer cap is separate from the
    /// conference cap.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn broadcast_viewers_receive_without_renegotiation() -> Result<()> {
        let host = SfuHost::new(SfuConfig {
            ice_servers: Vec::new(),
            bind_addrs: vec!["127.0.0.1:0".to_string()],
        });
        let broadcaster = make_client().await?;
        let joined = host.join("caster").await?;
        assert!(joined.renegotiate.is_empty());
        apply_offer(&broadcaster, &host, "caster", &joined.offer).await?;
        exchange_ice(&host, "caster", &broadcaster).await?;

        let mut viewers = Vec::new();
        for index in 0..3 {
            let id = format!("viewer-{index}");
            let client = make_client().await?;
            let offer = host.join_viewer(&id, 3).await?;
            apply_offer(&client, &host, &id, &offer).await?;
            exchange_ice(&host, &id, &client).await?;
            viewers.push((id, client));
        }
        assert_eq!(host.count(true), 3);
        assert_eq!(host.count(false), 1);
        assert!(host.join_viewer("viewer-extra", 3).await.is_err());

        for seq in 0..30u16 {
            broadcaster
                .track
                .write_rtp(video_packet(seq, seq as u32 * 3000))
                .await?;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let received = wait_received(&viewers).await;
        assert!(
            received.iter().all(|&n| n > 0),
            "every viewer must receive the broadcast: {received:?}"
        );
        for (id, _) in &viewers {
            host.leave(id).await;
        }
        host.leave("caster").await;
        Ok(())
    }

    /// Conference-scale spike: six participants (the F3 acceptance size), one
    /// 1000-byte video packet stream, measured forwarding throughput and the
    /// delivery ratio per receiver.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn forwards_at_conference_scale() -> Result<()> {
        let (host, clients) = conference(6).await?;
        #[cfg(target_os = "linux")]
        let cpu_before = process_cpu_secs();
        let started = std::time::Instant::now();
        let mut packet = video_packet(0, 0);
        packet.payload = Bytes::from(vec![0u8; 1000]);
        for seq in 0..300u16 {
            packet.header.sequence_number = seq;
            packet.header.timestamp = seq as u32 * 3000;
            clients[0].1.track.write_rtp(packet.clone()).await?;
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        let received = wait_received(&clients).await;
        let elapsed = started.elapsed();
        let (packets, bytes) = host.stats().snapshot();
        let mib = bytes as f64 / (1024.0 * 1024.0);
        #[cfg(target_os = "linux")]
        let cpu_used = process_cpu_secs()
            .zip(cpu_before)
            .map(|(after, before)| after - before);
        let delivered: u64 = received.iter().sum();
        let expected = 300u64 * (received.len() as u64);
        let ratio = if expected == 0 {
            0.0
        } else {
            delivered as f64 * 100.0 / expected as f64
        };
        println!(
            "sfu scale spike: 6 participants, forwarded {packets} packets / {bytes} bytes \
             ({mib:.2} MiB) in {elapsed:?}, cpu {cpu_used:?}, received per peer {received:?}, \
             delivery {ratio:.1}%"
        );
        assert!(
            received.iter().all(|&n| n > 0),
            "every receiver must get the forwarded stream: {received:?}"
        );
        assert_eq!(packets, 300 * 5, "one copy per receiver, no duplication");
        assert_eq!(
            delivered, expected,
            "every receiver must get the whole stream (no packet loss)"
        );
        for (id, _) in &clients {
            host.leave(id).await;
        }
        Ok(())
    }
}

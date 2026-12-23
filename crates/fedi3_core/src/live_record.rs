/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Records the broadcaster's own live so it can be shared to the story when
//! it ends.
//!
//! The SFU hands every RTP packet the broadcaster sends (VP8 video, Opus
//! audio) to [`LiveRecorder`], which rebuilds the frames and writes them, as
//! they are, into WebM files: nothing is decoded or encoded again, so the
//! recording costs almost no CPU and keeps the live quality. The recording
//! is cut into parts of about [`PART_MS`] that start on a keyframe; each part
//! fits the media upload limit and becomes one story segment.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use rtc::rtp;
use rtc::rtp_transceiver::rtp_sender::RtpCodecKind;
use tracing::{debug, warn};

/// Length of one part.
pub const PART_MS: u64 = 30_000;
/// A part is closed early, on the next keyframe, past this size.
pub const PART_SOFT_BYTES: usize = 12 * 1024 * 1024;
/// Frames that would push a part past this size are dropped.
pub const PART_HARD_BYTES: usize = 15 * 1024 * 1024;
/// The replay keeps the first half hour of a live.
pub const MAX_REPLAY_MS: u64 = 30 * 60 * 1000;
/// And never more than this on disk.
pub const MAX_REPLAY_BYTES: u64 = 600 * 1024 * 1024;

const VIDEO_TRACK: u8 = 1;
const AUDIO_TRACK: u8 = 2;
const VIDEO_CLOCK: u32 = 90_000;
const AUDIO_CLOCK: u32 = 48_000;
/// A cluster never spans more than this (block offsets are 16-bit).
const CLUSTER_MAX_MS: u64 = 5_000;

/// Receives the RTP of a participant from the SFU.
pub trait MediaTap: Send + Sync {
    fn on_rtp(&self, kind: RtpCodecKind, packet: &rtp::Packet);
}

/// A finished part of the recording.
#[derive(Debug, Clone)]
pub struct ReplayPart {
    pub index: usize,
    pub path: PathBuf,
    /// Wall clock (ms since the epoch) of the first frame of the part.
    pub started_at_ms: i64,
    pub duration_ms: u64,
    pub bytes: u64,
}

/// What the recorder ended with.
#[derive(Debug, Clone, Default)]
pub struct Recording {
    pub parts: Vec<ReplayPart>,
    /// The live went on past [`MAX_REPLAY_MS`] or [`MAX_REPLAY_BYTES`].
    pub truncated: bool,
}

pub struct LiveRecorder {
    state: Mutex<RecState>,
}

struct RecState {
    dir: PathBuf,
    /// A new part starts after this length or size.
    part_ms: u64,
    part_bytes: usize,
    t0: Instant,
    t0_wall_ms: i64,
    video_clock: TrackClock,
    audio_clock: TrackClock,
    assembler: Vp8Assembler,
    part: Option<WebmPart>,
    recording: Recording,
    total_bytes: u64,
    stopped: bool,
    width: u16,
    height: u16,
}

impl LiveRecorder {
    /// Records into `dir`, which is created if needed.
    pub fn new(dir: PathBuf) -> std::io::Result<Self> {
        Self::with_parts(dir, PART_MS, PART_SOFT_BYTES)
    }

    /// Records into one file, which ends at [`PART_HARD_BYTES`].
    pub fn single(dir: PathBuf) -> std::io::Result<Self> {
        Self::with_parts(dir, u64::MAX, usize::MAX)
    }

    fn with_parts(dir: PathBuf, part_ms: u64, part_bytes: usize) -> std::io::Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self {
            state: Mutex::new(RecState {
                dir,
                part_ms,
                part_bytes,
                t0: Instant::now(),
                t0_wall_ms: now_ms(),
                video_clock: TrackClock::new(VIDEO_CLOCK),
                audio_clock: TrackClock::new(AUDIO_CLOCK),
                assembler: Vp8Assembler::default(),
                part: None,
                recording: Recording::default(),
                total_bytes: 0,
                stopped: false,
                width: 0,
                height: 0,
            }),
        })
    }

    /// Closes the open part and returns every part written.
    pub fn finish(&self) -> Recording {
        let mut st = self.state.lock().unwrap();
        st.close_part();
        st.stopped = true;
        st.recording.clone()
    }
}

impl MediaTap for LiveRecorder {
    fn on_rtp(&self, kind: RtpCodecKind, packet: &rtp::Packet) {
        let mut st = self.state.lock().unwrap();
        if st.stopped {
            return;
        }
        let now = st.t0.elapsed().as_millis() as u64;
        match kind {
            RtpCodecKind::Video => {
                let frame = st.assembler.push(
                    packet.header.sequence_number,
                    packet.header.timestamp,
                    packet.header.marker,
                    &packet.payload,
                );
                if let Some(frame) = frame {
                    let pts = st.video_clock.ms(frame.timestamp, now);
                    st.on_video(pts, frame.key, frame.data);
                }
            }
            RtpCodecKind::Audio => {
                if packet.payload.is_empty() {
                    return;
                }
                let pts = st.audio_clock.ms(packet.header.timestamp, now);
                st.on_audio(pts, &packet.payload);
            }
            _ => {}
        }
    }
}

impl RecState {
    fn on_video(&mut self, pts: u64, key: bool, data: Vec<u8>) {
        if key {
            if let Some((w, h)) = vp8_dimensions(&data) {
                self.width = w;
                self.height = h;
            }
        }
        let rotate = match self.part.as_ref() {
            None => true,
            Some(part) => {
                key && (pts.saturating_sub(part.start_ms) >= self.part_ms
                    || part.len() >= self.part_bytes)
            }
        };
        if rotate {
            if !key {
                // A part must open on a keyframe to be playable on its own.
                return;
            }
            self.close_part();
            if self.stopped {
                return;
            }
            self.part = Some(WebmPart::new(pts, self.width, self.height));
        }
        if let Some(part) = self.part.as_mut() {
            if part.len() + data.len() < PART_HARD_BYTES {
                part.add(VIDEO_TRACK, pts, key, &data);
            }
        }
    }

    fn on_audio(&mut self, pts: u64, data: &[u8]) {
        let Some(part) = self.part.as_mut() else {
            // Audio before the first keyframe has no picture to go with.
            return;
        };
        if pts + 200 < part.start_ms || part.len() + data.len() >= PART_HARD_BYTES {
            return;
        }
        part.add(AUDIO_TRACK, pts.max(part.start_ms), true, data);
    }

    fn close_part(&mut self) {
        let Some(part) = self.part.take() else {
            return;
        };
        let index = self.recording.parts.len() + 1;
        let start_ms = part.start_ms;
        let duration_ms = part.duration_ms();
        if duration_ms < 500 {
            return;
        }
        let bytes = part.finish();
        let path = self.dir.join(format!("part-{index}.webm"));
        if let Err(e) = fs::write(&path, &bytes) {
            warn!("live replay: writing {} failed: {e}", path.display());
            self.stopped = true;
            return;
        }
        self.total_bytes += bytes.len() as u64;
        debug!(
            part = index,
            bytes = bytes.len(),
            duration_ms,
            "live replay part"
        );
        self.recording.parts.push(ReplayPart {
            index,
            path,
            started_at_ms: self.t0_wall_ms + start_ms as i64,
            duration_ms,
            bytes: bytes.len() as u64,
        });
        let recorded: u64 = self.recording.parts.iter().map(|p| p.duration_ms).sum();
        if recorded >= MAX_REPLAY_MS || self.total_bytes >= MAX_REPLAY_BYTES {
            self.recording.truncated = true;
            self.stopped = true;
        }
    }
}

/// Deletes a replay directory and everything in it.
pub fn remove_dir(dir: &Path) {
    if dir.exists() {
        if let Err(e) = fs::remove_dir_all(dir) {
            warn!("live replay: removing {} failed: {e}", dir.display());
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Maps the RTP timestamps of one track onto the recorder's millisecond
/// timeline, anchored on the arrival of the track's first packet.
struct TrackClock {
    rate: u32,
    base: Option<(u32, u64)>,
}

impl TrackClock {
    fn new(rate: u32) -> Self {
        Self { rate, base: None }
    }

    fn ms(&mut self, rtp_ts: u32, arrival_ms: u64) -> u64 {
        let (base_ts, base_ms) = *self.base.get_or_insert((rtp_ts, arrival_ms));
        // Signed difference: a packet slightly older than the first one stays
        // just before it instead of jumping hours ahead.
        let delta = rtp_ts.wrapping_sub(base_ts) as i32 as i64;
        let ms = base_ms as i64 + delta * 1000 / self.rate as i64;
        ms.max(0) as u64
    }
}

/// A complete VP8 frame.
struct Vp8Frame {
    timestamp: u32,
    key: bool,
    data: Vec<u8>,
}

/// Rebuilds VP8 frames from RTP (RFC 7741). A lost packet drops the frame and
/// everything up to the next keyframe, so the file never holds a broken
/// picture.
#[derive(Default)]
struct Vp8Assembler {
    buf: Vec<u8>,
    timestamp: u32,
    next_seq: Option<u16>,
    active: bool,
    need_key: bool,
}

impl Vp8Assembler {
    fn push(&mut self, seq: u16, timestamp: u32, marker: bool, payload: &[u8]) -> Option<Vp8Frame> {
        let (start, data) = vp8_payload(payload)?;
        let contiguous = self.next_seq.is_none_or(|n| n == seq);
        self.next_seq = Some(seq.wrapping_add(1));
        if start {
            if self.active {
                // The previous frame never got its marker.
                self.need_key = true;
            }
            self.buf.clear();
            self.timestamp = timestamp;
            self.active = true;
        } else if !self.active || !contiguous || timestamp != self.timestamp {
            self.active = false;
            self.need_key = true;
            return None;
        }
        self.buf.extend_from_slice(data);
        if !marker {
            return None;
        }
        self.active = false;
        let frame = std::mem::take(&mut self.buf);
        let key = frame.first().is_some_and(|b| b & 0x01 == 0);
        if self.need_key && !key {
            return None;
        }
        self.need_key = false;
        Some(Vp8Frame {
            timestamp,
            key,
            data: frame,
        })
    }
}

/// Skips the VP8 payload descriptor. Returns whether the packet starts a
/// frame and the VP8 bytes it carries.
fn vp8_payload(p: &[u8]) -> Option<(bool, &[u8])> {
    let b0 = *p.first()?;
    let mut idx = 1;
    if b0 & 0x80 != 0 {
        let b1 = *p.get(1)?;
        idx = 2;
        if b1 & 0x80 != 0 {
            let pid = *p.get(idx)?;
            idx += if pid & 0x80 != 0 { 2 } else { 1 };
        }
        if b1 & 0x40 != 0 {
            idx += 1;
        }
        if b1 & 0x30 != 0 {
            idx += 1;
        }
    }
    let data = p.get(idx..)?;
    if data.is_empty() {
        return None;
    }
    let start = b0 & 0x10 != 0 && b0 & 0x07 == 0;
    Some((start, data))
}

/// Width and height from a VP8 keyframe header.
fn vp8_dimensions(frame: &[u8]) -> Option<(u16, u16)> {
    if frame.len() < 10 || frame[3..6] != [0x9d, 0x01, 0x2a] {
        return None;
    }
    let w = u16::from_le_bytes([frame[6], frame[7]]) & 0x3fff;
    let h = u16::from_le_bytes([frame[8], frame[9]]) & 0x3fff;
    (w > 0 && h > 0).then_some((w, h))
}

// --- WebM (Matroska) ---------------------------------------------------------

/// One part being written: clusters are kept in memory (a part is a few
/// megabytes) so the header can carry the exact duration.
struct WebmPart {
    start_ms: u64,
    width: u16,
    height: u16,
    clusters: Vec<u8>,
    cluster: Vec<u8>,
    cluster_ms: Option<u64>,
    last_ms: u64,
}

impl WebmPart {
    fn new(start_ms: u64, width: u16, height: u16) -> Self {
        Self {
            start_ms,
            width,
            height,
            clusters: Vec::new(),
            cluster: Vec::new(),
            cluster_ms: None,
            last_ms: 0,
        }
    }

    fn len(&self) -> usize {
        self.clusters.len() + self.cluster.len()
    }

    fn duration_ms(&self) -> u64 {
        self.last_ms + 33
    }

    fn add(&mut self, track: u8, pts: u64, key: bool, data: &[u8]) {
        let rel = pts.saturating_sub(self.start_ms);
        let new_cluster = match self.cluster_ms {
            None => true,
            Some(start) => {
                (track == VIDEO_TRACK && key)
                    || rel.saturating_sub(start) >= CLUSTER_MAX_MS
                    || rel < start
            }
        };
        if new_cluster {
            self.close_cluster();
            self.cluster_ms = Some(rel);
        }
        let offset = (rel as i64 - self.cluster_ms.unwrap_or(0) as i64)
            .clamp(i16::MIN as i64, i16::MAX as i64) as i16;
        let mut block = Vec::with_capacity(data.len() + 4);
        block.push(0x80 | track);
        block.extend_from_slice(&offset.to_be_bytes());
        block.push(if key { 0x80 } else { 0x00 });
        block.extend_from_slice(data);
        element(&mut self.cluster, 0xA3, &block);
        self.last_ms = self.last_ms.max(rel);
    }

    fn close_cluster(&mut self) {
        let Some(start) = self.cluster_ms.take() else {
            return;
        };
        if self.cluster.is_empty() {
            return;
        }
        let mut body = Vec::with_capacity(self.cluster.len() + 16);
        uint_element(&mut body, 0xE7, start);
        body.append(&mut self.cluster);
        element(&mut self.clusters, 0x1F43_B675, &body);
    }

    fn finish(mut self) -> Vec<u8> {
        self.close_cluster();
        let mut out = Vec::with_capacity(self.clusters.len() + 512);

        let mut ebml = Vec::new();
        uint_element(&mut ebml, 0x4286, 1);
        uint_element(&mut ebml, 0x42F7, 1);
        uint_element(&mut ebml, 0x42F2, 4);
        uint_element(&mut ebml, 0x42F3, 8);
        element(&mut ebml, 0x4282, b"webm");
        uint_element(&mut ebml, 0x4287, 4);
        uint_element(&mut ebml, 0x4285, 2);
        element(&mut out, 0x1A45_DFA3, &ebml);

        let mut info = Vec::new();
        uint_element(&mut info, 0x2A_D7B1, 1_000_000);
        element(&mut info, 0x4D80, b"fedi3");
        element(&mut info, 0x5741, b"fedi3");
        element(
            &mut info,
            0x4489,
            &(self.duration_ms() as f64).to_be_bytes(),
        );

        let mut video = Vec::new();
        uint_element(&mut video, 0xB0, self.width.max(2) as u64);
        uint_element(&mut video, 0xBA, self.height.max(2) as u64);
        let mut vtrack = Vec::new();
        uint_element(&mut vtrack, 0xD7, VIDEO_TRACK as u64);
        uint_element(&mut vtrack, 0x73C5, VIDEO_TRACK as u64);
        uint_element(&mut vtrack, 0x83, 1);
        uint_element(&mut vtrack, 0x9C, 0);
        element(&mut vtrack, 0x86, b"V_VP8");
        element(&mut vtrack, 0xE0, &video);

        let mut opus_head = Vec::new();
        opus_head.extend_from_slice(b"OpusHead");
        opus_head.push(1); // version
        opus_head.push(2); // channels
        opus_head.extend_from_slice(&312u16.to_le_bytes()); // pre-skip
        opus_head.extend_from_slice(&48_000u32.to_le_bytes());
        opus_head.extend_from_slice(&0i16.to_le_bytes()); // gain
        opus_head.push(0); // mapping family
        let mut audio = Vec::new();
        element(&mut audio, 0xB5, &48_000f64.to_be_bytes());
        uint_element(&mut audio, 0x9F, 2);
        let mut atrack = Vec::new();
        uint_element(&mut atrack, 0xD7, AUDIO_TRACK as u64);
        uint_element(&mut atrack, 0x73C5, AUDIO_TRACK as u64);
        uint_element(&mut atrack, 0x83, 2);
        uint_element(&mut atrack, 0x9C, 0);
        element(&mut atrack, 0x86, b"A_OPUS");
        element(&mut atrack, 0x63A2, &opus_head);
        uint_element(&mut atrack, 0x56AA, 6_500_000);
        uint_element(&mut atrack, 0x56BB, 80_000_000);
        element(&mut atrack, 0xE1, &audio);

        let mut tracks = Vec::new();
        element(&mut tracks, 0xAE, &vtrack);
        element(&mut tracks, 0xAE, &atrack);

        let mut segment = Vec::with_capacity(self.clusters.len() + 256);
        element(&mut segment, 0x1549_A966, &info);
        element(&mut segment, 0x1654_AE6B, &tracks);
        segment.append(&mut self.clusters);
        element(&mut out, 0x1853_8067, &segment);
        out
    }
}

fn write_id(out: &mut Vec<u8>, id: u32) {
    let bytes = id.to_be_bytes();
    let skip = bytes.iter().take_while(|b| **b == 0).count();
    out.extend_from_slice(&bytes[skip..]);
}

fn write_size(out: &mut Vec<u8>, size: u64) {
    for len in 1..=8u32 {
        // All ones is reserved for "unknown size".
        if size < (1u64 << (7 * len)) - 1 {
            let marked = size | (1u64 << (7 * len));
            let bytes = marked.to_be_bytes();
            out.extend_from_slice(&bytes[8 - len as usize..]);
            return;
        }
    }
    out.push(0x01);
    out.extend_from_slice(&size.to_be_bytes()[1..]);
}

fn element(out: &mut Vec<u8>, id: u32, body: &[u8]) {
    write_id(out, id);
    write_size(out, body.len() as u64);
    out.extend_from_slice(body);
}

fn uint_element(out: &mut Vec<u8>, id: u32, value: u64) {
    let bytes = value.to_be_bytes();
    let skip = bytes.iter().take_while(|b| **b == 0).count().min(7);
    element(out, id, &bytes[skip..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal EBML reader: (id, body) of the top-level elements of `data`.
    fn children(mut data: &[u8]) -> Vec<(u32, &[u8])> {
        let mut out = Vec::new();
        while !data.is_empty() {
            let first = data[0];
            let id_len = first.leading_zeros() as usize + 1;
            let id = data[..id_len]
                .iter()
                .fold(0u32, |acc, b| (acc << 8) | *b as u32);
            data = &data[id_len..];
            let size_len = data[0].leading_zeros() as usize + 1;
            let mut size = (data[0] as u64) & ((1u64 << (8 - size_len)) - 1);
            for b in &data[1..size_len] {
                size = (size << 8) | *b as u64;
            }
            data = &data[size_len..];
            out.push((id, &data[..size as usize]));
            data = &data[size as usize..];
        }
        out
    }

    fn keyframe(w: u16, h: u16, len: usize) -> Vec<u8> {
        let mut f = vec![0x10, 0x02, 0x00, 0x9d, 0x01, 0x2a];
        f.extend_from_slice(&w.to_le_bytes());
        f.extend_from_slice(&h.to_le_bytes());
        f.resize(len, 0xAB);
        f
    }

    fn rtp_packet(seq: u16, ts: u32, marker: bool, payload: Vec<u8>) -> rtp::Packet {
        let mut p = rtp::Packet::default();
        p.header.sequence_number = seq;
        p.header.timestamp = ts;
        p.header.marker = marker;
        p.payload = payload.into();
        p
    }

    #[test]
    fn sizes_and_ids_are_ebml() {
        let mut out = Vec::new();
        write_size(&mut out, 5);
        assert_eq!(out, [0x85]);
        out.clear();
        write_size(&mut out, 127);
        assert_eq!(out, [0x40, 0x7F]);
        out.clear();
        write_id(&mut out, 0x1A45_DFA3);
        assert_eq!(out, [0x1A, 0x45, 0xDF, 0xA3]);
    }

    #[test]
    fn vp8_frames_are_rebuilt_and_losses_wait_for_a_keyframe() {
        let mut a = Vp8Assembler::default();
        let key = keyframe(640, 360, 40);
        // Keyframe split in two packets: S bit on the first, marker on the last.
        let mut p1 = vec![0x10];
        p1.extend_from_slice(&key[..20]);
        let mut p2 = vec![0x00];
        p2.extend_from_slice(&key[20..]);
        assert!(a.push(1, 100, false, &p1).is_none());
        let frame = a.push(2, 100, true, &p2).unwrap();
        assert!(frame.key);
        assert_eq!(frame.data, key);
        assert_eq!(vp8_dimensions(&frame.data), Some((640, 360)));

        // A delta frame with a lost middle packet is dropped...
        assert!(a.push(3, 200, false, &[0x10, 0x01, 1]).is_none());
        assert!(a.push(5, 200, true, &[0x00, 2]).is_none());
        // ...and so is the next delta frame, until a keyframe comes.
        assert!(a.push(6, 300, true, &[0x10, 0x01, 3]).is_none());
        let mut k = vec![0x10];
        k.extend_from_slice(&key);
        assert!(a.push(7, 400, true, &k).unwrap().key);
        assert!(!a.push(8, 500, true, &[0x10, 0x01, 4]).unwrap().key);
    }

    #[test]
    fn extended_descriptor_is_skipped() {
        // X, I with a 15-bit picture id, L, T/K.
        let p = [0x90, 0xF0, 0x80, 0x01, 0x00, 0x00, 0x42];
        let (start, data) = vp8_payload(&p).unwrap();
        assert!(start);
        assert_eq!(data, [0x42]);
    }

    #[test]
    fn recorder_writes_playable_parts_that_open_on_keyframes() {
        let dir = std::env::temp_dir().join(format!("fedi3-live-rec-{}", now_ms()));
        let rec = LiveRecorder::new(dir.clone()).unwrap();
        let key = keyframe(1280, 720, 200);
        let mut seq = 0u16;
        // Audio before any keyframe is ignored.
        rec.on_rtp(RtpCodecKind::Audio, &rtp_packet(1, 0, false, vec![1, 2, 3]));
        // 40 s of video at 10 fps, a keyframe every 2 s, audio every 20 ms.
        for i in 0..400u32 {
            seq = seq.wrapping_add(1);
            let mut payload = vec![0x10];
            if i % 20 == 0 {
                payload.extend_from_slice(&key);
            } else {
                payload.extend_from_slice(&[0x01, 0x00, 0x00, 7, 7, 7]);
            }
            rec.on_rtp(
                RtpCodecKind::Video,
                &rtp_packet(seq, i * 9_000, true, payload),
            );
            for j in 0..5u32 {
                rec.on_rtp(
                    RtpCodecKind::Audio,
                    &rtp_packet(0, (i * 5 + j) * 960, false, vec![0xFC, 1, 2]),
                );
            }
        }
        let recording = rec.finish();
        assert_eq!(recording.parts.len(), 2);
        assert!(!recording.truncated);
        let first = &recording.parts[0];
        assert!((29_000..=31_000).contains(&first.duration_ms), "{first:?}");

        let bytes = fs::read(&first.path).unwrap();
        assert_eq!(first.bytes, bytes.len() as u64);
        let sniffed = fedi3_media::sniff(&bytes, Some("video/webm"));
        assert_eq!(sniffed.kind, fedi3_media::MediaKind::Video);

        let top = children(&bytes);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].0, 0x1A45_DFA3);
        assert_eq!(top[1].0, 0x1853_8067);
        let segment = children(top[1].1);
        assert_eq!(segment[0].0, 0x1549_A966);
        assert_eq!(segment[1].0, 0x1654_AE6B);
        let clusters: Vec<_> = segment
            .iter()
            .filter(|(id, _)| *id == 0x1F43_B675)
            .collect();
        assert!(clusters.len() >= 15);
        // Every cluster of video starts with a timecode, the first one at 0
        // with the keyframe.
        let first_cluster = children(clusters[0].1);
        assert_eq!(first_cluster[0], (0xE7, &[0u8][..]));
        let block = first_cluster[1].1;
        assert_eq!(block[0], 0x81);
        assert_eq!(block[3], 0x80);
        assert_eq!(&block[4..], &key[..]);

        // The second part opens on a keyframe too.
        let second = fs::read(&recording.parts[1].path).unwrap();
        let seg2 = children(children(&second)[1].1);
        let c = seg2.iter().find(|(id, _)| *id == 0x1F43_B675).unwrap();
        let b = children(c.1)[1].1;
        assert_eq!((b[0], b[3]), (0x81, 0x80));
        remove_dir(&dir);
        assert!(!dir.exists());
    }
}

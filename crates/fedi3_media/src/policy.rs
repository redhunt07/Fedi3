/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Per-media compression policy.
//!
//! The rule for stored media is "compress only when it cannot degrade the
//! media", unless the sender chose the standard quality for photos:
//! lossless/high-quality image re-encoding, byte-for-byte pass-through for already-compressed audio/video, and an efficient codec at capture time
//! (Opus/AAC for audio notes, hardware H.264 for video notes and calls).

/// Longest edge kept for the stored image. Larger photos are downscaled with a
/// high-quality Lanczos filter: the cap is above any display size, so nothing
/// visible is lost while uploads shrink dramatically.
pub const IMAGE_MAX_EDGE: u32 = 4096;

/// Longest edge and JPEG quality of a photo sent at standard quality, the default of
/// the app: sharp on every screen, and a fraction of the size of the original.
pub const STANDARD_MAX_EDGE: u32 = 2048;
pub const STANDARD_JPEG_QUALITY: u8 = 85;

/// At standard quality a lossless picture becomes a JPEG when that is at least this many
/// times smaller. Only photos are: screenshots and drawings stay lossless.
pub const PHOTO_SAVING: usize = 4;

/// Longest edge of the derived feed/chat preview. The original media keeps its
/// full resolution; the preview only exists to cut feed bandwidth.
pub const THUMB_MAX_EDGE: u32 = 960;

/// JPEG re-encode quality. 92 is visually lossless for photos while still
/// stripping EXIF and typically saving 20-40% over camera originals.
pub const JPEG_REENCODE_QUALITY: u8 = 92;

/// Preview quality for photographic sources.
pub const THUMB_JPEG_QUALITY: u8 = 85;

/// A re-encode replaces the original only when it saves at least this share of
/// the payload; otherwise the untouched original is kept.
pub const MIN_IMAGE_SAVING_RATIO: f64 = 0.90;

/// Audio codecs that already deliver compressed, high-quality audio. Uploads
/// using one of these are passed through unchanged (no generation loss).
pub const EFFICIENT_AUDIO_CODECS: &[&str] = &["opus", "aac", "mp3", "vorbis", "flac"];

/// Video codecs that already deliver compressed, high-quality video.
pub const EFFICIENT_VIDEO_CODECS: &[&str] = &["h264", "hevc", "vp8", "vp9", "av1"];

pub fn is_efficient_audio_codec(codec: Option<&str>) -> bool {
    codec
        .map(|c| EFFICIENT_AUDIO_CODECS.contains(&c.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn is_efficient_video_codec(codec: Option<&str>) -> bool {
    codec
        .map(|c| EFFICIENT_VIDEO_CODECS.contains(&c.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_efficient_codecs() {
        assert!(is_efficient_audio_codec(Some("opus")));
        assert!(is_efficient_audio_codec(Some("AAC")));
        assert!(!is_efficient_audio_codec(Some("pcm")));
        assert!(is_efficient_video_codec(Some("h264")));
        assert!(!is_efficient_video_codec(None));
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Container/codec sniffing without decoding the payload.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Other,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Audio => "audio",
            MediaKind::Other => "other",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CodecInfo {
    pub kind: MediaKind,
    pub container: Option<String>,
    pub codec: Option<String>,
}

impl CodecInfo {
    fn new(kind: MediaKind) -> Self {
        Self {
            kind,
            container: None,
            codec: None,
        }
    }

    fn with(mut self, container: &str, codec: Option<&str>) -> Self {
        self.container = Some(container.to_string());
        self.codec = codec.map(|s| s.to_string());
        self
    }
}

/// Classify a payload from its magic bytes, falling back to the declared MIME
/// type when the payload is an opaque/unknown container.
pub fn sniff(bytes: &[u8], declared_mime: Option<&str>) -> CodecInfo {
    if let Some(info) = image_info(bytes) {
        return info;
    }
    if let Some(info) = bmff_info(bytes) {
        return info;
    }
    if let Some(info) = matroska_info(bytes) {
        return info;
    }
    if let Some(info) = ogg_info(bytes) {
        return info;
    }
    if let Some(info) = wav_info(bytes) {
        return info;
    }
    if bytes.starts_with(b"fLaC") {
        return CodecInfo::new(MediaKind::Audio).with("flac", Some("flac"));
    }
    if is_mp3(bytes) {
        return CodecInfo::new(MediaKind::Audio).with("mp3", Some("mp3"));
    }
    if is_adts_aac(bytes) {
        return CodecInfo::new(MediaKind::Audio).with("adts", Some("aac"));
    }
    if let Some(mime) = declared_mime {
        let base = mime
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let kind = if base.starts_with("image/") {
            MediaKind::Image
        } else if base.starts_with("video/") {
            MediaKind::Video
        } else if base.starts_with("audio/") {
            MediaKind::Audio
        } else {
            MediaKind::Other
        };
        return CodecInfo::new(kind);
    }
    CodecInfo::new(MediaKind::Other)
}

/// True when the payload is an image format the codec crate can decode and
/// re-encode (PNG/JPEG/GIF/WebP).
pub fn is_decodable_image(bytes: &[u8]) -> bool {
    image_info(bytes).is_some()
}

/// True for ISO-BMFF images (AVIF/HEIC/HEIF). They are accepted as-is because
/// the decoder features are not enabled; no preview is derived for them.
pub fn is_bmff_image(bytes: &[u8]) -> bool {
    bmff_info(bytes)
        .map(|info| info.kind == MediaKind::Image)
        .unwrap_or(false)
}

fn image_info(bytes: &[u8]) -> Option<CodecInfo> {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some(CodecInfo::new(MediaKind::Image).with("png", Some("png")));
    }
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(CodecInfo::new(MediaKind::Image).with("jpeg", Some("jpeg")));
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(CodecInfo::new(MediaKind::Image).with("gif", Some("gif")));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(CodecInfo::new(MediaKind::Image).with("webp", Some("webp")));
    }
    None
}

fn read_u32_be(bytes: &[u8], off: usize) -> Option<u32> {
    bytes
        .get(off..off + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_be_bytes)
}

fn read_u64_be(bytes: &[u8], off: usize) -> Option<u64> {
    bytes
        .get(off..off + 8)
        .and_then(|b| b.try_into().ok())
        .map(u64::from_be_bytes)
}

fn bmff_info(bytes: &[u8]) -> Option<CodecInfo> {
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let brand = &bytes[8..12];
    // HEIF/AVIF share the ISO-BMFF container but are still images.
    let mut kind = match brand {
        b"avif" | b"avis" => MediaKind::Image,
        b"M4A " | b"M4B " | b"F4A " | b"F4B " => MediaKind::Audio,
        _ => MediaKind::Video,
    };
    let box_len = read_u32_be(bytes, 0).unwrap_or(0) as usize;
    if box_len >= 12 {
        let end = box_len.min(bytes.len());
        for chunk in bytes[8..end].chunks(4) {
            if chunk == b"mif1" || chunk == b"heic" || chunk == b"heif" {
                kind = MediaKind::Image;
                break;
            }
        }
    }
    let codec = find_bmff_codec(bytes);
    let container = if kind == MediaKind::Image {
        "heif"
    } else if kind == MediaKind::Audio {
        "m4a"
    } else {
        "mp4"
    };
    Some(CodecInfo::new(kind).with(container, codec.as_deref()))
}

fn find_bmff_codec(bytes: &[u8]) -> Option<String> {
    // Walk the moov/trak/mdia/minf/stbl/stsd tree and return the first sample
    // entry fourcc. Bounded by the file size and a fixed depth.
    fn walk(data: &[u8], start: usize, end: usize, depth: usize) -> Option<String> {
        if depth > 8 || start >= end {
            return None;
        }
        let mut pos = start;
        while pos + 8 <= end {
            let size = read_u32_be(data, pos)? as u64;
            let kind = data.get(pos + 4..pos + 8)?;
            let (header_len, box_size) = if size == 1 {
                (16u64, read_u64_be(data, pos + 8)?)
            } else if size == 0 {
                (8u64, (end - pos) as u64)
            } else {
                (8u64, size)
            };
            if box_size < header_len || box_size > (end - pos) as u64 {
                break;
            }
            let payload_start = pos + header_len as usize;
            let box_end = pos + box_size as usize;
            match kind {
                b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" => {
                    if let Some(codec) = walk(data, payload_start, box_end, depth + 1) {
                        return Some(codec);
                    }
                }
                b"stsd" => {
                    // version(1) + flags(3) + entry_count(4) + first sample entry.
                    let entry = payload_start + 8;
                    if entry + 8 <= box_end {
                        let fourcc = data.get(entry + 4..entry + 8)?;
                        return Some(fourcc_to_codec(fourcc));
                    }
                }
                _ => {}
            }
            pos = box_end;
        }
        None
    }
    walk(bytes, 0, bytes.len(), 0)
}

fn fourcc_to_codec(fourcc: &[u8]) -> String {
    match fourcc {
        b"avc1" | b"avc3" => "h264".to_string(),
        b"hvc1" | b"hev1" => "hevc".to_string(),
        b"vp08" => "vp8".to_string(),
        b"vp09" => "vp9".to_string(),
        b"av01" => "av1".to_string(),
        b"mp4a" => "aac".to_string(),
        b"Opus" => "opus".to_string(),
        b"fLaC" => "flac".to_string(),
        b"alac" => "alac".to_string(),
        b"ac-3" | b"ec-3" => "ac3".to_string(),
        other => String::from_utf8_lossy(other).trim().to_string(),
    }
}

fn find_ascii(bytes: &[u8], needle: &[u8], limit: usize) -> Option<usize> {
    let end = bytes.len().min(limit);
    bytes[..end]
        .windows(needle.len())
        .position(|window| window == needle)
}

fn matroska_info(bytes: &[u8]) -> Option<CodecInfo> {
    if bytes.len() < 4 || &bytes[0..4] != b"\x1aE\xdf\xa3" {
        return None;
    }
    let doctype = find_ascii(bytes, b"webm", 256)
        .map(|_| "webm")
        .or_else(|| find_ascii(bytes, b"matroska", 256).map(|_| "matroska"))
        .unwrap_or("webm");
    let mut video = None;
    let mut audio = None;
    let scan = bytes.len().min(1 << 20);
    for (id, codec, kind) in [
        (b"V_VP8".as_slice(), "vp8", MediaKind::Video),
        (b"V_VP9".as_slice(), "vp9", MediaKind::Video),
        (b"V_AV1".as_slice(), "av1", MediaKind::Video),
        (b"V_MPEG4/ISO/AVC".as_slice(), "h264", MediaKind::Video),
        (b"V_MPEGH/ISO/HEVC".as_slice(), "hevc", MediaKind::Video),
        (b"A_OPUS".as_slice(), "opus", MediaKind::Audio),
        (b"A_VORBIS".as_slice(), "vorbis", MediaKind::Audio),
        (b"A_AAC".as_slice(), "aac", MediaKind::Audio),
        (b"A_FLAC".as_slice(), "flac", MediaKind::Audio),
    ] {
        if let Some(pos) = find_ascii(bytes, id, scan) {
            match kind {
                MediaKind::Video => video.get_or_insert((pos, codec)),
                MediaKind::Audio => audio.get_or_insert((pos, codec)),
                _ => continue,
            };
        }
    }
    match (video, audio) {
        (Some((_, codec)), _) => Some(CodecInfo::new(MediaKind::Video).with(doctype, Some(codec))),
        (None, Some((_, codec))) => {
            Some(CodecInfo::new(MediaKind::Audio).with(doctype, Some(codec)))
        }
        (None, None) => Some(CodecInfo::new(MediaKind::Video).with(doctype, None)),
    }
}

fn ogg_info(bytes: &[u8]) -> Option<CodecInfo> {
    if !bytes.starts_with(b"OggS") {
        return None;
    }
    let scan = bytes.len().min(1 << 16);
    if find_ascii(bytes, b"OpusHead", scan).is_some() {
        return Some(CodecInfo::new(MediaKind::Audio).with("ogg", Some("opus")));
    }
    if find_ascii(bytes, b"\x01vorbis", scan).is_some() {
        return Some(CodecInfo::new(MediaKind::Audio).with("ogg", Some("vorbis")));
    }
    if find_ascii(bytes, b"\x7fFLAC", scan).is_some() {
        return Some(CodecInfo::new(MediaKind::Audio).with("ogg", Some("flac")));
    }
    Some(CodecInfo::new(MediaKind::Audio).with("ogg", None))
}

fn wav_info(bytes: &[u8]) -> Option<CodecInfo> {
    if bytes.len() < 20 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    // Find the `fmt ` chunk and read the format tag (little-endian u16).
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let chunk = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize;
        if chunk == b"fmt " && pos + 10 <= bytes.len() {
            let tag = u16::from_le_bytes(bytes[pos + 8..pos + 10].try_into().ok()?);
            let codec = match tag {
                0x0001 => "pcm",
                0x0003 => "pcm_float",
                0x0050 => "mp2",
                0x0055 => "mp3",
                0x00FF | 0x1600 => "aac",
                _ => "unknown",
            };
            return Some(CodecInfo::new(MediaKind::Audio).with("wav", Some(codec)));
        }
        pos += 8 + size + (size % 2);
    }
    Some(CodecInfo::new(MediaKind::Audio).with("wav", None))
}

fn is_mp3(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"ID3") {
        return true;
    }
    bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0 && (bytes[1] & 0x06) != 0
}

fn is_adts_aac(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xF6) == 0xF0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_image_magic_and_mime_fallback() {
        assert_eq!(
            sniff(b"\x89PNG\r\n\x1a\nrest", Some("application/octet-stream")).kind,
            MediaKind::Image
        );
        assert_eq!(
            sniff(b"", Some("audio/ogg; codecs=opus")).kind,
            MediaKind::Audio
        );
        assert_eq!(sniff(b"", Some("video/mp4")).kind, MediaKind::Video);
    }

    #[test]
    fn detects_mp3_and_wav_audio_codecs() {
        let mp3 = sniff(b"ID3\x04\x00\x00\x00\x00\x00\x00", Some("audio/mpeg"));
        assert_eq!(mp3.kind, MediaKind::Audio);
        assert_eq!(mp3.codec.as_deref(), Some("mp3"));

        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&36u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&[0u8; 14]);
        let info = sniff(&wav, None);
        assert_eq!(info.kind, MediaKind::Audio);
        assert_eq!(info.container.as_deref(), Some("wav"));
        assert_eq!(info.codec.as_deref(), Some("pcm"));
    }

    #[test]
    fn detects_ogg_opus() {
        let mut ogg = b"OggS".to_vec();
        ogg.extend_from_slice(&[0u8; 22]);
        ogg.extend_from_slice(b"\x01OpusHead");
        let info = sniff(&ogg, None);
        assert_eq!(info.kind, MediaKind::Audio);
        assert_eq!(info.codec.as_deref(), Some("opus"));
    }
}

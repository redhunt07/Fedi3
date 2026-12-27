/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Derived storage keys for media previews.
//!
//! The preview lives next to the original (`<stem>.thumb`) so it can be served
//! from the same backend without a database row or schema change.

/// Build the preview key for a media storage key.
///
/// `prefix/user/0123.webp` becomes `prefix/user/0123.thumb`; keys without an
/// extension keep their full name and gain the suffix.
pub fn thumbnail_key(key: &str) -> String {
    let key = key.trim().trim_start_matches('/');
    let (dir, file) = match key.rsplit_once('/') {
        Some((dir, file)) => (Some(dir), file),
        None => (None, key),
    };
    let stem = match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => stem,
        _ => file,
    };
    let name = format!("{stem}.thumb");
    match dir {
        Some(dir) if !dir.is_empty() => format!("{dir}/{name}"),
        _ => name,
    }
}

pub fn is_thumbnail_key(key: &str) -> bool {
    key.rsplit('/')
        .next()
        .map(|file| file.ends_with(".thumb"))
        .unwrap_or(false)
}

/// Content type of a stored preview, detected from its magic bytes.
pub fn thumbnail_mime(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_preview_keys_without_touching_the_original() {
        assert_eq!(thumbnail_key("abc.webp"), "abc.thumb");
        assert_eq!(
            thumbnail_key("users/alice/abc.jpg"),
            "users/alice/abc.thumb"
        );
        assert_eq!(thumbnail_key("abc"), "abc.thumb");
        assert_eq!(thumbnail_key("/media/abc.png"), "media/abc.thumb");
        assert!(is_thumbnail_key("abc.thumb"));
        assert!(is_thumbnail_key("users/alice/abc.thumb"));
        assert!(!is_thumbnail_key("users/alice/abc.webp"));
    }

    #[test]
    fn detects_preview_mime() {
        assert_eq!(thumbnail_mime(b"\xff\xd8\xffrest"), "image/jpeg");
        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&[0u8; 4]);
        webp.extend_from_slice(b"WEBP");
        assert_eq!(thumbnail_mime(&webp), "image/webp");
        assert_eq!(thumbnail_mime(b"nope"), "application/octet-stream");
    }
}

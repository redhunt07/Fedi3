/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Media codec and compression policy shared by the local core and the relay.
//!
//! Every upload passes through this crate before it is persisted:
//! - images are validated, bounded, re-encoded without visible quality loss and
//!   get a small preview thumbnail plus a blurhash placeholder;
//! - audio and video are sniffed so the pipeline can confirm an efficient codec
//!   is in use (they are already compressed by the platform recorder/camera and
//!   are kept as they are to avoid generation loss);
//! - GPS position and other private metadata are removed from every file.
//!
//! The thumbnail is stored next to the original media under a derived key
//! (`<stem>.thumb`) and is served on demand with `?thumb=1`.

pub mod codec;
pub mod image_codec;
pub mod keys;
pub mod metadata;
pub mod policy;

pub use codec::{is_bmff_image, is_decodable_image, sniff, CodecInfo, MediaKind};
pub use image_codec::{
    encode_image, image_dimensions, normalize_poster, ImageOptions, ImageOutput, Thumbnail,
};
pub use keys::{is_thumbnail_key, thumbnail_key, thumbnail_mime};
pub use metadata::strip_private_metadata;
pub use policy::{
    is_efficient_audio_codec, is_efficient_video_codec, IMAGE_MAX_EDGE, JPEG_REENCODE_QUALITY,
    MIN_IMAGE_SAVING_RATIO, THUMB_JPEG_QUALITY, THUMB_MAX_EDGE,
};

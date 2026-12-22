/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Lossless/visually-lossless image codec and preview generation.
//!
//! The stored image is never degraded: a re-encode is used only when it is
//! smaller and either lossless (PNG/GIF/WebP to lossless WebP) or a
//! high-quality JPEG (quality 92, which also strips EXIF/GPS metadata).
//! Animated images are passed through untouched so the animation survives.

use crate::metadata::strip_private_metadata;
use crate::policy::{
    IMAGE_MAX_EDGE, JPEG_REENCODE_QUALITY, MIN_IMAGE_SAVING_RATIO, PHOTO_SAVING,
    STANDARD_JPEG_QUALITY, STANDARD_MAX_EDGE, THUMB_JPEG_QUALITY, THUMB_MAX_EDGE,
};
use anyhow::{Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat};
use std::io::Cursor;

/// Hard cap on a single decoded image dimension (guards decompression bombs).
pub const MAX_IMAGE_DIM: u32 = 8192;
/// Hard cap on decoder allocations.
pub const MAX_IMAGE_ALLOC_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ImageOptions {
    /// Longest edge of any stored picture.
    pub max_edge: u32,
    /// Longest edge of photos.
    pub photo_edge: u32,
    /// Whether a photo in a lossless format may become a JPEG.
    pub photos_to_jpeg: bool,
    pub thumb_edge: u32,
    pub jpeg_quality: u8,
    pub thumb_jpeg_quality: u8,
    pub min_saving_ratio: f64,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            max_edge: IMAGE_MAX_EDGE,
            photo_edge: IMAGE_MAX_EDGE,
            photos_to_jpeg: false,
            thumb_edge: THUMB_MAX_EDGE,
            jpeg_quality: JPEG_REENCODE_QUALITY,
            thumb_jpeg_quality: THUMB_JPEG_QUALITY,
            min_saving_ratio: MIN_IMAGE_SAVING_RATIO,
        }
    }
}

impl ImageOptions {
    /// What the app uses unless the user asks for high quality.
    pub fn standard() -> Self {
        Self {
            photo_edge: STANDARD_MAX_EDGE,
            photos_to_jpeg: true,
            jpeg_quality: STANDARD_JPEG_QUALITY,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct Thumbnail {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct ImageOutput {
    /// Bytes to persist: either the original without its private metadata or the
    /// smaller high-quality re-encode.
    pub bytes: Vec<u8>,
    pub mime: String,
    /// Extension for the stored file, without the leading dot.
    pub ext: String,
    pub width: u32,
    pub height: u32,
    pub blurhash: Option<String>,
    pub thumb: Option<Thumbnail>,
    /// True when the original is an animated image, which is never re-encoded.
    pub animated: bool,
    /// True when `bytes` is a re-encoded version of the upload.
    pub transcoded: bool,
}

/// Decode an image with strict dimension and allocation limits.
///
/// EXIF orientation is applied before any re-encode, so a rotated camera photo
/// keeps its correct orientation after the metadata is stripped.
pub fn decode_image_limited(bytes: &[u8]) -> Result<DynamicImage> {
    decode_with_profile(bytes).map(|(img, _)| img)
}

/// Also returns the colour profile. Without it, photos from wide-gamut cameras would
/// look dull once re-encoded.
fn decode_with_profile(bytes: &[u8]) -> Result<(DynamicImage, Option<Vec<u8>>)> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes));
    reader = reader.with_guessed_format().context("guess image format")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().context("image decoder")?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    // Output is always RGB: a CMYK or grey profile would not describe it.
    let profile = decoder
        .icc_profile()
        .ok()
        .flatten()
        .filter(|icc| icc.get(16..20) == Some(b"RGB "));
    let mut img = DynamicImage::from_decoder(decoder).context("decode image")?;
    img.apply_orientation(orientation);
    Ok((img, profile))
}

pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    decode_image_limited(bytes)
        .ok()
        .map(|img| (img.width(), img.height()))
}

fn source_format(bytes: &[u8]) -> Option<ImageFormat> {
    image::guess_format(bytes).ok()
}

fn format_meta(format: ImageFormat) -> (&'static str, &'static str) {
    match format {
        ImageFormat::Png => ("png", "image/png"),
        ImageFormat::Jpeg => ("jpg", "image/jpeg"),
        ImageFormat::Gif => ("gif", "image/gif"),
        ImageFormat::WebP => ("webp", "image/webp"),
        _ => ("bin", "application/octet-stream"),
    }
}

/// Compress an uploaded image according to the shared media policy.
pub fn encode_image(
    bytes: &[u8],
    _declared_mime: Option<&str>,
    opts: &ImageOptions,
) -> Result<ImageOutput> {
    let format =
        source_format(bytes).ok_or_else(|| anyhow::anyhow!("unsupported or non-image payload"))?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP
    ) {
        anyhow::bail!("unsupported image format: {format:?}");
    }
    let (source_ext, source_mime) = format_meta(format);
    let animated = match format {
        ImageFormat::Gif => gif_is_animated(bytes),
        ImageFormat::WebP => webp_is_animated(bytes),
        ImageFormat::Png => png_is_animated(bytes),
        _ => false,
    };
    let (img, profile) = decode_with_profile(bytes)?;
    let profile = profile.as_deref();
    let (orig_w, orig_h) = (img.width(), img.height());
    if orig_w == 0 || orig_h == 0 {
        anyhow::bail!("empty image dimensions");
    }

    let edge = if format == ImageFormat::Jpeg {
        opts.photo_edge
    } else {
        opts.max_edge
    };
    let mut working = if animated { img } else { shrink(img, edge) };

    let mut candidate = match format {
        _ if animated => None,
        ImageFormat::Jpeg => encode_jpeg(&working, profile, opts.jpeg_quality).map(as_jpeg),
        _ => encode_webp_lossless(&working, profile).map(|bytes| (bytes, "webp", "image/webp")),
    };
    let mut photo = matches!(format, ImageFormat::Jpeg | ImageFormat::WebP);
    if opts.photos_to_jpeg && !animated && format != ImageFormat::Jpeg && is_opaque(&working) {
        let small = shrink(working.clone(), opts.photo_edge);
        let lossless = candidate.as_ref().map_or(usize::MAX, |c| c.0.len());
        if let Some(jpeg) = encode_jpeg(&small, profile, opts.jpeg_quality)
            .filter(|jpeg| jpeg.len() <= lossless.min(bytes.len()) / PHOTO_SAVING)
        {
            candidate = Some(as_jpeg(jpeg));
            working = small;
            photo = true;
        }
    }

    let blurhash = compute_blurhash(&working);
    // Animated media keeps its animation: a static preview would freeze it, so
    // the tile falls back to the original and the feed still animates.
    let thumb = if animated {
        None
    } else {
        build_thumbnail(&working, profile, photo, opts)
    };

    let candidate =
        candidate.filter(|c| saves_enough(bytes.len(), c.0.len(), opts.min_saving_ratio));
    let transcoded = candidate.is_some();
    let (out_bytes, out_ext, out_mime) = candidate.unwrap_or_else(|| {
        (
            strip_private_metadata(bytes.to_vec()),
            source_ext,
            source_mime,
        )
    });

    let (width, height) = if transcoded || animated {
        (working.width(), working.height())
    } else {
        (orig_w, orig_h)
    };

    Ok(ImageOutput {
        bytes: out_bytes,
        mime: out_mime.to_string(),
        ext: out_ext.to_string(),
        width,
        height,
        blurhash,
        thumb,
        animated,
        transcoded,
    })
}

fn as_jpeg(bytes: Vec<u8>) -> (Vec<u8>, &'static str, &'static str) {
    (bytes, "jpg", "image/jpeg")
}

fn shrink(img: DynamicImage, edge: u32) -> DynamicImage {
    if img.width().max(img.height()) > edge {
        img.resize(edge, edge, image::imageops::FilterType::Lanczos3)
    } else {
        img
    }
}

/// Many tools save opaque pictures with an alpha channel.
fn is_opaque(img: &DynamicImage) -> bool {
    !img.color().has_alpha() || img.to_rgba8().pixels().all(|p| p[3] == u8::MAX)
}

fn saves_enough(original: usize, candidate: usize, ratio: f64) -> bool {
    if candidate == 0 || original == 0 {
        return false;
    }
    (candidate as f64) <= (original as f64) * ratio
}

fn encode_jpeg(img: &DynamicImage, profile: Option<&[u8]>, quality: u8) -> Option<Vec<u8>> {
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    if w == 0 || h == 0 || w > 65535 || h > 65535 {
        return None;
    }
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    if let Some(icc) = profile {
        encoder.set_icc_profile(icc.to_vec()).ok()?;
    }
    encoder
        .encode(rgb.as_raw(), w, h, ExtendedColorType::Rgb8)
        .ok()?;
    Some(out)
}

fn encode_webp_lossless(img: &DynamicImage, profile: Option<&[u8]>) -> Option<Vec<u8>> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut encoder = WebPEncoder::new_lossless(&mut out);
    if let Some(icc) = profile {
        encoder.set_icc_profile(icc.to_vec()).ok()?;
    }
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        encoder
            .encode(rgba.as_raw(), w, h, ExtendedColorType::Rgba8)
            .ok()?;
    } else {
        let rgb = img.to_rgb8();
        encoder
            .encode(rgb.as_raw(), w, h, ExtendedColorType::Rgb8)
            .ok()?;
    }
    Some(out)
}

fn build_thumbnail(
    img: &DynamicImage,
    profile: Option<&[u8]>,
    photo: bool,
    opts: &ImageOptions,
) -> Option<Thumbnail> {
    let max_edge = img.width().max(img.height());
    let resized = if max_edge > opts.thumb_edge {
        let scale = opts.thumb_edge as f64 / max_edge as f64;
        let w = ((img.width() as f64) * scale).round().max(1.0) as u32;
        let h = ((img.height() as f64) * scale).round().max(1.0) as u32;
        img.resize(w, h, image::imageops::FilterType::Lanczos3)
    } else {
        img.clone()
    };
    let (w, h) = (resized.width(), resized.height());
    if w == 0 || h == 0 {
        return None;
    }
    let (bytes, mime) = if photo && is_opaque(&resized) {
        (
            encode_jpeg(&resized, profile, opts.thumb_jpeg_quality)?,
            "image/jpeg".to_string(),
        )
    } else {
        (
            encode_webp_lossless(&resized, profile)?,
            "image/webp".to_string(),
        )
    };
    Some(Thumbnail {
        bytes,
        mime,
        width: w,
        height: h,
    })
}

/// Bounds a client-supplied video poster: decoded with the usual limits,
/// scaled down to the thumbnail edge and re-encoded as JPEG. Desktop and phone
/// decoders screenshot at the native video size, so a 4K clip otherwise
/// produced a multi-megabyte "thumbnail" that every feed tile downloaded.
pub fn normalize_poster(bytes: &[u8]) -> Result<Vec<u8>> {
    let img = decode_image_limited(bytes)?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        anyhow::bail!("empty poster dimensions");
    }
    let edge = crate::policy::THUMB_MAX_EDGE;
    // A JPEG already within the thumbnail edge is kept byte-for-byte.
    if bytes.starts_with(b"\xff\xd8\xff") && w.max(h) <= edge {
        return Ok(bytes.to_vec());
    }
    let resized = if w.max(h) > edge {
        let scale = edge as f64 / w.max(h) as f64;
        let nw = ((w as f64) * scale).round().max(1.0) as u32;
        let nh = ((h as f64) * scale).round().max(1.0) as u32;
        img.resize(nw, nh, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    encode_jpeg(&resized, None, crate::policy::THUMB_JPEG_QUALITY)
        .ok_or_else(|| anyhow::anyhow!("poster encode failed"))
}

/// `blurhash::encode` needs 4 bytes per pixel in RGBA order; the length check
/// keeps its index arithmetic valid.
fn compute_blurhash(img: &DynamicImage) -> Option<String> {
    let mut rgba = img.to_rgba8();
    let (mut w, mut h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    const MAX_DIM: u32 = 256;
    if w > MAX_DIM || h > MAX_DIM {
        let max_dim = w.max(h) as f32;
        let scale = (max_dim / MAX_DIM as f32).max(1.0);
        let new_w = ((w as f32) / scale).round().max(1.0) as u32;
        let new_h = ((h as f32) / scale).round().max(1.0) as u32;
        rgba = image::imageops::resize(&rgba, new_w, new_h, image::imageops::FilterType::Triangle);
        w = new_w;
        h = new_h;
    }
    if (w as u64).saturating_mul(h as u64) > 12_000_000 {
        return None;
    }
    let pixels = rgba.into_raw();
    let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    if pixels.len() != expected {
        return None;
    }
    match std::panic::catch_unwind(|| blurhash::encode(4, 3, w, h, &pixels)) {
        Ok(Ok(v)) => Some(v),
        Ok(Err(_)) => None,
        Err(_) => {
            tracing::warn!(w, h, "blurhash encode panicked; skipping");
            None
        }
    }
}

fn gif_is_animated(bytes: &[u8]) -> bool {
    if bytes.len() < 13 {
        return false;
    }
    let mut pos = 13usize;
    let packed = bytes[10];
    if packed & 0x80 != 0 {
        let table = 3usize * (1usize << ((packed & 0x07) + 1));
        pos = pos.saturating_add(table);
    }
    let mut images = 0usize;
    while pos < bytes.len() {
        match bytes[pos] {
            0x21 => {
                pos += 2; // introducer + label
                while pos < bytes.len() {
                    let size = bytes[pos] as usize;
                    pos += 1;
                    if size == 0 {
                        break;
                    }
                    pos += size;
                }
            }
            0x2C => {
                images += 1;
                if images > 1 {
                    return true;
                }
                pos += 1;
                if pos + 9 > bytes.len() {
                    return false;
                }
                let packed = bytes[pos + 8];
                pos += 9;
                if packed & 0x80 != 0 {
                    let table = 3usize * (1usize << ((packed & 0x07) + 1));
                    pos = pos.saturating_add(table);
                }
                pos += 1; // LZW minimum code size
                while pos < bytes.len() {
                    let size = bytes[pos] as usize;
                    pos += 1;
                    if size == 0 {
                        break;
                    }
                    pos += size;
                }
            }
            0x3B => break,
            _ => break,
        }
    }
    false
}

fn webp_is_animated(bytes: &[u8]) -> bool {
    let scan = bytes.len().min(1 << 16);
    bytes[..scan].windows(4).any(|window| window == b"ANIM")
}

fn png_is_animated(bytes: &[u8]) -> bool {
    let mut pos = 8usize;
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap_or([0; 4])) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        if kind == b"acTL" {
            return true;
        }
        if kind == b"IDAT" || kind == b"IEND" {
            return false;
        }
        pos += 12 + len;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageBuffer;

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<image::Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn poster_is_scaled_to_thumbnail_jpeg() {
        let big = png_bytes(3840, 2160);
        let out = normalize_poster(&big).expect("poster");
        assert!(out.starts_with(b"\xff\xd8\xff"));
        let (w, h) = image_dimensions(&out).expect("dims");
        assert_eq!(w.max(h), crate::policy::THUMB_MAX_EDGE);
        assert!(out.len() < big.len());
        assert!(normalize_poster(b"not an image").is_err());
    }

    fn jpeg_bytes(w: u32, h: u32) -> Vec<u8> {
        let img: ImageBuffer<image::Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 64])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
            .unwrap();
        out
    }

    #[test]
    fn png_is_reencoded_losslessly_and_gets_a_preview() {
        let png = png_bytes(320, 240);
        let out = encode_image(&png, Some("image/png"), &ImageOptions::default()).unwrap();
        assert_eq!(out.width, 320);
        assert_eq!(out.height, 240);
        assert!(out.blurhash.is_some());
        let thumb = out.thumb.expect("preview");
        assert_eq!(thumb.mime, "image/webp");
        assert!(thumb.width <= THUMB_MAX_EDGE && thumb.height <= THUMB_MAX_EDGE);
        if out.transcoded {
            assert_eq!(out.mime, "image/webp");
            assert!(out.bytes.len() < png.len());
        }
    }

    #[test]
    fn jpeg_is_reencoded_only_when_smaller() {
        let jpeg = jpeg_bytes(640, 480);
        let out = encode_image(&jpeg, Some("image/jpeg"), &ImageOptions::default()).unwrap();
        assert_eq!((out.width, out.height), (640, 480));
        assert!(out.thumb.is_some());
        if out.transcoded {
            assert_eq!(out.mime, "image/jpeg");
            assert!(out.bytes.len() < jpeg.len());
        } else {
            assert_eq!(out.bytes, strip_private_metadata(jpeg));
        }
    }

    /// Noise over a gradient: as hard to compress as a detailed photo.
    fn photo(w: u32, h: u32) -> DynamicImage {
        let mut seed = 1u32;
        DynamicImage::ImageRgba8(image::RgbaImage::from_fn(w, h, |x, y| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed >> 28) as u8;
            let v = |n: u32, of: u32| (n * 200 / of) as u8 + noise;
            image::Rgba([v(x, w), v(y, h), 90 + noise, 255])
        }))
    }

    fn png(img: &DynamicImage) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn standard_quality_shrinks_photos_in_any_format() {
        let img = photo(2600, 1300);
        let jpeg = encode_jpeg(&img, None, 95).unwrap();
        for source in [jpeg, png(&img)] {
            let out = encode_image(&source, None, &ImageOptions::standard()).unwrap();
            assert_eq!((out.width, out.height), (2048, 1024));
            assert_eq!((out.mime.as_str(), out.ext.as_str()), ("image/jpeg", "jpg"));
            assert_eq!(image_dimensions(&out.bytes), Some((2048, 1024)));
            assert_eq!(out.thumb.unwrap().mime, "image/jpeg");
            let high = encode_image(&source, None, &ImageOptions::default()).unwrap();
            assert_eq!(high.width, 2600);
        }
    }

    #[test]
    fn standard_quality_keeps_drawings_and_transparency_lossless() {
        let drawing = DynamicImage::ImageRgb8(image::RgbImage::from_fn(2600, 900, |x, y| {
            image::Rgb(if x / 7 % 3 == y / 9 % 2 {
                [20; 3]
            } else {
                [250, 240, 230]
            })
        }));
        let mut cutout = photo(300, 200);
        if let DynamicImage::ImageRgba8(img) = &mut cutout {
            img.put_pixel(0, 0, image::Rgba([0; 4]));
        }
        for img in [drawing, cutout] {
            let out = encode_image(&png(&img), None, &ImageOptions::standard()).unwrap();
            assert_eq!((out.width, out.height), (img.width(), img.height()));
            assert_ne!(out.mime, "image/jpeg");
            let stored = decode_image_limited(&out.bytes).unwrap();
            assert!(stored.to_rgba8() == img.to_rgba8());
        }
    }

    #[test]
    fn the_colour_profile_survives_a_reencode() {
        let mut icc = vec![0u8; 128];
        icc[16..20].copy_from_slice(b"RGB ");
        let img = decode_image_limited(&jpeg_bytes(640, 480)).unwrap();
        let mut png = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut png);
        encoder.set_icc_profile(icc.clone()).unwrap();
        encoder
            .write_image(img.to_rgb8().as_raw(), 640, 480, ExtendedColorType::Rgb8)
            .unwrap();
        let sources = [encode_jpeg(&img, Some(&icc), 100).unwrap(), png];
        for source in sources {
            let opts = ImageOptions {
                min_saving_ratio: f64::MAX,
                ..Default::default()
            };
            let out = encode_image(&source, None, &opts).unwrap();
            assert!(out.transcoded);
            for bytes in [&out.bytes, &out.thumb.unwrap().bytes] {
                assert_eq!(decode_with_profile(bytes).unwrap().1.as_ref(), Some(&icc));
            }
        }
    }

    #[test]
    fn a_photo_that_is_not_reencoded_still_loses_its_metadata() {
        let small = jpeg_with_exif_orientation(6);
        let opts = ImageOptions {
            min_saving_ratio: 0.0,
            ..Default::default()
        };
        let mut photo = small.clone();
        photo.extend_from_slice(b"GPS");
        let out = encode_image(&photo, None, &opts).unwrap();
        assert!(!out.transcoded);
        assert!(!out.bytes.ends_with(b"GPS"));
        assert_eq!((out.width, out.height), (10, 20));
        assert_eq!(image_dimensions(&out.bytes), Some((10, 20)));
    }

    #[test]
    fn oversized_images_are_downscaled() {
        let png = png_bytes(5000, 5000);
        let out = encode_image(&png, Some("image/png"), &ImageOptions::default()).unwrap();
        assert!(out.width <= IMAGE_MAX_EDGE && out.height <= IMAGE_MAX_EDGE);
    }

    fn jpeg_with_exif_orientation(orientation: u16) -> Vec<u8> {
        let jpeg = jpeg_bytes(20, 10);
        let mut app1 = Vec::new();
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(b"II*\0");
        app1.extend_from_slice(&8u32.to_le_bytes());
        app1.extend_from_slice(&1u16.to_le_bytes());
        app1.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation tag
        app1.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        app1.extend_from_slice(&1u32.to_le_bytes());
        app1.extend_from_slice(&orientation.to_le_bytes());
        app1.extend_from_slice(&[0, 0]);
        app1.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        let mut out = Vec::new();
        out.extend_from_slice(&jpeg[..2]);
        out.push(0xFF);
        out.push(0xE1);
        out.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn exif_orientation_is_applied_before_reencoding() {
        let jpeg = jpeg_with_exif_orientation(6);
        let out = encode_image(&jpeg, Some("image/jpeg"), &ImageOptions::default()).unwrap();
        // Orientation 6 rotates the 20x10 frame by 90 degrees.
        assert_eq!((out.width, out.height), (10, 20));
    }

    #[test]
    fn animated_gif_is_kept_and_has_no_static_preview() {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame, Rgba, RgbaImage};
        let mut gif = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut gif);
            let frame = |color: [u8; 4]| {
                Frame::from_parts(
                    RgbaImage::from_pixel(8, 8, Rgba(color)),
                    0,
                    0,
                    Delay::from_numer_denom_ms(100, 1),
                )
            };
            encoder
                .encode_frames(vec![frame([255, 0, 0, 255]), frame([0, 0, 255, 255])])
                .unwrap();
        }
        let out = encode_image(&gif, Some("image/gif"), &ImageOptions::default()).unwrap();
        assert!(out.animated);
        assert_eq!(
            out.bytes, gif,
            "the animation must be preserved byte-for-byte"
        );
        assert!(out.thumb.is_none());
    }

    #[test]
    fn rejects_non_images() {
        assert!(encode_image(b"hello", Some("text/plain"), &ImageOptions::default()).is_err());
    }
}

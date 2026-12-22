/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Removes private metadata (GPS position, camera, author, dates) from media that is
//! otherwise stored as it was sent.
//!
//! Pixels, sound and the colour profile never change. JPEG, PNG and WebP are rewritten
//! without the metadata blocks. In ISO-BMFF files (MP4, MOV, HEIC, AVIF) the blocks are
//! blanked in place, because the media data is addressed by its position in the file.
//! A file that cannot be parsed is returned unchanged.

use crate::codec::{sniff, MediaKind};
use image::metadata::Orientation;
use std::ops::Range;

/// Returns the media without private metadata.
pub fn strip_private_metadata(bytes: Vec<u8>) -> Vec<u8> {
    let stripped = if bytes.starts_with(b"\xff\xd8\xff") {
        strip_jpeg(&bytes)
    } else if bytes.starts_with(PNG_SIGNATURE) {
        strip_png(&bytes)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        strip_webp(&bytes)
    } else if bytes.get(4..8) == Some(b"ftyp") {
        return strip_bmff(bytes);
    } else {
        None
    };
    stripped.unwrap_or(bytes)
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The only EXIF value that changes how a photo is shown.
fn exif_with_orientation(orientation: Orientation) -> Vec<u8> {
    let mut exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend_from_slice(&[orientation.to_exif(), 0, 0, 0, 0, 0, 0, 0]);
    exif
}

fn rotated(exif: &[u8]) -> Option<Orientation> {
    Orientation::from_exif_chunk(exif).filter(|o| *o != Orientation::NoTransforms)
}

fn strip_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    const EXIF: &[u8] = b"Exif\0\0";
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..2]);
    let mut pos = 2;
    loop {
        if *bytes.get(pos)? != 0xff {
            return None;
        }
        let marker = *bytes.get(pos + 1)?;
        match marker {
            0xff => {
                // Fill byte.
                pos += 1;
                continue;
            }
            0xd9 => {
                // Phones append other pictures and clips here, with their own metadata.
                out.extend_from_slice(b"\xff\xd9");
                return Some(out);
            }
            0x01 | 0xd0..=0xd7 => {
                out.extend_from_slice(&bytes[pos..pos + 2]);
                pos += 2;
                continue;
            }
            _ => {}
        }
        let len = u16::from_be_bytes(bytes.get(pos + 2..pos + 4)?.try_into().ok()?) as usize;
        let end = pos + 2 + len;
        let payload = bytes.get(pos + 4..end)?;
        // Kept: JFIF, the colour profile and the Adobe colour transform.
        let keep = match marker {
            0xe0 | 0xee => true,
            0xe2 => payload.starts_with(b"ICC_PROFILE\0"),
            0xe1..=0xef | 0xfe => false,
            _ => true,
        };
        if keep {
            out.extend_from_slice(&bytes[pos..end]);
        } else if let Some(orientation) = payload.strip_prefix(EXIF).and_then(rotated) {
            let exif = exif_with_orientation(orientation);
            out.extend_from_slice(&[0xff, 0xe1]);
            out.extend_from_slice(&((2 + EXIF.len() + exif.len()) as u16).to_be_bytes());
            out.extend_from_slice(EXIF);
            out.extend_from_slice(&exif);
        }
        pos = end;
        if marker == 0xda {
            // Compressed data runs to the next marker that is not a stuffed 0xff byte or
            // a restart.
            let mut next = pos;
            loop {
                match (bytes.get(next), bytes.get(next + 1)) {
                    (Some(0xff), Some(0x00 | 0xd0..=0xd7)) => next += 2,
                    (Some(0xff), Some(_)) => break,
                    (Some(_), Some(_)) => next += 1,
                    // Truncated photos are still shown by most decoders.
                    _ => {
                        out.extend_from_slice(&bytes[pos..]);
                        return Some(out);
                    }
                }
            }
            out.extend_from_slice(&bytes[pos..next]);
            pos = next;
        }
    }
}

fn strip_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = PNG_SIGNATURE.to_vec();
    let mut pos = PNG_SIGNATURE.len();
    loop {
        let len = be_u32(bytes, pos)? as usize;
        let kind = bytes.get(pos + 4..pos + 8)?;
        let end = pos.checked_add(12)?.checked_add(len)?;
        let chunk = bytes.get(pos..end)?;
        if !matches!(kind, b"eXIf" | b"tEXt" | b"zTXt" | b"iTXt" | b"tIME") {
            out.extend_from_slice(chunk);
        }
        if kind == b"IEND" {
            return Some(out);
        }
        pos = end;
    }
}

fn strip_webp(bytes: &[u8]) -> Option<Vec<u8>> {
    const EXIF_FLAG: u8 = 0x08;
    const XMP_FLAG: u8 = 0x04;
    let mut out = bytes[..12].to_vec();
    let mut pos = 12;
    let mut flags_at = None;
    while pos < bytes.len() {
        let kind = bytes.get(pos..pos + 4)?;
        let len = u32::from_le_bytes(bytes.get(pos + 4..pos + 8)?.try_into().ok()?) as usize;
        let payload = bytes.get(pos + 8..(pos + 8).checked_add(len)?)?;
        let end = (pos + 8 + len + len % 2).min(bytes.len());
        match kind {
            b"EXIF" => {
                let exif = payload.strip_prefix(b"Exif\0\0").unwrap_or(payload);
                if let (Some(orientation), Some(at)) = (rotated(exif), flags_at) {
                    let exif = exif_with_orientation(orientation);
                    out.extend_from_slice(b"EXIF");
                    out.extend_from_slice(&(exif.len() as u32).to_le_bytes());
                    out.extend_from_slice(&exif);
                    out[at] |= EXIF_FLAG;
                }
            }
            b"XMP " => {}
            _ => {
                if kind == b"VP8X" && !payload.is_empty() {
                    flags_at = Some(out.len() + 8);
                }
                out.extend_from_slice(&bytes[pos..end]);
                if kind == b"VP8X" && !payload.is_empty() {
                    out[flags_at?] &= !(EXIF_FLAG | XMP_FLAG);
                }
            }
        }
        pos = end;
    }
    let riff_len = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&riff_len.to_le_bytes());
    Some(out)
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_be_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// Big-endian integer of 0 to 8 bytes.
fn be_uint(bytes: &[u8], at: usize, size: usize) -> Option<u64> {
    let raw = bytes.get(at..at.checked_add(size)?)?;
    Some(raw.iter().fold(0, |n, b| (n << 8) | *b as u64))
}

#[derive(Clone)]
struct Mp4Box {
    kind: [u8; 4],
    start: usize,
    body: Range<usize>,
}

fn boxes(bytes: &[u8], range: Range<usize>) -> Vec<Mp4Box> {
    let mut found = Vec::new();
    let mut pos = range.start;
    while pos + 8 <= range.end {
        let (Some(size), Some(kind)) = (be_u32(bytes, pos), bytes.get(pos + 4..pos + 8)) else {
            break;
        };
        let (header, size) = match size {
            0 => (8, (range.end - pos) as u64),
            1 => match be_uint(bytes, pos + 8, 8) {
                Some(size) => (16, size),
                None => break,
            },
            n => (8, n as u64),
        };
        if size < header || size > (range.end - pos) as u64 {
            break;
        }
        let end = pos + size as usize;
        found.push(Mp4Box {
            kind: kind.try_into().expect("four bytes"),
            start: pos,
            body: pos + header as usize..end,
        });
        pos = end;
    }
    found
}

fn child(bytes: &[u8], parent: &Mp4Box, path: &[&[u8; 4]]) -> Option<Mp4Box> {
    let mut current = parent.clone();
    for kind in path {
        current = boxes(bytes, current.body)
            .into_iter()
            .find(|b| b.kind == **kind)?;
    }
    Some(current)
}

/// What to overwrite in an ISO-BMFF file.
#[derive(Default)]
struct Blanks {
    /// Boxes turned into free space.
    boxes: Vec<Mp4Box>,
    /// Bytes outside those boxes.
    ranges: Vec<Range<usize>>,
    /// EXIF items: replaced with an EXIF block that holds no value.
    exif: Vec<Range<usize>>,
}

fn strip_bmff(mut bytes: Vec<u8>) -> Vec<u8> {
    let kind = sniff(&bytes, None).kind;
    let mut blanks = Blanks::default();
    for top in boxes(&bytes, 0..bytes.len()) {
        match &top.kind {
            b"moov" => find_movie_metadata(&bytes, &top, kind, &mut blanks),
            b"meta" if kind == MediaKind::Image => {
                // Without a complete index nothing is known to be metadata.
                let _ = find_image_metadata(&bytes, &top, &mut blanks);
            }
            // XMP and vendor data.
            b"uuid" => blanks.boxes.push(top),
            _ => {}
        }
    }
    for b in blanks.boxes {
        bytes[b.start + 4..b.start + 8].copy_from_slice(b"free");
        bytes[b.body].fill(0);
    }
    for range in blanks.ranges {
        if let Some(data) = bytes.get_mut(range) {
            data.fill(0);
        }
    }
    for range in blanks.exif {
        if let Some(data) = bytes.get_mut(range) {
            data.fill(0);
            const EMPTY: &[u8] = b"\0\0\0\0II*\0\x08\0\0\0\0\0\0\0\0\0";
            if data.len() >= EMPTY.len() {
                data[..EMPTY.len()].copy_from_slice(EMPTY);
            }
        }
    }
    bytes
}

fn find_movie_metadata(bytes: &[u8], moov: &Mp4Box, kind: MediaKind, blanks: &mut Blanks) {
    for item in boxes(bytes, moov.body.clone()) {
        match &item.kind {
            // Title, artist and cover of a song stay; its position does not.
            b"udta" if kind == MediaKind::Audio => blanks.boxes.extend(
                boxes(bytes, item.body)
                    .into_iter()
                    .filter(|b| matches!(&b.kind, b"\xa9xyz" | b"loci")),
            ),
            b"udta" | b"uuid" => blanks.boxes.push(item),
            b"meta" if kind != MediaKind::Audio => blanks.boxes.push(item),
            b"trak" => {
                let handler = child(bytes, &item, &[b"mdia", b"hdlr"])
                    .and_then(|h| bytes.get(h.body.start + 8..h.body.start + 12));
                if handler == Some(b"meta") {
                    // Action cameras and some phones record the position over time.
                    blanks
                        .ranges
                        .extend(sample_ranges(bytes, &item).unwrap_or_default());
                    blanks.boxes.push(item);
                } else {
                    blanks.boxes.extend(
                        boxes(bytes, item.body)
                            .into_iter()
                            .filter(|b| matches!(&b.kind, b"udta" | b"meta")),
                    );
                }
            }
            _ => {}
        }
    }
}

/// Where the samples of a track are in the file.
fn sample_ranges(bytes: &[u8], trak: &Mp4Box) -> Option<Vec<Range<usize>>> {
    let stbl = child(bytes, trak, &[b"mdia", b"minf", b"stbl"])?;
    let tables = boxes(bytes, stbl.body);
    let table = |kind: &[u8; 4]| tables.iter().find(|b| b.kind == *kind).map(|b| &b.body);
    let stsz = table(b"stsz")?;
    let fixed_size = be_u32(bytes, stsz.start + 4)? as usize;
    let stsc = table(b"stsc")?;
    let runs = be_u32(bytes, stsc.start + 4)? as usize;
    let (offsets, width) = match (table(b"stco"), table(b"co64")) {
        (Some(b), _) => (b, 4),
        (_, Some(b)) => (b, 8),
        _ => return None,
    };
    let chunks = (be_u32(bytes, offsets.start + 4)? as usize).min(offsets.len() / width);

    let mut ranges = Vec::with_capacity(chunks);
    let (mut run, mut sample) = (0, 0usize);
    for chunk in 0..chunks {
        // A run applies until the first chunk of the next one.
        while run + 1 < runs
            && be_u32(bytes, stsc.start + 8 + (run + 1) * 12)? as usize <= chunk + 1
        {
            run += 1;
        }
        let samples = be_u32(bytes, stsc.start + 8 + run * 12 + 4)? as usize;
        let size = if fixed_size > 0 {
            samples.checked_mul(fixed_size)?
        } else {
            let first = stsz.start + 12 + sample.checked_mul(4)?;
            let sizes = bytes.get(first..first.checked_add(samples.checked_mul(4)?)?)?;
            let (sizes, _) = sizes.as_chunks::<4>();
            sizes
                .iter()
                .map(|size| u32::from_be_bytes(*size) as usize)
                .sum()
        };
        sample = sample.checked_add(samples)?;
        let start = be_uint(bytes, offsets.start + 8 + chunk * width, width)? as usize;
        ranges.push(start..start.checked_add(size)?.min(bytes.len()));
    }
    Some(ranges)
}

/// EXIF and XMP of a HEIC or AVIF photo are items listed in `iinf` and located by `iloc`.
/// The rotation of these formats is stored elsewhere.
fn find_image_metadata(bytes: &[u8], meta: &Mp4Box, blanks: &mut Blanks) -> Option<()> {
    let children = boxes(bytes, meta.body.start + 4..meta.body.end);
    let find = |kind: &[u8; 4]| children.iter().find(|b| b.kind == *kind).map(|b| &b.body);

    let iinf = find(b"iinf")?;
    let entries = iinf.start + if bytes.get(iinf.start)? == &0 { 6 } else { 8 };
    let mut items = std::collections::HashMap::new();
    for infe in boxes(bytes, entries..iinf.end) {
        let at = infe.body.start;
        let id_size = match bytes.get(at)? {
            2 => 2,
            3 => 4,
            _ => continue,
        };
        let kind = bytes.get(at + 4 + id_size + 2..at + 4 + id_size + 6)?;
        if matches!(kind, b"Exif" | b"mime") {
            items.insert(be_uint(bytes, at + 4, id_size)?, kind == b"Exif");
        }
    }

    let iloc = find(b"iloc")?.start;
    let version = *bytes.get(iloc)?;
    let nibble = |at: usize, high: bool| {
        let b = *bytes.get(at)? as usize;
        Some(if high { b >> 4 } else { b & 15 })
    };
    let offset_size = nibble(iloc + 4, true)?;
    let length_size = nibble(iloc + 4, false)?;
    let base_size = nibble(iloc + 5, true)?;
    let index_size = if version == 0 {
        0
    } else {
        nibble(iloc + 5, false)?
    };
    let id_size = if version == 2 { 4 } else { 2 };
    let mut at = iloc + 6;
    let mut take = |size: usize| {
        let value = be_uint(bytes, at, size)?;
        at += size;
        Some(value as usize)
    };
    for _ in 0..take(id_size)? {
        let id = take(id_size)? as u64;
        let method = if version == 0 { 0 } else { take(2)? & 15 };
        take(2)?; // data reference
        let base = take(base_size)?;
        for _ in 0..take(2)? {
            take(index_size)?;
            let (offset, length) = (take(offset_size)?, take(length_size)?);
            let origin = match method {
                0 => 0,
                1 => find(b"idat")?.start,
                _ => continue,
            };
            let Some(is_exif) = items.get(&id) else {
                continue;
            };
            let start = origin.checked_add(base)?.checked_add(offset)?;
            let range = start..start.checked_add(length)?;
            if *is_exif {
                blanks.exif.push(range);
            } else {
                blanks.ranges.push(range);
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_codec::decode_image_limited;
    use image::{DynamicImage, ImageFormat};
    use std::io::Cursor;

    const SECRET: &[u8] = b"+45.4600+009.1800/";

    fn has_secret(bytes: &[u8]) -> bool {
        bytes.windows(SECRET.len()).any(|w| w == SECRET)
    }

    fn picture(format: ImageFormat) -> Vec<u8> {
        let img = image::RgbImage::from_fn(40, 20, |x, y| image::Rgb([x as u8, y as u8, 9]));
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut out), format)
            .unwrap();
        out
    }

    fn exif(orientation: Orientation) -> Vec<u8> {
        [exif_with_orientation(orientation).as_slice(), SECRET].concat()
    }

    fn same_picture(a: &[u8], b: &[u8]) {
        let (a, b) = (
            decode_image_limited(a).unwrap(),
            decode_image_limited(b).unwrap(),
        );
        assert!(a == b, "the picture changed");
    }

    #[test]
    fn jpeg_loses_everything_but_the_picture_and_its_rotation() {
        let plain = picture(ImageFormat::Jpeg);
        let segment = |marker: u8, body: &[u8]| {
            let len = (body.len() as u16 + 2).to_be_bytes();
            [&[0xff, marker], len.as_slice(), body].concat()
        };
        for orientation in [Orientation::NoTransforms, Orientation::Rotate90] {
            let icc = segment(0xe2, b"ICC_PROFILE\0\x01\x01profile");
            let photo = [
                &plain[..2],
                &segment(0xe1, &[b"Exif\0\0", exif(orientation).as_slice()].concat()),
                &segment(0xe1, &[b"http://ns.adobe.com/xap/1.0/\0", SECRET].concat()),
                &segment(0xed, SECRET),
                &segment(0xfe, SECRET),
                &icc,
                &plain[2..],
                // A motion photo.
                SECRET,
            ]
            .concat();
            let out = strip_private_metadata(photo.clone());
            assert!(!has_secret(&out));
            assert!(out.windows(icc.len()).any(|w| w == icc));
            same_picture(&photo, &out);
            assert_eq!(strip_private_metadata(out.clone()), out);
        }
        assert_eq!(strip_private_metadata(plain.clone()), plain);
    }

    #[test]
    fn png_loses_its_text_and_exif() {
        let plain = picture(ImageFormat::Png);
        let chunk = |kind: &[u8], body: &[u8]| {
            let len = (body.len() as u32).to_be_bytes();
            [len.as_slice(), kind, body, &[0; 4]].concat()
        };
        let after_header = 8 + 25;
        let photo = [
            &plain[..after_header],
            &chunk(b"eXIf", &exif(Orientation::NoTransforms)),
            &chunk(b"tEXt", SECRET),
            &plain[after_header..],
        ]
        .concat();
        assert_eq!(strip_private_metadata(photo), plain);
    }

    #[test]
    fn webp_loses_its_metadata_and_stays_valid() {
        let plain = picture(ImageFormat::WebP);
        let chunk = |kind: &[u8], body: &[u8]| {
            let len = (body.len() as u32).to_le_bytes();
            let pad = &[0u8][..body.len() % 2];
            [kind, &len, body, pad].concat()
        };
        for orientation in [Orientation::NoTransforms, Orientation::Rotate90] {
            let body = [
                b"WEBP".as_slice(),
                &chunk(b"VP8X", &[0x0c, 0, 0, 0, 39, 0, 0, 19, 0, 0]),
                &plain[12..],
                &chunk(b"EXIF", &exif(orientation)),
                &chunk(b"XMP ", SECRET),
            ]
            .concat();
            let photo = [b"RIFF", &(body.len() as u32).to_le_bytes(), body.as_slice()].concat();
            let out = strip_private_metadata(photo.clone());
            assert!(!has_secret(&out));
            same_picture(&photo, &out);
        }
        assert_eq!(strip_private_metadata(plain.clone()), plain);
    }

    fn mp4_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes(), kind, body].concat()
    }

    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    fn track(handler: &[u8], offset: u32, sizes: &[u32]) -> Vec<u8> {
        let count = sizes.len() as u32;
        let stbl = [
            mp4_box(b"stsc", &words(&[0, 1, 1, count, 1])),
            mp4_box(b"stsz", &[words(&[0, 0, count]), words(sizes)].concat()),
            mp4_box(b"stco", &words(&[0, 1, offset])),
        ]
        .concat();
        let mdia = [
            mp4_box(b"hdlr", &[&[0; 8], handler, &[0; 13]].concat()),
            mp4_box(b"minf", &mp4_box(b"stbl", &stbl)),
        ]
        .concat();
        mp4_box(b"trak", &mp4_box(b"mdia", &mdia))
    }

    #[test]
    fn video_loses_its_position_without_moving_the_media_data() {
        let ftyp = mp4_box(b"ftyp", b"isom\0\0\0\0isom");
        let mdat = mp4_box(b"mdat", &[b"PICTURES".as_slice(), SECRET].concat());
        let media = (ftyp.len() + 8) as u32;
        let video = track(b"vide", media, &[8]);
        let gps = track(b"meta", media + 8, &[10, 8]);
        let udta = mp4_box(b"udta", &mp4_box(b"\xa9xyz", SECRET));
        let moov = [video.clone(), gps, udta, mp4_box(b"meta", SECRET)].concat();
        let clip = [
            ftyp,
            mdat,
            mp4_box(b"moov", &moov),
            mp4_box(b"uuid", SECRET),
        ]
        .concat();

        let out = strip_private_metadata(clip.clone());
        assert_eq!(out.len(), clip.len());
        assert!(!has_secret(&out));
        assert!(!out.windows(10).any(|w| w == &SECRET[..10]));
        assert_eq!(&out[media as usize..][..8], b"PICTURES");
        assert!(out.windows(video.len()).any(|w| w == video));
    }

    #[test]
    fn songs_keep_their_title() {
        let udta = [
            mp4_box(b"\xa9xyz", SECRET),
            mp4_box(b"meta", b"title and cover"),
        ]
        .concat();
        let song = [
            mp4_box(b"ftyp", b"M4A \0\0\0\0M4A "),
            mp4_box(b"moov", &mp4_box(b"udta", &udta)),
        ]
        .concat();
        let out = strip_private_metadata(song);
        assert!(!has_secret(&out));
        assert!(out.windows(15).any(|w| w == b"title and cover"));
    }

    #[test]
    fn heic_loses_its_exif_item() {
        let ftyp = mp4_box(b"ftyp", b"heic\0\0\0\0mif1heic");
        let infe = |id: u8, kind: &[u8]| {
            mp4_box(
                b"infe",
                &[&[2, 0, 0, 0, 0, id, 0, 0], kind, b"\0".as_slice()].concat(),
            )
        };
        let iinf = [&[0, 0, 0, 0, 0, 2], &*infe(1, b"hvc1"), &infe(2, b"Exif")].concat();
        let exif = exif(Orientation::NoTransforms);
        let build = |data: u32| {
            let extent = |id: u8, at: u32, len: u32| {
                [&[0, id, 0, 0, 0, 1], words(&[at, len]).as_slice()].concat()
            };
            let iloc = [
                &[0, 0, 0, 0, 0x44, 0, 0, 2],
                &*extent(1, data, 8),
                &extent(2, data + 8, exif.len() as u32),
            ]
            .concat();
            let meta = [&[0; 4], &*mp4_box(b"iinf", &iinf), &mp4_box(b"iloc", &iloc)].concat();
            [ftyp.clone(), mp4_box(b"meta", &meta)].concat()
        };
        let data = build(0).len() as u32 + 8;
        let photo = [
            build(data),
            mp4_box(b"mdat", &[b"PICTURE!", exif.as_slice()].concat()),
        ]
        .concat();
        let out = strip_private_metadata(photo.clone());
        assert!(has_secret(&photo) && !has_secret(&out));
        assert_eq!(out.len(), photo.len());
        assert_eq!(&out[..data as usize + 8], &photo[..data as usize + 8]);
    }

    #[test]
    fn damaged_files_never_panic() {
        for file in [
            picture(ImageFormat::Jpeg),
            picture(ImageFormat::Png),
            picture(ImageFormat::WebP),
            [
                mp4_box(b"ftyp", b"isom\0\0\0\0isom"),
                mp4_box(b"moov", &track(b"meta", 4, &[9, 9])),
            ]
            .concat(),
        ] {
            for cut in 0..file.len() {
                strip_private_metadata(file[..cut].to_vec());
                for value in [0, 0xff] {
                    let mut altered = file.clone();
                    altered[cut] = value;
                    strip_private_metadata(altered);
                }
            }
        }
    }
}

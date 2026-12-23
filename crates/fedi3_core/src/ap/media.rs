/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Upload, download and caching of media.
use super::*;

/// A validated upload: what is stored, and what the codec learned about an image.
pub(super) struct PreparedUpload {
    pub(super) bytes: Vec<u8>,
    pub(super) filename: String,
    pub(super) content_type: Option<String>,
    pub(super) image: Option<fedi3_media::ImageOutput>,
}

/// Reads an upload of the local app and applies the limits and the media codec.
pub(super) async fn prepare_upload(
    state: &ApState,
    req: Request<Body>,
) -> std::result::Result<PreparedUpload, Response<Body>> {
    let (parts, body) = req.into_parts();
    require_internal(state, &parts.headers)?;
    // H-05: reject before buffering when the client declares an oversized body. The streamed
    // `to_bytes` cap below still protects against a missing or lying Content-Length.
    if let Some(declared) = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        if declared > state.max_body_bytes as u64 {
            return Err(simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large"));
        }
    }
    let bytes = match axum::body::to_bytes(body, state.max_body_bytes).await {
        Ok(b) => b.to_vec(),
        Err(_) => return Err(simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large")),
    };
    if bytes.is_empty() {
        return Err(simple(StatusCode::BAD_REQUEST, "empty body"));
    }
    if let Some(ip) = client_ip_from_request(&parts) {
        let limits = state.inbox_limits.clone();
        if let Err(resp) = rate_limit_with(
            state,
            &format!("media:ip:{ip}"),
            bytes.len() as u64,
            limits.max_reqs_per_min,
            limits.max_bytes_per_min.saturating_mul(32),
        )
        .await
        {
            state.net.rate_limit_hit();
            let _ = state.social.insert_audit_event(
                "rate_limit",
                None,
                None,
                None,
                false,
                Some("429"),
                Some("media_upload ip"),
            );
            return Err(resp);
        }
    }

    let filename = parts
        .headers
        .get("X-Filename")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("upload.bin")
        .to_string();
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let effective_media_type = content_type.clone().unwrap_or_else(|| {
        mime_guess::from_path(&filename)
            .first()
            .map(|m| m.to_string())
            .unwrap_or_else(|| "application/octet-stream".to_string())
    });

    // H-05 + media codec: every image is validated, decoded with bounded limits and
    // re-encoded only when that saves space: without degrading the media, or at the
    // standard quality when the app asks for it. Audio and
    // video are kept as they are (they are already compressed by the capture stack),
    // so the codec policy never introduces generation loss. Every file loses its GPS
    // position and other private metadata.
    let sniffed = fedi3_media::sniff(&bytes, Some(&effective_media_type));
    let mut image_output: Option<fedi3_media::ImageOutput> = None;
    if sniffed.kind == fedi3_media::MediaKind::Image && !fedi3_media::is_bmff_image(&bytes) {
        let payload = bytes.clone();
        let standard = parts
            .headers
            .get("X-Fedi3-Quality")
            .is_some_and(|v| v == "standard");
        let opts = if standard {
            fedi3_media::ImageOptions::standard()
        } else {
            fedi3_media::ImageOptions::default()
        };
        match tokio::task::spawn_blocking(move || fedi3_media::encode_image(&payload, None, &opts))
            .await
        {
            Ok(Ok(encoded)) => image_output = Some(encoded),
            Ok(Err(e)) => {
                return Err(simple(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    &format!("image codec failed: {e}"),
                ))
            }
            Err(e) => {
                return Err(simple(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("image codec task failed: {e}"),
                ))
            }
        }
    }

    let (upload_bytes, upload_filename, upload_content_type) = match image_output.as_ref() {
        Some(encoded) => {
            let stem = std::path::Path::new(&filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("upload");
            (
                encoded.bytes.clone(),
                format!("{stem}.{}", encoded.ext),
                Some(encoded.mime.clone()),
            )
        }
        None => (
            fedi3_media::strip_private_metadata(bytes),
            filename.clone(),
            content_type.clone(),
        ),
    };

    Ok(PreparedUpload {
        bytes: upload_bytes,
        filename: upload_filename,
        content_type: upload_content_type,
        image: image_output,
    })
}

/// Stores a file on the relay, or in the configured backend when that is not possible.
pub(super) async fn store_upload(
    state: &ApState,
    filename: &str,
    content_type: Option<&str>,
    bytes: &[u8],
) -> anyhow::Result<crate::media_backend::MediaSaved> {
    if should_mirror_to_relay(state) {
        match relay_upload_and_cache(state, filename, content_type, bytes).await {
            Ok(saved) => return Ok(saved),
            Err(e) => warn!("relay mirror failed: {e:#}"),
        }
    }
    state
        .media_backend
        .save_upload(
            &state.cfg.username,
            &state.cfg.public_base_url,
            filename,
            content_type,
            bytes,
        )
        .await
}

pub(super) async fn media_upload(state: &ApState, req: Request<Body>) -> Response<Body> {
    let upload = match prepare_upload(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let saved = match store_upload(
        state,
        &upload.filename,
        upload.content_type.as_deref(),
        &upload.bytes,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e:#}")),
    };
    let image_output = upload.image;

    // The derived preview lives next to the local copy and is served with
    // `?thumb=1` by the media route. Backends without a local copy (WebDAV)
    // simply fall back to the original media URL.
    if let (Some(encoded), Some(local_name)) = (image_output.as_ref(), saved.local_name.as_deref())
    {
        if let Some(thumb) = encoded.thumb.as_ref() {
            let thumb_name = fedi3_media::thumbnail_key(local_name);
            if media_store::is_valid_media_id(&thumb_name) {
                let dir = media_store::media_dir(&state.data_dir);
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = std::fs::write(dir.join(&thumb_name), &thumb.bytes) {
                    warn!("failed to persist media preview {thumb_name}: {e}");
                }
            }
        }
    }

    let mut response = saved.response.clone();
    if let Some(encoded) = image_output.as_ref() {
        response.width = Some(encoded.width);
        response.height = Some(encoded.height);
        response.blurhash = encoded.blurhash.clone();
    }

    let me = canonical_actor_url(&state.cfg);
    let _ = state.social.upsert_media(
        &response.id,
        &response.url,
        &response.media_type,
        response.size as i64,
        saved.local_name.as_deref(),
        Some(&me),
        response.width.map(|v| v as i64),
        response.height.map(|v| v as i64),
        response.blurhash.as_deref(),
    );

    let body = serde_json::to_string(&response).unwrap_or_else(|_| "{}".to_string());
    (
        StatusCode::CREATED,
        [("Content-Type", "application/json; charset=utf-8")],
        body,
    )
        .into_response()
}

pub(super) async fn media_poster(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let path = parts.uri.path().to_string();
    let prefix = format!("/users/{}/media/", state.cfg.username);
    let Some(rest) = path.strip_prefix(&prefix) else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    let Some(id) = rest.strip_suffix("/poster") else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    if !media_store::is_valid_media_id(id) {
        return simple(StatusCode::BAD_REQUEST, "invalid media id");
    }
    if let Some(declared) = parts
        .headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        if declared > state.max_body_bytes as u64 {
            return simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large");
        }
    }
    let bytes = match axum::body::to_bytes(body, state.max_body_bytes).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::PAYLOAD_TOO_LARGE, "body too large"),
    };
    if bytes.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "empty poster");
    }
    let bytes =
        match tokio::task::spawn_blocking(move || fedi3_media::normalize_poster(&bytes)).await {
            Ok(Ok(poster)) => poster,
            _ => return simple(StatusCode::UNSUPPORTED_MEDIA_TYPE, "poster is not an image"),
        };
    let thumb_name = fedi3_media::thumbnail_key(id);
    if !media_store::is_valid_media_id(&thumb_name) {
        return simple(StatusCode::BAD_REQUEST, "invalid preview id");
    }
    let dir = media_store::media_dir(&state.data_dir);
    let _ = std::fs::create_dir_all(&dir);
    if let Err(e) = std::fs::write(dir.join(&thumb_name), &bytes) {
        return simple(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("store preview failed: {e}"),
        );
    }

    // A relay-backed core keeps the local preview for its own `?thumb=1`
    // route and forwards the poster to the relay that stores the original.
    let relay_base = state.cfg.relay_base_url.as_deref().unwrap_or("").trim();
    let relay_token = state.cfg.relay_token.as_deref().unwrap_or("").trim();
    if state.post_delivery_mode != PostDeliveryMode::P2pOnly
        && !relay_base.is_empty()
        && !relay_token.is_empty()
    {
        let url = format!(
            "{}/users/{}/media/{id}/poster",
            relay_base.trim_end_matches('/'),
            state.cfg.username
        );
        let mime = poster_mime(&bytes);
        match state
            .http
            .post(url)
            .header("Authorization", format!("Bearer {relay_token}"))
            .header(header::CONTENT_TYPE, mime)
            .body(bytes.clone())
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {}
            Ok(resp) => warn!("relay poster upload failed: {}", resp.status()),
            Err(e) => warn!("relay poster upload failed: {e:#}"),
        }
    }

    (
        StatusCode::CREATED,
        [("Content-Type", "application/json; charset=utf-8")],
        serde_json::json!({"id": id, "thumb": true}).to_string(),
    )
        .into_response()
}

pub(super) fn poster_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

pub(super) fn should_mirror_to_relay(state: &ApState) -> bool {
    if state.post_delivery_mode == PostDeliveryMode::P2pOnly {
        return false;
    }
    let backend = state
        .media_cfg
        .backend
        .as_deref()
        .unwrap_or("local")
        .to_ascii_lowercase();
    if backend == "relay" {
        return false;
    }
    let base = state.cfg.relay_base_url.as_deref().unwrap_or("").trim();
    let token = state.cfg.relay_token.as_deref().unwrap_or("").trim();
    !base.is_empty() && !token.is_empty()
}

pub(super) async fn relay_upload_and_cache(
    state: &ApState,
    filename: &str,
    content_type: Option<&str>,
    bytes: &[u8],
) -> anyhow::Result<crate::media_backend::MediaSaved> {
    let relay_base = state.cfg.relay_base_url.as_deref().unwrap_or("").trim();
    let token = state.cfg.relay_token.as_deref().unwrap_or("").trim();
    if relay_base.is_empty() || token.is_empty() {
        anyhow::bail!("missing relay_base_url or relay_token");
    }
    let media_type = content_type
        .map(|s| s.to_string())
        .or_else(|| {
            mime_guess::from_path(filename)
                .first()
                .map(|m| m.to_string())
        })
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let url = format!(
        "{}/users/{}/media",
        relay_base.trim_end_matches('/'),
        state.cfg.username
    );
    let resp = state
        .http
        .post(url)
        .header("Authorization", format!("Bearer {}", token))
        .header("X-Filename", filename)
        .header(header::CONTENT_TYPE, &media_type)
        .timeout(crate::net_policy::transfer_timeout(bytes.len()))
        .body(bytes.to_vec())
        .send()
        .await
        .context("relay upload request failed")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        anyhow::bail!("relay upload failed: {} {}", status, text);
    }
    let mut response = resp
        .json::<crate::media_backend::MediaUploadResponse>()
        .await
        .context("relay upload json")?;
    if response.media_type.trim().is_empty() {
        response.media_type = media_type.clone();
    }
    let dir = media_store::media_dir(&state.data_dir);
    std::fs::create_dir_all(&dir).ok();
    let stored_name = response.id.clone();
    if !media_store::is_valid_media_id(&stored_name) {
        anyhow::bail!("relay returned an invalid media id: {stored_name}");
    }
    let path = dir.join(&stored_name);
    let _ = std::fs::write(&path, bytes);
    Ok(crate::media_backend::MediaSaved {
        response,
        local_name: Some(stored_name),
    })
}

pub(super) fn wants_thumbnail(query: Option<&str>) -> bool {
    query
        .map(|q| {
            q.split('&').any(|pair| {
                let mut it = pair.splitn(2, '=');
                let key = it.next().unwrap_or("");
                let value = it.next().unwrap_or("");
                key == "thumb" && (value == "1" || value.eq_ignore_ascii_case("true"))
            })
        })
        .unwrap_or(false)
}

pub(super) async fn media_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let path = req.uri().path().to_string();
    let prefix = format!("/users/{}/media/", state.cfg.username);
    let Some(stored_name) = path.strip_prefix(&prefix) else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    if !media_store::is_valid_media_id(stored_name) {
        return simple(StatusCode::BAD_REQUEST, "invalid media id");
    }
    // Audio/video players seek with byte ranges; without them some players
    // refuse to play at all ("the server does not support seeking").
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    // Feed and chat tiles request the derived preview instead of the full
    // original. A missing preview (remote media, WebDAV backend) falls through
    // to the normal media path.
    let local_client = is_local_client(&req);
    if wants_thumbnail(req.uri().query()) {
        let thumb_name = fedi3_media::thumbnail_key(stored_name);
        if media_store::is_valid_media_id(&thumb_name) {
            if let Ok((thumb_bytes, _)) = media_store::load_media(&state.data_dir, &thumb_name) {
                return (
                    StatusCode::OK,
                    [
                        ("Content-Type", fedi3_media::thumbnail_mime(&thumb_bytes)),
                        ("Cache-Control", "public, max-age=31536000, immutable"),
                    ],
                    thumb_bytes,
                )
                    .into_response();
            }
            // Media uploaded by another device of this account: the preview
            // was made there, and the relay has a copy.
            if let Some(url) = own_media_relay_url(state, &req, stored_name) {
                if let Some(bytes) = fetch_and_cache_thumbnail(state, &url, &thumb_name).await {
                    return (
                        StatusCode::OK,
                        [
                            ("Content-Type", fedi3_media::thumbnail_mime(&bytes)),
                            ("Cache-Control", "public, max-age=31536000, immutable"),
                        ],
                        bytes,
                    )
                        .into_response();
                }
            }
        }
        // A preview request must not stream the full video: clients fall back
        // to the original URL when the preview is genuinely absent.
        return simple(StatusCode::NOT_FOUND, "no preview");
    }

    if let Ok(Some(item)) = state.social.get_media(stored_name) {
        if let Ok((bytes, mime)) =
            media_store::load_cached_media(&state.data_dir, stored_name, item.local_name.as_deref())
        {
            return media_bytes_response(range.as_deref(), bytes, mime);
        }
        if let Ok(Some((bytes, mime))) = fetch_and_cache_media(state, &item, local_client).await {
            return media_bytes_response(range.as_deref(), bytes, mime);
        }
        if state.post_delivery_mode == PostDeliveryMode::P2pOnly {
            return simple(StatusCode::NOT_FOUND, "not found");
        }
        if crate::net_policy::check_url_allowed(&item.url)
            .await
            .is_err()
        {
            return simple(StatusCode::BAD_GATEWAY, "media URL is not allowed");
        }
        return (
            StatusCode::FOUND,
            [("Location", item.url)],
            Vec::<u8>::new(),
        )
            .into_response();
    }

    match media_store::load_media(&state.data_dir, stored_name) {
        Ok((bytes, mime)) => media_bytes_response(range.as_deref(), bytes, mime),
        Err(_) => {
            // Another device may have uploaded this account's attachment before this
            // core had a media row. Only a local client may restore it from the relay:
            // tunnel/P2P requests must not recurse through the public media route.
            if let Some(url) = own_media_relay_url(state, &req, stored_name) {
                let item = crate::social_db::MediaItem {
                    id: stored_name.into(),
                    url,
                    media_type: "application/octet-stream".into(),
                    size: 0,
                    created_at_ms: now_ms(),
                    local_name: None,
                    actor_id: Some(canonical_actor_url(&state.cfg)),
                    last_access_ms: now_ms(),
                    width: None,
                    height: None,
                    blurhash: None,
                };
                if let Ok(Some((bytes, mime))) = fetch_and_cache_media(state, &item, true).await {
                    return media_bytes_response(range.as_deref(), bytes, mime);
                }
            }
            simple(StatusCode::NOT_FOUND, "not found")
        }
    }
}

/// True for the app on this device; false for requests forwarded by the relay
/// tunnel or a P2P peer, which must not travel back to where they came from.
pub(super) fn is_local_client(req: &Request<Body>) -> bool {
    req.extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .is_some_and(|peer| peer.0.ip().is_loopback())
        && req
            .extensions()
            .get::<AuthenticatedRelayForward>()
            .is_none()
}

/// Relay URL of this account's media, when the local app asks for it and the
/// relay may be used.
pub(super) fn own_media_relay_url(
    state: &ApState,
    req: &Request<Body>,
    stored_name: &str,
) -> Option<String> {
    if !is_local_client(req) || state.post_delivery_mode == PostDeliveryMode::P2pOnly {
        return None;
    }
    let url = format!(
        "{}/users/{}/media/{stored_name}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok());
    let same_server = url
        .parse::<Uri>()
        .ok()
        .is_some_and(|target| target.authority().map(|a| a.as_str()) == host);
    (!same_server).then_some(url)
}

/// Largest preview accepted from the relay.
pub(super) const MAX_THUMBNAIL_BYTES: usize = 2 * 1024 * 1024;

pub(super) async fn fetch_and_cache_thumbnail(
    state: &ApState,
    media_url: &str,
    thumb_name: &str,
) -> Option<Vec<u8>> {
    let resp = crate::net_policy::get_checked(&format!("{media_url}?thumb=1"), HeaderMap::new())
        .await
        .ok()?;
    // A relay without previews may answer with the original instead.
    let is_image = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|mime| mime.starts_with("image/"));
    if !resp.status().is_success() || !is_image {
        return None;
    }
    let bytes = crate::net_policy::read_capped(resp, MAX_THUMBNAIL_BYTES)
        .await
        .ok()
        .filter(|bytes| !bytes.is_empty())?;
    let dir = media_store::media_dir(&state.data_dir);
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(thumb_name), &bytes);
    Some(bytes)
}

/// Parses a single `bytes=` range against a body of `len` bytes. Returns
/// `None` when the header is absent, malformed or asks for several ranges
/// (the whole body is served then), and `Some(Err(()))` when unsatisfiable.
pub(super) fn parse_byte_range(
    range: Option<&str>,
    len: usize,
) -> Option<Result<(usize, usize), ()>> {
    let spec = range?.trim().strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let (first, last) = spec.split_once('-')?;
    let (first, last) = (first.trim(), last.trim());
    if len == 0 {
        return Some(Err(()));
    }
    if first.is_empty() {
        let suffix: usize = last.parse().ok()?;
        if suffix == 0 {
            return Some(Err(()));
        }
        return Some(Ok((len.saturating_sub(suffix), len - 1)));
    }
    let start: usize = first.parse().ok()?;
    let end: usize = if last.is_empty() {
        len - 1
    } else {
        last.parse::<usize>().ok()?.min(len - 1)
    };
    if start >= len || start > end {
        return Some(Err(()));
    }
    Some(Ok((start, end)))
}

/// Serves media bytes, honouring a single byte range.
pub(super) fn media_bytes_response(
    range: Option<&str>,
    bytes: Vec<u8>,
    mime: String,
) -> Response<Body> {
    let len = bytes.len();
    match parse_byte_range(range, len) {
        Some(Ok((start, end))) => (
            StatusCode::PARTIAL_CONTENT,
            [
                (header::CONTENT_TYPE, mime),
                (header::ACCEPT_RANGES, "bytes".to_string()),
                (header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}")),
            ],
            bytes[start..=end].to_vec(),
        )
            .into_response(),
        Some(Err(())) => (
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{len}"))],
            Vec::<u8>::new(),
        )
            .into_response(),
        None => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, mime),
                (header::ACCEPT_RANGES, "bytes".to_string()),
            ],
            bytes,
        )
            .into_response(),
    }
}

pub(super) async fn fetch_and_cache_media(
    state: &ApState,
    item: &crate::social_db::MediaItem,
    local_client: bool,
) -> Result<Option<(Vec<u8>, String)>, anyhow::Error> {
    let url = item.url.trim();
    if url.is_empty() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    let mut mime = item.media_type.clone();
    let mut ok = false;
    // The account's own media was uploaded to the relay by whichever device
    // published it, and that device is often a phone that is asleep: waiting
    // for it first left the picture blank for many seconds.
    let own = item.actor_id.as_deref().is_some_and(|actor| {
        actor == canonical_actor_url(&state.cfg) || actor == local_actor(state)
    });
    let relay_first = own && local_client;

    if !relay_first {
        if let Ok(Some((b, m))) = fetch_media_from_peer(state, item, own).await {
            bytes = b;
            mime = m;
            ok = true;
        }
    }

    // A forwarded request for our own media comes from that same relay.
    if !ok && state.post_delivery_mode != PostDeliveryMode::P2pOnly && (local_client || !own) {
        if !relay_first && state.p2p_relay_fallback.as_secs() > 0 {
            sleep(state.p2p_relay_fallback).await;
        }
        if let Ok(resp) = crate::net_policy::get_checked_media(url).await {
            let status = resp.status();
            let headers = resp.headers().clone();
            if status.is_success() {
                bytes = crate::net_policy::read_capped(resp, crate::net_policy::MAX_MEDIA_BYTES)
                    .await?;
                if !bytes.is_empty() {
                    mime = headers
                        .get(header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| item.media_type.clone());
                    ok = true;
                }
            }
        }
    }

    if !ok && relay_first {
        if let Ok(Some((b, m))) = fetch_media_from_peer(state, item, own).await {
            bytes = b;
            mime = m;
            ok = true;
        }
    }

    if !ok || bytes.is_empty() {
        return Ok(None);
    }
    anyhow::ensure!(
        bytes.len() <= crate::net_policy::MAX_MEDIA_BYTES,
        "media too large"
    );
    let dir = media_store::media_dir(&state.data_dir);
    std::fs::create_dir_all(&dir).ok();
    let stored_name = item.id.clone();
    if !media_store::is_valid_media_id(&stored_name) {
        return Ok(Some((bytes, mime)));
    }
    let path = dir.join(&stored_name);
    if std::fs::write(&path, &bytes).is_ok() {
        let me = canonical_actor_url(&state.cfg);
        let _ = state.social.upsert_media(
            &item.id,
            &item.url,
            &mime,
            bytes.len() as i64,
            Some(&stored_name),
            Some(&me),
            item.width,
            item.height,
            item.blurhash.as_deref(),
        );
    }
    Ok(Some((bytes, mime)))
}

pub(super) async fn media_p2p_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let query = req.uri().query().unwrap_or("");
    let media_id = query
        .split('&')
        .find(|p| p.starts_with("id="))
        .and_then(|p| p.split_once('='))
        .map(|(_, v)| url_decode(v))
        .unwrap_or_default();
    if !media_store::is_valid_media_id(&media_id) {
        return simple(StatusCode::BAD_REQUEST, "invalid media id");
    }
    if let Ok(Some(item)) = state.social.get_media(&media_id) {
        if let Some(local) = item.local_name.clone() {
            if let Ok((bytes, mime)) = media_store::load_media(&state.data_dir, &local) {
                return (StatusCode::OK, [("Content-Type", mime)], bytes).into_response();
            }
        }
    }
    simple(StatusCode::NOT_FOUND, "not found")
}

/// P2P peers of the account's other devices, with their addresses registered.
pub(super) async fn own_device_peers(state: &ApState) -> Vec<String> {
    let Some(did) = state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
    else {
        return Vec::new();
    };
    let lookup = state.delivery.p2p_resolve_did(did);
    let Ok(Ok(Some(record))) = tokio::time::timeout(Duration::from_secs(2), lookup).await else {
        return Vec::new();
    };
    let me = state.cfg.p2p_peer_id.as_deref().unwrap_or("");
    let mut peers = Vec::new();
    for peer in record.peers {
        if peer.peer_id == me || peer.peer_id.trim().is_empty() || peers.contains(&peer.peer_id) {
            continue;
        }
        let _ = state
            .delivery
            .p2p_add_peer_addrs(&peer.peer_id, peer.addrs)
            .await;
        peers.push(peer.peer_id);
    }
    peers
}

/// Asks the author's device for a media file; for the account's own media
/// (`own`) every other linked device is asked.
pub(super) async fn fetch_media_from_peer(
    state: &ApState,
    item: &crate::social_db::MediaItem,
    own: bool,
) -> Result<Option<(Vec<u8>, String)>, anyhow::Error> {
    if own {
        for peer_id in own_device_peers(state).await {
            if let Some(found) = request_media_from_peer(state, item, &peer_id).await {
                return Ok(Some(found));
            }
        }
        return Ok(None);
    }
    let actor = item.actor_id.as_deref().unwrap_or("").trim();
    if actor.is_empty() {
        return Ok(None);
    }
    let info = match state.delivery.resolve_actor_info(actor).await {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    let Some(peer_id) = info.p2p_peer_id else {
        return Ok(None);
    };
    if !info.p2p_peer_addrs.is_empty() {
        let _ = state
            .delivery
            .p2p_add_peer_addrs(&peer_id, info.p2p_peer_addrs)
            .await;
    }
    Ok(request_media_from_peer(state, item, &peer_id).await)
}

pub(super) async fn request_media_from_peer(
    state: &ApState,
    item: &crate::social_db::MediaItem,
    peer_id: &str,
) -> Option<(Vec<u8>, String)> {
    let query = format!("?id={}", urlencoding::encode(&item.id));
    let req = RelayHttpRequest {
        id: format!("media-{}", now_ms()),
        method: "GET".to_string(),
        path: "/.fedi3/media".to_string(),
        query,
        headers: vec![("accept".to_string(), "*/*".to_string())],
        body_b64: "".to_string(),
    };
    let resp = state.delivery.p2p_request(peer_id, req).await.ok()?;
    if !(200..300).contains(&resp.status) {
        return None;
    }
    let bytes = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
    if bytes.is_empty() {
        return None;
    }
    let mut mime = item.media_type.clone();
    for (k, v) in resp.headers {
        if k.to_ascii_lowercase() == "content-type" && !v.trim().is_empty() {
            mime = v;
            break;
        }
    }
    Some((bytes, mime))
}

#[cfg(test)]
mod media_range_tests {
    use super::parse_byte_range;

    #[test]
    fn parses_single_ranges() {
        assert_eq!(parse_byte_range(None, 10), None);
        assert_eq!(parse_byte_range(Some("bytes=0-3"), 10), Some(Ok((0, 3))));
        assert_eq!(parse_byte_range(Some("bytes=4-"), 10), Some(Ok((4, 9))));
        assert_eq!(parse_byte_range(Some("bytes=-3"), 10), Some(Ok((7, 9))));
        assert_eq!(parse_byte_range(Some("bytes=5-100"), 10), Some(Ok((5, 9))));
        assert_eq!(parse_byte_range(Some("bytes=-30"), 10), Some(Ok((0, 9))));
    }

    #[test]
    fn rejects_unsatisfiable_and_ignores_unsupported() {
        assert_eq!(parse_byte_range(Some("bytes=10-"), 10), Some(Err(())));
        assert_eq!(parse_byte_range(Some("bytes=6-2"), 10), Some(Err(())));
        assert_eq!(parse_byte_range(Some("bytes=0-1,4-5"), 10), None);
        assert_eq!(parse_byte_range(Some("items=0-1"), 10), None);
        assert_eq!(parse_byte_range(Some("bytes=a-b"), 10), None);
    }
}

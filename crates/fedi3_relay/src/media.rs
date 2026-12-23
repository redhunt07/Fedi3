/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Upload, download and deletion of media.
use super::*;

/// Allowlist for uploaded media types (M-16 / RM-03). Anything that can carry
/// active content (e.g. text/html) is rejected.
pub(super) fn media_type_allowed(content_type: &str) -> bool {
    let base = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    base != "image/svg+xml"
        && (base.starts_with("image/")
            || base.starts_with("video/")
            || base.starts_with("audio/")
            || matches!(
                base.as_str(),
                "application/pdf" | "application/octet-stream"
            ))
}

pub(super) fn media_signature_matches(content_type: &str, bytes: &[u8]) -> bool {
    let mime = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let riff = |kind: &[u8]| bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(kind);
    let bmff = bytes.get(4..8) == Some(b"ftyp");
    match mime.as_str() {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" | "image/jpg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/webp" => riff(b"WEBP"),
        "image/bmp" => bytes.starts_with(b"BM"),
        "image/tiff" => bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"),
        "image/x-icon" | "image/vnd.microsoft.icon" => bytes.starts_with(b"\0\0\x01\0"),
        "image/avif" | "image/heic" | "image/heif" => bmff,
        "audio/ogg" | "video/ogg" | "application/ogg" => bytes.starts_with(b"OggS"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => riff(b"WAVE"),
        "video/avi" | "video/x-msvideo" => riff(b"AVI "),
        "video/webm" | "audio/webm" | "video/x-matroska" => bytes.starts_with(b"\x1aE\xdf\xa3"),
        "video/mp4" | "audio/mp4" | "audio/x-m4a" | "video/quicktime" => bmff,
        "audio/mpeg" | "audio/aac" => {
            bytes.starts_with(b"ID3")
                || (bytes.first() == Some(&255)
                    && bytes.get(1).map(|b| b & 0xe0 == 0xe0).unwrap_or(false))
        }
        "audio/flac" | "audio/x-flac" => bytes.starts_with(b"fLaC"),
        "audio/amr" => bytes.starts_with(b"#!AMR"),
        "application/pdf" => bytes.starts_with(b"%PDF-"),
        "application/octet-stream" => true,
        _ => false,
    }
}

/// Restrict the extension used in storage keys to a short alphanumeric token
/// (M-15 / RM-08); anything else becomes "bin".
pub(super) fn safe_extension(ext: &str) -> String {
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if ext.is_empty() || ext.len() > 8 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        "bin".to_string()
    } else {
        ext
    }
}

pub(super) async fn cleanup_pending_media_uploads(state: &AppState, cutoff: i64) -> Result<()> {
    for item in state
        .db
        .expired_media_reservations(&state.media_cfg.backend, cutoff)
        .await?
    {
        delete_media_blobs(state, &item.storage_key).await?;
        state.db.delete_media_item(&item.username, &item.id).await?;
    }
    Ok(())
}

pub(super) async fn media_upload(
    State(state): State<AppState>,
    Path(user): Path<String>,
    headers: HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    body: Bytes,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    let token = match bearer_token(&headers) {
        Some(v) => v,
        None => return (StatusCode::UNAUTHORIZED, "missing token").into_response(),
    };
    let db = state.db.clone();
    let ok = db.verify_token(&user, &token).await.unwrap_or(false);
    let enabled = db.is_user_enabled(&user).await.unwrap_or(false);
    drop(db);
    if !ok || !enabled {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    if !state
        .limiter
        .check_weighted(
            client_ip(&state.cfg, &peer, &headers),
            "media_upload",
            state.cfg.rate_limit_inbox_per_min,
            1,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "empty body").into_response();
    }
    let bytes = body.clone();
    let filename = headers
        .get("X-Filename")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("upload.bin");
    let ext = safe_extension(
        FsPath::new(filename)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("bin"),
    );
    let media_type = headers
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream");
    if !media_type_allowed(media_type) || !media_signature_matches(media_type, &bytes) {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported media type").into_response();
    }
    // Shared media codec: images are re-encoded only when that saves space
    // without visible loss and get a feed preview; audio/video keep their
    // efficient codec byte-for-byte.
    let sniffed = fedi3_media::sniff(&bytes, Some(media_type));
    let mut encoded_image: Option<fedi3_media::ImageOutput> = None;
    if sniffed.kind == fedi3_media::MediaKind::Image && !fedi3_media::is_bmff_image(&bytes) {
        let payload = bytes.clone();
        let opts = fedi3_media::ImageOptions::default();
        match tokio::task::spawn_blocking(move || fedi3_media::encode_image(&payload, None, &opts))
            .await
        {
            Ok(Ok(encoded)) => encoded_image = Some(encoded),
            Ok(Err(e)) => {
                // The signature already matched the declared image type. If a
                // client sends a decodable-looking but corrupt payload, keep it
                // unchanged (no preview) instead of rejecting the upload.
                warn!("image codec skipped: {e:#}");
            }
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("image codec task failed: {e}"),
                )
                    .into_response()
            }
        }
    }
    let (stored_bytes, stored_type, ext) = match encoded_image.as_ref() {
        Some(encoded) => (
            Bytes::from(encoded.bytes.clone()),
            encoded.mime.clone(),
            encoded.ext.clone(),
        ),
        None => (
            Bytes::from(fedi3_media::strip_private_metadata(bytes.to_vec())),
            media_type.to_string(),
            ext,
        ),
    };
    let id = generate_media_id(&safe_extension(&ext));
    let prefix = state.cfg.media_prefix.trim().trim_matches('/').to_string();
    let prefix = if prefix.is_empty() {
        String::new()
    } else {
        format!("{}/", prefix)
    };
    let storage_key = media_store::sanitize_key(&format!("{prefix}{user}/{id}"));
    let item = MediaItem {
        id: id.clone(),
        username: user.clone(),
        backend: state.media_cfg.backend.clone(),
        storage_key: storage_key.clone(),
        media_type: stored_type.clone(),
        size: stored_bytes.len() as i64,
        created_at_ms: now_ms(),
    };
    match state
        .db
        .reserve_media_item(&item, state.cfg.media_max_bytes_per_user)
        .await
    {
        Ok(MediaReservation::Reserved) => {}
        Ok(MediaReservation::QuotaExceeded) => {
            return (StatusCode::PAYLOAD_TOO_LARGE, "media quota exceeded").into_response()
        }
        Ok(MediaReservation::UserUnavailable) => {
            return (StatusCode::FORBIDDEN, "user unavailable").into_response()
        }
        Err(_) => return (StatusCode::BAD_GATEWAY, "quota database unavailable").into_response(),
    }
    let saved = match state
        .media_backend
        .save_upload(&storage_key, &stored_type, &stored_bytes)
        .await
    {
        Ok(saved)
            if saved.size == stored_bytes.len() as u64 && saved.storage_key == storage_key =>
        {
            saved
        }
        _ => {
            if delete_media_blobs(&state, &storage_key).await.is_ok() {
                let _ = state.db.delete_media_item(&user, &id).await;
            }
            return (StatusCode::BAD_GATEWAY, "media storage failed").into_response();
        }
    };
    if !matches!(state.db.finish_media_upload(&item).await, Ok(true)) {
        if delete_media_blobs(&state, &storage_key).await.is_ok() {
            let _ = state.db.delete_media_item(&user, &id).await;
        }
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "upload cancelled; retry later",
        )
            .into_response();
    }
    if let Some(thumb) = encoded_image
        .as_ref()
        .and_then(|encoded| encoded.thumb.as_ref())
    {
        let thumb_key = fedi3_media::thumbnail_key(&storage_key);
        let thumb_bytes = Bytes::from(thumb.bytes.clone());
        if let Err(e) = state
            .media_backend
            .save_upload(&thumb_key, &thumb.mime, &thumb_bytes)
            .await
        {
            warn!(thumb_key, "failed to persist media preview: {e:#}");
        }
    }
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    let url = format!("{scheme}://{host}/users/{user}/media/{id}");
    let mut body = serde_json::json!({
      "id": id,
      "url": url,
      "mediaType": saved.media_type,
      "size": saved.size
    });
    if let Some(encoded) = encoded_image.as_ref() {
        body["width"] = serde_json::json!(encoded.width);
        body["height"] = serde_json::json!(encoded.height);
        if let Some(blurhash) = encoded.blurhash.as_ref() {
            body["blurhash"] = serde_json::json!(blurhash);
        }
    }
    (
        StatusCode::CREATED,
        [(
            http::header::CONTENT_TYPE,
            "application/json; charset=utf-8",
        )],
        body.to_string(),
    )
        .into_response()
}

pub(super) async fn media_poster(
    State(state): State<AppState>,
    Path((user, id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return (StatusCode::BAD_REQUEST, "invalid media id").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    let db = state.db.clone();
    let ok = db.verify_token(&user, &token).await.unwrap_or(false);
    let item = match db.get_media_item(&user, &id).await {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_GATEWAY, "db error").into_response(),
    };
    drop(db);
    if !ok {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    let Some(item) = item else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "empty poster").into_response();
    }
    let body = match tokio::task::spawn_blocking(move || fedi3_media::normalize_poster(&body)).await
    {
        Ok(Ok(poster)) => Bytes::from(poster),
        _ => return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "poster is not an image").into_response(),
    };
    let thumb_key = fedi3_media::thumbnail_key(&item.storage_key);
    let mime = poster_mime(&body);
    if let Err(e) = state
        .media_backend
        .save_upload(&thumb_key, mime, &body)
        .await
    {
        return (
            StatusCode::BAD_GATEWAY,
            format!("preview storage failed: {e:#}"),
        )
            .into_response();
    }
    (
        StatusCode::CREATED,
        [(
            http::header::CONTENT_TYPE,
            "application/json; charset=utf-8",
        )],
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

pub(super) async fn media_delete(
    State(state): State<AppState>,
    Path((user, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return (StatusCode::BAD_REQUEST, "invalid media id").into_response();
    }
    let Some(token) = bearer_token(&headers) else {
        return (StatusCode::UNAUTHORIZED, "missing token").into_response();
    };
    let db = state.db.clone();
    let ok = db.verify_token(&user, &token).await.unwrap_or(false);
    let item = match db.get_media_item(&user, &id).await {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_GATEWAY, "db error").into_response(),
    };
    drop(db);
    if !ok {
        return (StatusCode::UNAUTHORIZED, "invalid token").into_response();
    }
    let Some(item) = item else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if let Err(e) = delete_media_blobs(&state, &item.storage_key).await {
        return (StatusCode::BAD_GATEWAY, format!("delete failed: {e:#}")).into_response();
    }
    let db = state.db.clone();
    if let Err(e) = db.delete_media_item(&user, &id).await {
        return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response();
    }
    (StatusCode::OK, "deleted").into_response()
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

/// Delete the stored blob together with its derived preview.
///
/// The original blob error is propagated (callers decide whether to retry);
/// the preview is best-effort so a missing preview never blocks a deletion.
pub(super) async fn delete_media_blobs(state: &AppState, storage_key: &str) -> Result<()> {
    state.media_backend.delete(storage_key).await?;
    let thumb_key = fedi3_media::thumbnail_key(storage_key);
    let _ = state.media_backend.delete(&thumb_key).await;
    Ok(())
}

pub(super) async fn media_get(
    State(state): State<AppState>,
    Path((user, id)): Path<(String, String)>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return (StatusCode::BAD_REQUEST, "invalid media id").into_response();
    }
    let db = state.db.clone();
    let item = match db.get_media_item(&user, &id).await {
        Ok(Some(v)) => v,
        Ok(None) => {
            drop(db);
            let is_online = { state.tunnels.read().await.contains_key(&user) };
            if is_online {
                // Preserve the preview request so a core that owns the media
                // can answer it directly.
                let media_path = if wants_thumbnail(uri.query()) {
                    format!("/users/{user}/media/{id}?thumb=1")
                } else {
                    format!("/users/{user}/media/{id}")
                };
                let mut media_headers = HeaderMap::new();
                for name in [
                    header::RANGE,
                    header::IF_RANGE,
                    header::IF_NONE_MATCH,
                    header::ACCEPT,
                ] {
                    if let Some(value) = headers.get(&name) {
                        media_headers.insert(name, value.clone());
                    }
                }
                return forward_to_user(
                    state,
                    user.clone(),
                    Method::GET,
                    &media_path,
                    String::new(),
                    media_headers,
                    Bytes::new(),
                )
                .await;
            }
            return (StatusCode::NOT_FOUND, "not found").into_response();
        }
        Err(_) => return (StatusCode::BAD_GATEWAY, "db error").into_response(),
    };
    drop(db);
    if wants_thumbnail(uri.query()) {
        let thumb_key = fedi3_media::thumbnail_key(&item.storage_key);
        if let Ok(body) = state.media_backend.load(&thumb_key, None).await {
            if let Ok(bytes) = axum::body::to_bytes(body, 8 * 1024 * 1024).await {
                let etag = format!("\"{}\"", token_hash_hex(&format!("{thumb_key}:thumb")));
                let not_modified = headers
                    .get(http::header::IF_NONE_MATCH)
                    .and_then(|h| h.to_str().ok())
                    .map(|value| {
                        value
                            .split(',')
                            .any(|v| v.trim() == "*" || v.trim().trim_start_matches("W/") == etag)
                    })
                    .unwrap_or(false);
                let mut out = HeaderMap::new();
                out.insert(
                    http::header::CONTENT_TYPE,
                    HeaderValue::from_static(fedi3_media::thumbnail_mime(&bytes)),
                );
                out.insert(
                    http::header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=31536000, immutable"),
                );
                out.insert(
                    http::header::ETAG,
                    HeaderValue::from_str(&etag).expect("hex ETag"),
                );
                out.insert(
                    http::header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                );
                out.insert(
                    http::header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static("default-src 'none'; sandbox"),
                );
                if not_modified {
                    return (StatusCode::NOT_MODIFIED, out, axum::body::Body::empty())
                        .into_response();
                }
                out.insert(
                    http::header::CONTENT_LENGTH,
                    HeaderValue::from_str(&bytes.len().to_string()).expect("numeric length"),
                );
                return (StatusCode::OK, out, bytes).into_response();
            }
        }
        // Never stream a full video for a preview request: the client falls
        // back to the original URL when no preview was generated.
        return (StatusCode::NOT_FOUND, "no preview").into_response();
    }
    let size = item.size.max(0) as u64;
    let etag = format!(
        "\"{}\"",
        token_hash_hex(&format!("{}:{size}", item.storage_key))
    );
    let not_modified = headers
        .get(http::header::IF_NONE_MATCH)
        .and_then(|h| h.to_str().ok())
        .map(|value| {
            value
                .split(',')
                .any(|v| v.trim() == "*" || v.trim().trim_start_matches("W/") == etag)
        })
        .unwrap_or(false);
    let range = if not_modified
        || headers
            .get(http::header::IF_RANGE)
            .map(|h| h.as_bytes() != etag.as_bytes())
            .unwrap_or(false)
    {
        None
    } else {
        match media_byte_range(
            headers
                .get(http::header::RANGE)
                .and_then(|h| h.to_str().ok()),
            size,
        ) {
            Ok(range) => range,
            Err(()) => {
                return (
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    [(http::header::CONTENT_RANGE, format!("bytes */{size}"))],
                )
                    .into_response()
            }
        }
    };
    let body = if not_modified {
        Ok(axum::body::Body::empty())
    } else {
        state.media_backend.load(&item.storage_key, range).await
    };
    match body {
        Ok(body) => {
            let mut headers_out = HeaderMap::new();
            headers_out.insert(
                http::header::CONTENT_TYPE,
                HeaderValue::from_str(&item.media_type)
                    .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
            );
            headers_out.insert(
                http::header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
            headers_out.insert(
                http::header::ETAG,
                HeaderValue::from_str(&etag).expect("hex ETag"),
            );
            headers_out.insert(
                http::header::ACCEPT_RANGES,
                HeaderValue::from_static("bytes"),
            );
            headers_out.insert(
                http::header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("default-src 'none'; sandbox"),
            );
            headers_out.insert(
                http::header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            if not_modified {
                return (StatusCode::NOT_MODIFIED, headers_out, body).into_response();
            }
            let (status, length) = if let Some((start, end)) = range {
                headers_out.insert(
                    http::header::CONTENT_RANGE,
                    HeaderValue::from_str(&format!("bytes {start}-{end}/{size}"))
                        .expect("numeric range"),
                );
                (StatusCode::PARTIAL_CONTENT, end - start + 1)
            } else {
                (StatusCode::OK, size)
            };
            headers_out.insert(
                http::header::CONTENT_LENGTH,
                HeaderValue::from_str(&length.to_string()).expect("numeric length"),
            );
            (status, headers_out, body).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

pub(super) fn media_byte_range(value: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(value) = value else {
        return Ok(None);
    };
    let Some(value) = value.strip_prefix("bytes=") else {
        return Ok(None);
    };
    // Multipart ranges are optional; serve the full representation instead.
    if value.contains(',') {
        return Ok(None);
    }
    let (start, end) = value.trim().split_once('-').ok_or(())?;
    if size == 0 {
        return Err(());
    }
    if start.is_empty() {
        let suffix: u64 = end.parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        return Ok(Some((size.saturating_sub(suffix), size - 1)));
    }
    let start: u64 = start.parse().map_err(|_| ())?;
    let end: u64 = if end.is_empty() {
        size - 1
    } else {
        end.parse::<u64>().map_err(|_| ())?.min(size - 1)
    };
    if start >= size || start > end {
        return Err(());
    }
    Ok(Some((start, end)))
}

pub(super) fn generate_media_id(ext: &str) -> String {
    let mut b = [0u8; 16];
    use rand::RngCore as _;
    rand::rngs::OsRng.fill_bytes(&mut b);
    let id = b.iter().map(|v| format!("{v:02x}")).collect::<String>();
    let ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if ext.is_empty() {
        id
    } else {
        format!("{id}.{ext}")
    }
}

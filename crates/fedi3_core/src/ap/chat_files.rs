/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Encrypted chat files and contact keys.
use super::*;

/// `POST /_fedi3/chat/media`: like a normal upload, but the file and its preview are
/// encrypted before they are stored. The returned addresses carry the keys.
pub(super) async fn chat_media_upload(state: &ApState, req: Request<Body>) -> Response<Body> {
    // The first frame of a video becomes the preview of that video: one small image.
    let poster = req.uri().query() == Some("poster=1");
    let mut upload = match prepare_upload(state, req).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if poster {
        let bytes = upload.bytes;
        let small = tokio::task::spawn_blocking(move || fedi3_media::normalize_poster(&bytes));
        let Ok(Ok(small)) = small.await else {
            return simple(StatusCode::UNSUPPORTED_MEDIA_TYPE, "poster is not an image");
        };
        upload.content_type = Some(poster_mime(&small).to_string());
        upload.bytes = small;
        upload.image = None;
    }
    let media_type = upload.content_type.clone().unwrap_or_else(|| {
        mime_guess::from_path(&upload.filename)
            .first_or_octet_stream()
            .to_string()
    });
    let file = match store_encrypted(state, &upload.bytes).await {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("store failed: {e:#}")),
    };
    let image = upload.image.as_ref();
    let mut thumb = None;
    if let Some(preview) = image.and_then(|i| i.thumb.as_ref()) {
        // Without a preview the app shows the file itself.
        match store_encrypted(state, &preview.bytes).await {
            Ok((_, reference)) => thumb = Some(reference),
            Err(e) => warn!("chat preview upload failed: {e:#}"),
        }
    }
    (
        StatusCode::CREATED,
        axum::Json(serde_json::json!({
            "id": file.0,
            "url": file.1,
            "mediaType": media_type,
            "size": upload.bytes.len(),
            "width": image.map(|i| i.width),
            "height": image.map(|i| i.height),
            "blurhash": image.and_then(|i| i.blurhash.clone()),
            "thumb": thumb,
        })),
    )
        .into_response()
}

/// Returns the id of the stored file and its address with the key.
pub(super) async fn store_encrypted(
    state: &ApState,
    plain: &[u8],
) -> anyhow::Result<(String, String)> {
    let plain = plain.to_vec();
    let sealed =
        tokio::task::spawn_blocking(move || crate::chat_media::Sealed::new(&plain)).await??;
    // Neither the name nor the type of the file is the relay's business.
    let kind = "application/octet-stream";
    let saved = store_upload(state, "file.bin", Some(kind), &sealed.bytes).await?;
    let stored = &saved.response;
    let reference = sealed.reference(&stored.url)?;
    state.social.upsert_media(
        &stored.id,
        &stored.url,
        kind,
        sealed.bytes.len() as i64,
        saved.local_name.as_deref(),
        Some(&canonical_actor_url(&state.cfg)),
        None,
        None,
        None,
    )?;
    Ok((stored.id.clone(), reference))
}

/// `GET /_fedi3/chat/media/{name}`: decrypts a chat file for the app. `name` only helps
/// players that look at the extension.
pub(super) async fn chat_media_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let query = req.uri().query().unwrap_or("");
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| url_decode(value))
            .unwrap_or_default()
    };
    let (src, media_type, thumb) = (param("src"), param("type"), param("preview"));
    if !crate::chat_media::address_signature_matches(
        &state.internal_token,
        &src,
        &media_type,
        &thumb,
        &param("sig"),
    ) {
        if let Err(resp) = require_internal(state, req.headers()) {
            return resp;
        }
    }
    let preview = wants_thumbnail(Some(query));
    if preview && thumb.is_empty() {
        return simple(StatusCode::NOT_FOUND, "no preview");
    }
    let source = match crate::chat_media::Source::parse(if preview { &thumb } else { &src }) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_REQUEST, &e.to_string()),
    };
    let stored = match load_encrypted(state, &source).await {
        Ok(v) => v,
        Err(e) => {
            debug!("chat file unavailable: {e:#}");
            return simple(StatusCode::NOT_FOUND, "file unavailable");
        }
    };
    let plain = match tokio::task::spawn_blocking(move || source.open(&stored)).await {
        Ok(Ok(v)) => v,
        _ => return simple(StatusCode::BAD_GATEWAY, "file cannot be decrypted"),
    };
    let mime = if preview {
        fedi3_media::thumbnail_mime(&plain)
    } else {
        crate::chat_media::served_type(&media_type)
    }
    .to_string();
    let range = req
        .headers()
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok());
    let mut resp = media_bytes_response(range, plain, mime);
    let headers = resp.headers_mut();
    for (name, value) in [
        ("X-Content-Type-Options", "nosniff"),
        ("Content-Security-Policy", "sandbox; default-src 'none'"),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
    ] {
        headers.insert(name, http::HeaderValue::from_static(value));
    }
    resp
}

/// Finds the encrypted bytes on this device, on the relay or on the author's device.
pub(super) async fn load_encrypted(
    state: &ApState,
    source: &crate::chat_media::Source,
) -> anyhow::Result<Vec<u8>> {
    let cache_id = source.cache_id();
    let owner = source.owner();
    let own_id = owner
        .filter(|(actor, _)| {
            // An identity anchor keeps the actor on another host than the relay.
            let relay = state.cfg.relay_base_url.as_deref().unwrap_or("");
            *actor == local_actor(state)
                || *actor == canonical_actor_url(&state.cfg)
                || *actor
                    == format!(
                        "{}/users/{}",
                        relay.trim().trim_end_matches('/'),
                        state.cfg.username
                    )
        })
        .map(|(_, id)| id);
    for id in own_id.into_iter().chain([cache_id.as_str()]) {
        if let Some(item) = state.social.get_media(id)? {
            if let Ok((bytes, _)) =
                media_store::load_cached_media(&state.data_dir, id, item.local_name.as_deref())
            {
                return Ok(bytes);
            }
        }
    }

    let mut found = None;
    if state.post_delivery_mode != PostDeliveryMode::P2pOnly {
        match crate::net_policy::get_checked_media(&source.url).await {
            Ok(resp) if resp.status().is_success() => {
                found = Some(
                    crate::net_policy::read_capped(resp, crate::net_policy::MAX_MEDIA_BYTES)
                        .await?,
                );
            }
            Ok(resp) => debug!(status=%resp.status(), "chat file not on the relay"),
            Err(e) => debug!("chat file download failed: {e:#}"),
        }
    }
    if let (None, Some((actor, id))) = (&found, owner) {
        let item = crate::social_db::MediaItem {
            id: id.to_string(),
            url: source.url.clone(),
            media_type: "application/octet-stream".into(),
            size: 0,
            created_at_ms: now_ms(),
            local_name: None,
            actor_id: Some(actor.to_string()),
            last_access_ms: now_ms(),
            width: None,
            height: None,
            blurhash: None,
        };
        found = fetch_media_from_peer(state, &item, own_id.is_some())
            .await?
            .map(|(bytes, _)| bytes);
    }
    let bytes = found.context("not found")?;
    anyhow::ensure!(
        bytes.len() <= crate::net_policy::MAX_MEDIA_BYTES,
        "file too large"
    );
    // Only what really is the file is kept, and it is kept encrypted.
    source.open(&bytes)?;
    let dir = media_store::media_dir(&state.data_dir);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(&cache_id), &bytes)?;
    state.social.upsert_media(
        &cache_id,
        &source.url,
        "application/octet-stream",
        bytes.len() as i64,
        Some(&cache_id),
        Some(&canonical_actor_url(&state.cfg)),
        None,
        None,
        None,
    )?;
    Ok(bytes)
}

/// `GET /_fedi3/chat/contact_keys`: keys of the members of `thread_id`, or of `actor`.
pub(super) async fn chat_contact_keys_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let query = req.uri().query().unwrap_or("");
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| url_decode(value))
            .filter(|value| !value.trim().is_empty())
    };
    let keys = if let Some(actor) = param("actor") {
        let lookup = state.key_resolver.resolve_actor_summary_for_key_id(&actor);
        // A contact never written to has no entry yet; a known one works offline too.
        match tokio::time::timeout(Duration::from_secs(10), lookup).await {
            Ok(Ok(summary)) => {
                crate::contact_keys::observe(state, &actor, &summary.public_key_pem).map(Some)
            }
            _ => state.social.get_contact_key(&actor),
        }
        .map(|key| key.into_iter().collect::<Vec<_>>())
    } else if let Some(thread_id) = param("thread_id") {
        state.social.list_chat_members(&thread_id).and_then(|m| {
            m.iter()
                .filter(|(actor, _)| !chat::is_local_actor(state, actor))
                .filter_map(|(actor, _)| state.social.get_contact_key(actor).transpose())
                .collect()
        })
    } else {
        return simple(StatusCode::BAD_REQUEST, "missing actor or thread_id");
    };
    let items = keys.and_then(|keys| {
        keys.iter()
            .map(|key| crate::contact_keys::describe(state, key))
            .collect::<anyhow::Result<Vec<_>>>()
    });
    match items {
        Ok(items) => axum::Json(serde_json::json!({ "items": items })).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("key error: {e}")),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct ContactKeyReq {
    pub(super) actor: String,
    pub(super) fingerprint: String,
    pub(super) action: crate::contact_keys::Decision,
}

/// `POST /_fedi3/chat/contact_keys`: verifies or accepts the key the user has just seen.
pub(super) async fn chat_contact_keys_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: ContactKeyReq = match live_json_body(state, req, 8 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.social.get_contact_key(&input.actor) {
        Ok(Some(key)) if key.fingerprint == input.fingerprint => {}
        Ok(_) => return simple(StatusCode::CONFLICT, "the key changed again"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
    match crate::contact_keys::decide(state, &input.actor, &input.fingerprint, input.action).await {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

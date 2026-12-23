/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Export, recovery and chat snapshot of the identity.
use super::*;

pub(super) async fn chat_bundle_get(state: &ApState, _req: Request<Body>) -> Response<Body> {
    match chat::build_chat_bundle(state) {
        Ok(bundle) => (
            StatusCode::OK,
            [("Content-Type", "application/json; charset=utf-8")],
            serde_json::to_string(&bundle).unwrap_or_else(|_| "{}".to_string()),
        )
            .into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("chat bundle error: {e}")),
    }
}

pub(super) async fn identity_export_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    // A fresh profile must export a usable chat identity too: ensure_chat_keys creates
    // the Kyber768 identity (and keeps prekey generation harmless for older peers).
    if let Err(e) = chat::ensure_chat_keys(state) {
        return simple(StatusCode::BAD_GATEWAY, &format!("chat key error: {e}"));
    }
    let chat_keys = match state.social.get_chat_identity_key() {
        Ok(Some(keys)) => keys,
        Ok(None) => return simple(StatusCode::BAD_GATEWAY, "missing chat identity key"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    axum::Json(serde_json::json!({
        "public_key_pem": state.cfg.public_key_pem,
        "private_key_pem": state.private_key_pem,
        "chat_identity_public_b64": chat_keys.0,
        "chat_identity_secret_b64": chat_keys.1,
        "chat_keys_rejected": crate::account_sync::chat_keys_rejected(&state.social),
        "recovery_version": recovery_version(&state.social),
    }))
    .into_response()
}

pub(super) const RECOVERY_VERSION_META: &str = "identity_recovery_version";

/// Version of the recovery key the user has seen. A package published again, for example
/// on another relay, must stay readable with the key that was saved.
pub(super) fn recovery_version(db: &SocialDb) -> u64 {
    db.get_local_meta(RECOVERY_VERSION_META)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2)
}

pub(super) async fn identity_recovery_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let version = match axum::body::to_bytes(body, 1024).await {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|v| v["version"].as_u64()),
        Err(_) => None,
    };
    let Some(version @ 2..=3) = version else {
        return simple(StatusCode::BAD_REQUEST, "invalid version");
    };
    match state
        .social
        .set_local_meta(RECOVERY_VERSION_META, &version.to_string())
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

pub(super) async fn chat_snapshot_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    match chat::export_chat_snapshot(state) {
        Ok(snapshot) => axum::Json(snapshot).into_response(),
        Err(e) => simple(
            StatusCode::BAD_GATEWAY,
            &format!("chat snapshot error: {e}"),
        ),
    }
}

pub(super) async fn chat_snapshot_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    // Bound memory: the body is read with an explicit cap and parsed into structs whose
    // fields are all defaulted, so missing fields are tolerated and unknown ones ignored.
    let bytes = match axum::body::to_bytes(body, chat::CHAT_SNAPSHOT_MAX_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let snapshot: chat::ChatSnapshot = match serde_json::from_slice(&bytes) {
        Ok(snapshot) => snapshot,
        Err(e) => return simple(StatusCode::BAD_REQUEST, &format!("invalid snapshot: {e}")),
    };
    match chat::import_chat_snapshot(state, &snapshot) {
        Ok(()) => simple(StatusCode::OK, "ok"),
        Err(e) => simple(
            StatusCode::BAD_GATEWAY,
            &format!("chat snapshot import failed: {e}"),
        ),
    }
}

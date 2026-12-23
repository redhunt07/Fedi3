/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Posts and received activities for the other devices.
use super::*;

pub(super) async fn p2p_sync_outbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let since = query
        .split('&')
        .find(|p| p.starts_with("since="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .unwrap_or(0);

    let (rows, latest_ms) = match state.social.list_outbox_since(since, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut items = Vec::<serde_json::Value>::new();
    for bytes in rows {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if is_public_activity(&v) {
                items.push(v);
            }
        }
    }

    axum::Json(serde_json::json!({
      "items": items,
      "latest_ms": latest_ms,
    }))
    .into_response()
}

pub(super) fn fedi3_did(state: &ApState) -> Option<String> {
    state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
        .cloned()
}

pub(super) fn verify_device_signature(
    state: &ApState,
    parts: &http::request::Parts,
    body: &[u8],
) -> std::result::Result<(), Response<Body>> {
    let sig = parts
        .headers
        .get("Signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if sig.is_empty() {
        return Err(simple(StatusCode::UNAUTHORIZED, "missing Signature header"));
    }

    if let Err(e) = verify_digest(&parts.headers, body, true) {
        return Err(simple(
            StatusCode::UNAUTHORIZED,
            &format!("bad Digest: {e}"),
        ));
    }
    if let Err(e) = verify_date(&parts.headers, Duration::from_secs(300)) {
        return Err(simple(StatusCode::UNAUTHORIZED, &format!("bad Date: {e}")));
    }

    let params = match parse_signature_header(sig) {
        Ok(v) => v,
        Err(e) => {
            return Err(simple(
                StatusCode::UNAUTHORIZED,
                &format!("bad Signature: {e}"),
            ))
        }
    };
    if let Err(error) = require_min_signed_headers(&params.headers) {
        return Err(simple(StatusCode::UNAUTHORIZED, &error.to_string()));
    }
    let signing =
        match build_signing_string(&parts.method, &parts.uri, &parts.headers, &params.headers) {
            Ok(v) => v,
            Err(e) => {
                return Err(simple(
                    StatusCode::UNAUTHORIZED,
                    &format!("bad signing string: {e}"),
                ))
            }
        };
    if let Err(e) =
        verify_signature_rsa_sha256(&state.cfg.public_key_pem, &signing, &params.signature)
    {
        return Err(simple(
            StatusCode::UNAUTHORIZED,
            &format!("signature verify failed: {e}"),
        ));
    }
    Ok(())
}

#[derive(Debug, serde::Serialize)]
pub(super) struct DeviceOutboxItem {
    pub(super) id: String,
    pub(super) created_at_ms: i64,
    pub(super) activity: serde_json::Value,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct DeviceOutboxResp {
    pub(super) did: Option<String>,
    pub(super) items: Vec<DeviceOutboxItem>,
    pub(super) latest_ms: i64,
}

pub(super) async fn device_outbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if let Err(resp) = verify_device_signature(state, &parts, &body_bytes) {
        return resp;
    }

    let want_did = parts
        .headers
        .get("X-Fedi3-Did")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let my_did = fedi3_did(state);
    if let (Some(w), Some(m)) = (want_did.as_deref(), my_did.as_deref()) {
        if w != m {
            return simple(StatusCode::FORBIDDEN, "did mismatch");
        }
    }

    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let since = query
        .split('&')
        .find(|p| p.starts_with("since="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .unwrap_or(0);

    let (rows, latest_ms) = match state.social.list_outbox_since_with_ts(since, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut items = Vec::<DeviceOutboxItem>::new();
    for (bytes, created_at_ms) in rows {
        let Ok(activity) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(id) = activity
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        items.push(DeviceOutboxItem {
            id: id.to_string(),
            created_at_ms,
            activity,
        });
    }

    axum::Json(DeviceOutboxResp {
        did: my_did,
        items,
        latest_ms,
    })
    .into_response()
}

#[derive(Debug, serde::Serialize)]
pub(super) struct DeviceInboxItem {
    pub(super) id: String,
    pub(super) created_at_ms: i64,
    pub(super) activity: serde_json::Value,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct DeviceInboxResp {
    pub(super) did: Option<String>,
    pub(super) items: Vec<DeviceInboxItem>,
    pub(super) latest_ms: i64,
}

pub(super) async fn device_inbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if let Err(resp) = verify_device_signature(state, &parts, &body_bytes) {
        return resp;
    }

    let want_did = parts
        .headers
        .get("X-Fedi3-Did")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let my_did = fedi3_did(state);
    if let (Some(w), Some(m)) = (want_did.as_deref(), my_did.as_deref()) {
        if w != m {
            return simple(StatusCode::FORBIDDEN, "did mismatch");
        }
    }

    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find(|p| p.starts_with("limit="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .unwrap_or(50)
        .min(200);
    let since = query
        .split('&')
        .find(|p| p.starts_with("since="))
        .and_then(|p| p.split_once('='))
        .and_then(|(_, v)| v.parse::<i64>().ok())
        .unwrap_or(0);

    let (rows, latest_ms) = match state.social.list_inbox_since_with_ts(since, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut items = Vec::<DeviceInboxItem>::new();
    for (bytes, created_at_ms) in rows {
        let Ok(activity) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(id) = activity
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        items.push(DeviceInboxItem {
            id: id.to_string(),
            created_at_ms,
            activity,
        });
    }

    axum::Json(DeviceInboxResp {
        did: my_did,
        items,
        latest_ms,
    })
    .into_response()
}

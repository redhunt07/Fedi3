/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The relays known to this device.
use super::*;

pub(super) async fn hello_get(state: &ApState) -> Response<Body> {
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let actor_id = format!("{base}/users/{}", state.cfg.username);
    let did = state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
        .cloned();
    let body = serde_json::json!({
      "username": state.cfg.username,
      "actor": actor_id,
      "core_version": env!("CARGO_PKG_VERSION"),
      "did": did,
      "p2p": {
        "peer_id": state.cfg.p2p_peer_id,
        "addrs": state.cfg.p2p_peer_addrs,
      }
    });
    (
        StatusCode::OK,
        [("Content-Type", "application/json; charset=utf-8")],
        body.to_string(),
    )
        .into_response()
}

pub(super) async fn relays_list_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("limit="))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(200);
    let items = state.social.list_relay_entries(limit).unwrap_or_default();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

pub(super) async fn relays_public_get(state: &ApState) -> Response<Body> {
    let items = state.social.list_relay_entries(200).unwrap_or_default();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

pub(super) async fn relays_update_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let bytes = match axum::body::to_bytes(body, 256 * 1024).await {
        Ok(b) => b.to_vec(),
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let input: RelayUpdateReq = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if let Some(add) = input.add {
        for item in add {
            let _ = state.social.upsert_relay_entry(
                &item.relay_base_url,
                item.relay_ws_url.as_deref(),
                "manual",
            );
        }
    }
    if let Some(remove) = input.remove {
        for base in remove {
            let _ = state.social.remove_relay_entry(&base);
        }
    }
    simple(StatusCode::OK, "ok")
}

pub(super) async fn relays_refresh_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let _ = crate::relay_sync::sync_once(state).await;
    simple(StatusCode::OK, "ok")
}

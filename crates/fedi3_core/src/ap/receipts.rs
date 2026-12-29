/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Delivery receipts between devices.
use super::*;

#[derive(Debug, serde::Deserialize)]
pub(super) struct ReceiptReq {
    pub(super) activity_id: String,
    /// Optional declared sender; when present it must match the signing actor.
    #[serde(default)]
    pub(super) actor: Option<String>,
}

pub(super) async fn receipt_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };

    if let Err(e) = verify_digest(&parts.headers, &body_bytes, true) {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("digest invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("digest invalid: {e}"));
    }
    if let Err(e) = verify_date(&parts.headers, effective_max_date_skew(state, &parts)) {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("date invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("date invalid: {e}"));
    }

    let sig_header = parts
        .headers
        .get("Signature")
        .or_else(|| parts.headers.get("signature"))
        .and_then(|v| v.to_str().ok());

    let Some(sig_header) = sig_header else {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("missing Signature"),
        );
        return simple(StatusCode::UNAUTHORIZED, "missing Signature header");
    };

    let sig = match parse_signature_header(sig_header) {
        Ok(v) => v,
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "receipt",
                None,
                None,
                None,
                false,
                Some("401"),
                Some("bad Signature"),
            );
            return simple(StatusCode::UNAUTHORIZED, &format!("bad Signature: {e}"));
        }
    };
    if let Err(e) = require_min_signed_headers(&sig.headers) {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("signed headers incomplete"),
        );
        return simple(
            StatusCode::UNAUTHORIZED,
            &format!("bad signed headers: {e}"),
        );
    }

    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_key_id(&sig.key_id))
    {
        let _ = state.social.insert_audit_event(
            "receipt",
            None,
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked keyId"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    let signing_string =
        match build_signing_string(&parts.method, &parts.uri, &parts.headers, &sig.headers) {
            Ok(s) => s,
            Err(e) => {
                return simple(
                    StatusCode::UNAUTHORIZED,
                    &format!("bad signed headers: {e}"),
                )
            }
        };

    let summary = match state
        .key_resolver
        .resolve_actor_summary_for_key_id(&sig.key_id)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            let _ = state
                .social
                .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
            let _ = state.social.insert_audit_event(
                "receipt",
                None,
                Some(&sig.key_id),
                None,
                false,
                Some("401"),
                Some("key resolve failed"),
            );
            return simple(
                StatusCode::UNAUTHORIZED,
                &format!("key resolve failed: {e}"),
            );
        }
    };

    if let Err(e) =
        verify_signature_rsa_sha256(&summary.public_key_pem, &signing_string, &sig.signature)
    {
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_actor(&summary.actor_url), 1);
        let _ = state.social.insert_audit_event(
            "receipt",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("401"),
            Some("signature invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("signature invalid: {e}"));
    }

    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_actor(&summary.actor_url))
    {
        let _ = state.social.insert_audit_event(
            "receipt",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked actor"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    let input: ReceiptReq = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };
    if input.activity_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing activity_id");
    }
    if let Some(actor) = input.actor.as_deref() {
        if actor.trim_end_matches('/') != summary.actor_url.trim_end_matches('/') {
            let _ = state.social.insert_audit_event(
                "receipt",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&input.activity_id),
                false,
                Some("401"),
                Some("actor binding mismatch"),
            );
            return simple(StatusCode::UNAUTHORIZED, "actor binding mismatch");
        }
    }

    let updated = match state
        .queue
        .mark_delivered_by_receipt(&input.activity_id, &summary.actor_url)
        .await
    {
        Ok(n) => n,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let _ = state.social.insert_audit_event(
        "receipt",
        Some(&summary.actor_url),
        Some(&sig.key_id),
        Some(&input.activity_id),
        true,
        Some("200"),
        Some(&format!("updated={updated}")),
    );
    axum::Json(serde_json::json!({ "ok": true, "updated": updated })).into_response()
}

pub(super) async fn send_delivery_receipt_best_effort(
    state: &ApState,
    sender_actor_url: &str,
    activity_id: &str,
) -> anyhow::Result<()> {
    let sender_actor_url = sender_actor_url.trim();
    let activity_id = activity_id.trim();
    if sender_actor_url.is_empty() || activity_id.is_empty() {
        return Ok(());
    }

    let sender_uri: Uri = sender_actor_url.parse()?;
    let Some(scheme) = sender_uri.scheme_str() else {
        return Ok(());
    };
    let Some(auth) = sender_uri.authority() else {
        return Ok(());
    };
    let sender_base = format!("{scheme}://{auth}");
    let receipt_url = format!("{sender_base}/.fedi3/receipt");

    let me = canonical_actor_url(&state.cfg);
    let my_key_id = format!("{me}#main-key");

    let body = serde_json::json!({
        "activity_id": activity_id,
    });
    let body_bytes = serde_json::to_vec(&body).unwrap_or_default();

    // Prefer P2P/WebRTC when available; fall back to HTTPS.
    let actor_info = state
        .delivery
        .resolve_actor_info(sender_actor_url)
        .await
        .ok();
    if let Some(info) = actor_info {
        if let Some(peer_id) = info.p2p_peer_id.as_deref() {
            if !info.p2p_peer_addrs.is_empty() {
                let _ = state
                    .delivery
                    .p2p_add_peer_addrs(peer_id, info.p2p_peer_addrs.clone())
                    .await;
            }
            if state
                .delivery
                .deliver_json_p2p(
                    peer_id,
                    &state.private_key_pem,
                    &my_key_id,
                    &receipt_url,
                    info.hybrid_key.as_deref(),
                    &body_bytes,
                )
                .await
                .is_ok()
            {
                return Ok(());
            }
            if let Some(hybrid_key) = info.hybrid_key.as_deref() {
                if state
                    .delivery
                    .deliver_json_webrtc(
                        sender_actor_url,
                        peer_id,
                        &state.private_key_pem,
                        &my_key_id,
                        &receipt_url,
                        hybrid_key,
                        &body_bytes,
                    )
                    .await
                    .is_ok()
                {
                    return Ok(());
                }
            }
        }
    }

    let _ = state
        .delivery
        .deliver_json(
            &state.private_key_pem,
            &my_key_id,
            &receipt_url,
            &body_bytes,
        )
        .await;
    Ok(())
}

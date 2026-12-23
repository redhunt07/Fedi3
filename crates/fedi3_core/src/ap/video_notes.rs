/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Endpoints that record a video message for the app of this computer.
use super::*;

/// Prepares the recording of a video message and returns the offer for the app.
pub(super) async fn video_note_start_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match state.notes.start().await {
        Ok(offer) => axum::Json(serde_json::json!({"ok": true, "offer": offer})).into_response(),
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct VideoNoteAnswer {
    pub(super) sdp: String,
}

pub(super) async fn video_note_answer_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: VideoNoteAnswer = match live_json_body(state, req, 1024 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match state.notes.answer(input.sdp).await {
        Ok(candidates) => {
            axum::Json(serde_json::json!({"ok": true, "candidates": candidates})).into_response()
        }
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

pub(super) async fn video_note_record_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match state.notes.record().await {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

/// Ends the recording and returns the file, which is kept nowhere else.
pub(super) async fn video_note_finish_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match state.notes.finish().await {
        Ok(Some(video)) => ([(http::header::CONTENT_TYPE, "video/webm")], video).into_response(),
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => simple(StatusCode::CONFLICT, &e.to_string()),
    }
}

pub(super) async fn video_note_cancel_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    state.notes.cancel().await;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! "What I missed" (`/_fedi3/timeline/catchup`): see [`crate::catchup`].
use super::*;
use crate::catchup::{self, Entry, Period};
use std::collections::HashSet;

/// `GET /_fedi3/timeline/catchup`: the posts to find again after the time away.
pub(super) async fn catchup_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let st = state.clone();
    let page = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let now = now_ms();
        let period = st.social.catchup_period(now)?;
        build(&st, period, now)
    })
    .await;
    match page {
        Ok(Ok(page)) => axum::Json(page).into_response(),
        Ok(Err(e)) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        Err(e) => simple(StatusCode::INTERNAL_SERVER_ERROR, &format!("catch-up: {e}")),
    }
}

/// `POST /_fedi3/timeline/catchup/seen`: read, or not wanted.
pub(super) fn catchup_seen(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match state.social.close_catchup(now_ms()) {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

fn build(state: &ApState, period: Period, now: i64) -> anyhow::Result<Value> {
    let mut page = serde_json::json!({
        "since": period.since_ms,
        "until": period.until_ms,
        "quiet": [],
        "shared": [],
    });
    if period.since_ms >= period.until_ms {
        return Ok(page);
    }
    let hidden = crate::moderation::Hidden::load(state);
    let me = [local_actor(state), canonical_actor_url(&state.cfg)];
    let mut entries: Vec<Entry> = Vec::new();
    let mut raw: Vec<Vec<u8>> = Vec::new();
    for row in state.social.list_followed_between(period)? {
        let Ok(activity) = serde_json::from_slice::<Value>(&row.activity_json) else {
            continue;
        };
        let (Some(object_id), Some(actor)) = (
            activity_object_ref_id(&activity),
            activity_actor(&activity).or(row.actor_id.as_deref()),
        ) else {
            continue;
        };
        if is_visual_post(&activity) || hidden.activity(&activity) {
            continue;
        }
        let object = &activity["object"];
        let author = activity_actor(object).or(object["attributedTo"].as_str());
        let boost = activity["type"].as_str() == Some("Announce");
        // A boost of the reader's own post is in the notifications.
        if boost && author.is_some_and(|a| me.iter().any(|m| m == a.trim_end_matches('/'))) {
            continue;
        }
        entries.push(Entry {
            object_id,
            actor: actor.trim_end_matches('/').to_string(),
            at_ms: row.created_at_ms,
            boost,
            reply: object["inReplyTo"].as_str().is_some_and(|r| !r.is_empty()),
        });
        raw.push(row.activity_json);
    }

    let authors: HashSet<String> = entries
        .iter()
        .filter(|e| !e.boost && !e.reply)
        .map(|e| e.actor.clone())
        .collect();
    let quiet = state.social.quiet_accounts(&authors, now)?;
    let picked = catchup::pick(&entries, &quiet);

    // Hydrated and checked again as any timeline: a post deleted meanwhile is left out.
    let take = |indexes: Vec<usize>| -> Vec<Value> {
        timeline_values(state, indexes.iter().map(|i| raw[*i].clone()).collect())
    };
    page["quiet"] = take(picked.quiet).into();
    let mut shared = take(picked.shared.iter().map(|(index, _)| *index).collect());
    for item in &mut shared {
        let others = activity_object_ref_id(item).and_then(|id| {
            picked
                .shared
                .iter()
                .find(|(index, _)| entries[*index].object_id == id)
                .map(|(_, others)| others)
        });
        if let Some(others) = others {
            item["fedi3BoostedBy"] = serde_json::json!(others);
        }
    }
    // A boost whose post never arrived has nothing to show.
    shared.retain(|item| item["object"].is_object());
    page["shared"] = shared.into();
    Ok(page)
}

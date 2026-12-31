/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Views of stories and reels.
//!
//! The device that watches one tells its author with a signed `View`, sent to nobody else.
//! The author sees who watched a story. Of a reel only the number is kept and published.
use super::*;
use crate::social_db::ReactionTotals;

const TYPE: &str = "View";
/// Posts named by one activity.
pub(crate) const MAX_BATCH: usize = 100;
/// Added to the posts given to the app.
const COUNT: &str = "fedi3ViewCount";
/// The author can still read who watched a story, and late views still count, for this
/// long after it expired.
pub(crate) const AFTER_EXPIRY_MS: i64 = 24 * 60 * 60 * 1000;
/// A total younger than this is not asked again.
const FRESH_MS: i64 = 30_000;

fn kind(object: &Value) -> &str {
    object["fedi3MediaKind"].as_str().unwrap_or("")
}

fn stored(state: &ApState, id: &str) -> Option<Value> {
    if state.social.is_object_deleted(id).unwrap_or(true) {
        return None;
    }
    let bytes = state.social.get_object_json(id).ok().flatten()?;
    serde_json::from_slice(&bytes).ok()
}

fn is_me(state: &ApState, actor: &str) -> bool {
    same_actor(actor, &canonical_actor_url(&state.cfg)) || same_actor(actor, &local_actor(state))
}

fn is_own(state: &ApState, object: &Value) -> bool {
    object_author(object).is_some_and(|author| is_me(state, author))
}

/// What is stored of a viewer. The author never needs to know who watched a reel: a digest
/// is enough to count each person once.
fn viewer_key(kind: &str, object_id: &str, actor: &str) -> String {
    let actor = actor.trim_end_matches('/');
    if kind == "story" {
        return actor.to_string();
    }
    let digest = fedi3_protocol::receipts::sha256(format!("{object_id}\n{actor}").as_bytes());
    format!("viewer:{digest}")
}

/// Counts the views another account says it gave to posts of this one.
pub(super) fn receive_views(state: &ApState, activity: &Value) -> anyhow::Result<()> {
    let actor = activity_actor(activity).unwrap_or("");
    if actor.is_empty() || is_me(state, actor) {
        return Ok(());
    }
    let ids: Vec<&str> = match &activity["object"] {
        Value::Array(ids) => ids.iter().filter_map(Value::as_str).collect(),
        id => id.as_str().into_iter().collect(),
    };
    let now = now_ms();
    for id in ids.into_iter().take(MAX_BATCH) {
        let Some(object) = stored(state, id) else {
            continue;
        };
        let kind = kind(&object);
        let countable = match kind {
            "reel" => true,
            "story" => parse_time(object.get("expiresAt"))
                .is_some_and(|expires| expires + AFTER_EXPIRY_MS > now),
            _ => false,
        };
        if !countable || !is_own(state, &object) || !object_visible_to(state, &object, Some(actor))
        {
            continue;
        }
        // It can arrive long after, when this device was off.
        let published = parse_time(object.get("published")).unwrap_or(0).min(now);
        let at = parse_time(activity.get("published"))
            .unwrap_or(now)
            .clamp(published, now);
        if state
            .social
            .record_view(id, &viewer_key(kind, id, actor), at)?
        {
            let _ = state
                .ui_events
                .send(UiEvent::new("post_views", None, Some(id.to_string())));
        }
    }
    Ok(())
}

/// Tells the authors what was watched on this device.
pub(crate) async fn send_views(state: &ApState) -> anyhow::Result<()> {
    loop {
        let due = state.social.views_due(MAX_BATCH)?;
        if due.is_empty() {
            return Ok(());
        }
        let mut by_author: std::collections::BTreeMap<String, Vec<&str>> = Default::default();
        for id in &due {
            let Some(object) = stored(state, id) else {
                continue;
            };
            if !matches!(kind(&object), "story" | "reel") || is_own(state, &object) {
                continue;
            }
            if let Some(author) = object_author(&object) {
                by_author.entry(author.to_string()).or_default().push(id);
            }
        }
        let me = canonical_actor_url(&state.cfg);
        for (author, ids) in by_author {
            let mut activity = serde_json::json!({
                "id": state.social.new_activity_id(&me),
                "type": TYPE,
                "actor": me,
                "object": ids,
                "to": [author],
                "published": ms_to_rfc3339(now_ms()),
            });
            add_context(&mut activity);
            let bytes = serde_json::to_vec(&activity)?;
            state.queue.enqueue_activity(bytes, vec![author]).await?;
        }
        state.social.views_sent(&due)?;
    }
}

/// Views of a reel as this device knows them.
pub(super) fn reel_views(state: &ApState, object: &Value) -> Option<u64> {
    if kind(object) != "reel" {
        return None;
    }
    let id = object["id"].as_str()?;
    if is_own(state, object) {
        return state.social.view_count(id).ok();
    }
    let known = state.social.declared_totals(&[id.to_string()]).ok()?;
    known.get(id).map(|(totals, _)| totals.views)
}

/// Adds the number of views to a reel shown by the app.
pub(super) fn show_views(state: &ApState, object: &mut Value) {
    if let Some(views) = reel_views(state, object) {
        object[COUNT] = views.into();
    }
}

/// The number of views of a post and, for a story of this account, who watched it.
pub(super) async fn views_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let id = query_text(parts.uri.query().unwrap_or(""), "object").unwrap_or_default();
    let Some(object) = stored(state, &id) else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    match (kind(&object), is_own(state, &object)) {
        ("story", true) => match state.social.story_viewers(&id) {
            Ok(viewers) => {
                let viewers: Vec<_> = viewers
                    .into_iter()
                    .filter(|viewer| !is_me(state, &viewer.actor_id))
                    .map(|viewer| {
                        serde_json::json!({
                            "actor": viewer.actor_id,
                            "viewed_at_ms": viewer.viewed_at_ms,
                            "liked": viewer.liked,
                        })
                    })
                    .collect();
                axum::Json(serde_json::json!({"count": viewers.len(), "viewers": viewers}))
                    .into_response()
            }
            Err(e) => simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        },
        ("reel", own) => {
            if !own {
                refresh_views(state, &id).await;
            }
            let count = reel_views(state, &object).unwrap_or(0);
            axum::Json(serde_json::json!({"count": count})).into_response()
        }
        // Only its author knows about a story.
        _ => simple(StatusCode::NOT_FOUND, "no views"),
    }
}

/// Asks the author of a reel for its totals, unless they are recent.
async fn refresh_views(state: &ApState, id: &str) {
    let known: Option<(ReactionTotals, i64)> = state
        .social
        .declared_totals(&[id.to_string()])
        .ok()
        .and_then(|known| known.get(id).copied());
    if state.post_delivery_mode == PostDeliveryMode::P2pOnly
        || known.is_some_and(|(_, at)| at > now_ms() - FRESH_MS)
    {
        return;
    }
    let totals = fetch_totals(state, id).await;
    if let Err(e) = state.social.store_declared_totals(id, totals) {
        warn!("views of a reel not stored: {e:#}");
    }
}

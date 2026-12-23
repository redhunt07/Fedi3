/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Stories, reels and live announcements.
use super::*;

/// Validate visual publication after uploaded media IDs have been expanded.
/// Desktop receives the same object format but cannot publish it locally.
pub(super) fn prepare_visual_post(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    now: i64,
    mobile: bool,
) -> Result<(), (StatusCode, &'static str)> {
    let Some(kind) = obj.get("fedi3MediaKind") else {
        return Ok(());
    };
    if kind.as_str() == Some("live") {
        return prepare_live_post(obj, now);
    }
    // Desktop publishes stories only to keep the recording of its own live.
    if !mobile && !obj.contains_key("fedi3LiveReplay") {
        return Err((StatusCode::FORBIDDEN, "visual publishing is mobile only"));
    }
    let kind = kind.as_str().unwrap_or("").to_owned();
    if !matches!(kind.as_str(), "story" | "reel")
        || obj.get("type").and_then(|v| v.as_str()) != Some("Note")
    {
        return Err((StatusCode::BAD_REQUEST, "invalid visual media kind"));
    }
    let valid = obj
        .get("attachment")
        .and_then(|v| v.as_array())
        .is_some_and(|files| {
            files.len() == 1
                && files[0]
                    .get("url")
                    .and_then(|v| v.as_str())
                    .is_some_and(|url| url.starts_with("https://") || url.starts_with("http://"))
                && files[0]
                    .get("mediaType")
                    .and_then(|v| v.as_str())
                    .is_some_and(|mime| {
                        mime.starts_with("video/")
                            || (kind == "story" && mime.starts_with("image/"))
                    })
        });
    if !valid {
        return Err((StatusCode::BAD_REQUEST, "invalid visual attachment"));
    }
    if let Some(published) = ms_to_rfc3339(now) {
        obj.insert("published".into(), serde_json::Value::String(published));
    }
    obj.remove("expiresAt");
    if kind == "story" {
        if let Some(expires) = ms_to_rfc3339(now + 86_400_000) {
            obj.insert("expiresAt".into(), serde_json::Value::String(expires));
        }
    }
    Ok(())
}

/// Live announcements: a Note without media that names the live id. Desktop
/// can broadcast too (webcam), and the announcement expires on its own in case
/// the broadcaster disappears without deleting it.
pub(super) fn prepare_live_post(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    now: i64,
) -> Result<(), (StatusCode, &'static str)> {
    let live_id_ok = obj
        .get("fedi3LiveId")
        .and_then(|v| v.as_str())
        .is_some_and(|id| id.starts_with("urn:fedi3:live:") && id.len() <= 128);
    if !live_id_ok || obj.get("type").and_then(|v| v.as_str()) != Some("Note") {
        return Err((StatusCode::BAD_REQUEST, "invalid live announcement"));
    }
    if obj
        .get("attachment")
        .and_then(|v| v.as_array())
        .is_some_and(|files| !files.is_empty())
    {
        return Err((StatusCode::BAD_REQUEST, "invalid live announcement"));
    }
    obj.remove("attachment");
    if let Some(published) = ms_to_rfc3339(now) {
        obj.insert("published".into(), serde_json::Value::String(published));
    }
    if let Some(expires) = ms_to_rfc3339(now + LIVE_ANNOUNCEMENT_TTL_MS) {
        obj.insert("expiresAt".into(), serde_json::Value::String(expires));
    }
    Ok(())
}

/// A live announcement disappears from the tray after this long.
pub(super) const LIVE_ANNOUNCEMENT_TTL_MS: i64 = 4 * 3_600_000;

#[test]
fn live_announcement_policy() {
    let mut live = serde_json::json!({"type":"Note","fedi3MediaKind":"live",
        "fedi3LiveId":"urn:fedi3:live:abc"});
    let obj = live.as_object_mut().unwrap();
    prepare_visual_post(obj, 1_700_000_000_000, false).unwrap();
    assert_eq!(
        obj["expiresAt"],
        ms_to_rfc3339(1_700_000_000_000 + LIVE_ANNOUNCEMENT_TTL_MS).unwrap()
    );
    assert!(!visual_story_expired(&serde_json::json!({
        "fedi3MediaKind":"live","expiresAt":"2999-01-01T00:00:00Z"
    })));
    assert!(visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"live"})
    ));
    let mut bad = serde_json::json!({"type":"Note","fedi3MediaKind":"live",
        "fedi3LiveId":"https://evil.example/x"});
    assert!(prepare_visual_post(bad.as_object_mut().unwrap(), 0, true).is_err());
}

#[test]
fn visual_creation_policy_is_enforced_in_core() {
    let mut story = serde_json::json!({"type":"Note","fedi3MediaKind":"story",
        "expiresAt":"2999-01-01T00:00:00Z",
        "attachment":[{"mediaType":"image/jpeg","url":"https://example.test/photo.jpg"}]});
    let obj = story.as_object_mut().unwrap();
    assert_eq!(
        prepare_visual_post(obj, 1_700_000_000_000, false)
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    prepare_visual_post(obj, 1_700_000_000_000, true).unwrap();
    assert_eq!(obj["expiresAt"], ms_to_rfc3339(1_700_086_400_000).unwrap());
    obj.insert("fedi3MediaKind".into(), serde_json::json!("reel"));
    assert_eq!(
        prepare_visual_post(obj, 1_700_000_000_000, true)
            .unwrap_err()
            .0,
        StatusCode::BAD_REQUEST
    );
    obj["attachment"][0]["mediaType"] = serde_json::json!("video/mp4");
    prepare_visual_post(obj, 1_700_000_000_000, true).unwrap();
    assert!(!obj.contains_key("expiresAt"));
}

pub(super) fn visual_story_expired(object: &serde_json::Value) -> bool {
    if !matches!(
        object.get("fedi3MediaKind").and_then(|v| v.as_str()),
        Some("story" | "live")
    ) {
        return false;
    }
    let expires = object
        .get("expiresAt")
        .and_then(|v| v.as_str())
        .and_then(|v| {
            time::OffsetDateTime::parse(v, &time::format_description::well_known::Rfc3339).ok()
        });
    expires.is_none_or(|v| v <= time::OffsetDateTime::now_utc())
}

#[test]
fn visual_story_requires_a_future_expiry() {
    assert!(visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"story"})
    ));
    assert!(visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"story","expiresAt":"2000-01-01T00:00:00Z"})
    ));
    assert!(!visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"story","expiresAt":"2999-01-01T00:00:00Z"})
    ));
    assert!(!visual_story_expired(
        &serde_json::json!({"fedi3MediaKind":"reel"})
    ));
}

/// Live id of an announcement made by this account.
pub(super) fn own_live_id(state: &ApState, activity: &Value) -> Option<String> {
    let actor = activity.get("actor").and_then(Value::as_str)?;
    if actor != canonical_actor_url(&state.cfg) && actor != local_actor(state) {
        return None;
    }
    activity["object"]["fedi3LiveId"]
        .as_str()
        .map(str::to_string)
}

/// Deletes this account's announcement of `live_id`, for its followers and
/// its other devices too.
pub(crate) async fn retract_live_announcement(state: &ApState, live_id: &str) {
    let Ok(page) = state.social.list_visual_feed("live", 100, None) else {
        return;
    };
    for item in page.items {
        let Ok(create) = serde_json::from_slice::<Value>(&item.activity_json) else {
            continue;
        };
        if own_live_id(state, &create).as_deref() != Some(live_id) {
            continue;
        }
        let object = &create["object"];
        let audience = |key: &str| create.get(key).or_else(|| object.get(key)).cloned();
        let mut delete = serde_json::json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "type": "Delete",
            "object": {
                "id": object["id"],
                "type": "Tombstone",
                "formerType": "Note",
                "deleted": ms_to_rfc3339(now_ms()),
            },
        });
        for key in ["to", "cc"] {
            if let Some(value) = audience(key) {
                delete[key] = value;
            }
        }
        let request = Request::builder()
            .method("POST")
            .uri(format!("/users/{}/outbox", state.cfg.username))
            .header("X-Fedi3-Internal", state.internal_token.as_str())
            .header(header::CONTENT_TYPE, "application/activity+json")
            .body(Body::from(delete.to_string()));
        let Ok(request) = request else { continue };
        let status = outbox_post(state, request).await.status();
        if !status.is_success() {
            tracing::warn!(live = %live_id, %status, "live announcement not removed");
        }
    }
}

pub(super) async fn timeline_visual(
    state: &ApState,
    req: Request<Body>,
    kind: &str,
) -> Response<Body> {
    let (parts, _) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query
        .split('&')
        .find_map(|p| p.strip_prefix("limit="))
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(30)
        .clamp(1, 100);
    let cursor_value = query
        .split('&')
        .find_map(|p| p.strip_prefix("cursor="))
        .map(url_decode);
    let cursor = if let Some(value) = cursor_value.as_deref() {
        let Some((ms, id)) = value.split_once(':') else {
            return simple(StatusCode::BAD_REQUEST, "invalid visual cursor");
        };
        let Ok(ms) = ms.parse::<i64>() else {
            return simple(StatusCode::BAD_REQUEST, "invalid visual cursor");
        };
        Some((ms, id))
    } else {
        None
    };
    let page = match state.social.list_visual_feed(kind, limit, cursor) {
        Ok(page) => page,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let mut items: Vec<_> = timeline_values(
        state,
        page.items
            .into_iter()
            .map(|item| item.activity_json)
            .collect(),
    )
    .into_iter()
    .filter(|activity| {
        activity.get("object").is_some_and(|obj| {
            obj.get("fedi3MediaKind").and_then(|v| v.as_str()) == Some(kind)
                && !visual_story_expired(obj)
        })
    })
    .collect();
    if kind == "live" {
        // The account's own live is shown while one of its devices reports it
        // running. An announcement whose broadcaster vanished is only hidden:
        // the device that made it retracts it when it is back.
        let hosting = state.live.hosting_id().await;
        items.retain_mut(|activity| {
            let Some(live_id) = own_live_id(state, activity) else {
                return true;
            };
            let here = hosting.as_deref() == Some(live_id.as_str());
            activity["object"]["fedi3LiveHere"] = here.into();
            here || state.devices.remote_live(&live_id)
        });
    }
    axum::Json(serde_json::json!({"items": items, "next": page.next})).into_response()
}

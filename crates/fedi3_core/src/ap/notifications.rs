/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reactions and notifications.
use super::*;

pub(super) async fn reactions_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let object_id = query_text(query, "object").unwrap_or_default();
    if object_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing object");
    }
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);

    let rows = match state.social.list_reaction_counts(&object_id, limit) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(ty, content, count)| serde_json::json!({ "type": ty, "content": content, "count": count }))
        .collect();
    axum::Json(serde_json::json!({ "object": object_id, "items": items })).into_response()
}

pub(super) async fn reactions_me_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let object_id = query_text(query, "object").unwrap_or_default();
    if object_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing object");
    }

    let me = canonical_actor_url(&state.cfg);

    let rows = match state
        .social
        .list_reactions_for_actor_object(&me, &object_id, 100)
    {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };

    let mut like_id: Option<String> = None;
    let mut announce_id: Option<String> = None;
    let mut emojis: Vec<serde_json::Value> = Vec::new();
    for (rid, ty, content) in rows {
        match ty.as_str() {
            "Like" => {
                if like_id.is_none() {
                    like_id = Some(rid);
                }
            }
            "Announce" => {
                if announce_id.is_none() {
                    announce_id = Some(rid);
                }
            }
            "EmojiReact" => {
                let c = content.unwrap_or_default();
                if c.trim().is_empty() {
                    continue;
                }
                emojis.push(serde_json::json!({ "id": rid, "content": c }));
            }
            _ => {}
        }
    }

    axum::Json(serde_json::json!({
      "object": object_id,
      "like": like_id,
      "announce": announce_id,
      "emojis": emojis,
    }))
    .into_response()
}

pub(super) async fn reactions_actors_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let object_id = query_text(query, "object").unwrap_or_default();
    if object_id.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing object");
    }
    let ty = query_text(query, "type").unwrap_or_default();
    if ty.trim().is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing type");
    }
    let content = query_text(query, "content");
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);

    let rows = match state.social.list_reaction_actors_for_object(
        &object_id,
        &ty,
        content.as_deref(),
        limit,
    ) {
        Ok(v) => v,
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    };
    axum::Json(serde_json::json!({
      "object": object_id,
      "type": ty,
      "content": content,
      "items": rows,
    }))
    .into_response()
}

/// Reads of the inbox for one page of notifications.
const MAX_EMPTY_READS: usize = 10;

pub(super) async fn notifications_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");

    let me_actor = canonical_actor_url(&state.cfg);
    let my_handle = format!("@{}@{}", state.cfg.username, state.cfg.domain);

    let mut items = Vec::<serde_json::Value>::new();
    let mut cache: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    let hidden = crate::moderation::Hidden::load(state);
    let mut next = None;
    let mut before = cursor;
    // Replies and boosts between other people are read and left out: when they are all
    // there is, the notifications are further back.
    for _ in 0..MAX_EMPTY_READS {
        let page = match state.social.list_inbox_notifications(
            &state.cfg.username,
            limit.saturating_mul(3),
            before,
        ) {
            Ok(p) => p,
            Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
        };
        next = page.next;
        let mut read_until = None;
        for (raw, ts) in page.items {
            if items.len() as u32 >= limit {
                // The rest of what was read belongs to the next page.
                next = read_until;
                break;
            }
            read_until = Some(ts.to_string());
            if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&raw) {
                // The post a boost or a like is about is looked for, perhaps on another
                // server, only when it is of this account.
                if v.get("type").and_then(Value::as_str) != Some("Create")
                    && !is_notification(state, &v, &me_actor, &my_handle)
                {
                    continue;
                }
                hydrate_activity(state, &mut v, &mut cache);
                if let Some(ty) = v.get("type").and_then(|v| v.as_str()) {
                    if ty == "Create" || ty == "Announce" {
                        if let Some(serde_json::Value::String(obj_ref)) = v.get("object") {
                            if let Some(obj) = resolve_activity_ref(state, obj_ref).await {
                                if let Some(map) = v.as_object_mut() {
                                    map.insert("object".to_string(), obj);
                                }
                            }
                        }
                    }
                }
                if is_notification(state, &v, &me_actor, &my_handle) && !hidden.activity(&v) {
                    items.push(serde_json::json!({ "ts": ts, "activity": v }));
                }
            }
        }
        before = next.as_deref().and_then(|ts| ts.parse().ok());
        if !items.is_empty() || before.is_none() {
            break;
        }
    }

    axum::Json(serde_json::json!({
      "items": items,
      "next": next,
    }))
    .into_response()
}

pub(crate) fn is_notification(
    state: &ApState,
    activity: &Value,
    me_actor: &str,
    my_handle: &str,
) -> bool {
    // A quote of an own post is told like a reply, unless the post refuses it.
    quotes_own_post(state, activity)
        || notification_for_account(activity, me_actor, my_handle, |object| {
            let id = object
                .as_str()
                .or_else(|| object.get("id").and_then(Value::as_str))
                .unwrap_or("");
            if id.is_empty() {
                return false;
            }
            let record = state.social.connect().ok().and_then(|c| {
                c.query_row(
                    "SELECT actor_id,object_json FROM objects WHERE object_id=?1",
                    [id],
                    |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Vec<u8>>(1)?)),
                )
                .ok()
            });
            record.is_some_and(|(actor, raw)| {
                actor.as_deref() == Some(me_actor)
                    || serde_json::from_slice::<Value>(&raw)
                        .ok()
                        .is_some_and(|v| value_has_actor(v.get("attributedTo"), me_actor))
            })
        })
}

pub(super) fn value_has_actor(value: Option<&Value>, actor: &str) -> bool {
    match value {
        Some(Value::String(s)) => s == actor,
        Some(Value::Array(list)) => list.iter().any(|v| value_has_actor(Some(v), actor)),
        Some(Value::Object(map)) => map.get("id").and_then(Value::as_str) == Some(actor),
        _ => false,
    }
}

pub(super) fn notification_for_account(
    activity: &Value,
    me_actor: &str,
    my_handle: &str,
    owns: impl Fn(&Value) -> bool,
) -> bool {
    if value_has_actor(activity.get("actor"), me_actor) {
        return false;
    }
    let object = activity.get("object").unwrap_or(&Value::Null);
    match activity.get("type").and_then(Value::as_str).unwrap_or("") {
        "Follow" => value_has_actor(Some(object), me_actor),
        "Accept" | "Reject" => {
            value_has_actor(object.get("actor"), me_actor)
                || value_has_actor(activity.get("to"), me_actor)
        }
        "Like" | "EmojiReact" | "Announce" => owns(object),
        "Create"
            if object
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(is_post_type) =>
        {
            if object.get("inReplyTo").is_some_and(&owns) {
                return true;
            }
            object
                .get("tag")
                .and_then(Value::as_array)
                .is_some_and(|tags| {
                    tags.iter().any(|tag| {
                        tag.get("type").and_then(Value::as_str) == Some("Mention")
                            && (value_has_actor(tag.get("href"), me_actor)
                                || tag.get("name").and_then(Value::as_str) == Some(my_handle))
                    })
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod notification_policy_tests {
    use super::*;
    #[test]
    fn personal_notifications_exclude_other_peoples_reactions_and_replies() {
        let me = "https://me.example/users/alice";
        let other = "https://other.example/users/alice";
        let owns = |v: &Value| v.as_str() == Some("https://me.example/objects/owned");
        for kind in ["Like", "Announce", "EmojiReact"] {
            assert!(!notification_for_account(
                &serde_json::json!({"type":kind,"actor":other,"object":"https://else.example/users/bob/objects/post","to":[me]}),
                me,
                "@alice@me.example",
                owns
            ));
            assert!(notification_for_account(
                &serde_json::json!({"type":kind,"actor":other,"object":"https://me.example/objects/owned"}),
                me,
                "@alice@me.example",
                owns
            ));
        }
        assert!(!notification_for_account(
            &serde_json::json!({"type":"Follow","actor":other,"object":"https://else.example/users/bob"}),
            me,
            "@alice@me.example",
            owns
        ));
        assert!(notification_for_account(
            &serde_json::json!({"type":"Follow","actor":other,"object":me}),
            me,
            "@alice@me.example",
            owns
        ));
        assert!(!notification_for_account(
            &serde_json::json!({"type":"Create","actor":other,"object":{"type":"Note","inReplyTo":"https://else.example/users/bob/objects/post"}}),
            me,
            "@alice@me.example",
            owns
        ));
        assert!(notification_for_account(
            &serde_json::json!({"type":"Create","actor":other,"object":{"type":"Note","tag":[{"type":"Mention","href":me}]}}),
            me,
            "@alice@me.example",
            owns
        ));
    }
}

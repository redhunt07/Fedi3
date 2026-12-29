/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Followed hashtags and lists of accounts: their settings and their timelines.
//!
//! Both timelines are in order of time and hold what the user asked for, nothing
//! else: they are never ordered or filled from what the user reads.
use super::*;
use crate::social_db::{normalize_tag, MAX_LIST_TITLE_CHARS};

const MAX_BODY_BYTES: usize = 16 * 1024;

fn json_error(status: StatusCode, error: &str) -> Response<Body> {
    (status, axum::Json(serde_json::json!({ "error": error }))).into_response()
}

pub(super) fn db_error(error: anyhow::Error) -> Response<Body> {
    simple(StatusCode::BAD_GATEWAY, &format!("db error: {error}"))
}

/// The body of an authenticated request of the app.
pub(super) async fn internal_json<T: serde::de::DeserializeOwned>(
    state: &ApState,
    req: Request<Body>,
) -> std::result::Result<T, Response<Body>> {
    internal_json_within(state, req, MAX_BODY_BYTES).await
}

/// Like [`internal_json`], for a request that may carry a file.
pub(super) async fn internal_json_within<T: serde::de::DeserializeOwned>(
    state: &ApState,
    req: Request<Body>,
    max_bytes: usize,
) -> std::result::Result<T, Response<Body>> {
    let (parts, body) = req.into_parts();
    require_internal(state, &parts.headers)?;
    let bytes = axum::body::to_bytes(body, max_bytes)
        .await
        .map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid body"))?;
    serde_json::from_slice(&bytes).map_err(|_| simple(StatusCode::BAD_REQUEST, "invalid json"))
}

/// Tells the open screens that the tabs changed.
fn changed(state: &ApState) -> Response<Body> {
    let _ = state.ui_events.send(UiEvent::new("feeds", None, None));
    axum::Json(serde_json::json!({ "ok": true })).into_response()
}

/// A title as it is shown: one line, without spaces around it.
fn list_title(input: &str) -> Option<String> {
    let title = input.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty() && title.chars().count() <= MAX_LIST_TITLE_CHARS).then_some(title)
}

/// `GET /_fedi3/feeds[?actor=]`: followed hashtags and lists. With `actor`, each
/// list also says whether it holds that account.
pub(super) fn feeds_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let actor = query_text(req.uri().query().unwrap_or(""), "actor");
    let load = || -> anyhow::Result<serde_json::Value> {
        let holding = match actor.as_deref() {
            Some(actor) => Some(state.social.lists_of_actor(actor)?),
            None => None,
        };
        let lists: Vec<_> = state
            .social
            .list_actor_lists()?
            .into_iter()
            .map(|list| {
                let mut item = serde_json::json!({
                    "id": list.id, "title": list.title, "members": list.members,
                });
                if let Some(holding) = &holding {
                    item["member"] = holding.contains(&list.id).into();
                }
                item
            })
            .collect();
        Ok(serde_json::json!({
            "tags": state.social.list_followed_tags()?,
            "lists": lists,
        }))
    };
    match load() {
        Ok(body) => axum::Json(body).into_response(),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize)]
struct TagRequest {
    tag: String,
    followed: bool,
}

/// `POST /_fedi3/feeds/tags`: follows a hashtag or stops following it.
pub(super) async fn feeds_tags_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: TagRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let Some(tag) = normalize_tag(&request.tag) else {
        return json_error(StatusCode::BAD_REQUEST, "invalid_tag");
    };
    match state.social.set_tag_followed(&tag, request.followed) {
        Ok(true) => changed(state),
        Ok(false) => json_error(StatusCode::CONFLICT, "too_many_tags"),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize)]
struct ListRequest {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    delete: bool,
}

/// `POST /_fedi3/feeds/lists`: creates a list (`title`), renames it (`id` and
/// `title`) or deletes it (`id` and `delete`).
pub(super) async fn feeds_lists_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: ListRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let id = request
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let (Some(id), true) = (id, request.delete) {
        return match state.social.delete_actor_list(id) {
            Ok(()) => changed(state),
            Err(e) => db_error(e),
        };
    }
    let Some(title) = request.title.as_deref().and_then(list_title) else {
        return json_error(StatusCode::BAD_REQUEST, "invalid_title");
    };
    match id {
        Some(id) => match state.social.rename_actor_list(id, &title) {
            Ok(true) => changed(state),
            Ok(false) => json_error(StatusCode::NOT_FOUND, "unknown_list"),
            Err(e) => db_error(e),
        },
        None => match state.social.create_actor_list(&title) {
            Ok(Some(id)) => {
                let _ = state.ui_events.send(UiEvent::new("feeds", None, None));
                axum::Json(serde_json::json!({ "ok": true, "id": id })).into_response()
            }
            Ok(None) => json_error(StatusCode::CONFLICT, "too_many_lists"),
            Err(e) => db_error(e),
        },
    }
}

/// `GET /_fedi3/feeds/lists/members?id=`: the accounts of a list.
pub(super) fn feeds_list_members_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let id = query_text(req.uri().query().unwrap_or(""), "id").unwrap_or_default();
    match state.social.list_members(id.trim()) {
        Ok(actors) => axum::Json(serde_json::json!({ "actors": actors })).into_response(),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize)]
struct MemberRequest {
    id: String,
    actor: String,
    member: bool,
}

/// `POST /_fedi3/feeds/lists/members`: adds an account to a list or takes it out.
pub(super) async fn feeds_list_members_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: MemberRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let actor = request.actor.trim().trim_end_matches('/');
    let own = same_actor(actor, &canonical_actor_url(&state.cfg));
    if !(actor.starts_with("https://") || actor.starts_with("http://")) || own {
        return json_error(StatusCode::BAD_REQUEST, "invalid_actor");
    }
    match state
        .social
        .set_list_member(request.id.trim(), actor, request.member)
    {
        Ok(true) => {
            if request.member {
                read_unfollowed_member(state, actor);
            }
            changed(state)
        }
        Ok(false) => json_error(StatusCode::CONFLICT, "list_full_or_unknown"),
        Err(e) => db_error(e),
    }
}

/// Nobody delivers here the posts of an account that is not followed: its latest
/// ones are read from its server now, the next ones with the periodic pull.
fn read_unfollowed_member(state: &ApState, actor: &str) {
    let followed = state
        .social
        .list_unfollowed_list_members()
        .is_ok_and(|unfollowed| !unfollowed.iter().any(|a| a == actor));
    if followed {
        return;
    }
    let (state, actor) = (state.clone(), actor.to_string());
    tokio::spawn(async move {
        if let Err(e) = crate::legacy_sync::pull_actor(&state, &actor).await {
            debug!("posts of list member {actor} not read: {e:#}");
            return;
        }
        let _ = state.ui_events.send(UiEvent::new("timeline", None, None));
    });
}

/// `GET /_fedi3/timeline/list?id=`: posts and boosts of the accounts of a list.
pub(super) async fn timeline_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let id = query_text(query, "id").unwrap_or_default();
    let limit = query_number::<u32>(query, "limit").unwrap_or(50).min(200);
    let cursor = query_number::<i64>(query, "cursor");
    let page = match state.social.list_feed_of_list(id.trim(), limit, cursor) {
        Ok(page) => page,
        Err(e) => return db_error(e),
    };
    let raw = page.items.into_iter().map(|it| it.activity_json).collect();
    let items = post_values(state, raw);
    axum::Json(serde_json::json!({
        "total": items.len(),
        "items": items,
        "next": page.next,
    }))
    .into_response()
}

/// Where the next page of a hashtag starts: on this device and on the relay.
/// Each side is absent once it has nothing older.
#[derive(Debug, Default, PartialEq, Eq)]
struct TagCursor {
    local: Option<i64>,
    relay: Option<i64>,
}

impl TagCursor {
    fn parse(text: &str) -> Option<Self> {
        let mut cursor = Self::default();
        for part in text.split(',') {
            let (side, value) = part.split_at_checked(1)?;
            let value = value.parse().ok()?;
            match side {
                "l" => cursor.local = Some(value),
                "r" => cursor.relay = Some(value),
                _ => return None,
            }
        }
        Some(cursor)
    }

    fn text(&self) -> Option<String> {
        let parts: Vec<String> = [("l", self.local), ("r", self.relay)]
            .into_iter()
            .filter_map(|(side, value)| Some(format!("{side}{}", value?)))
            .collect();
        (!parts.is_empty()).then(|| parts.join(","))
    }
}

/// `GET /_fedi3/timeline/tag?tag=`: public posts with a hashtag, the ones stored here
/// and, unless `net=0`, the ones the relay knows.
pub(super) async fn timeline_tag(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let query = parts.uri.query().unwrap_or("");
    let Some(tag) = query_text(query, "tag").as_deref().and_then(normalize_tag) else {
        return simple(StatusCode::BAD_REQUEST, "invalid tag");
    };
    let limit = query_number::<u32>(query, "limit").unwrap_or(30).min(100);
    let network = query_param(query, "net") != Some("0");
    let first = query_text(query, "cursor").filter(|c| !c.is_empty());
    let cursor = match first.as_deref().map(TagCursor::parse) {
        Some(Some(cursor)) => cursor,
        Some(None) => return simple(StatusCode::BAD_REQUEST, "invalid cursor"),
        None => TagCursor::default(),
    };
    let first = first.is_none();
    let mut next = TagCursor::default();
    let mut notes = Vec::new();

    if first || cursor.local.is_some() {
        let page = match state.social.list_feed_of_tag(&tag, limit, cursor.local) {
            Ok(page) => page,
            Err(e) => return db_error(e),
        };
        next.local = page.next.and_then(|n| n.parse().ok());
        notes.extend(
            page.items
                .iter()
                .filter_map(|row| {
                    serde_json::from_slice::<serde_json::Value>(&row.object_json).ok()
                })
                // A private post that carries the hashtag stays in its conversation.
                .filter(is_public_activity),
        );
    }
    if network && (first || cursor.relay.is_some()) {
        // Best-effort: without the relay the tab shows what this device holds.
        let wanted = fedi3_protocol::search::SearchQuery {
            tags: vec![tag.clone()],
            ..Default::default()
        };
        let typed = format!("#{tag}");
        if let Ok(Some(page)) =
            relay_search_notes(state, &typed, &wanted, limit, cursor.relay).await
        {
            next.relay = page.next.and_then(|n| n.parse().ok());
            // The relay is not taken at its word: only public posts with the hashtag.
            notes.extend(
                page.items
                    .into_iter()
                    .filter(|note| wanted.matches(note, 0)),
            );
        }
    }

    let hidden = crate::moderation::Hidden::load(state);
    let mut cache = std::collections::HashMap::new();
    let mut seen = std::collections::HashSet::new();
    let mut items: Vec<(i64, serde_json::Value)> = notes
        .into_iter()
        .filter(|note| is_post_type(note["type"].as_str().unwrap_or("")))
        .filter(|note| note.get("fedi3MediaKind").is_none())
        .filter_map(|note| {
            let mut activity = activity_from_note(&note)?;
            if !seen.insert(note_id_from_activity(&activity)?) {
                return None;
            }
            hydrate_activity(state, &mut activity, &mut cache);
            let deleted = note_id_from_activity(&activity)
                .is_some_and(|id| state.social.is_object_deleted(&id).unwrap_or(false));
            if deleted || hidden.activity(&activity) {
                return None;
            }
            let published = ranked::parse_time(activity["object"].get("published")).unwrap_or(0);
            Some((published, activity))
        })
        .collect();
    items.sort_by_key(|(published, _)| std::cmp::Reverse(*published));
    let items: Vec<_> = items.into_iter().map(|(_, activity)| activity).collect();
    axum::Json(serde_json::json!({
        "total": items.len(),
        "items": items,
        "next": next.text(),
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_of_a_hashtag_keeps_each_side_apart() {
        let both = TagCursor {
            local: Some(1700),
            relay: Some(42),
        };
        assert_eq!(both.text().as_deref(), Some("l1700,r42"));
        assert_eq!(TagCursor::parse("l1700,r42"), Some(both));
        assert_eq!(
            TagCursor::parse("r7"),
            Some(TagCursor {
                local: None,
                relay: Some(7)
            })
        );
        assert_eq!(TagCursor::default().text(), None);
        for invalid in ["", "x1", "l", "l1,", "1700", "lé"] {
            assert_eq!(TagCursor::parse(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn titles_are_one_line_of_bounded_length() {
        assert_eq!(
            list_title("  Close \n friends ").as_deref(),
            Some("Close friends")
        );
        assert_eq!(list_title("   "), None);
        assert_eq!(list_title(&"a".repeat(MAX_LIST_TITLE_CHARS + 1)), None);
    }
}

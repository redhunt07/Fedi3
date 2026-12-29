/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reading of ActivityPub notes for the search index.
use super::*;

#[derive(Debug, Clone)]
pub(super) struct RelayNoteIndex {
    pub(super) note_id: String,
    pub(super) actor_id: Option<String>,
    pub(super) published_ms: Option<i64>,
    pub(super) content_text: String,
    pub(super) content_html: String,
    pub(super) note_json: String,
    pub(super) created_at_ms: i64,
    pub(super) tags: Vec<String>,
}

pub(super) fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(super) fn extract_notes_from_value(value: &serde_json::Value) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    match value {
        serde_json::Value::Object(map) => {
            let ty = map.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if ty == "Note" {
                out.push(value.clone());
                return out;
            }
            if ty == "Create" || ty == "Update" || ty == "Announce" {
                if let Some(obj) = map.get("object") {
                    if let serde_json::Value::Object(obj_map) = obj {
                        let inner = if obj_map.get("type").and_then(|t| t.as_str()) == Some("Note")
                        {
                            Some(obj)
                        } else {
                            obj_map.get("object")
                        };
                        if let Some(note) = inner {
                            if note.get("type").and_then(|t| t.as_str()) == Some("Note") {
                                // A boost's audience says nothing about the boosted note.
                                out.push(if ty == "Announce" {
                                    note.clone()
                                } else {
                                    note_visibility::with_activity_audience(note, map)
                                });
                                return out;
                            }
                        }
                    }
                }
            }
            if ty == "OrderedCollection"
                || ty == "OrderedCollectionPage"
                || ty == "Collection"
                || ty == "CollectionPage"
            {
                if let Some(serde_json::Value::Array(arr)) =
                    map.get("orderedItems").or_else(|| map.get("items"))
                {
                    for item in arr {
                        out.extend(extract_notes_from_value(item));
                    }
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                out.extend(extract_notes_from_value(item));
            }
        }
        _ => {}
    }
    out
}

/// Expired stories must not be exposed from relay search or an offline cached
/// outbox. Keep the full JSON for non-expired visual posts and ordinary notes.
pub(super) fn relay_story_expired(note: &serde_json::Value) -> bool {
    note.get("fedi3MediaKind").and_then(|v| v.as_str()) == Some("story")
        && note
            .get("expiresAt")
            .and_then(|v| v.as_str())
            .and_then(parse_rfc3339)
            .is_none_or(|expires| expires <= time::OffsetDateTime::now_utc())
}

pub(super) fn relay_expired_activity(value: &serde_json::Value) -> bool {
    relay_story_expired(value)
        || value.get("object").is_some_and(|object| {
            relay_story_expired(object) || object.get("object").is_some_and(relay_story_expired)
        })
}

pub(super) fn filter_expired_stories(value: &mut serde_json::Value) {
    for key in ["items", "orderedItems"] {
        if let Some(items) = value.get_mut(key).and_then(|v| v.as_array_mut()) {
            items.retain(|item| !relay_expired_activity(item));
        }
    }
}

pub(super) fn filter_expired_outbox(json: String) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&json) else {
        return json;
    };
    filter_expired_stories(&mut value);
    note_visibility::retain_public_items(&mut value);
    value.to_string()
}

#[test]
fn visual_relay_preserves_live_metadata_and_filters_expired_cached_outbox() {
    let story = serde_json::json!({"id":"https://example.test/story","type":"Note",
        "to":["https://www.w3.org/ns/activitystreams#Public"],"fedi3MediaKind":"story","expiresAt":"2999-01-01T00:00:00Z","attachment":[{"mediaType":"image/jpeg","url":"https://example.test/p.jpg"}]});
    let indexed = note_to_index(&story).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&indexed.note_json).unwrap(),
        story
    );
    let mut expired = story.clone();
    expired["expiresAt"] = serde_json::json!("2000-01-01T00:00:00Z");
    assert!(note_to_index(&expired).is_none());
    let body = serde_json::json!({"next":"https://example.test/page2","orderedItems":[
        {"type":"Create","object":expired},{"type":"Create","object":story}
    ]});
    let filtered: serde_json::Value =
        serde_json::from_str(&filter_expired_outbox(body.to_string())).unwrap();
    assert_eq!(filtered["orderedItems"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["next"], body["next"]);
}

fn parse_rfc3339(value: &str) -> Option<time::OffsetDateTime> {
    time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339).ok()
}

pub(super) fn published_ms(note: &serde_json::Value) -> Option<i64> {
    note.get("published")
        .and_then(|v| v.as_str())
        .and_then(parse_rfc3339)
        .map(|dt| (dt.unix_timestamp_nanos() / 1_000_000) as i64)
}

/// Search and peer sync are public, so only public notes are indexed.
pub(super) fn note_to_index(note: &serde_json::Value) -> Option<RelayNoteIndex> {
    if relay_story_expired(note) || !note_visibility::is_public(note) {
        return None;
    }
    let id = note
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let actor_id = note
        .get("attributedTo")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());
    let published_ms = published_ms(note);
    let content_html = note
        .get("content")
        .or_else(|| note.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // Everything the note says, so that a search also finds a content warning, the
    // description of a picture or a choice of a poll.
    let content_text = fedi3_protocol::search::note_readable_text(note);
    let tags = extract_tags(note.get("tag"));
    let note_json = serde_json::to_string(note).unwrap_or_default();
    Some(RelayNoteIndex {
        note_id: id,
        actor_id,
        published_ms,
        content_text,
        content_html,
        note_json,
        created_at_ms: now_ms(),
        tags,
    })
}

pub(super) fn extract_tags(tag_value: Option<&serde_json::Value>) -> Vec<String> {
    let Some(tag_value) = tag_value else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut push_tag = |name: &str| {
        let t = name.trim().trim_start_matches('#').to_string();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    };
    match tag_value {
        serde_json::Value::Array(arr) => {
            for item in arr {
                if let Some(tag) = extract_tag_name(item) {
                    push_tag(&tag);
                }
            }
        }
        _ => {
            if let Some(tag) = extract_tag_name(tag_value) {
                push_tag(&tag);
            }
        }
    }
    out
}

pub(super) fn extract_tag_name(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => {
            if s.trim().starts_with('#') {
                Some(s.trim().to_string())
            } else {
                None
            }
        }
        serde_json::Value::Object(map) => {
            let ty = map.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let name = map.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if ty == "Hashtag" || name.starts_with('#') {
                Some(name.to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod date_tests {
    use super::published_ms;

    #[test]
    fn dates_of_other_servers_are_read() {
        let at = |published: &str| published_ms(&serde_json::json!({ "published": published }));
        assert_eq!(at("2026-12-28T08:00:00Z"), Some(1_798_444_800_000));
        assert_eq!(at("2026-12-28T08:00:00.123Z"), Some(1_798_444_800_123));
        assert_eq!(at("2026-12-28T09:00:00+01:00"), Some(1_798_444_800_000));
        assert_eq!(
            at("2026-12-28T08:00:00.123456789+00:00"),
            Some(1_798_444_800_123)
        );
        assert_eq!(at("yesterday"), None);
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What the user does not want to see, and how it is reported.
//!
//! * **Block**: the account cannot reach the user any more (posts, chat, calls)
//!   and both follows end. A whole server can be blocked too.
//! * **Mute**: its posts and notifications are hidden here; the other side is not
//!   told, and it can still write in chat.
//! * **Report**: sent to the administrators of the user's relay and, for accounts
//!   of other fediverse servers, to theirs.

use std::collections::HashSet;

use axum::response::{IntoResponse, Response};
use http::StatusCode;
use serde_json::Value;
use tracing::warn;

use crate::ap::ApState;
use crate::muted_words::{MutedWords, PREFIX as WORD_PREFIX};
use crate::social_db::SocialDb;

const MAX_REPORT_POSTS: usize = 20;
const MAX_REPORT_COMMENT_CHARS: usize = 2000;

fn normalize(actor: &str) -> &str {
    actor.trim().trim_end_matches('/')
}

/// Host of a domain typed by the user: tolerates a pasted address or handle.
pub fn normalize_domain(input: &str) -> Option<String> {
    let text = input.trim().to_ascii_lowercase();
    let text = text
        .split_once("://")
        .map_or(text.as_str(), |(_, rest)| rest);
    let text = text.split(['/', '?', '#']).next().unwrap_or("");
    let text = text.rsplit('@').next().unwrap_or("");
    // Accounts are matched by host name, whatever the port.
    let text = text.split(':').next().unwrap_or("").trim_matches('.');
    // A lone "*" would block every server.
    let valid = text.chars().any(char::is_alphanumeric)
        && text.len() <= 253
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '*'));
    valid.then(|| text.to_string())
}

/// Snapshot of what the user hid, taken once per request.
pub struct Hidden {
    actors: HashSet<String>,
    domains: Vec<String>,
    words: MutedWords,
    /// The user's own posts are never hidden by a word.
    me: [String; 2],
}

impl Hidden {
    /// Blocked and muted accounts, muted words: what timelines and notifications leave out.
    pub fn load(state: &ApState) -> Self {
        let mut actors: HashSet<String> = state
            .cfg
            .blocked_actors
            .iter()
            .chain(
                &state
                    .social
                    .list_blocked_actors(10_000, 0)
                    .unwrap_or_default(),
            )
            .chain(&state.social.list_muted_actors().unwrap_or_default())
            .map(|a| normalize(a).to_string())
            .collect();
        actors.remove(&crate::ap::canonical_actor_url(&state.cfg));
        let mut domains = state.cfg.blocked_domains.clone();
        domains.extend(state.social.list_blocked_domains().unwrap_or_default());
        Self {
            actors,
            domains,
            words: MutedWords::load(&state.social),
            me: [
                crate::ap::canonical_actor_url(&state.cfg),
                crate::ap::local_actor(state),
            ],
        }
    }

    pub fn actor(&self, actor: &str) -> bool {
        if self.actors.is_empty() && self.domains.is_empty() {
            return false;
        }
        self.actors.contains(normalize(actor))
            || crate::ap::host_from_url(actor).is_some_and(|host| {
                self.domains
                    .iter()
                    .any(|domain| crate::ap::domain_matches(&host, domain))
            })
    }

    /// An activity by a hidden account, or that brings here one of its posts or a post
    /// with a muted word.
    pub fn activity(&self, activity: &Value) -> bool {
        self.account(activity) || self.word(activity)
    }

    /// The post of `activity` holds a muted word, and is not the user's own.
    fn word(&self, activity: &Value) -> bool {
        if self.words.is_empty() {
            return false;
        }
        // `Create{object: Note}`, and the wrapper form `Create{object: {object: Note}}`.
        let post = match &activity["object"] {
            wrapper if wrapper["object"].is_object() => &wrapper["object"],
            post => post,
        };
        if !post.is_object() {
            return false;
        }
        let author = post["attributedTo"]
            .as_str()
            .or_else(|| post["attributedTo"]["id"].as_str())
            .or_else(|| crate::ap::activity_actor(activity))
            .map(normalize);
        let own = author.is_some_and(|a| self.me.iter().any(|me| normalize(me) == a));
        !own && self.words.hides(post)
    }

    fn account(&self, activity: &Value) -> bool {
        // A video of PeerTube names its account and its channel.
        let ids = |value: &Value| -> Vec<String> {
            let values = match value {
                Value::Array(values) => values.as_slice(),
                value => std::slice::from_ref(value),
            };
            values
                .iter()
                .filter_map(|v| v.as_str().or_else(|| v.get("id").and_then(Value::as_str)))
                .map(str::to_string)
                .collect()
        };
        let object = &activity["object"];
        [
            &activity["actor"],
            &activity["attributedTo"],
            &object["attributedTo"],
            &object["actor"],
        ]
        .into_iter()
        .flat_map(ids)
        .any(|actor| self.actor(&actor))
    }
}

/// Whether an account may not contact the user at all.
pub fn is_blocked(state: &ApState, actor: &str) -> bool {
    let wanted = normalize(actor);
    if state
        .cfg
        .blocked_actors
        .iter()
        .any(|a| normalize(a) == wanted)
        || state.social.is_actor_blocked(wanted).unwrap_or(false)
    {
        return true;
    }
    let Some(host) = crate::ap::host_from_url(actor) else {
        return false;
    };
    state
        .cfg
        .blocked_domains
        .iter()
        .chain(&state.social.list_blocked_domains().unwrap_or_default())
        .any(|domain| crate::ap::domain_matches(&host, domain))
}

fn json(value: Value) -> Response {
    axum::Json(value).into_response()
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, message.to_string()).into_response()
}

/// `GET /_fedi3/blocks`
pub(crate) fn list_blocks(state: &ApState, limit: u32, offset: u32) -> Response {
    json(serde_json::json!({
        "actors": state.social.list_blocked_actors(limit, offset).unwrap_or_default(),
        "domains": state.social.list_blocked_domains().unwrap_or_default(),
    }))
}

#[derive(serde::Deserialize)]
struct BlockRequest {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    domain: Option<String>,
    blocked: bool,
}

/// `POST /_fedi3/blocks`
pub(crate) async fn update_block(state: &ApState, body: &[u8]) -> Response {
    let Ok(request) = serde_json::from_slice::<BlockRequest>(body) else {
        return error(StatusCode::BAD_REQUEST, "invalid json");
    };
    let actor = request.actor.as_deref().map(normalize).unwrap_or("");
    let result = if !actor.is_empty() {
        if actor == crate::ap::canonical_actor_url(&state.cfg) {
            return error(StatusCode::BAD_REQUEST, "cannot block yourself");
        }
        if request.blocked {
            let result = state.social.block_actor(actor);
            if result.is_ok() {
                end_relationship(state, actor).await;
            }
            result
        } else {
            state.social.unblock_actor(actor)
        }
    } else if let Some(domain) = request.domain.as_deref().and_then(normalize_domain) {
        state.social.set_domain_blocked(&domain, request.blocked)
    } else {
        return error(StatusCode::BAD_REQUEST, "missing actor or domain");
    };
    if let Err(e) = result {
        return error(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    // The relay drops blocked senders before they reach the core. A slow or
    // unreachable relay must not delay the block here.
    let state = state.clone();
    tokio::spawn(async move { crate::ap::sync_blocks_to_relay(&state).await });
    json(serde_json::json!({"ok": true}))
}

/// Ends both follows, as people expect from a block.
async fn end_relationship(state: &ApState, actor: &str) {
    let me = crate::ap::canonical_actor_url(&state.cfg);
    let mut activities = Vec::new();
    if matches!(state.social.get_following_status(actor), Ok(Some(_))) {
        let _ = state.social.remove_following(actor);
        activities.push(serde_json::json!({
            "type": "Undo",
            "object": {"type": "Follow", "actor": me, "object": actor},
        }));
    }
    let requested = matches!(state.social.get_follow_request(actor), Ok(Some(_)));
    if requested || state.social.is_follower(actor).unwrap_or(false) {
        let _ = state.social.remove_follow_request(actor);
        let _ = state.social.remove_follower(actor);
        activities.push(serde_json::json!({
            "type": "Reject",
            "object": {"type": "Follow", "actor": actor, "object": me},
        }));
    }
    for mut activity in activities {
        activity["@context"] = "https://www.w3.org/ns/activitystreams".into();
        activity["id"] = state.social.new_activity_id(&me).into();
        activity["actor"] = me.as_str().into();
        activity["to"] = serde_json::json!([actor]);
        let bytes = activity.to_string().into_bytes();
        if let Err(e) = state
            .queue
            .enqueue_activity(bytes, vec![actor.to_string()])
            .await
        {
            warn!(%actor, "block: relationship update not sent: {e:#}");
        }
    }
}

/// `GET /_fedi3/mutes`
pub(crate) fn list_mutes(state: &ApState) -> Response {
    json(serde_json::json!({
        "actors": state.social.list_muted_actors().unwrap_or_default(),
    }))
}

#[derive(serde::Deserialize)]
struct MuteRequest {
    actor: String,
    muted: bool,
}

/// `POST /_fedi3/mutes`
pub(crate) fn update_mute(state: &ApState, body: &[u8]) -> Response {
    let Ok(request) = serde_json::from_slice::<MuteRequest>(body) else {
        return error(StatusCode::BAD_REQUEST, "invalid json");
    };
    let actor = normalize(&request.actor);
    if actor.is_empty() || actor == crate::ap::canonical_actor_url(&state.cfg) {
        return error(StatusCode::BAD_REQUEST, "invalid actor");
    }
    match state.social.set_actor_muted(actor, request.muted) {
        Ok(()) => json(serde_json::json!({"ok": true})),
        Err(e) => error(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

#[derive(serde::Deserialize)]
struct ReportRequest {
    actor: String,
    #[serde(default)]
    objects: Vec<String>,
    #[serde(default)]
    comment: String,
}

/// `POST /_fedi3/report`: tells the administrators who can act on it.
pub(crate) async fn report(state: &ApState, body: &[u8]) -> Response {
    let Ok(mut request) = serde_json::from_slice::<ReportRequest>(body) else {
        return error(StatusCode::BAD_REQUEST, "invalid json");
    };
    let target = normalize(&request.actor).to_string();
    let me = crate::ap::canonical_actor_url(&state.cfg);
    if target.is_empty() || target == me {
        return error(StatusCode::BAD_REQUEST, "invalid actor");
    }
    request.objects.truncate(MAX_REPORT_POSTS);
    let comment: String = request
        .comment
        .trim()
        .chars()
        .take(MAX_REPORT_COMMENT_CHARS)
        .collect();

    let relay = send_to_relay(state, &target, &request.objects, &comment).await;
    let remote = send_flag(state, &me, &target, &request.objects, &comment).await;
    if !relay && !remote {
        return error(StatusCode::BAD_GATEWAY, "report not delivered");
    }
    json(serde_json::json!({"ok": true, "relay": relay, "remote": remote}))
}

async fn send_to_relay(state: &ApState, target: &str, objects: &[String], comment: &str) -> bool {
    let (Some(base), Some(token)) = (
        state.cfg.relay_base_url.as_deref(),
        state.cfg.relay_token.as_deref(),
    ) else {
        return false;
    };
    let url = format!(
        "{}/_fedi3/relay/reports/{}",
        base.trim_end_matches('/'),
        state.cfg.username
    );
    let response = state
        .http
        .post(url)
        .header("X-Fedi3-Relay-Token", token)
        .json(&serde_json::json!({
            "target": target,
            "objects": objects,
            "comment": comment,
        }))
        .send()
        .await;
    match response {
        Ok(response) if response.status().is_success() => true,
        Ok(response) => {
            warn!(status = %response.status(), "report refused by the relay");
            false
        }
        Err(e) => {
            warn!("report not sent to the relay: {e:#}");
            false
        }
    }
}

/// Sends the standard `Flag` to the server of the reported account. A Fedi3
/// account is its own server: there the report would only reach the reported
/// person, so it stays with the relay.
async fn send_flag(
    state: &ApState,
    me: &str,
    target: &str,
    objects: &[String],
    comment: &str,
) -> bool {
    let info = match state.delivery.resolve_actor_info(target).await {
        Ok(info) => info,
        Err(e) => {
            warn!("report: account not resolved: {e:#}");
            return false;
        }
    };
    if info.p2p_peer_id.is_some() {
        return false;
    }
    let mut reported = vec![target.to_string()];
    reported.extend(objects.iter().cloned());
    let flag = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": state.social.new_activity_id(me),
        "type": "Flag",
        "actor": me,
        "content": comment,
        "object": reported,
        "to": [target],
    });
    state
        .queue
        .enqueue_activity(flag.to_string().into_bytes(), vec![info.inbox])
        .await
        .is_ok()
}

impl SocialDb {
    pub fn set_actor_muted(&self, actor: &str, muted: bool) -> anyhow::Result<()> {
        let conn = self.connect()?;
        if muted {
            conn.execute(
                "INSERT OR IGNORE INTO muted_actors(actor_id, created_at_ms) VALUES (?1, ?2)",
                rusqlite::params![actor, crate::ap::now_ms()],
            )?;
        } else {
            conn.execute("DELETE FROM muted_actors WHERE actor_id=?1", [actor])?;
        }
        Ok(())
    }

    /// The muted accounts. The same table holds the muted words, under their prefix.
    pub fn list_muted_actors(&self) -> anyhow::Result<Vec<String>> {
        let mut actors = self.list_moderation_column(
            "SELECT actor_id FROM muted_actors ORDER BY created_at_ms DESC",
        )?;
        actors.retain(|actor| !actor.starts_with(WORD_PREFIX));
        Ok(actors)
    }

    pub fn set_domain_blocked(&self, domain: &str, blocked: bool) -> anyhow::Result<()> {
        let conn = self.connect()?;
        if blocked {
            conn.execute(
                "INSERT OR IGNORE INTO blocked_domains(domain, created_at_ms) VALUES (?1, ?2)",
                rusqlite::params![domain, crate::ap::now_ms()],
            )?;
        } else {
            conn.execute("DELETE FROM blocked_domains WHERE domain=?1", [domain])?;
        }
        Ok(())
    }

    pub fn list_blocked_domains(&self) -> anyhow::Result<Vec<String>> {
        self.list_moderation_column(
            "SELECT domain FROM blocked_domains ORDER BY created_at_ms DESC",
        )
    }

    fn list_moderation_column(&self, sql: &str) -> anyhow::Result<Vec<String>> {
        let conn = self.connect()?;
        let mut statement = conn.prepare_cached(sql)?;
        let rows = statement
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> [String; 2] {
        [
            "https://relay.example/users/me".to_string(),
            "https://relay.example/users/me".to_string(),
        ]
    }

    #[test]
    fn a_muted_word_hides_posts_and_boosts_but_not_the_users_own() {
        let hidden = Hidden {
            actors: HashSet::new(),
            domains: Vec::new(),
            words: MutedWords::new(["gatti".to_string()]),
            me: me(),
        };
        let alice = "https://a.example/users/alice";
        let note = |author: &str, text: &str| serde_json::json!({"type": "Note", "attributedTo": author, "content": text});
        let create = |author: &str, text: &str| serde_json::json!({"type": "Create", "actor": author, "object": note(author, text)});
        assert!(hidden.activity(&create(alice, "<p>i miei gatti</p>")));
        assert!(!hidden.activity(&create(alice, "<p>i miei cani</p>")));
        assert!(!hidden.activity(&create(&me()[0], "<p>i miei gatti</p>")));
        // A boost, by anyone, of a post with the word; and not of the user's own post.
        let boost =
            |post: Value| serde_json::json!({"type": "Announce", "actor": alice, "object": post});
        assert!(hidden.activity(&boost(note("https://b.example/users/bob", "gatti"))));
        assert!(!hidden.activity(&boost(note("https://relay.example/users/me/", "gatti"))));
        // A like or a boost that only names the post says nothing of its text.
        assert!(!hidden.activity(&serde_json::json!({"type": "Like", "actor": alice, "object": "https://relay.example/users/me/objects/1"})));
        let wrapped = serde_json::json!({"type": "Create", "actor": alice, "object": {"object": note(alice, "gatti")}});
        assert!(hidden.activity(&wrapped));
    }

    #[test]
    fn a_pasted_address_or_handle_becomes_a_domain() {
        for input in [
            "spam.example",
            " https://Spam.example/about ",
            "@bob@spam.example",
            "http://spam.example:8080",
        ] {
            assert_eq!(normalize_domain(input).as_deref(), Some("spam.example"));
        }
        assert_eq!(normalize_domain("  "), None);
        assert_eq!(normalize_domain("*"), None);
        assert_eq!(normalize_domain("two words"), None);
    }

    #[test]
    fn hidden_accounts_cover_authors_boosts_and_domains() {
        let hidden = Hidden {
            actors: HashSet::from(["https://a.example/users/bob".to_string()]),
            domains: vec!["*.spam.example".into()],
            words: MutedWords::default(),
            me: me(),
        };
        let post = |actor: &str, author: &str| serde_json::json!({"actor": actor, "object": {"attributedTo": author}});
        let alice = "https://a.example/users/alice";
        assert!(!hidden.activity(&post(alice, alice)));
        assert!(hidden.activity(&post(alice, "https://a.example/users/bob/")));
        assert!(hidden.activity(&post("https://a.example/users/bob", alice)));
        assert!(hidden.activity(&post("https://x.spam.example/u/1", alice)));
        let video = serde_json::json!({"actor": alice, "object": {"type": "Video",
            "attributedTo": [{"type": "Group", "id": alice},
                {"type": "Person", "id": "https://a.example/users/bob"}]}});
        assert!(hidden.activity(&video));
    }
}

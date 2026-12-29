/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Votes of polls: the ones this account casts and the ones it receives.
use super::*;
use crate::polls::{self, Poll};

/// The totals of a poll go to the followers at most this often.
const ANNOUNCE_DELAY_MS: i64 = 60_000;

fn stored_object(state: &ApState, id: &str) -> Option<Value> {
    if state.social.is_object_deleted(id).unwrap_or(true) {
        return None;
    }
    let bytes = state.social.get_object_json(id).ok().flatten()?;
    serde_json::from_slice(&bytes).ok()
}

fn is_own(state: &ApState, object: &Value) -> bool {
    object_author(object).is_some_and(|author| {
        same_actor(author, &canonical_actor_url(&state.cfg))
            || same_actor(author, &local_actor(state))
    })
}

fn store_poll(state: &ApState, id: &str, object: &Value) -> anyhow::Result<()> {
    let bytes = serde_json::to_vec(object)?;
    state
        .social
        .upsert_object_with_actor(id, object_author(object), bytes.clone())?;
    // The feeds keep a copy of the post inside its activity.
    state
        .social
        .rewrite_activity_objects_for_object(id, &bytes)?;
    Ok(())
}

/// Adds to a poll shown by the app what the account voted. Never part of what
/// other servers read.
pub(super) fn show_own_votes(state: &ApState, object: &mut Value) {
    if object["type"] != "Question" {
        return;
    }
    let Some(id) = object["id"].as_str() else {
        return;
    };
    let me = canonical_actor_url(&state.cfg);
    if let Ok(votes) = polls::votes_of(&state.social, id, &me) {
        if !votes.is_empty() {
            object[polls::OWN_VOTES] = votes.into();
        }
    }
}

pub(super) fn hide_own_votes(activity: &mut Value) {
    if let Some(object) = activity.get_mut("object").and_then(Value::as_object_mut) {
        object.remove(polls::OWN_VOTES);
    }
}

/// Takes a vote out of the inbox. True when the activity was one: a vote is
/// never a reply to show, whether it counts or not.
pub(super) fn receive_vote(state: &ApState, activity: &Value) -> anyhow::Result<bool> {
    let vote = &activity["object"];
    if activity["type"] != "Create" || !polls::is_vote(vote) {
        return Ok(false);
    }
    let poll_id = vote["inReplyTo"].as_str().unwrap_or("");
    let Some(mut object) = stored_object(state, poll_id) else {
        // A reply to a post unknown here may still be a note with a title.
        return Ok(false);
    };
    let Some(poll) = Poll::of(&object) else {
        return Ok(false);
    };
    let voter = activity_actor(activity).unwrap_or("");
    let choice = vote["name"].as_str().unwrap_or("");
    let me = canonical_actor_url(&state.cfg);
    if !is_own(state, &object)
        || voter.is_empty()
        || same_actor(voter, &me)
        || !poll.open(now_ms())
        || !poll.options.iter().any(|option| option == choice)
    {
        return Ok(true);
    }
    let voted = polls::votes_of(&state.social, poll_id, voter)?;
    if voted.iter().any(|v| v == choice) || (!poll.multiple && !voted.is_empty()) {
        return Ok(true);
    }
    polls::record(&state.social, poll_id, voter, choice)?;
    let (counts, voters) = polls::tally(&state.social, poll_id)?;
    polls::set_counts(&mut object, &counts, voters);
    store_poll(state, poll_id, &object)?;
    polls::announce_at(&state.social, poll_id, now_ms() + ANNOUNCE_DELAY_MS)?;
    state.publisher.notify_one();
    let _ = state.ui_events.send(UiEvent::new(
        "timeline",
        Some("Update".into()),
        Some(poll_id.to_owned()),
    ));
    Ok(true)
}

/// After the account published a poll: its last totals go out when it ends.
pub(super) fn poll_published(state: &ApState, object: &Value) {
    let (Some(id), Some(poll)) = (object["id"].as_str(), Poll::of(object)) else {
        return;
    };
    if let Some(end) = poll.end_ms {
        if polls::announce_at(&state.social, id, end).is_ok() {
            state.publisher.notify_one();
        }
    }
}

/// Sends the current totals of an own poll to who received it. Returns when
/// they are next due: at its end, or never again.
pub(crate) async fn announce_poll(state: &ApState, poll_id: &str) -> anyhow::Result<Option<i64>> {
    let Some(mut object) = stored_object(state, poll_id).filter(|o| is_own(state, o)) else {
        return Ok(None);
    };
    let Some(poll) = Poll::of(&object) else {
        return Ok(None);
    };
    // The votes another device of the account received are counted here too.
    let (counts, voters) = polls::tally(&state.social, poll_id)?;
    polls::set_counts(&mut object, &counts, voters);
    let now = now_ms();
    let ended = poll.end_ms.is_some_and(|end| end <= now);
    if ended && !poll.closed {
        object["closed"] = object["endTime"].clone();
    }
    store_poll(state, poll_id, &object)?;

    let me = canonical_actor_url(&state.cfg);
    let mut update = serde_json::json!({
        "id": state.social.new_activity_id(&me),
        "type": "Update",
        "actor": me,
        "to": object.get("to").cloned().unwrap_or_default(),
        "cc": object.get("cc").cloned().unwrap_or_default(),
        "object": object,
    });
    add_context(&mut update);
    let followers = format!("{}/followers", local_actor(state));
    enqueue_for_audience(state, &update, &followers, &[])
        .await
        .map_err(|resp| anyhow::anyhow!("totals not queued: {}", resp.status()))?;
    Ok(poll.end_ms.filter(|_| !ended))
}

#[derive(serde::Deserialize)]
pub(super) struct PollVoteReq {
    poll: String,
    #[serde(default)]
    choices: Vec<String>,
}

fn poll_json(state: &ApState, mut object: Value) -> Response<Body> {
    show_own_votes(state, &mut object);
    axum::Json(object).into_response()
}

/// `POST /_fedi3/polls/vote`: the account votes in the poll of somebody else.
pub(super) async fn poll_vote_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: PollVoteReq = match live_json_body(state, req, 64 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let poll_id = input.poll.trim();
    let Some(mut object) = stored_object(state, poll_id) else {
        return simple(StatusCode::NOT_FOUND, "poll not found");
    };
    let Some(poll) = Poll::of(&object) else {
        return simple(StatusCode::BAD_REQUEST, "not a poll");
    };
    let mut choices = input.choices;
    choices.sort();
    choices.dedup();
    let valid = !choices.is_empty()
        && (poll.multiple || choices.len() == 1)
        && choices.iter().all(|c| poll.options.contains(c));
    if !valid {
        return simple(StatusCode::BAD_REQUEST, "invalid choices");
    }
    if is_own(state, &object) {
        return simple(StatusCode::CONFLICT, "own poll");
    }
    if !poll.open(now_ms()) {
        return simple(StatusCode::CONFLICT, "poll closed");
    }
    let me = canonical_actor_url(&state.cfg);
    let Some(author) = object_author(&object).map(str::to_owned) else {
        return simple(StatusCode::BAD_REQUEST, "poll without author");
    };
    match polls::votes_of(&state.social, poll_id, &me) {
        Ok(voted) if voted.is_empty() => {}
        Ok(_) => return simple(StatusCode::CONFLICT, "already voted"),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }

    let base = state.cfg.public_base_url.trim_end_matches('/');
    for choice in &choices {
        let activity_id = state.social.new_activity_id(&me);
        let vote_id = format!(
            "{base}/users/{}/objects/{}",
            state.cfg.username,
            short_hash(&activity_id)
        );
        let vote = serde_json::json!({
            "id": vote_id,
            "type": "Note",
            "name": choice,
            "inReplyTo": poll_id,
            "attributedTo": me,
            "to": [author],
        });
        let mut activity = serde_json::json!({
            "id": activity_id,
            "type": "Create",
            "actor": me,
            "to": [author],
            "object": vote,
        });
        add_context(&mut activity);
        // The server of the poll may ask for the vote by its address: only the
        // author of the poll is allowed to read it.
        let stored = serde_json::to_vec(&activity["object"])
            .map_err(anyhow::Error::from)
            .and_then(|bytes| {
                state
                    .social
                    .upsert_object_with_actor(&vote_id, Some(&me), bytes)
            });
        let queued = match (stored, serde_json::to_vec(&activity)) {
            (Ok(()), Ok(bytes)) => {
                state
                    .queue
                    .enqueue_activity(bytes, vec![author.clone()])
                    .await
            }
            (Err(e), _) => Err(e),
            (_, Err(e)) => Err(e.into()),
        };
        if let Err(e) = queued.and_then(|_| polls::record(&state.social, poll_id, &me, choice)) {
            return simple(StatusCode::BAD_GATEWAY, &format!("vote not sent: {e}"));
        }
    }
    // Shown at once; the next totals of its server replace this.
    polls::add_own_vote(&mut object, &choices);
    if let Err(e) = store_poll(state, poll_id, &object) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }
    poll_json(state, object)
}

#[derive(serde::Deserialize)]
pub(super) struct PollRefreshReq {
    poll: String,
}

/// `POST /_fedi3/polls/refresh`: reads the totals again from the server of the poll.
pub(super) async fn poll_refresh_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let input: PollRefreshReq = match live_json_body(state, req, 64 * 1024).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let poll_id = input.poll.trim();
    let Some(known) = stored_object(state, poll_id) else {
        return simple(StatusCode::NOT_FOUND, "poll not found");
    };
    if Poll::of(&known).is_none() {
        return simple(StatusCode::BAD_REQUEST, "not a poll");
    }
    if is_own(state, &known) {
        let Ok((counts, voters)) = polls::tally(&state.social, poll_id) else {
            return simple(StatusCode::BAD_GATEWAY, "db error");
        };
        let mut object = known;
        polls::set_counts(&mut object, &counts, voters);
        return poll_json(state, object);
    }
    if let Err(e) = fetch_remote_object(state, poll_id).await {
        return simple(StatusCode::BAD_GATEWAY, &format!("poll not read: {e}"));
    }
    match stored_object(state, poll_id) {
        // Its server answered with something that is no longer this poll.
        Some(object) if Poll::of(&object).is_some() => poll_json(state, object),
        _ => simple(StatusCode::NOT_FOUND, "poll not found"),
    }
}

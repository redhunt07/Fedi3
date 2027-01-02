/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Keeps the copies of a group equal on the devices of its members.
//!
//! The notices of a group say what happened, one change each, and one that is lost leaves a
//! member with the wrong list for good. Each change is therefore followed by the whole
//! state of the group, and a device that finds a gap asks the others for theirs. Versions
//! before 1.0.4 ignore both and go on with the notices.
use crate::ap::{local_actor, now_ms, ApState};
use crate::chat::{self, ChatEnvelope, ChatPayload};
use crate::chat_delivery;
use crate::social_db::{GroupState, SocialDb, MEMBER};
use crate::ui_events::UiEvent;
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

pub const OP: &str = "group";
const STATE: &str = "state";
const JOIN: &str = "join";
/// UI event: the members or the settings of a group changed.
pub const EVENT: &str = "group";
/// A question goes to this many members when none of them administers the group.
const ASK_MEMBERS: usize = 8;
/// The questions about a group are counted over this time.
const ASK_PAUSE: Duration = Duration::from_secs(60);
const DAILY_MS: i64 = 24 * 3_600_000;
/// An invitation that was not answered in this time does not open a group any more.
const JOIN_WAIT_MS: i64 = 30 * DAILY_MS;
/// Messages kept for senders this device does not know as members yet.
const MAX_DEFERRED: u32 = 500;

#[derive(serde::Serialize, serde::Deserialize)]
struct StateMessage {
    /// The sender wants the answer of who knows more.
    #[serde(default)]
    ask: bool,
    state: GroupState,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct JoinMessage {
    key: String,
}

fn payload(thread_id: &str, action: &str, text: String) -> ChatPayload {
    ChatPayload {
        op: OP.to_string(),
        text: Some(text),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: Some(action.to_string()),
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    }
}

fn announce(state: &ApState, thread_id: &str) {
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some(EVENT.to_string()),
        Some(thread_id.to_string()),
    ));
}

/// Sends this device's copy to `to`. The other devices of the account always get it.
async fn send_state(state: &ApState, thread_id: &str, to: &[String], ask: bool) {
    if let Ok(Some(group)) = state.social.chat_group(thread_id) {
        send(state, thread_id, to, ask, group).await;
    }
}

/// Before this account leaves: the others learn who has the group from now on.
pub(crate) async fn send_last_state(state: &ApState, thread_id: &str, group: GroupState) {
    let to: Vec<String> = group.members.iter().map(|m| m.actor.clone()).collect();
    send(state, thread_id, &to, false, group).await;
}

async fn send(state: &ApState, thread_id: &str, to: &[String], ask: bool, group: GroupState) {
    let Ok(text) = serde_json::to_string(&StateMessage { ask, state: group }) else {
        return;
    };
    let payload = payload(thread_id, STATE, text);
    chat_delivery::dispatch(state, thread_id, to, &payload, &chat::random_id()).await;
}

/// Tells all the members how the group is now.
pub(crate) async fn broadcast(state: &ApState, thread_id: &str) {
    let Ok(Some(group)) = state.social.chat_group(thread_id) else {
        return;
    };
    let members: Vec<String> = group.members.into_iter().map(|m| m.actor).collect();
    send_state(state, thread_id, &members, false).await;
}

static ASKED: Mutex<Option<HashMap<String, (Instant, u32)>>> = Mutex::new(None);

/// Whether `reason` may ask now, `most` times in each [`ASK_PAUSE`].
fn may_ask(state: &ApState, thread_id: &str, reason: &str, most: u32) -> bool {
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let asked = asked.get_or_insert_with(HashMap::new);
    asked.retain(|_, (since, _)| since.elapsed() < ASK_PAUSE);
    // Tests run several cores in one process.
    let key = format!("{} {thread_id} {reason}", local_actor(state));
    let (_, count) = asked.entry(key).or_insert((Instant::now(), 0));
    *count += 1;
    *count <= most
}

/// Asks the members for what this device may have missed. Strangers can cause it too, so
/// only a few times a minute for each group.
pub(crate) fn ask(state: &ApState, thread_id: &str) {
    if may_ask(state, thread_id, "gap", 3) {
        ask_now(state, thread_id);
    }
}

/// Like [`ask`], for somebody who looks at the group without a sign that it is wrong.
pub(crate) fn refresh(state: &ApState, thread_id: &str) {
    if may_ask(state, thread_id, "look", 1) {
        ask_now(state, thread_id);
    }
}

fn ask_now(state: &ApState, thread_id: &str) {
    let (state, thread_id) = (state.clone(), thread_id.to_string());
    tokio::spawn(async move {
        let me = local_actor(&state);
        let Ok(Some(group)) = state.social.chat_group(&thread_id) else {
            return;
        };
        if group.role(&me).is_none() {
            return;
        }
        // Who administers the group tells everybody, the others ask who does.
        let everybody = group.manages(&me);
        let mut to: Vec<String> = group
            .members
            .iter()
            .filter(|m| m.actor != me && (everybody || group.manages(&m.actor)))
            .map(|m| m.actor.clone())
            .collect();
        if !everybody && (to.is_empty() || !group.owner_known) {
            let others = group.members.iter().map(|m| m.actor.clone());
            to = others.filter(|a| *a != me).take(ASK_MEMBERS).collect();
        }
        send_state(&state, &thread_id, &to, true).await;
    });
}

fn join_meta(thread_id: &str) -> String {
    format!("chat_join:{thread_id}")
}

/// Whether this account asked to enter the group through an invitation link.
pub(crate) fn asked_to_join(social: &SocialDb, thread_id: &str) -> Result<bool> {
    Ok(social
        .get_local_meta(&join_meta(thread_id))?
        .and_then(|at| at.parse::<i64>().ok())
        .is_some_and(|at| now_ms() - at < JOIN_WAIT_MS))
}

/// Asks `inviters` to let this account in. They answer with the notice that opens the
/// group here, now or when they are back.
pub(crate) fn request_join(
    state: &ApState,
    thread_id: &str,
    key: &str,
    inviters: Vec<String>,
) -> Result<()> {
    state
        .social
        .set_local_meta(&join_meta(thread_id), &now_ms().to_string())?;
    let text = serde_json::to_string(&JoinMessage {
        key: key.to_string(),
    })?;
    let payload = payload(thread_id, JOIN, text);
    let (state, thread_id) = (state.clone(), thread_id.to_string());
    tokio::spawn(async move {
        chat_delivery::dispatch(&state, &thread_id, &inviters, &payload, &chat::random_id()).await;
    });
    Ok(())
}

/// A message of somebody who is not in the local list of a group. The list may be the one
/// that is wrong, so the message waits while the members are asked.
pub(crate) fn from_unknown_member(
    state: &ApState,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<bool> {
    if !matches!(
        payload.op.as_str(),
        "message" | "system" | "edit" | "delete" | crate::private_posts::OP
    ) || chat::is_local_actor(state, &env.sender_actor)
    {
        return Ok(false);
    }
    let thread_id = env.thread_id.trim();
    let Some(group) = state.social.chat_group(thread_id)? else {
        return Ok(false);
    };
    if group.role(&env.sender_actor).is_some() || group.role(&local_actor(state)).is_none() {
        return Ok(false);
    }
    ask(state, thread_id);
    // Somebody who was removed is not a member that this device missed.
    let sender = env.sender_actor.trim_end_matches('/');
    Ok(!group.former.iter().any(|m| m.actor == sender && m.removed))
}

/// Keeps an envelope to try it again later.
pub(crate) fn defer(state: &ApState, env: &ChatEnvelope) -> Result<()> {
    if state.social.count_deferred_chat_envelopes()? >= MAX_DEFERRED {
        warn!(thread=%env.thread_id, "too many chat envelopes wait already; skipping");
        return Ok(());
    }
    state.social.defer_chat_envelope(env, now_ms())
}

pub(crate) async fn handle_inbound(
    state: &ApState,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<()> {
    let thread_id = env.thread_id.trim();
    let text = payload.text.as_deref().unwrap_or("{}");
    match payload.action.as_deref() {
        Some(STATE) => {
            let Ok(message) = serde_json::from_str::<StateMessage>(text) else {
                return Ok(());
            };
            on_state(state, thread_id, env.sender_actor.trim(), message)
        }
        Some(JOIN) if chat::is_local_actor(state, &env.sender_actor) => {
            // The other device of the account waits for the group as well.
            state
                .social
                .set_local_meta(&join_meta(thread_id), &env.created_at_ms.to_string())
        }
        Some(JOIN) => {
            let Ok(message) = serde_json::from_str::<JoinMessage>(text) else {
                return Ok(());
            };
            on_join(state, thread_id, env, &message.key)
        }
        _ => Ok(()),
    }
}

fn on_state(state: &ApState, thread_id: &str, sender: &str, message: StateMessage) -> Result<()> {
    let own = chat::is_local_actor(state, sender);
    let me = local_actor(state);
    let Some(group) = state.social.chat_group(thread_id)? else {
        debug!(thread=%thread_id, sender=%sender, "state of an unknown group; skipping");
        return Ok(());
    };
    if !own && group.role(sender).is_none() {
        if group.role(&me).is_some() {
            ask(state, thread_id);
            tell_former(state, thread_id, sender, &group);
        }
        return Ok(());
    }
    let result = state
        .social
        .merge_chat_group(thread_id, &message.state, sender, own)?;
    if result.changed {
        announce(state, thread_id);
        if state.social.hasten_chat_envelopes(thread_id)? > 0 {
            let state = state.clone();
            tokio::spawn(async move { chat::retry_deferred(&state).await });
        }
    }
    let Some(group) = state.social.chat_group(thread_id)? else {
        return Ok(());
    };
    if group.role(&me).is_none() {
        return Ok(());
    }
    let tell_all = result.changed && !own && group.manages(&me);
    if !tell_all && !(message.ask && result.differs) {
        return Ok(());
    }
    let (state, thread_id) = (state.clone(), thread_id.to_string());
    let to: Vec<String> = if tell_all {
        // Somebody knew more than who administers the group: the others may not know it.
        group.members.into_iter().map(|m| m.actor).collect()
    } else if own {
        Vec::new()
    } else {
        vec![sender.trim_end_matches('/').to_string()]
    };
    tokio::spawn(async move { send_state(&state, &thread_id, &to, false).await });
    Ok(())
}

/// Somebody still believes to be in the group: the notice about it was lost. They learn
/// that, and nothing about who is in the group now.
fn tell_former(state: &ApState, thread_id: &str, sender: &str, group: &GroupState) {
    let sender = sender.trim_end_matches('/');
    let Some(gone) = group.former.iter().find(|m| m.actor == sender) else {
        return;
    };
    if !group.manages(&local_actor(state)) {
        return;
    }
    let answer = GroupState {
        thread_id: thread_id.to_string(),
        former: vec![gone.clone()],
        ..Default::default()
    };
    let (state, thread_id, to) = (state.clone(), thread_id.to_string(), sender.to_string());
    tokio::spawn(async move { send(&state, &thread_id, &[to], false, answer).await });
}

/// Somebody opened an invitation link made by this account.
fn on_join(state: &ApState, thread_id: &str, env: &ChatEnvelope, key: &str) -> Result<()> {
    let sender = env.sender_actor.trim().trim_end_matches('/').to_string();
    let Some(group) = state.social.chat_group(thread_id)? else {
        return Ok(());
    };
    let me = local_actor(state);
    let refused = |why: &str| {
        warn!(thread=%thread_id, sender=%sender, "request to join refused: {why}");
        Ok(())
    };
    if key.is_empty() || group.invite != key {
        return refused("wrong or revoked link");
    }
    if !group.allows(&me, |r| r.add) {
        return refused("this account may not add people");
    }
    if group.former.iter().any(|m| m.actor == sender && m.removed) {
        return refused("removed before");
    }
    // Already in: the notice may have been lost, so it goes out again.
    let state = state.clone();
    let thread_id = thread_id.to_string();
    // The same on every device that answers, so that the members see one notice.
    let id = format!("urn:fedi3:chat:msg:join-{}", env.message_id);
    tokio::spawn(async move {
        crate::ap::add_group_members(&state, &thread_id, vec![sender], Some(id)).await;
    });
    Ok(())
}

/// Makes the local change, tells it as a notice and sends the new state.
pub(crate) fn change(
    state: &ApState,
    thread_id: &str,
    apply: impl FnOnce(&mut GroupState),
) -> Result<Option<GroupState>> {
    let group = state.social.change_chat_group(thread_id, apply)?;
    announce(state, thread_id);
    Ok(group)
}

/// Once a day each group is compared with the others: also a change that nobody noticed
/// is found in the end.
pub fn start_worker(
    state: ApState,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // What waits on the relay comes first.
        let mut pause = Duration::from_secs(20);
        loop {
            tokio::select! {
                _ = tokio::time::sleep(pause) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() { break; }
                    continue;
                }
            }
            pause = Duration::from_secs(3600);
            for thread_id in state.social.list_group_ids().unwrap_or_default() {
                let key = format!("chat_group_asked:{thread_id}");
                let last = state.social.get_local_meta(&key).ok().flatten();
                let last = last.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                if (now_ms() - last).abs() < DAILY_MS {
                    continue;
                }
                let _ = state.social.set_local_meta(&key, &now_ms().to_string());
                ask(&state, &thread_id);
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    })
}

/// Applies what another member announces about a group. Returns the notice to show, or
/// `None` when nothing changed.
///
/// Direct chats have no such changes: whoever deletes one deletes their own copy.
pub(crate) fn apply_notice(
    social: &SocialDb,
    env: &ChatEnvelope,
    payload: &ChatPayload,
    known: bool,
    own: bool,
) -> Result<Option<ChatPayload>> {
    let thread_id = env.thread_id.trim();
    let sender = env.sender_actor.trim().trim_end_matches('/');
    // A notice that waited for this device says when it happened.
    let happened = payload.status.as_deref().and_then(|at| at.parse().ok());
    let at = happened.map_or(env.created_at_ms, |at: i64| at.min(env.created_at_ms));
    let action = payload.action.as_deref().unwrap_or("");
    let targets = payload.targets.as_deref().unwrap_or_default();
    let refused = |reason: &str| {
        warn!(thread=%thread_id, sender=%sender, action=%action, "chat change refused: {reason}");
        Ok(None)
    };
    if chat::is_direct_thread(thread_id) {
        return refused("direct chat");
    }
    if !known && matches!(action, "add_member" | "create_group") {
        social.create_chat_thread(thread_id, "group", payload.title.as_deref())?;
    }
    let Some(group) = social.chat_group(thread_id)? else {
        return refused("not a group");
    };
    let mut notice = payload.clone();
    match action {
        "delete_thread" => {
            if group.owner_known && group.owner() == Some(sender) {
                social.delete_chat_thread(thread_id)?;
                return Ok(None);
            }
            if group.owner_known {
                return refused("not the owner");
            }
            // The history stays: this device cannot tell who created the group.
            social.change_chat_group(thread_id, |g| g.drop_member(sender, at, false))?;
            notice.action = Some("leave".to_string());
            notice.text = Some("Left the group".to_string());
        }
        "leave" => {
            let successor = (group.owner() == Some(sender))
                .then(|| group.successor(sender))
                .flatten();
            social.change_chat_group(thread_id, |g| {
                g.drop_member(sender, at, false);
                if let Some(next) = &successor {
                    g.set_owner(next, false, at);
                }
            })?;
        }
        "remove_member" => {
            if !own
                && !targets
                    .iter()
                    .all(|target| group.may_remove(sender, target))
            {
                return refused("not allowed to remove");
            }
            social.change_chat_group(thread_id, |g| {
                for target in targets {
                    g.drop_member(target, at, target.trim_end_matches('/') != sender);
                }
            })?;
        }
        "add_member" | "create_group" => {
            if known && !own && !group.allows(sender, |r| r.add) {
                return refused("not allowed to add");
            }
            let clean = |actor: &String| actor.trim().trim_end_matches('/').to_string();
            // The list can only grow, and the notice names everybody who was added. Who is
            // named only in the list may have left since.
            let mut added = Vec::new();
            let creates = action == "create_group" && !group.owner_known;
            social.change_chat_group(thread_id, |g| {
                let listed = payload.members.iter().flatten().map(clean);
                let listed = listed.map(|actor| (actor, if known { 0 } else { at }));
                for (actor, at) in listed.chain(targets.iter().map(|t| (clean(t), at))) {
                    if g.role(&actor).is_none() {
                        g.set_member(&actor, MEMBER, at);
                        if g.role(&actor).is_some() {
                            added.push(actor);
                        }
                    }
                }
                if creates && g.role(sender).is_some() {
                    g.set_owner(sender, true, at);
                }
            })?;
            if known {
                notice.action = Some("add_member".to_string());
                if !added.is_empty() {
                    notice.text = Some(format!("Added: {}", added.join(", ")));
                    notice.targets = Some(added);
                } else if action == "add_member" {
                    // The state of the group came first. The notice still belongs here.
                    notice.targets = Some(targets.iter().map(clean).collect());
                }
            }
        }
        "rename" => {
            if !own && !group.allows(sender, |r| r.info) {
                return refused("not allowed to rename");
            }
            if at >= group.info_at {
                social.change_chat_group(thread_id, |g| {
                    g.title = payload.title.clone().or(g.title.take());
                    g.info_at = at;
                })?;
            }
        }
        // The state that follows makes the change; here is only what people read.
        "about" | "photo" if own || group.allows(sender, |r| r.info) => {}
        "promote" | "demote" | "transfer" | "rules"
            if own || group.manages(sender) || group.owner().is_none() => {}
        _ => return refused("unknown change"),
    }
    Ok(Some(notice))
}

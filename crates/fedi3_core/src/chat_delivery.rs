//! Delivery of chat payloads to the members of a conversation.
//!
//! A payload is encrypted for each member and sent at once. When a member cannot be
//! reached it stays in `chat_pending_deliveries` and the worker tries again, so what
//! was said while somebody was offline is not lost.
use crate::ap::{canonical_actor_url, local_actor, now_ms, ApState};
use crate::chat::{self, ChatBundle, ChatEnvelope, ChatPayload, ChatSendOutcome};
use crate::social_db::ChatPendingDelivery;
use crate::ui_events::UiEvent;
use anyhow::Result;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::RelayHttpRequest;
use futures_util::StreamExt;
use serde_json::Value;
use std::collections::HashSet;
use std::time::Duration;
use tracing::{debug, info, warn};

/// Members reached at the same time, so that one offline member does not hold the others.
const PARALLEL_MEMBERS: usize = 8;
/// Queued payloads tried for one member in a round.
const ROUND_MAX: u32 = 40;
/// A round for one member stops here: it is offline. One failure alone can be the
/// payload's own fault and must not hold the ones after it.
const ROUND_MAX_FAILURES: u32 = 2;
const FIRST_RETRY_MS: i64 = 2_000;
/// Somebody waits on the phone: a call signal that was refused goes out again at once,
/// before it is queued like everything else.
const CALL_AGAIN: [Duration; 2] = [Duration::from_millis(250), Duration::from_millis(750)];
/// The recipient may be gone after this time.
const GIVE_UP_MS: i64 = 24 * 60 * 60 * 1000;
/// A call signal is useless later than this.
const CALL_GIVE_UP_MS: i64 = 60_000;
/// Pause for a message that waits for the user to accept a new key.
const HELD_RETRY_MS: i64 = 60_000;

/// What became of a payload, counting one per member.
#[derive(Default)]
pub(crate) struct ChatDispatch {
    pub sent: u32,
    pub queued: u32,
    /// Last delivery failure, surfaced to the client so the UI can explain it.
    pub last_error: Option<String>,
}

/// Whether a payload goes to every known device of a member or stops at the first
/// that takes it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    EveryDevice,
    FirstDevice,
}

/// Sends `payload` to all members of the thread but this account, whose other devices
/// get their own copy.
pub(crate) async fn dispatch_to_thread(
    state: &ApState,
    thread_id: &str,
    payload: &ChatPayload,
    envelope_id: &str,
) -> ChatDispatch {
    let members: Vec<String> = state
        .social
        .list_chat_members(thread_id)
        .unwrap_or_default()
        .into_iter()
        .map(|(actor, _role)| actor)
        .collect();
    dispatch(state, thread_id, &members, payload, envelope_id).await
}

/// Like [`dispatch_to_thread`] for an explicit list, such as members just removed.
pub(crate) async fn dispatch(
    state: &ApState,
    thread_id: &str,
    members: &[String],
    payload: &ChatPayload,
    envelope_id: &str,
) -> ChatDispatch {
    // One self-sync copy per payload, never per recipient. The recipients do not wait
    // for it.
    let own_copy = async {
        if !chat::self_sync_chat_payload(state, thread_id, payload, envelope_id).await {
            let own = canonical_actor_url(&state.cfg);
            queue(state, thread_id, &own, envelope_id, payload);
        }
    };
    let (dispatch, ()) = tokio::join!(
        send_to_members(state, thread_id, members, payload, envelope_id),
        own_copy
    );
    dispatch
}

/// Sends to the recipients side by side and queues what could not be delivered.
async fn send_to_members(
    state: &ApState,
    thread_id: &str,
    members: &[String],
    payload: &ChatPayload,
    envelope_id: &str,
) -> ChatDispatch {
    let sends = recipients(state, members, payload)
        .into_iter()
        .map(|actor| async move {
            let send = || {
                deliver(
                    state,
                    &actor,
                    thread_id,
                    payload,
                    envelope_id,
                    Reach::EveryDevice,
                )
            };
            let started = std::time::Instant::now();
            let mut result = send().await;
            if payload.op == "call" {
                for pause in CALL_AGAIN {
                    if result.is_ok() {
                        break;
                    }
                    tokio::time::sleep(pause).await;
                    result = send().await;
                }
                info!(
                    action = payload.action.as_deref().unwrap_or_default(),
                    ms = started.elapsed().as_millis() as u64,
                    delivered = result.is_ok(),
                    "call signal sent"
                );
            }
            (actor, result)
        });
    let mut results = futures_util::stream::iter(sends).buffer_unordered(PARALLEL_MEMBERS);
    let mut dispatch = ChatDispatch::default();
    while let Some((actor, result)) = results.next().await {
        match result {
            Ok(ChatSendOutcome::Sent | ChatSendOutcome::RelayAccepted) => dispatch.sent += 1,
            Ok(ChatSendOutcome::Queued) => dispatch.queued += 1,
            Err(error) => {
                warn!(%actor, op=%payload.op, "chat delivery queued for a retry: {error:#}");
                queue(state, thread_id, &actor, envelope_id, payload);
                dispatch.queued += 1;
                dispatch.last_error = Some(format!("{actor}: {error:#}"));
            }
        }
    }
    dispatch
}

/// Sends a payload that is not worth keeping when a member cannot be reached.
pub(crate) async fn dispatch_once(
    state: &ApState,
    thread_id: &str,
    members: &[String],
    payload: &ChatPayload,
    envelope_id: &str,
) {
    chat::self_sync_chat_payload(state, thread_id, payload, envelope_id).await;
    futures_util::stream::iter(recipients(state, members, payload))
        .for_each_concurrent(PARALLEL_MEMBERS, |actor| async move {
            let sent = deliver(
                state,
                &actor,
                thread_id,
                payload,
                envelope_id,
                Reach::EveryDevice,
            )
            .await;
            if let Err(error) = sent {
                debug!(%actor, op=%payload.op, "chat payload not delivered: {error:#}");
            }
        })
        .await;
}

/// The next notice replaces one that takes longer than this.
const TYPING_LIMIT: Duration = Duration::from_secs(5);

/// Tells the other members of a chat that this account is writing. Whoever cannot be
/// reached at once does not need to know later.
pub(crate) async fn send_typing(state: &ApState, thread_id: &str) {
    let members: Vec<String> = state
        .social
        .list_chat_members(thread_id)
        .unwrap_or_default()
        .into_iter()
        .map(|(actor, _role)| actor)
        .collect();
    let id = chat::random_id();
    let payload = ChatPayload {
        op: "typing".to_string(),
        text: None,
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.to_string()),
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    };
    let (id, payload) = (&id, &payload);
    let sends = futures_util::stream::iter(recipients(state, &members, payload))
        .for_each_concurrent(PARALLEL_MEMBERS, |actor| async move {
            let sent = deliver(
                state,
                &actor,
                chat::TYPING_THREAD,
                payload,
                id,
                Reach::EveryDevice,
            )
            .await;
            if let Err(error) = sent {
                debug!(%actor, "typing notice not delivered: {error:#}");
            }
        });
    let _ = tokio::time::timeout(TYPING_LIMIT, sends).await;
}

/// Tells the people this account chats with that it is online, away and so on.
pub(crate) async fn broadcast_presence(
    state: &ApState,
    self_actor: &str,
    status: &str,
) -> Result<()> {
    let mut contacts = HashSet::new();
    for thread in state.social.list_chat_threads(200, None)?.items {
        for (actor, _role) in state.social.list_chat_members(&thread.thread_id)? {
            if actor != self_actor {
                contacts.insert(actor);
            }
        }
    }
    futures_util::stream::iter(contacts)
        .for_each_concurrent(PARALLEL_MEMBERS, |actor| async move {
            let id = chat::random_id();
            let payload = ChatPayload {
                op: "presence".to_string(),
                text: None,
                reply_to: None,
                message_id: Some(id.clone()),
                status: Some(status.to_string()),
                thread_id: None,
                attachments: None,
                action: None,
                targets: None,
                members: None,
                title: None,
                reaction: None,
                emojis: None,
                link_preview: None,
            };
            let thread = format!("presence:{actor}");
            let sent = deliver(state, &actor, &thread, &payload, &id, Reach::EveryDevice).await;
            if let Err(error) = sent {
                debug!(%actor, "presence not delivered: {error:#}");
            }
        })
        .await;
    Ok(())
}

/// Actor URLs are stored with inconsistent trailing slashes across federation paths;
/// compare them normalized or call signals silently skip their only target.
fn recipients(state: &ApState, members: &[String], payload: &ChatPayload) -> Vec<String> {
    let own = local_actor(state);
    let targets = payload.targets.as_ref().filter(|_| payload.op == "call");
    members
        .iter()
        .filter(|actor| {
            let key = actor.trim_end_matches('/');
            key != own
                && targets.is_none_or(|list| list.iter().any(|t| t.trim_end_matches('/') == key))
        })
        .cloned()
        .collect()
}

/// Sends to the devices of one member. It is enough that one of them takes the payload.
async fn deliver(
    state: &ApState,
    actor: &str,
    thread_id: &str,
    payload: &ChatPayload,
    envelope_id: &str,
    reach: Reach,
) -> Result<ChatSendOutcome> {
    let mut peers = resolve_actor_peers(state, actor).await?;
    if peers.is_empty() {
        // No P2P there: the keys are published for an empty peer and only the relay
        // reaches the account.
        peers.push(String::new());
    }
    let send = |peer_id: String| async move {
        let sent = async {
            let env = seal(state, &peer_id, actor, thread_id, payload, envelope_id).await?;
            chat::send_envelope_to_peer(state, &peer_id, actor, &env).await
        }
        .await;
        sent.inspect_err(
            |error| debug!(peer=%peer_id, %actor, "chat device not reached: {error:#}"),
        )
    };
    // Side by side: a device that is switched off must not delay the others.
    let parallel = match reach {
        Reach::EveryDevice => peers.len(),
        Reach::FirstDevice => 1,
    };
    let mut sends = futures_util::stream::iter(peers.into_iter().map(send)).buffered(parallel);
    let mut delivered = None;
    let mut failure = anyhow::anyhow!("no chat device known");
    while let Some(sent) = sends.next().await {
        match sent {
            // An acknowledgement of any device counts more than a mailbox.
            Ok(ChatSendOutcome::Queued) if delivered.is_some() => {}
            Ok(outcome) => delivered = Some(outcome),
            Err(error) => {
                failure = error;
                continue;
            }
        }
        if reach == Reach::FirstDevice {
            break;
        }
    }
    let outcome = delivered.ok_or(failure)?;
    if matches!(payload.op.as_str(), "message" | "system") {
        let status = match outcome {
            ChatSendOutcome::Queued => "queued",
            ChatSendOutcome::Sent | ChatSendOutcome::RelayAccepted => "sent",
        };
        let _ = state
            .social
            .upsert_chat_message_status(envelope_id, actor, status);
        if status == "sent" {
            // The open chat turns the clock into a tick without waiting for its poll.
            let _ = state.ui_events.send(UiEvent::new(
                "chat",
                Some("receipt".to_string()),
                Some(thread_id.to_string()),
            ));
        }
    }
    Ok(outcome)
}

/// Encrypts a payload for one device, after checking who owns its keys.
pub(crate) async fn seal(
    state: &ApState,
    peer_id: &str,
    actor: &str,
    thread_id: &str,
    payload: &ChatPayload,
    envelope_id: &str,
) -> Result<ChatEnvelope> {
    let bundle = fetch_chat_bundle(state, peer_id, actor)
        .await?
        .ok_or_else(|| anyhow::anyhow!("no chat keys for device {peer_id}"))?;
    chat::verify_bundle(state, &bundle).await?;
    chat::encrypt_payload_for_bundle(state, &bundle, thread_id, envelope_id, payload)
}

fn queue(state: &ApState, thread_id: &str, actor: &str, envelope_id: &str, payload: &ChatPayload) {
    let now = now_ms();
    let queued = serde_json::to_vec(payload)
        .map_err(anyhow::Error::from)
        .and_then(|bytes| {
            state.social.enqueue_chat_delivery(
                thread_id,
                actor,
                envelope_id,
                &bytes,
                now,
                now + FIRST_RETRY_MS,
            )
        });
    if let Err(error) = queued {
        warn!(%actor, op=%payload.op, "chat retry could not be stored: {error:#}");
    }
}

/// Delivers what is queued while the core runs. Each member has its own round: a new
/// message for somebody online does not wait for the attempts towards somebody offline.
pub fn start_worker(
    state: ApState,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut rounds = tokio::task::JoinSet::new();
        let mut busy = HashSet::new();
        loop {
            let now = now_ms();
            let mut next = i64::MAX;
            for (actor, due_at) in state.social.pending_chat_actors().unwrap_or_default() {
                if busy.contains(&actor) {
                    continue;
                }
                if due_at > now || busy.len() >= PARALLEL_MEMBERS {
                    next = next.min(due_at);
                    continue;
                }
                busy.insert(actor.clone());
                let state = state.clone();
                rounds.spawn(async move {
                    deliver_pending(&state, &actor).await;
                    actor
                });
            }
            // Chat and call signaling are latency-sensitive: retries follow their own
            // time while the client is visible, and are grouped when it is not. New
            // payloads and the end of a round wake the loop anyway.
            let least = crate::power::interval_secs(1, 15, 30) as i64 * 1000;
            let wait = next.saturating_sub(now).clamp(least, 60_000) as u64;
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(wait)) => {}
                _ = state.social.chat_notify.notified() => {}
                _ = crate::power::changed() => {}
                Some(done) = rounds.join_next_with_id() => match done {
                    Ok((_, actor)) => {
                        busy.remove(&actor);
                    }
                    // A round that panicked cannot name its member any more.
                    Err(error) => {
                        warn!("chat delivery round failed: {error}");
                        rounds.abort_all();
                        while rounds.join_next().await.is_some() {}
                        busy.clear();
                    }
                },
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() { break; }
                }
            }
        }
    })
}

/// Tries what is queued for one member, in the order it was said: a reaction or an edit
/// is refused by a device that does not have the message yet.
async fn deliver_pending(state: &ApState, actor: &str) {
    let Ok(pending) = state.social.pending_chat_deliveries(actor, ROUND_MAX) else {
        return;
    };
    let held = crate::contact_keys::is_held(&state.social, actor);
    let mut failures = 0;
    let mut postponed = 0;
    for row in pending {
        let now = now_ms();
        let Ok(payload) = serde_json::from_slice::<ChatPayload>(&row.payload_json) else {
            let _ = state.social.finish_chat_delivery(row.id);
            continue;
        };
        if expired(&row, &payload, held, now) {
            let _ = state.social.finish_chat_delivery(row.id);
            continue;
        }
        if held || failures >= ROUND_MAX_FAILURES {
            let at = if held { now + HELD_RETRY_MS } else { postponed };
            let _ = state
                .social
                .reschedule_chat_delivery(row.id, row.attempts, at);
            continue;
        }
        let delivered = if actor == canonical_actor_url(&state.cfg) {
            chat::self_sync_chat_payload(state, &row.thread_id, &payload, &row.message_id).await
        } else {
            deliver(
                state,
                actor,
                &row.thread_id,
                &payload,
                &row.message_id,
                Reach::FirstDevice,
            )
            .await
            .inspect_err(|error| debug!(%actor, "chat retry failed: {error:#}"))
            .is_ok()
        };
        if delivered {
            let _ = state.social.finish_chat_delivery(row.id);
        } else {
            failures += 1;
            let attempts = row.attempts.saturating_add(1);
            postponed = now_ms() + retry_backoff_ms(attempts);
            let _ = state
                .social
                .reschedule_chat_delivery(row.id, attempts, postponed);
        }
    }
}

/// A message that waits for the user to accept a new key is not given up on.
fn expired(row: &ChatPendingDelivery, payload: &ChatPayload, held: bool, now: i64) -> bool {
    let age = now.saturating_sub(row.created_at_ms);
    (!held && age > GIVE_UP_MS) || (payload.op == "call" && age > CALL_GIVE_UP_MS)
}

/// Chat should reach a peer that just reconnected promptly: one minute at most in the
/// first half hour, then five.
fn retry_backoff_ms(attempts: u32) -> i64 {
    match attempts {
        0..=3 => 5_000 << attempts,
        4..=30 => 60_000,
        _ => 300_000,
    }
}

async fn fetch_chat_bundle(
    state: &ApState,
    peer_id: &str,
    actor_url: &str,
) -> anyhow::Result<Option<ChatBundle>> {
    // Discovery already fetched an origin-bound actor document. Its signed
    // bundle avoids another P2P timeout before every message and call signal.
    if let Ok(doc) = fetch_chat_actor(state, actor_url).await {
        if let Some(bundle) = bundle_from(&doc, peer_id, actor_url) {
            return Ok(Some(bundle));
        }
    }
    let req = RelayHttpRequest {
        id: format!("chat-bundle-{}", chat::random_id()),
        method: "GET".to_string(),
        path: "/_fedi3/chat/bundle".to_string(),
        query: "".to_string(),
        headers: vec![("accept".to_string(), "application/json".to_string())],
        body_b64: "".to_string(),
    };
    let resp = state.delivery.p2p_request(peer_id, req).await.ok();
    if let Some(resp) = resp {
        if (200..300).contains(&resp.status) {
            let body = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
            if let Ok(bundle) = serde_json::from_slice::<ChatBundle>(&body) {
                if bundle.peer_id == peer_id && bundle.actor == actor_url {
                    return Ok(Some(bundle));
                }
            }
        }
    }
    // HTTP fallback: the actor document carries the public chat bundle, so a
    // peer whose P2P circuit is temporarily unavailable can still be reached
    // through the relay.
    // The intended actor is already known. Requiring a DHT lookup here makes
    // the fallback fail precisely when discovery is unavailable.
    let doc = fetch_chat_actor(state, actor_url).await?;
    Ok(bundle_from(&doc, peer_id, actor_url))
}

/// Whether the account publishes chat keys, so that it can read what is encrypted for it.
/// Accounts of other platforms do not.
pub(crate) async fn reads_encrypted(state: &ApState, actor_url: &str) -> bool {
    fetch_chat_actor(state, actor_url).await.is_ok_and(|doc| {
        doc.get("fedi3ChatBundle")
            .or_else(|| doc.get("endpoints").and_then(|e| e.get("fedi3ChatBundle")))
            .is_some_and(|bundle| !bundle.is_null())
    })
}

/// Chat keys published in an actor document that `peer_id` can read. All devices of an
/// account share its chat identity, so the keys of one fit the others. Only the prekeys
/// of old versions belong to a single device.
fn bundle_from(doc: &Value, peer_id: &str, actor_url: &str) -> Option<ChatBundle> {
    doc.get("fedi3ChatBundle")
        .or_else(|| doc.get("endpoints").and_then(|e| e.get("fedi3ChatBundle")))
        .and_then(|v| serde_json::from_value::<ChatBundle>(v.clone()).ok())
        .filter(|bundle| {
            let shared = bundle.pq.is_some() || bundle.prekeys.is_empty();
            bundle.actor == actor_url && (shared || bundle.peer_id == peer_id)
        })
}

async fn fetch_chat_actor(state: &ApState, actor_url: &str) -> anyhow::Result<Value> {
    fetch_chat_actor_with(state, actor_url, false).await
}

async fn fetch_chat_actor_with(
    state: &ApState,
    actor_url: &str,
    force_refresh: bool,
) -> anyhow::Result<Value> {
    // Remember the actor-to-peer binding obtained from the actor's HTTP origin.
    // PEX alone never grants authority to claim somebody else's actor URL.
    let cached = state
        .social
        .cached_chat_actor(actor_url)
        .ok()
        .flatten()
        .and_then(|(bytes, fetched)| {
            serde_json::from_slice::<Value>(&bytes)
                .ok()
                .map(|doc| (doc, fetched))
        })
        .filter(|(doc, _)| doc.get("id").and_then(Value::as_str) == Some(actor_url));
    if !force_refresh {
        if let Some((doc, fetched)) = &cached {
            if now_ms() - fetched < 3600 * 1000 {
                return Ok(doc.clone());
            }
        }
    }
    crate::net_policy::check_url_allowed(actor_url).await?;
    let response = state
        .http
        .get(actor_url)
        .timeout(Duration::from_secs(10))
        .header("Accept", "application/activity+json")
        .send()
        .await;
    let resp = match response {
        Ok(resp) if resp.status().is_success() => resp,
        // A known peer can still be reached while its HTTP relay is down.
        Ok(resp) if resp.status().is_server_error() => {
            if let Some((doc, _)) = cached {
                return Ok(doc);
            }
            resp.error_for_status()?
        }
        // 4xx is a real answer from the origin, not an outage: do not mask it
        // with a cached document, which could belong to a deleted/moved actor.
        Ok(resp) => resp.error_for_status()?,
        Err(error) => {
            if let Some((doc, _)) = cached {
                return Ok(doc);
            }
            return Err(error.into());
        }
    };
    crate::net_policy::check_url_allowed(resp.url().as_str()).await?;
    let bytes =
        crate::net_policy::read_capped(resp, crate::net_policy::MAX_ACTOR_DOC_BYTES).await?;
    let doc: Value = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(
        doc.get("id").and_then(Value::as_str) == Some(actor_url),
        "chat actor identity mismatch"
    );
    let _ = state.social.cache_chat_actor(actor_url, &bytes);
    Ok(doc)
}

/// Peer id advertised by an actor document, either at the top level/endpoints
/// or inside the chat bundle (relay deployments may only publish the bundle).
fn chat_peer_id_from(actor_json: &Value) -> Option<&str> {
    let endpoints = actor_json.get("endpoints");
    actor_json
        .get("fedi3PeerId")
        .or_else(|| endpoints.and_then(|e| e.get("fedi3PeerId")))
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .or_else(|| {
            actor_json
                .get("fedi3ChatBundle")
                .or_else(|| endpoints.and_then(|e| e.get("fedi3ChatBundle")))
                .and_then(|b| b.get("peer_id"))
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
        })
}

pub(crate) async fn resolve_actor_peers(
    state: &ApState,
    actor_id: &str,
) -> anyhow::Result<Vec<String>> {
    let mut actor_json = fetch_chat_actor(state, actor_id).await?;
    // A cached document may predate the peer advertising its chat bundle (for
    // example right after P2P is enabled); refetch once when it yields no peer.
    if chat_peer_id_from(&actor_json).is_none() {
        actor_json = fetch_chat_actor_with(state, actor_id, true).await?;
    }
    let endpoints = actor_json.get("endpoints");
    let peer_id = chat_peer_id_from(&actor_json);
    let mut out = Vec::new();
    if let Some(peer_id) = peer_id {
        if peer_id.parse::<libp2p::PeerId>().is_ok() {
            // Actor documents advertise usable circuit addresses even when the
            // DHT is empty. Register them before any request or bundle fetch.
            let addrs = endpoints
                .and_then(|e| e.get("fedi3PeerAddrs"))
                .or_else(|| actor_json.get("fedi3PeerAddrs"))
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            // Address hints are best-effort: a peer without a live P2P runtime
            // can still be reached through the relay HTTP path.
            if let Err(e) = state.delivery.p2p_add_peer_addrs(peer_id, addrs).await {
                tracing::debug!(peer=%peer_id, "p2p add_peer_addrs failed: {e}");
            }
            out.push(peer_id.to_string());
        }
    }
    let did = actor_json
        .get("alsoKnownAs")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .find(|s| s.starts_with("did:fedi3:"))
        });
    if let Some(did) = did {
        if let Ok(Ok(Some(rec))) = tokio::time::timeout(
            Duration::from_millis(300),
            state.delivery.p2p_resolve_did(did),
        )
        .await
        {
            if rec.did == did && rec.actor == actor_id {
                for p in rec.peers {
                    if p.peer_id.parse::<libp2p::PeerId>().is_err() {
                        continue;
                    }
                    state
                        .delivery
                        .p2p_add_peer_addrs(&p.peer_id, p.addrs)
                        .await?;
                    if !out.contains(&p.peer_id) {
                        out.push(p.peer_id);
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_start_soon_and_last_the_whole_day() {
        let waits: Vec<i64> = (1..=6).map(retry_backoff_ms).collect();
        assert_eq!(waits, [10_000, 20_000, 40_000, 60_000, 60_000, 60_000]);
        assert_eq!(retry_backoff_ms(u32::MAX), 300_000);
    }

    #[test]
    fn a_payload_is_dropped_only_when_it_is_too_old() {
        let mut payload: ChatPayload = serde_json::from_str(r#"{"op":"message"}"#).unwrap();
        // The number of attempts does not matter.
        let row = ChatPendingDelivery {
            id: 1,
            thread_id: String::new(),
            actor_id: String::new(),
            message_id: String::new(),
            payload_json: Vec::new(),
            attempts: 500,
            created_at_ms: 0,
        };
        assert!(!expired(&row, &payload, false, GIVE_UP_MS));
        assert!(expired(&row, &payload, false, GIVE_UP_MS + 1));
        assert!(!expired(&row, &payload, true, GIVE_UP_MS + 1));
        payload.op = "call".into();
        assert!(expired(&row, &payload, true, CALL_GIVE_UP_MS + 1));
    }
}

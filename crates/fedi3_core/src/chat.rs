/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use hkdf::Hkdf;
use pqcrypto_kyber::kyber768;
use pqcrypto_traits::kem::{Ciphertext as _, PublicKey as _, SecretKey as _, SharedSecret as _};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tracing::{debug, warn};

use crate::ap::ApState;
use crate::http_sig::{sign_bytes_rsa_sha256, verify_bytes_rsa_sha256};
use crate::social_db::{ChatMessage, ChatThread, CollectionPage, SocialDb};
use crate::ui_events::UiEvent;
use fedi3_protocol::RelayHttpRequest;

const CHAT_VERSION: u32 = 1;
const CHAT_PREKEY_TARGET: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatSendOutcome {
    /// The recipient core acknowledged the envelope over P2P.
    Sent,
    /// The envelope was stored in a mailbox for later delivery.
    Queued,
    /// The relay accepted the HTTP POST, but the recipient core may be offline:
    /// the relay does not queue chat envelopes, so this needs a retry.
    RelayAccepted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatPreKey {
    pub id: String,
    pub public_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatBundle {
    pub v: u32,
    pub actor: String,
    pub peer_id: String,
    pub did: Option<String>,
    pub device_id: String,
    pub kem_public_b64: String,
    pub prekeys: Vec<ChatPreKey>,
    pub created_at_ms: i64,
    pub signature_b64: Option<String>,
}

pub use fedi3_protocol::chat::ChatEnvelope;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatPayload {
    pub op: String,
    pub text: Option<String>,
    pub reply_to: Option<String>,
    pub message_id: Option<String>,
    pub status: Option<String>,
    pub thread_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<ChatAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatAttachment {
    pub id: String,
    pub url: String,
    #[serde(rename = "mediaType", alias = "media_type", default)]
    pub media_type: String,
    pub name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub blurhash: Option<String>,
}

pub fn ensure_chat_keys(state: &ApState) -> Result<()> {
    if state.social.get_chat_identity_key()?.is_none() {
        let (pk, sk) = kyber768::keypair();
        state
            .social
            .set_chat_identity_key(&B64.encode(pk.as_bytes()), &B64.encode(sk.as_bytes()))?;
    }
    let prekey_count = state.social.count_unused_chat_prekeys()?;
    if prekey_count >= CHAT_PREKEY_TARGET {
        return Ok(());
    }
    let missing = CHAT_PREKEY_TARGET - prekey_count;
    for _ in 0..missing {
        let (pk, sk) = kyber768::keypair();
        let key_id = format!("prekey-{}", random_id());
        state.social.insert_chat_prekey(
            &key_id,
            &B64.encode(pk.as_bytes()),
            &B64.encode(sk.as_bytes()),
        )?;
    }
    Ok(())
}

pub fn build_chat_bundle(state: &ApState) -> Result<ChatBundle> {
    ensure_chat_keys(state)?;
    let (pub_b64, _secret_b64) = state
        .social
        .get_chat_identity_key()?
        .context("missing chat identity key")?;
    // No prekeys are advertised: every linked client of an account shares the chat
    // identity key, and an envelope is encrypted once for the account so all of them
    // must be able to decrypt it. A prekey belongs to a single device, so advertising
    // one would make the envelope unreadable on the other clients. Prekey decryption
    // remains supported for envelopes produced by older clients.
    let prekeys = Vec::new();
    let device_id = get_or_create_device_id(state)?;
    let actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let did = state
        .cfg
        .also_known_as
        .iter()
        .find(|s| s.starts_with("did:fedi3:"))
        .cloned();
    let mut bundle = ChatBundle {
        v: CHAT_VERSION,
        actor,
        peer_id: state.cfg.p2p_peer_id.clone().unwrap_or_default(),
        did,
        device_id,
        kem_public_b64: pub_b64,
        prekeys,
        created_at_ms: now_ms(),
        signature_b64: None,
    };
    let sig = sign_bundle(state, &bundle)?;
    bundle.signature_b64 = Some(B64.encode(sig));
    Ok(bundle)
}

pub async fn verify_bundle(state: &ApState, bundle: &ChatBundle) -> Result<()> {
    let sig_b64 = bundle
        .signature_b64
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing bundle signature"))?;
    let sig = B64.decode(sig_b64.as_bytes())?;
    let mut clone = bundle.clone();
    clone.signature_b64 = None;
    let bytes = serde_json::to_vec(&clone)?;
    // Self-sync bundles and envelopes are signed by this same account: verifying them with
    // the local public key avoids a network actor resolution that a device talking only to
    // the relay may not be able to perform.
    let public_key_pem = if is_local_actor(state, &bundle.actor) {
        state.cfg.public_key_pem.clone()
    } else {
        state
            .key_resolver
            .resolve_actor_summary_for_key_id(&bundle.actor)
            .await?
            .public_key_pem
    };
    verify_bytes_rsa_sha256(&public_key_pem, &bytes, &sig)?;
    Ok(())
}

pub fn encrypt_payload_for_bundle(
    state: &ApState,
    bundle: &ChatBundle,
    thread_id: &str,
    message_id: &str,
    payload: &ChatPayload,
) -> Result<ChatEnvelope> {
    let payload_bytes = serde_json::to_vec(payload)?;
    let (kem_key_id, kem_ct, shared) = select_kem_target(bundle)?;
    let key = derive_key(&shared, thread_id, message_id)?;
    let nonce = random_nonce();
    let cipher = Aes256Gcm::new_from_slice(&key)?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), payload_bytes.as_ref())
        .context("encrypt payload")?;
    let mut env = ChatEnvelope {
        v: CHAT_VERSION,
        thread_id: thread_id.to_string(),
        message_id: message_id.to_string(),
        sender_actor: format!(
            "{}/users/{}",
            state.cfg.public_base_url.trim_end_matches('/'),
            state.cfg.username
        ),
        sender_device: get_or_create_device_id(state)?,
        sender_peer_id: state.cfg.p2p_peer_id.clone().unwrap_or_default(),
        created_at_ms: now_ms(),
        kem_alg: "kyber768".to_string(),
        kem_ciphertext_b64: B64.encode(kem_ct.as_bytes()),
        kem_key_id,
        nonce_b64: B64.encode(nonce),
        ciphertext_b64: B64.encode(ciphertext),
        signature_b64: None,
    };
    let sig = sign_envelope(state, &env)?;
    env.signature_b64 = Some(B64.encode(sig));
    Ok(env)
}

pub async fn decrypt_envelope(state: &ApState, env: &ChatEnvelope) -> Result<ChatPayload> {
    verify_envelope(state, env).await?;
    let shared = if env.kem_key_id.starts_with("prekey-") {
        let Some(sec_b64) = state.social.get_chat_prekey_secret(&env.kem_key_id)? else {
            return Err(anyhow::anyhow!("missing prekey"));
        };
        state.social.mark_chat_prekey_used(&env.kem_key_id)?;
        let sk = kyber768::SecretKey::from_bytes(&B64.decode(sec_b64.as_bytes())?)?;
        kyber768::decapsulate(
            &kyber768::Ciphertext::from_bytes(&B64.decode(env.kem_ciphertext_b64.as_bytes())?)?,
            &sk,
        )
    } else {
        let (_pub, sec) = state
            .social
            .get_chat_identity_key()?
            .context("missing chat identity key")?;
        let sk = kyber768::SecretKey::from_bytes(&B64.decode(sec.as_bytes())?)?;
        kyber768::decapsulate(
            &kyber768::Ciphertext::from_bytes(&B64.decode(env.kem_ciphertext_b64.as_bytes())?)?,
            &sk,
        )
    };
    let key = derive_key(&shared, &env.thread_id, &env.message_id)?;
    let cipher = Aes256Gcm::new_from_slice(&key)?;
    let nonce = B64.decode(env.nonce_b64.as_bytes())?;
    if nonce.len() != 12 {
        return Err(anyhow::anyhow!("invalid nonce length"));
    }
    let ciphertext = B64.decode(env.ciphertext_b64.as_bytes())?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce), ciphertext.as_ref())
        .context("decrypt payload")?;
    let payload = serde_json::from_slice::<ChatPayload>(&plaintext)?;
    Ok(payload)
}

pub async fn store_incoming_payload(
    state: &ApState,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<()> {
    let local_actor = format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    if payload.op == crate::device_activity::OP {
        return crate::device_activity::handle_inbound(state, env, payload);
    }
    if payload.op == "call" {
        if let Some(action) = payload.action.as_deref() {
            if crate::live::LiveWire::is_live(action) {
                // Live signals are ephemeral and come from people outside any
                // chat thread: handle them and keep them out of the history.
                if now_ms().saturating_sub(env.created_at_ms) > 60_000 {
                    return Ok(());
                }
                if let Err(e) = handle_inbound_live(state, env, payload).await {
                    warn!(action=%action, "live signal failed: {e}");
                }
                return Ok(());
            }
            if crate::conference::ConferenceWire::is_conference(action) {
                if let Err(e) = handle_inbound_conference(state, env, payload).await {
                    warn!(thread=%env.thread_id, action=%action, "conference signal failed: {e}");
                }
            }
        }
    }
    store_incoming_payload_db(&state.social, &local_actor, env, payload)
}

/// Routes a live signal to the live state machine. Followers may watch a
/// followers-only live; the sender identity comes from the signed envelope.
async fn handle_inbound_live(
    state: &ApState,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<()> {
    let raw: serde_json::Value = serde_json::from_str(payload.text.as_deref().unwrap_or("{}"))?;
    let data = raw.get("data").unwrap_or(&raw);
    let wire: crate::live::LiveWire = serde_json::from_value(data.clone())?;
    // The same envelope can arrive directly, through the tunnel and from the
    // spool: a repeated join would replace a connection that is being set up.
    if !state.live.first_delivery(&env.message_id) {
        return Ok(());
    }
    let sender = crate::live::LiveSender {
        actor: env.sender_actor.trim().to_string(),
        device: env.sender_device.clone(),
        peer: Some(env.sender_peer_id.clone()),
    };
    let allowed = wire.action != crate::live::ACTION_JOIN
        || is_local_actor(state, &sender.actor)
        || state.social.is_follower(&sender.actor).unwrap_or(false);
    let outbound = state.live.on_inbound_from(&sender, &wire, allowed).await?;
    crate::ap::send_live_signals(state, outbound).await;
    Ok(())
}

/// Routes a conference signal to the local conference state machine and sends
/// the signals it produces (offers, renegotiations, candidates, roster).
async fn handle_inbound_conference(
    state: &ApState,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<()> {
    let raw: serde_json::Value = serde_json::from_str(payload.text.as_deref().unwrap_or("{}"))?;
    let data = raw.get("data").unwrap_or(&raw);
    let wire: crate::conference::ConferenceWire = serde_json::from_value(data.clone())?;
    let outbound = state
        .conference
        .on_inbound(&env.sender_actor, &wire)
        .await?;
    crate::ap::send_conference_signals(state, env.thread_id.trim(), outbound).await;
    Ok(())
}

/// H-17: DB-only implementation of inbound chat storage, shared by every inbound path.
///
/// A message is only stored when the thread already exists and the envelope sender is a member.
/// The only exception is the legitimate first DM: an unknown thread is created only when its id
/// is the deterministic hash of the sender and the local actor (i.e. the envelope recipient is
/// the local user). Everything else is logged and skipped, so no ghost threads are created.
fn message_operation_allowed(
    social: &SocialDb,
    message_id: &str,
    thread_id: &str,
    sender: &str,
    author_only: bool,
) -> Result<bool> {
    if social.get_chat_message_thread_id(message_id)?.as_deref() != Some(thread_id) {
        return Ok(false);
    }
    if author_only {
        return Ok(social
            .get_chat_message_meta(message_id)?
            .map(|(author, _)| author == sender)
            .unwrap_or(false));
    }
    Ok(true)
}

pub fn store_incoming_payload_db(
    social: &SocialDb,
    local_actor: &str,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<()> {
    let thread_id = env.thread_id.trim();
    if thread_id.is_empty() {
        return Err(anyhow::anyhow!("missing thread_id"));
    }
    let sender = env.sender_actor.trim();
    if sender.is_empty() {
        warn!(thread=%thread_id, "chat envelope without sender_actor; skipping");
        return Ok(());
    }
    let thread_exists = social.chat_thread_exists(thread_id)?;
    if !thread_exists {
        if payload.op == "message" {
            // A linked client bootstraps a thread from a spooled message even when the
            // pairing snapshot did not carry it (manual login, older snapshot). A message
            // signed by the local actor is a self-sync copy from another client of this
            // account, so the thread is a DM owned locally. A remote sender is a first
            // contact only when the thread id is the deterministic DM hash of the sender
            // and the local actor; any other unknown thread is a group.
            let mut dm_members = vec![
                sender.to_string(),
                local_actor.trim_end_matches('/').to_string(),
            ];
            dm_members.sort();
            dm_members.dedup();
            let sender_is_local = sender.trim_end_matches('/') == local_actor.trim_end_matches('/');
            let kind = if sender_is_local || thread_id == crate::ap::chat_dm_thread_id(&dm_members)
            {
                "dm"
            } else {
                "group"
            };
            let sender_role = if sender_is_local { "owner" } else { "member" };
            social.create_chat_thread(thread_id, kind, None)?;
            social.upsert_chat_member(thread_id, sender, sender_role)?;
            social.upsert_chat_member(thread_id, local_actor, "owner")?;
        } else if payload.op == "call" {
            // A call invite can precede any message: accept it when the thread id is the
            // deterministic hash of the sender and the local actor (existing first-DM path).
            let mut members = vec![
                sender.to_string(),
                local_actor.trim_end_matches('/').to_string(),
            ];
            members.sort();
            members.dedup();
            let expected_thread = crate::ap::chat_dm_thread_id(&members);
            let sender_is_local = sender.trim_end_matches('/') == local_actor.trim_end_matches('/');
            if sender_is_local || thread_id != expected_thread {
                warn!(
                    thread=%thread_id,
                    sender=%sender,
                    expected=%expected_thread,
                    "chat payload for unknown thread from a non-participant; skipping"
                );
                return Ok(());
            }
            social.create_chat_thread(thread_id, "dm", None)?;
            social.upsert_chat_member(thread_id, sender, "member")?;
            social.upsert_chat_member(thread_id, local_actor, "owner")?;
        } else if payload.op == "system" {
            // A group can be introduced by its creator: accept the first system message only if
            // the sender is in the announced member list and the local actor is a member too.
            let members = payload.members.clone().unwrap_or_default();
            let sender_listed = members
                .iter()
                .any(|m| m.trim_end_matches('/') == sender.trim_end_matches('/'));
            let local_listed = members
                .iter()
                .any(|m| m.trim_end_matches('/') == local_actor.trim_end_matches('/'));
            if !sender_listed || !local_listed {
                warn!(
                    thread=%thread_id,
                    sender=%sender,
                    "chat system message for unknown thread without valid membership; skipping"
                );
                return Ok(());
            }
        } else {
            warn!(
                thread=%thread_id,
                sender=%sender,
                op=%payload.op,
                "chat payload for unknown thread; skipping"
            );
            return Ok(());
        }
    } else if social.get_chat_member_role(thread_id, sender)?.is_none() {
        warn!(
            thread=%thread_id,
            sender=%sender,
            op=%payload.op,
            "chat payload from non-member; skipping"
        );
        return Ok(());
    }

    if payload.op == "pin" {
        if let Some(message_id) = payload.message_id.as_deref() {
            if social.get_chat_message_thread_id(message_id)?.as_deref() == Some(thread_id) {
                if payload.action.as_deref() == Some("unpin") {
                    social.clear_chat_pin(thread_id)?;
                } else {
                    social.set_chat_pin(thread_id, message_id, sender)?;
                }
            }
        }
    } else if payload.op == "call" {
        let call_id = payload.message_id.as_deref().unwrap_or_default();
        let action = payload.action.as_deref().unwrap_or("signal");
        // An invite that arrives late must not ring a finished call, but an
        // offer/answer/ICE delivered from the relay spool after a retry is
        // still useful. Dropping those after a minute left calls connected on
        // signaling yet without media.
        let max_age_ms = if action == "invite" { 60_000 } else { 600_000 };
        if now_ms().saturating_sub(env.created_at_ms) > max_age_ms {
            return Ok(());
        }
        let to = payload.targets.as_ref().and_then(|t| t.first());
        // Calls, like messages, require an existing thread and a member sender.
        let sender_is_local = sender.trim_end_matches('/') == local_actor.trim_end_matches('/');
        let to = if sender_is_local {
            // Copy of a signal another device of this account sent to somebody
            // else. The call state (answered, declined, left) matters here:
            // it stops this device ringing. SDP and ICE belong to the device
            // that owns the call.
            if !matches!(action, "invite" | "accept" | "decline" | "reject" | "leave") {
                return Ok(());
            }
            None
        } else if to.is_some_and(|to| to.trim_end_matches('/') != local_actor.trim_end_matches('/'))
        {
            return Ok(());
        } else {
            to
        };
        let raw: serde_json::Value = serde_json::from_str(payload.text.as_deref().unwrap_or("{}"))?;
        // The wire payload wraps signaling data alongside call metadata. The UI
        // consumes the inner SDP/ICE/media object from the signals endpoint.
        let data = raw.get("data").unwrap_or(&raw);
        social.insert_chat_call_signal(
            thread_id,
            sender,
            to.map(String::as_str),
            call_id,
            action,
            &serde_json::to_string(data)?,
        )?;
    } else if payload.op == "message" {
        social.create_chat_thread(thread_id, "dm", None)?;
        // Bootstrap already assigned the right role (the local actor is owner on a
        // self-sync thread); never downgrade an existing member.
        if social.get_chat_member_role(thread_id, sender)?.is_none() {
            social.upsert_chat_member(thread_id, sender, "member")?;
        }
        let msg = ChatMessage {
            message_id: env.message_id.clone(),
            thread_id: thread_id.to_string(),
            sender_actor: env.sender_actor.clone(),
            sender_device: env.sender_device.clone(),
            created_at_ms: env.created_at_ms,
            edited_at_ms: None,
            deleted: false,
            body_json: serde_json::to_string(payload)?,
        };
        social.insert_chat_message(&msg)?;
        social.touch_chat_thread(thread_id)?;
    } else if payload.op == "edit" {
        if let Some(message_id) = payload.message_id.as_deref() {
            if !message_operation_allowed(social, message_id, thread_id, sender, true)? {
                return Ok(());
            }
            social.update_chat_message_edit(message_id, &serde_json::to_string(payload)?)?;
        }
    } else if payload.op == "delete" {
        if let Some(message_id) = payload.message_id.as_deref() {
            if !message_operation_allowed(social, message_id, thread_id, sender, true)? {
                return Ok(());
            }
            social.mark_chat_message_deleted(message_id)?;
        }
    } else if payload.op == "system" {
        let title = payload.title.as_deref();
        social.create_chat_thread(thread_id, "group", title)?;
        if let Some(members) = payload.members.as_ref() {
            social.set_chat_members(thread_id, members)?;
            // The wire member list carries no roles. When the announcement is a self-sync
            // copy of our own system message (sender is the local actor), this account
            // created the group and must keep ownership locally.
            if sender.trim_end_matches('/') == local_actor.trim_end_matches('/') {
                social.upsert_chat_member(thread_id, local_actor, "owner")?;
            }
        }
        if let Some(action) = payload.action.as_deref() {
            if action == "delete_thread" {
                let _ = social.delete_chat_thread(thread_id);
                return Ok(());
            }
            if action == "add_member" {
                if let Some(targets) = payload.targets.as_ref() {
                    for actor in targets {
                        let _ = social.upsert_chat_member(thread_id, actor, "member");
                    }
                }
            } else if action == "remove_member" {
                if let Some(targets) = payload.targets.as_ref() {
                    for actor in targets {
                        let _ = social.remove_chat_member(thread_id, actor);
                    }
                }
            } else if action == "leave" {
                let was_owner = social
                    .get_chat_member_role(thread_id, sender)
                    .ok()
                    .flatten()
                    .as_deref()
                    == Some("owner");
                let _ = social.remove_chat_member(thread_id, sender);
                if was_owner {
                    if let Ok(members) = social.list_chat_members(thread_id) {
                        if let Some((next, _)) = members.first() {
                            let _ = social.upsert_chat_member(thread_id, next, "owner");
                        }
                    }
                }
                let _ = social.touch_chat_thread(thread_id);
            } else if action == "rename" {
                let _ = social.update_chat_thread_title(thread_id, title);
            }
        }
        let msg = ChatMessage {
            message_id: env.message_id.clone(),
            thread_id: thread_id.to_string(),
            sender_actor: env.sender_actor.clone(),
            sender_device: env.sender_device.clone(),
            created_at_ms: env.created_at_ms,
            edited_at_ms: None,
            deleted: false,
            body_json: serde_json::to_string(payload)?,
        };
        social.insert_chat_message(&msg)?;
        social.touch_chat_thread(thread_id)?;
    } else if payload.op == "receipt" {
        if let (Some(message_id), Some(status)) =
            (payload.message_id.as_deref(), payload.status.as_deref())
        {
            if !message_operation_allowed(social, message_id, thread_id, sender, false)? {
                return Ok(());
            }
            social.upsert_chat_message_status(message_id, &env.sender_actor, status)?;
            if matches!(status, "seen" | "read") {
                social.mark_chat_seen_through(thread_id, message_id, &env.sender_actor)?;
            }
        }
    } else if payload.op == "react" {
        if let (Some(message_id), Some(reaction)) =
            (payload.message_id.as_deref(), payload.reaction.as_deref())
        {
            if !message_operation_allowed(social, message_id, thread_id, sender, false)? {
                return Ok(());
            }
            let action = payload.action.as_deref().unwrap_or("add");
            if action == "remove" {
                let _ = social.remove_chat_reaction(message_id, &env.sender_actor, reaction);
            } else {
                let _ = social.add_chat_reaction(message_id, &env.sender_actor, reaction);
            }
            if let Ok(Some(thread_id)) = social.get_chat_message_thread_id(message_id) {
                let _ = social.touch_chat_thread(&thread_id);
            }
        }
    }
    Ok(())
}

pub async fn send_envelope_to_peer(
    state: &ApState,
    peer_id: &str,
    actor_id: &str,
    env: &ChatEnvelope,
) -> Result<ChatSendOutcome> {
    let bytes = serde_json::to_vec(env)?;
    let direct = async {
        anyhow::ensure!(!peer_id.is_empty(), "chat peer missing");
        let req = RelayHttpRequest {
            id: format!("chat-{}", random_id()),
            method: "POST".to_string(),
            path: "/_fedi3/chat/inbox".to_string(),
            query: "".to_string(),
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body_b64: B64.encode(&bytes),
        };
        let resp = state.delivery.p2p_request(peer_id, req).await?;
        anyhow::ensure!(
            (200..300).contains(&resp.status),
            "chat P2P status {}",
            resp.status
        );
        Ok(ChatSendOutcome::Sent)
    };
    let relay = async {
        // Give a healthy direct connection a short head start. A stale circuit
        // must not hold messages, invites and ICE behind its ten-second timeout.
        tokio::time::sleep(Duration::from_millis(300)).await;
        send_envelope_over_http(state, actor_id, &bytes).await
    };
    let (outcome, route) = first_chat_route(direct, relay).await;
    if outcome.is_ok() {
        match route {
            ChatRoute::Direct => {
                state.net.chat_direct_total.fetch_add(1, Ordering::Relaxed);
            }
            ChatRoute::Relay => {
                state.net.chat_relay_total.fetch_add(1, Ordering::Relaxed);
            }
        }
        return outcome;
    }
    // Mailboxes are a durability fallback, not a prerequisite for live delivery.
    if !peer_id.is_empty() {
        let req = RelayHttpRequest {
            id: format!("chat-{}", random_id()),
            method: "POST".to_string(),
            path: "/_fedi3/chat/inbox".to_string(),
            query: "".to_string(),
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body_b64: B64.encode(&bytes),
        };
        if state
            .delivery
            .store_in_mailboxes(peer_id, req, state.cfg.p2p_cache_ttl_secs)
            .await
            .is_ok()
        {
            state.net.chat_queued_total.fetch_add(1, Ordering::Relaxed);
            return Ok(ChatSendOutcome::Queued);
        }
    }
    outcome
}

/// Which route delivered an envelope; counted as a metric so the relay-free
/// share stays measurable (F2 acceptance criterion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChatRoute {
    Direct,
    Relay,
}

async fn first_chat_route<P, H>(direct: P, relay: H) -> (Result<ChatSendOutcome>, ChatRoute)
where
    P: std::future::Future<Output = Result<ChatSendOutcome>>,
    H: std::future::Future<Output = Result<ChatSendOutcome>>,
{
    tokio::pin!(direct, relay);
    tokio::select! {
        result = &mut direct => match result {
            Ok(outcome) => (Ok(outcome), ChatRoute::Direct),
            Err(direct_error) => (
                relay.await.with_context(|| format!("chat P2P failed: {direct_error}")),
                ChatRoute::Relay,
            ),
        },
        result = &mut relay => match result {
            Ok(outcome) => (Ok(outcome), ChatRoute::Relay),
            Err(relay_error) => (
                direct.await.with_context(|| format!("chat relay failed: {relay_error}")),
                ChatRoute::Direct,
            ),
        },
    }
}

async fn send_envelope_over_http(
    state: &ApState,
    actor_id: &str,
    bytes: &[u8],
) -> Result<ChatSendOutcome> {
    let url = format!("{}/_fedi3/chat/inbox", actor_id.trim_end_matches('/'));
    crate::net_policy::check_url_allowed(&url).await?;
    let resp = state
        .http
        .post(&url)
        .timeout(Duration::from_secs(8))
        .header("content-type", "application/json")
        .body(bytes.to_vec())
        .send()
        .await?;
    if resp.status().is_success() {
        debug!(actor=%actor_id, "chat delivered over relay HTTP");
        Ok(ChatSendOutcome::RelayAccepted)
    } else {
        Err(anyhow::anyhow!(
            "chat http delivery failed: {}",
            resp.status()
        ))
    }
}

/// Best-effort self-sync copy of a locally originated chat payload.
///
/// The envelope is encrypted for this account's own chat identity key and POSTed to the
/// account chat inbox on the relay transport (`relay_base_url`, not the public identity
/// anchor, which may be a static domain without the chat endpoint). The relay appends it
/// to the account spool, so every linked client of the account can then decrypt it, which
/// is what makes messages, edits, deletions, reactions, receipts, pins, system notices and
/// call signals visible on the other devices. Delivery to the real recipients is handled
/// separately; a missing relay or a failed POST must never fail the user-visible send.
pub async fn self_sync_chat_payload(
    state: &ApState,
    thread_id: &str,
    payload: &ChatPayload,
    envelope_message_id: &str,
) -> bool {
    let Some(relay_base) = state
        .cfg
        .relay_base_url
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return true;
    };
    let bundle = match build_chat_bundle(state) {
        Ok(bundle) => bundle,
        Err(e) => {
            debug!(error=%e, "self-sync bundle unavailable");
            return false;
        }
    };
    let env =
        match encrypt_payload_for_bundle(state, &bundle, thread_id, envelope_message_id, payload) {
            Ok(env) => env,
            Err(e) => {
                debug!(error=%e, "self-sync encryption failed");
                return false;
            }
        };
    let bytes = match serde_json::to_vec(&env) {
        Ok(bytes) => bytes,
        Err(e) => {
            debug!(error=%e, "self-sync serialization failed");
            return false;
        }
    };
    let url = format!(
        "{}/users/{}/_fedi3/chat/inbox",
        relay_base.trim_end_matches('/'),
        state.cfg.username
    );
    match state
        .http
        .post(&url)
        .timeout(Duration::from_secs(8))
        .header("content-type", "application/json")
        .body(bytes)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            debug!(thread=%thread_id, "chat payload self-synced to the account spool");
            true
        }
        Ok(resp) => {
            debug!(thread=%thread_id, status=%resp.status(), "self-sync rejected");
            false
        }
        Err(e) => {
            debug!(thread=%thread_id, error=%e, "self-sync failed");
            false
        }
    }
}

const CHAT_SPOOL_AFTER_META: &str = "chat_spool_after";
/// Foreground chat latency. Background and doze clients poll far less often:
/// this worker is one of the most expensive network wakeups on a phone.
const CHAT_SPOOL_POLL_SECS: u64 = 3;
const CHAT_SPOOL_BACKGROUND_SECS: u64 = 10;
const CHAT_SPOOL_DOZE_SECS: u64 = 30;

#[derive(Debug, serde::Deserialize)]
struct ChatSpoolPage {
    #[serde(default)]
    items: Vec<ChatSpoolItem>,
    #[serde(default)]
    latest_id: i64,
}

#[derive(Debug, serde::Deserialize)]
struct ChatSpoolItem {
    id: i64,
    envelope: serde_json::Value,
}

/// Relay chat spool poller: applies the envelopes the relay stored for this account to the
/// local database and wakes the UI. It only stores; nothing is re-broadcast here.
pub fn start_chat_spool_worker(
    state: ApState,
    relay_base: String,
    relay_token: String,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // The first poll runs immediately so a client that just came online
        // sees pending envelopes without waiting for the foreground cadence.
        poll_chat_spool_once(&state, &relay_base, &relay_token).await;
        loop {
            // Setting up a live takes several round trips and its viewers give
            // up on a silent broadcaster, so nothing may slow the poll then.
            let live = state.live.active().await;
            let pause = async {
                if live {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                } else {
                    crate::power::sleep(
                        CHAT_SPOOL_POLL_SECS,
                        CHAT_SPOOL_BACKGROUND_SECS,
                        CHAT_SPOOL_DOZE_SECS,
                    )
                    .await;
                }
            };
            tokio::select! {
                _ = pause => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                    continue;
                }
            }
            if *shutdown.borrow() {
                break;
            }
            poll_chat_spool_once(&state, &relay_base, &relay_token).await;
        }
    })
}

/// Live signals and device activity travel as chat envelopes but never become
/// part of a conversation.
pub(crate) fn is_ephemeral(payload: &ChatPayload) -> bool {
    payload.op == crate::device_activity::OP
        || (payload.op == "call"
            && payload
                .action
                .as_deref()
                .is_some_and(crate::live::LiveWire::is_live))
}

async fn poll_chat_spool_once(state: &ApState, relay_base: &str, relay_token: &str) {
    let cursor = state
        .social
        .get_local_meta(CHAT_SPOOL_AFTER_META)
        .ok()
        .flatten()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);
    let url = format!(
        "{}/_fedi3/chat/spool?user={}&after={}&limit=100",
        relay_base.trim_end_matches('/'),
        urlencoding::encode(&state.cfg.username),
        cursor
    );
    let resp = match state
        .http
        .get(&url)
        .timeout(Duration::from_secs(8))
        .bearer_auth(relay_token)
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(e) => {
            debug!(error=%e, "chat spool fetch failed");
            return;
        }
    };
    if !resp.status().is_success() {
        debug!(status=%resp.status(), "chat spool rejected");
        return;
    }
    let page: ChatSpoolPage = match resp.json().await {
        Ok(page) => page,
        Err(e) => {
            debug!(error=%e, "chat spool response invalid");
            return;
        }
    };
    let mut highest = cursor;
    for item in page.items {
        // The cursor always advances past an item that was consumed, even when the
        // envelope cannot be decrypted: retrying it forever would block the spool.
        highest = highest.max(item.id);
        let env = match serde_json::from_value::<ChatEnvelope>(item.envelope) {
            Ok(env) => env,
            Err(e) => {
                warn!(spool_id=item.id, error=%e, "chat spool envelope invalid");
                continue;
            }
        };
        let payload = match decrypt_envelope(state, &env).await {
            Ok(payload) => payload,
            Err(e) => {
                warn!(spool_id=item.id, error=%e, "chat spool envelope undecryptable");
                continue;
            }
        };
        // A message that is already stored came from another path (live delivery, or a
        // previous poll): do not acknowledge it again.
        let already_stored = state
            .social
            .get_chat_message_thread_id(&env.message_id)
            .ok()
            .flatten()
            .is_some();
        if let Err(e) = store_incoming_payload(state, &env, &payload).await {
            warn!(spool_id=item.id, error=%e, "chat spool store failed");
            continue;
        }
        if is_ephemeral(&payload) {
            // Nothing was stored in a thread: open chats have nothing to reload.
            continue;
        }
        if payload.op == "message" && !already_stored {
            // Storage succeeded: acknowledge it. Receipt delivery must not hold the
            // poller, so it runs in its own task.
            let state = state.clone();
            let env = env.clone();
            tokio::spawn(async move {
                if let Err(e) = crate::ap::send_chat_receipt(&state, &env, "delivered").await {
                    debug!(error=%e, "chat spool delivered receipt failed");
                }
            });
        }
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some(payload.op.clone()),
            Some(env.thread_id.clone()),
        ));
    }
    if highest > cursor {
        let _ = state
            .social
            .set_local_meta(CHAT_SPOOL_AFTER_META, &highest.to_string());
    }
    if page.latest_id > highest {
        debug!(
            cursor=%highest,
            latest=%page.latest_id,
            "chat spool has more envelopes to fetch"
        );
    }
}

/// Maximum accepted snapshot request body. The snapshot travels inside a sealed pairing
/// envelope (base64 adds ~33%), so it stays well below the relay pair-envelope cap.
pub const CHAT_SNAPSHOT_MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

const CHAT_SNAPSHOT_VERSION: u32 = 1;
/// Newest messages carried by one snapshot.
const CHAT_SNAPSHOT_MAX_MESSAGES: usize = 10_000;
/// Serialized snapshot budget for the messages array. The sealed pairing package is
/// base64-encoded and the relay caps pair envelopes at 16 MB, so the raw JSON must stay
/// around 8 MB to fit with margin.
const CHAT_SNAPSHOT_MAX_MESSAGES_BYTES: usize = 8 * 1024 * 1024;
const CHAT_SNAPSHOT_BYTE_MARGIN: usize = 64 * 1024;

/// Chat snapshot exchanged by QR pairing / manual login. Every field is defaulted so an
/// older or newer peer can import it without failing on missing or unknown fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatSnapshot {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub threads: Vec<SnapshotThread>,
    #[serde(default)]
    pub members: Vec<SnapshotMember>,
    #[serde(default)]
    pub messages: Vec<SnapshotMessage>,
    #[serde(default)]
    pub statuses: Vec<SnapshotStatus>,
    #[serde(default)]
    pub reactions: Vec<SnapshotReaction>,
    #[serde(default)]
    pub pins: Vec<SnapshotPin>,
    #[serde(default)]
    pub call_signals: Vec<SnapshotCallSignal>,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotThread {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub created_at_ms: i64,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotMember {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub actor_id: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub added_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotMessage {
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub sender_actor: String,
    #[serde(default)]
    pub sender_device: String,
    #[serde(default)]
    pub created_at_ms: i64,
    #[serde(default)]
    pub edited_at_ms: Option<i64>,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub body_json: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotStatus {
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub actor_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotReaction {
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub actor_id: String,
    #[serde(default)]
    pub reaction: String,
    #[serde(default)]
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotPin {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub message_id: String,
    #[serde(default)]
    pub pinned_by: String,
    #[serde(default)]
    pub pinned_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotCallSignal {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub from_actor: String,
    #[serde(default)]
    pub to_actor: Option<String>,
    #[serde(default)]
    pub call_id: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub data_json: String,
    #[serde(default)]
    pub created_at_ms: i64,
}

/// Build the chat snapshot of this client. Messages are capped both by count and by the
/// serialized size budget; `truncated` tells the importing client that older history is
/// missing from this package.
pub fn export_chat_snapshot(state: &ApState) -> Result<ChatSnapshot> {
    let threads = state
        .social
        .list_chat_threads_snapshot()?
        .into_iter()
        .map(|thread| SnapshotThread {
            thread_id: thread.thread_id,
            kind: thread.kind,
            title: thread.title,
            created_at_ms: thread.created_at_ms,
            updated_at_ms: thread.updated_at_ms,
        })
        .collect();
    let members = state
        .social
        .list_all_chat_members()?
        .into_iter()
        .map(|(thread_id, actor_id, role, added_at_ms)| SnapshotMember {
            thread_id,
            actor_id,
            role,
            added_at_ms,
        })
        .collect();
    let statuses = state
        .social
        .list_all_chat_statuses()?
        .into_iter()
        .map(
            |(message_id, actor_id, status, updated_at_ms)| SnapshotStatus {
                message_id,
                actor_id,
                status,
                updated_at_ms,
            },
        )
        .collect();
    let reactions = state
        .social
        .list_all_chat_reactions()?
        .into_iter()
        .map(
            |(message_id, actor_id, reaction, created_at_ms)| SnapshotReaction {
                message_id,
                actor_id,
                reaction,
                created_at_ms,
            },
        )
        .collect();
    let pins = state
        .social
        .list_all_chat_pins()?
        .into_iter()
        .map(
            |(thread_id, message_id, pinned_by, pinned_at_ms)| SnapshotPin {
                thread_id,
                message_id,
                pinned_by,
                pinned_at_ms,
            },
        )
        .collect();
    let call_signals = state
        .social
        .list_all_chat_call_signals()?
        .into_iter()
        .map(
            |(thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)| {
                SnapshotCallSignal {
                    thread_id,
                    from_actor,
                    to_actor,
                    call_id,
                    action,
                    data_json,
                    created_at_ms,
                }
            },
        )
        .collect();

    let mut snapshot = ChatSnapshot {
        v: CHAT_SNAPSHOT_VERSION,
        threads,
        members,
        messages: Vec::new(),
        statuses,
        reactions,
        pins,
        call_signals,
        truncated: false,
    };
    // Fetch one extra row to detect that the count cap was hit.
    let raw_messages = state
        .social
        .list_chat_messages_snapshot(CHAT_SNAPSHOT_MAX_MESSAGES as u32 + 1)?;
    let mut truncated = raw_messages.len() > CHAT_SNAPSHOT_MAX_MESSAGES;
    // Base size of everything except the messages array; each accepted message adds its
    // encoded length plus the separating comma. Newest messages are kept first.
    let mut budget_used = serde_json::to_vec(&snapshot)?.len();
    for message in raw_messages.into_iter().take(CHAT_SNAPSHOT_MAX_MESSAGES) {
        let record = SnapshotMessage {
            message_id: message.message_id,
            thread_id: message.thread_id,
            sender_actor: message.sender_actor,
            sender_device: message.sender_device,
            created_at_ms: message.created_at_ms,
            edited_at_ms: message.edited_at_ms,
            deleted: message.deleted,
            body_json: message.body_json,
        };
        let encoded_len = serde_json::to_vec(&record)?.len() + 1;
        if budget_used
            .saturating_add(encoded_len)
            .saturating_add(CHAT_SNAPSHOT_BYTE_MARGIN)
            > CHAT_SNAPSHOT_MAX_MESSAGES_BYTES
        {
            truncated = true;
            break;
        }
        budget_used = budget_used.saturating_add(encoded_len);
        snapshot.messages.push(record);
    }
    snapshot.truncated = truncated;
    Ok(snapshot)
}

/// Import a chat snapshot idempotently. Nothing is re-broadcast and no receipts are sent:
/// this only fills the local database of a newly linked client.
pub fn import_chat_snapshot(state: &ApState, snapshot: &ChatSnapshot) -> Result<()> {
    // Import in one transaction: the previous per-row helpers opened a
    // connection (and an implicit transaction) for every insert, which made
    // large histories take minutes and time out the pairing HTTP call.
    state.social.import_chat_snapshot(snapshot)
}

pub fn list_threads(
    state: &ApState,
    limit: u32,
    cursor: Option<i64>,
) -> Result<CollectionPage<ChatThread>> {
    state.social.list_chat_threads(limit, cursor)
}

pub fn list_messages(
    state: &ApState,
    thread_id: &str,
    limit: u32,
    cursor: Option<i64>,
) -> Result<CollectionPage<ChatMessage>> {
    state.social.list_chat_messages(thread_id, limit, cursor)
}

pub fn random_id() -> String {
    let mut bytes = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sign_bundle(state: &ApState, bundle: &ChatBundle) -> Result<Vec<u8>> {
    let mut clone = bundle.clone();
    clone.signature_b64 = None;
    let bytes = serde_json::to_vec(&clone)?;
    Ok(sign_bytes_rsa_sha256(&state.private_key_pem, &bytes)?)
}

fn sign_envelope(state: &ApState, env: &ChatEnvelope) -> Result<Vec<u8>> {
    let mut clone = env.clone();
    clone.signature_b64 = None;
    let bytes = serde_json::to_vec(&clone)?;
    Ok(sign_bytes_rsa_sha256(&state.private_key_pem, &bytes)?)
}

async fn verify_envelope(state: &ApState, env: &ChatEnvelope) -> Result<()> {
    let sig_b64 = env
        .signature_b64
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing signature"))?;
    let sig = B64.decode(sig_b64.as_bytes())?;
    let mut clone = env.clone();
    clone.signature_b64 = None;
    let bytes = serde_json::to_vec(&clone)?;
    // A self-sync envelope was signed by another client of this account, so its sender is
    // the local actor and the local public key verifies it without any network lookup.
    let public_key_pem = if is_local_actor(state, &env.sender_actor) {
        state.cfg.public_key_pem.clone()
    } else {
        state
            .key_resolver
            .resolve_actor_summary_for_key_id(&env.sender_actor)
            .await?
            .public_key_pem
    };
    verify_bytes_rsa_sha256(&public_key_pem, &bytes, &sig)?;
    Ok(())
}

fn local_actor(state: &ApState) -> String {
    format!(
        "{}/users/{}",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    )
}

pub(crate) fn is_local_actor(state: &ApState, actor: &str) -> bool {
    actor.trim_end_matches('/') == local_actor(state).trim_end_matches('/')
}

fn derive_key(
    shared: &kyber768::SharedSecret,
    thread_id: &str,
    message_id: &str,
) -> Result<[u8; 32]> {
    let hk = Hkdf::<Sha256>::new(Some(thread_id.as_bytes()), shared.as_bytes());
    let mut out = [0u8; 32];
    hk.expand(message_id.as_bytes(), &mut out)
        .map_err(|_| anyhow::anyhow!("hkdf expand failed"))?;
    Ok(out)
}

fn select_kem_target(
    bundle: &ChatBundle,
) -> Result<(String, kyber768::Ciphertext, kyber768::SharedSecret)> {
    if let Some(pk) = bundle.prekeys.first() {
        let public = kyber768::PublicKey::from_bytes(&B64.decode(pk.public_b64.as_bytes())?)?;
        let (ss, ct) = kyber768::encapsulate(&public);
        return Ok((pk.id.clone(), ct, ss));
    }
    let public = kyber768::PublicKey::from_bytes(&B64.decode(bundle.kem_public_b64.as_bytes())?)?;
    let (ss, ct) = kyber768::encapsulate(&public);
    Ok(("identity".to_string(), ct, ss))
}

fn random_nonce() -> [u8; 12] {
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    nonce
}

fn get_or_create_device_id(state: &ApState) -> Result<String> {
    device_id(&state.social)
}

/// Stable id of this installation; the account's other devices have their own.
pub fn device_id(social: &SocialDb) -> Result<String> {
    if let Some(v) = social.get_local_meta("chat_device_id")? {
        if !v.trim().is_empty() {
            return Ok(v);
        }
    }
    let id = format!("dev-{}", random_id());
    social.set_local_meta("chat_device_id", &id)?;
    Ok(id)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod route_tests {
    use super::*;

    #[test]
    fn received_media_accepts_legacy_types_and_serializes_canonically() {
        for (field, media_type) in [("mediaType", "audio/mp4"), ("media_type", "video/mp4")] {
            let attachment: ChatAttachment = serde_json::from_value(serde_json::json!({
                "id": "note", "url": "https://example.invalid/media/note", field: media_type
            }))
            .unwrap();
            assert_eq!(attachment.media_type, media_type);
            let encoded = serde_json::to_value(attachment).unwrap();
            assert_eq!(encoded["mediaType"], media_type);
            assert!(encoded.get("media_type").is_none());
        }
        let attachment: ChatAttachment = serde_json::from_value(serde_json::json!({
            "id": "legacy", "url": "https://example.invalid/media/note.m4a"
        }))
        .unwrap();
        assert!(attachment.media_type.is_empty());
    }

    #[tokio::test]
    async fn stalled_direct_route_does_not_delay_live_relay() {
        let direct = std::future::pending::<Result<ChatSendOutcome>>();
        let outcome = tokio::time::timeout(
            Duration::from_millis(100),
            first_chat_route(direct, async { Ok(ChatSendOutcome::RelayAccepted) }),
        )
        .await
        .unwrap()
        .0
        .unwrap();
        assert_eq!(outcome, ChatSendOutcome::RelayAccepted);
    }
    #[tokio::test]
    async fn failed_relay_keeps_waiting_for_direct_delivery() {
        let direct = async {
            tokio::task::yield_now().await;
            Ok(ChatSendOutcome::Sent)
        };
        assert_eq!(
            first_chat_route(direct, async { Err(anyhow::anyhow!("relay offline")) })
                .await
                .0
                .unwrap(),
            ChatSendOutcome::Sent
        );
    }
    #[tokio::test]
    async fn both_routes_failing_is_not_reported_as_delivered() {
        assert!(
            first_chat_route(async { Err(anyhow::anyhow!("P2P offline")) }, async {
                Err(anyhow::anyhow!("relay offline"))
            })
            .await
            .0
            .is_err()
        );
    }
}

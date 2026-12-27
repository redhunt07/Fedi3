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
/// Envelope version encrypted with the hybrid post-quantum KEM.
const CHAT_VERSION_HYBRID: u32 = 2;
const CHAT_PREKEY_TARGET: u32 = 20;
/// The inbox accepts 256 KiB envelopes; text compresses, so allow for its real size.
const MAX_CHAT_PAYLOAD_BYTES: usize = 4 * 1024 * 1024;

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
    /// Hybrid key of accounts whose relay and linked devices can all read it. It has
    /// its own signature: `signature_b64` must keep verifying on clients that drop
    /// fields they do not know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pq: Option<HybridKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HybridKey {
    pub alg: String,
    pub public_b64: String,
    pub signature_b64: String,
}

fn hybrid_key_signing_bytes(actor: &str, alg: &str, public_b64: &str) -> Vec<u8> {
    format!("fedi3-chat-hybrid-key/v1\n{actor}\n{alg}\n{public_b64}").into_bytes()
}

/// Keys derived from the chat identity that all linked devices share.
pub(crate) fn account_keys(social: &SocialDb) -> Result<crate::pq::AccountKeys> {
    let (_public, secret) = social
        .get_chat_identity_key()?
        .context("missing chat identity key")?;
    crate::pq::AccountKeys::derive(&B64.decode(secret.as_bytes())?)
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
    /// Custom emoji used in `text`, carried like the `Emoji` tags of a post so
    /// the receiver shows the picture even for a shortcode it has never seen.
    /// Optional and ignored by older clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emojis: Option<Vec<ChatEmoji>>,
}

/// A custom emoji named in a chat message: its `:shortcode:` and image URL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEmoji {
    pub name: String,
    pub url: String,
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
    /// Encrypted preview of an encrypted file (see `chat_media`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    /// Recorded in the chat: a voice or a video message, not a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<bool>,
    #[serde(
        rename = "durationMs",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub duration_ms: Option<u64>,
    /// Loudness along a voice message, one hexadecimal digit for each bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waveform: Option<String>,
}

pub fn ensure_chat_keys(state: &ApState) -> Result<()> {
    if state.social.get_chat_identity_key()?.is_none() {
        let (pk, sk) = kyber768::keypair();
        // Startup tasks may race here: they must all end up with the first key.
        state
            .social
            .init_chat_identity_key(&B64.encode(pk.as_bytes()), &B64.encode(sk.as_bytes()))?;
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
        pq: None,
    };
    let sig = sign_bundle(state, &bundle)?;
    bundle.signature_b64 = Some(B64.encode(sig));
    if hybrid_ready(state) {
        let public_b64 = account_keys(&state.social)?.public_b64();
        let bytes = hybrid_key_signing_bytes(&bundle.actor, crate::pq::ALG, &public_b64);
        bundle.pq = Some(HybridKey {
            alg: crate::pq::ALG.to_string(),
            public_b64,
            signature_b64: B64.encode(sign_bytes_rsa_sha256(&state.private_key_pem, &bytes)?),
        });
    }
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
    clone.pq = None;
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
    if let Some(pq) = &bundle.pq {
        verify_bytes_rsa_sha256(
            &public_key_pem,
            &hybrid_key_signing_bytes(&bundle.actor, &pq.alg, &pq.public_b64),
            &B64.decode(pq.signature_b64.as_bytes())?,
        )
        .context("hybrid key signature")?;
    }
    if !is_local_actor(state, &bundle.actor) {
        let key = crate::contact_keys::observe(state, &bundle.actor, &public_key_pem)?;
        if key.held() {
            return Err(crate::contact_keys::KeyHeld(key.actor).into());
        }
    }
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
    if let Some(pq) = bundle.pq.as_ref().filter(|pq| pq.alg == crate::pq::ALG) {
        return encrypt_hybrid(state, pq, thread_id, message_id, &payload_bytes);
    }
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
        kem_alg: fedi3_protocol::chat::KEM_LEGACY.to_string(),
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

fn encrypt_hybrid(
    state: &ApState,
    pq: &HybridKey,
    thread_id: &str,
    message_id: &str,
    payload: &[u8],
) -> Result<ChatEnvelope> {
    let (kem_ciphertext, shared) = crate::pq::encapsulate(&B64.decode(&pq.public_b64)?)?;
    let nonce = random_nonce();
    let mut env = ChatEnvelope {
        v: CHAT_VERSION_HYBRID,
        thread_id: thread_id.to_string(),
        message_id: message_id.to_string(),
        sender_actor: local_actor(state),
        sender_device: get_or_create_device_id(state)?,
        sender_peer_id: state.cfg.p2p_peer_id.clone().unwrap_or_default(),
        created_at_ms: now_ms(),
        kem_alg: crate::pq::ALG.to_string(),
        kem_ciphertext_b64: B64.encode(kem_ciphertext),
        kem_key_id: "identity".to_string(),
        nonce_b64: B64.encode(nonce),
        ciphertext_b64: String::new(),
        signature_b64: None,
    };
    let sealed = crate::pq::aead_seal(
        &hybrid_message_key(&shared, &env),
        &nonce,
        &hybrid_aad(&env)?,
        &crate::pq::pack(payload)?,
    )?;
    env.ciphertext_b64 = B64.encode(sealed);
    env.signature_b64 = Some(B64.encode(sign_envelope(state, &env)?));
    Ok(env)
}

fn decrypt_hybrid(keys: &crate::pq::AccountKeys, env: &ChatEnvelope) -> Result<Vec<u8>> {
    let shared = keys.decapsulate(&B64.decode(&env.kem_ciphertext_b64)?)?;
    let packed = crate::pq::aead_open(
        &hybrid_message_key(&shared, env),
        &B64.decode(&env.nonce_b64)?,
        &hybrid_aad(env)?,
        &B64.decode(&env.ciphertext_b64)?,
    )?;
    crate::pq::unpack(&packed, MAX_CHAT_PAYLOAD_BYTES)
}

fn hybrid_message_key(shared: &[u8; 32], env: &ChatEnvelope) -> [u8; 32] {
    crate::pq::derive_key(
        shared,
        env.thread_id.as_bytes(),
        &[b"fedi3-chat/v2\0", env.message_id.as_bytes()],
    )
}

/// Everything in the envelope except the ciphertext itself and the signature.
fn hybrid_aad(env: &ChatEnvelope) -> Result<Vec<u8>> {
    let mut header = env.clone();
    header.ciphertext_b64 = String::new();
    header.signature_b64 = None;
    Ok(serde_json::to_vec(&header)?)
}

pub async fn decrypt_envelope(state: &ApState, env: &ChatEnvelope) -> Result<ChatPayload> {
    verify_envelope(state, env).await?;
    if env.kem_alg == crate::pq::ALG {
        anyhow::ensure!(env.v == CHAT_VERSION_HYBRID, "envelope version mismatch");
        let plaintext = decrypt_hybrid(&account_keys(&state.social)?, env)?;
        return Ok(serde_json::from_slice(&plaintext)?);
    }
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
    let local_actor = local_actor(state);
    if payload.op == crate::device_activity::OP {
        return crate::device_activity::handle_inbound(state, env, payload);
    }
    if payload.op == crate::story_seen::OP {
        return crate::story_seen::handle_inbound(state, env, payload);
    }
    if payload.op == crate::contact_keys::OP {
        return crate::contact_keys::handle_inbound(state, env, payload);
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
                if now_ms().saturating_sub(env.created_at_ms) > RING_MS {
                    if action == crate::conference::ACTION_START {
                        store_incoming_payload_db(&state.social, &local_actor, env, payload)?;
                    }
                    return Ok(());
                }
                if let Err(e) = handle_inbound_conference(state, env, payload).await {
                    warn!(thread=%env.thread_id, action=%action, "conference signal failed: {e}");
                }
                if is_ephemeral(payload) {
                    return Ok(());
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
    if !state.conference.first_delivery(&env.message_id) {
        return Ok(());
    }
    let outbound = state
        .conference
        .on_inbound(&env.sender_actor, &wire)
        .await?;
    if wire.action != crate::conference::ACTION_HOST {
        // The app reads the new offer or candidate now instead of at its next poll.
        let _ = state.ui_events.send(UiEvent::new(
            "chat",
            Some("call".to_string()),
            Some(env.thread_id.trim().to_string()),
        ));
    }
    crate::ap::send_conference_signals(state, outbound).await;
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

/// Whether the id is the one of a chat between two people.
pub fn is_direct_thread(thread_id: &str) -> bool {
    thread_id.starts_with("urn:fedi3:chat:dm:")
}

/// Whether `actor` may remove other members of a group. When this device does not know the
/// creator every member may, as before: otherwise nobody could.
pub fn may_remove_members(social: &SocialDb, thread_id: &str, actor: &str) -> Result<bool> {
    Ok(match social.chat_group_creator(thread_id)? {
        Some(creator) if creator != actor => matches!(
            social.get_chat_member_role(thread_id, actor)?.as_deref(),
            Some("owner" | "admin")
        ),
        _ => true,
    })
}

/// Applies what another member announces about a group. Returns the notice to show, or
/// `None` when nothing changed.
///
/// Everybody may rename the group, invite and leave. Only the creator deletes the group and
/// removes people. Direct chats have no such changes: whoever deletes one deletes their own
/// copy.
fn apply_group_change(
    social: &SocialDb,
    thread_id: &str,
    sender: &str,
    payload: &ChatPayload,
    known: bool,
) -> Result<Option<ChatPayload>> {
    let action = payload.action.as_deref().unwrap_or("");
    let targets = payload.targets.as_deref().unwrap_or_default();
    let refused = |reason: &str| {
        warn!(thread=%thread_id, sender=%sender, action=%action, "chat change refused: {reason}");
        Ok(None)
    };
    if is_direct_thread(thread_id) {
        return refused("direct chat");
    }
    let mut notice = payload.clone();
    match action {
        "delete_thread" => {
            let creator = social.chat_group_creator(thread_id)?;
            if creator.as_deref() == Some(sender) {
                social.delete_chat_thread(thread_id)?;
                return Ok(None);
            }
            if creator.is_some() {
                return refused("not the creator");
            }
            // The history stays: this device cannot tell who created the group.
            social.remove_chat_member(thread_id, sender)?;
            notice.action = Some("leave".to_string());
            notice.text = Some("Left the group".to_string());
        }
        "leave" => {
            let was_owner =
                social.get_chat_member_role(thread_id, sender)?.as_deref() == Some("owner");
            social.remove_chat_member(thread_id, sender)?;
            if was_owner {
                if let Some((next, _)) = social.list_chat_members(thread_id)?.first() {
                    social.upsert_chat_member(thread_id, next, "owner")?;
                }
            }
        }
        "remove_member" => {
            let only_self = targets.iter().all(|target| target == sender);
            if !only_self && !may_remove_members(social, thread_id, sender)? {
                return refused("not the creator");
            }
            for target in targets {
                social.remove_chat_member(thread_id, target)?;
            }
        }
        "add_member" | "create_group" => {
            social.create_chat_thread(thread_id, "group", payload.title.as_deref())?;
            // The list can only grow, and the notice names everybody who was added.
            let mut added = Vec::new();
            for actor in payload.members.iter().flatten().chain(targets) {
                let actor = actor.trim().trim_end_matches('/');
                if !actor.is_empty() && social.get_chat_member_role(thread_id, actor)?.is_none() {
                    social.upsert_chat_member(thread_id, actor, "member")?;
                    added.push(actor);
                }
            }
            if known {
                notice.action = Some("add_member".to_string());
                if !added.is_empty() {
                    notice.text = Some(format!("Added: {}", added.join(", ")));
                }
            }
        }
        "rename" => social.update_chat_thread_title(thread_id, payload.title.as_deref())?,
        _ => {}
    }
    Ok(Some(notice))
}

/// Groups that somebody the user does not know can open before the user writes in one.
const STRANGER_GROUPS_PER_SENDER: u32 = 3;

/// The same limit for all the people the user does not know together.
const STRANGER_GROUPS_TOTAL: u32 = 50;

/// Whether `sender` may introduce a group this device does not know yet.
///
/// People the user follows or wrote to directly always can. The others are limited, so that
/// nobody fills the list of chats, but not refused: an invitation from a new contact, and the
/// groups a new device rebuilds from the relay, still arrive.
fn may_open_group(
    social: &SocialDb,
    thread_id: &str,
    local_actor: &str,
    sender: &str,
) -> Result<bool> {
    if social.get_following_status(sender)?.is_some()
        || social.wrote_directly_to(local_actor, sender)?
    {
        return Ok(true);
    }
    let (by_sender, total) = social.count_unanswered_groups(local_actor, sender)?;
    let allowed = by_sender < STRANGER_GROUPS_PER_SENDER && total < STRANGER_GROUPS_TOTAL;
    if !allowed {
        warn!(thread=%thread_id, sender=%sender, "too many groups opened by strangers; skipping");
    }
    Ok(allowed)
}

/// Whether [`store_incoming_payload`] left out a message or a group, so that nothing is
/// shown and nothing is acknowledged for it.
pub(crate) fn was_refused(
    social: &SocialDb,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<bool> {
    Ok(match payload.op.as_str() {
        "message" | crate::private_posts::OP => social
            .get_chat_message_thread_id(&env.message_id)?
            .is_none(),
        "system" => {
            payload.action.as_deref() != Some("delete_thread")
                && !social.chat_thread_exists(&env.thread_id)?
        }
        _ => false,
    })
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
    if crate::private_posts::is_friends_thread(thread_id) {
        // Not a chat: the list of friends belongs to its owner and has its own rules.
        return crate::private_posts::store_friends_payload(social, local_actor, env, payload);
    }
    let from_own_device = sender.trim_end_matches('/') == local_actor.trim_end_matches('/');
    let direct = is_direct_thread(thread_id);
    // The id of a direct chat names its two people. If somebody else opened the thread
    // first, it still belongs to them alone.
    if direct && !from_own_device {
        let mut pair = vec![
            sender.to_string(),
            local_actor.trim_end_matches('/').to_string(),
        ];
        pair.sort();
        if thread_id == crate::ap::chat_dm_thread_id(&pair)
            && social.chat_thread_exists(thread_id)?
        {
            let members = social.list_chat_members(thread_id)?;
            if members.len() != 2 || !members.iter().any(|(actor, _)| actor == sender) {
                social.set_direct_chat(thread_id, local_actor, sender)?;
            }
        }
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
                if !may_open_group(social, thread_id, local_actor, sender)? {
                    return Ok(());
                }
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
            if !sender_listed || !local_listed || direct {
                warn!(
                    thread=%thread_id,
                    sender=%sender,
                    "chat system message for unknown thread without valid membership; skipping"
                );
                return Ok(());
            }
            if !from_own_device && !may_open_group(social, thread_id, local_actor, sender)? {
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
        let rings = matches!(action, "invite" | crate::conference::ACTION_START);
        let age_ms = now_ms().saturating_sub(env.created_at_ms);
        // Calls, like messages, require an existing thread and a member sender.
        let sender_is_local = sender.trim_end_matches('/') == local_actor.trim_end_matches('/');
        let max_age_ms = if rings || (sender_is_local && is_call_state(action)) {
            // The call may have been answered on another device long ago.
            MISSED_CALL_MS
        } else {
            600_000
        };
        if age_ms > max_age_ms {
            return Ok(());
        }
        tracing::info!(action, age_ms, "call signal received");
        let missed = rings && age_ms > RING_MS;
        if missed && (sender_is_local || env.created_at_ms < crate::notifications::epoch(social)) {
            return Ok(());
        }
        let to = payload.targets.as_ref().and_then(|t| t.first());
        let to = if sender_is_local {
            // Copy of a signal another device of this account sent to somebody
            // else. The call state (answered, declined, left) matters here:
            // it stops this device ringing. SDP and ICE belong to the device
            // that owns the call.
            if !is_call_state(action) {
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
        if missed {
            social.insert_missed_call(thread_id, sender, call_id, data, env.created_at_ms)?;
            return Ok(());
        }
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
    } else if payload.op == crate::private_posts::OP {
        // The thread exists and the sender is one of its members: checked above.
        if crate::private_posts::is_community_thread(thread_id) {
            crate::private_posts::store_post(social, env, payload)?;
        }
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
    } else if payload.op == "system" && !from_own_device {
        if let Some(notice) = apply_group_change(social, thread_id, sender, payload, thread_exists)?
        {
            social.insert_chat_message(&ChatMessage {
                message_id: env.message_id.clone(),
                thread_id: thread_id.to_string(),
                sender_actor: env.sender_actor.clone(),
                sender_device: env.sender_device.clone(),
                created_at_ms: env.created_at_ms,
                edited_at_ms: None,
                deleted: false,
                body_json: serde_json::to_string(&notice)?,
            })?;
            social.touch_chat_thread(thread_id)?;
        }
    } else if payload.op == "system" {
        // Another device of this account: it already changed the thread the same way.
        let title = payload.title.as_deref();
        social.create_chat_thread(thread_id, "group", title)?;
        if let Some(members) = payload.members.as_ref() {
            social.set_chat_members(thread_id, members)?;
            // The wire member list carries no roles: this account created the group and
            // must keep ownership locally.
            social.upsert_chat_member(thread_id, local_actor, "owner")?;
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

/// A phone that wakes up or changes network keeps connections that look open and
/// answer nothing. After this time the same request also goes over a new one; the
/// receiver recognizes the copy.
const STALE_CONNECTION: Duration = Duration::from_secs(2);

/// Client that opens a connection for each request.
fn fresh_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        fedi3_protocol::net::guard_client(
            reqwest::Client::builder(),
            crate::net_policy::allow_private_fetch(),
        )
        .pool_max_idle_per_host(0)
        .redirect(crate::net_policy::redirect_policy())
        .user_agent(concat!("fedi3/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("valid HTTP client configuration")
    })
}

async fn post_envelope(
    http: &reqwest::Client,
    url: &str,
    bytes: &[u8],
) -> reqwest::Result<reqwest::Response> {
    http.post(url)
        .timeout(Duration::from_secs(8))
        .header("content-type", "application/json")
        .body(bytes.to_vec())
        .send()
        .await
}

async fn send_envelope_over_http(
    state: &ApState,
    actor_id: &str,
    bytes: &[u8],
) -> Result<ChatSendOutcome> {
    let url = format!("{}/_fedi3/chat/inbox", actor_id.trim_end_matches('/'));
    crate::net_policy::check_url_allowed(&url).await?;
    let pooled = post_envelope(&state.http, &url, bytes);
    let fresh = async {
        tokio::time::sleep(STALE_CONNECTION).await;
        post_envelope(fresh_client(), &url, bytes).await
    };
    tokio::pin!(pooled, fresh);
    let resp = tokio::select! {
        resp = &mut pooled => match resp {
            Ok(resp) => resp,
            Err(_) => fresh.await?,
        },
        resp = &mut fresh => match resp {
            Ok(resp) => resp,
            Err(_) => pooled.await?,
        },
    };
    if resp.status().is_success() {
        debug!(actor=%actor_id, "chat delivered over relay HTTP");
        let background = resp
            .headers()
            .get(fedi3_protocol::chat::RECIPIENT_PRESENCE_HEADER)
            .and_then(|v| match v.to_str() {
                Ok(fedi3_protocol::chat::RECIPIENT_AWAY) => Some("afk"),
                Ok(fedi3_protocol::chat::RECIPIENT_BUSY) => Some("busy"),
                _ => None,
            });
        if let Some(status) = background {
            if let Err(e) = state.social.set_actor_background(actor_id, status) {
                debug!(error=%e, "contact presence not updated");
            }
        }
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
    if payload.op == "call" && !payload.action.as_deref().is_some_and(is_call_state) {
        // SDP and ICE belong to the device that owns the call.
        return true;
    }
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
/// Cadence towards relays that answer at once, and after a failed request.
const CHAT_SPOOL_POLL_SECS: u64 = 3;
const CHAT_SPOOL_BACKGROUND_SECS: u64 = 10;
const CHAT_SPOOL_DOZE_SECS: u64 = 30;
const CHAT_SPOOL_PAGE: usize = 100;
/// How long the relay may hold a request until something arrives. An idle open
/// request costs a phone less than asking again every few seconds.
const CHAT_SPOOL_WAIT_SECS: u64 = 25;
const CHAT_SPOOL_BACKGROUND_WAIT_SECS: u64 = 50;
/// Lower bound between two held requests, so a misbehaving relay cannot spin us.
const CHAT_SPOOL_MIN_GAP: Duration = Duration::from_millis(200);

/// Set once every device of the account and its relay can read hybrid envelopes.
const HYBRID_READY_META: &str = "chat_hybrid_ready";
/// Spool id up to which an older version of this client consumed the spool. It
/// skipped hybrid envelopes for good, so they are read again once.
const HYBRID_RESCAN_META: &str = "chat_hybrid_rescan_until";

#[derive(Debug, serde::Deserialize)]
struct ChatSpoolPage {
    #[serde(default)]
    items: Vec<ChatSpoolItem>,
    #[serde(default)]
    latest_id: i64,
    /// Newest account record on the relay.
    #[serde(default)]
    account_cursor: i64,
    /// Only sent by relays that hold requests and carry hybrid envelopes.
    #[serde(default)]
    pq: Option<ChatSpoolPq>,
}

#[derive(Debug, serde::Deserialize)]
struct ChatSpoolPq {
    ready: bool,
}

#[derive(Debug, serde::Deserialize)]
struct ChatSpoolItem {
    id: i64,
    envelope: serde_json::Value,
}

/// Whether hybrid envelopes can be used for this account.
///
/// Without a relay nothing reports older linked devices, and there is no spool they
/// could lose messages from, so the hybrid KEM is used right away.
pub(crate) fn hybrid_ready(state: &ApState) -> bool {
    match state.cfg.relay_base_url.as_deref().map(str::trim) {
        None | Some("") => true,
        Some(_) => {
            matches!(state.social.get_local_meta(HYBRID_READY_META), Ok(Some(v)) if v == "1")
        }
    }
}

enum PollResult {
    /// More envelopes are waiting: fetch the next page immediately.
    More,
    /// The relay held the request, so the next one can follow immediately.
    Held,
    /// The relay is unreachable or answers at once: wait before asking again.
    Idle,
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
        if let Err(e) = ensure_chat_keys(&state).and_then(|()| schedule_hybrid_rescan(&state)) {
            warn!(error=%e, "chat spool setup failed");
        }
        let mut poller = SpoolPoller {
            state,
            relay_base,
            relay_token,
            account_seen: None,
        };
        // The first poll does not wait: a client that just came online sees
        // pending envelopes at once.
        let mut wait = 0;
        loop {
            // Leaving the background must not wait for a request held for longer.
            let result = tokio::select! {
                result = poller.poll(wait) => result,
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                    continue;
                }
            };
            wait = match crate::power::mode() {
                // Not answered yet: learn what the relay supports before holding.
                _ if poller.account_seen.is_none() => 0,
                crate::power::FOREGROUND => CHAT_SPOOL_WAIT_SECS,
                crate::power::BACKGROUND => CHAT_SPOOL_BACKGROUND_WAIT_SECS,
                _ => 0,
            };
            // Setting up a live takes several round trips and its viewers give
            // up on a silent broadcaster, so nothing may slow the poll then.
            let live = poller.state.live.active().await;
            let pause = async {
                match result {
                    PollResult::More => {}
                    PollResult::Held if wait > 0 => tokio::time::sleep(CHAT_SPOOL_MIN_GAP).await,
                    _ if live => tokio::time::sleep(Duration::from_secs(1)).await,
                    _ => {
                        crate::power::sleep(
                            CHAT_SPOOL_POLL_SECS,
                            CHAT_SPOOL_BACKGROUND_SECS,
                            CHAT_SPOOL_DOZE_SECS,
                        )
                        .await
                    }
                }
            };
            tokio::select! {
                _ = pause => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
            }
        }
    })
}

fn schedule_hybrid_rescan(state: &ApState) -> Result<()> {
    if state.social.get_local_meta(HYBRID_RESCAN_META)?.is_some() {
        return Ok(());
    }
    let consumed = state
        .social
        .get_local_meta(CHAT_SPOOL_AFTER_META)?
        .unwrap_or_else(|| "0".to_string());
    state.social.set_local_meta(HYBRID_RESCAN_META, &consumed)?;
    state.social.set_local_meta(CHAT_SPOOL_AFTER_META, "0")
}

/// Nobody waits longer than this for an answer.
const RING_MS: i64 = 60_000;

/// An invitation that comes later than it rings, because this device was off or
/// without a network, still tells of a missed call.
const MISSED_CALL_MS: i64 = 7 * 24 * 3_600_000;

/// Signals that say whether a call rings, was answered or is over. The others
/// set up the media and only matter to the two devices that talk.
fn is_call_state(action: &str) -> bool {
    matches!(action, "invite" | "accept" | "decline" | "reject" | "leave")
        || crate::conference::ConferenceWire::is_call_state(action)
}

/// Live signals, device activity and watched stories travel as chat envelopes but never become
/// part of a conversation.
pub(crate) fn is_ephemeral(payload: &ChatPayload) -> bool {
    payload.op == crate::device_activity::OP
        || payload.op == crate::story_seen::OP
        || payload.op == crate::contact_keys::OP
        || (payload.op == "call"
            && payload.action.as_deref().is_some_and(|action| {
                crate::live::LiveWire::is_live(action)
                    || (crate::conference::ConferenceWire::is_conference(action)
                        && !crate::conference::ConferenceWire::is_call_state(action))
            }))
}

struct SpoolPoller {
    state: ApState,
    relay_base: String,
    relay_token: String,
    /// Newest account record announced so far; the relay answers when it moves on.
    account_seen: Option<i64>,
}

impl SpoolPoller {
    fn meta(&self, key: &str) -> i64 {
        self.state
            .social
            .get_local_meta(key)
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0)
            .max(0)
    }

    async fn fetch(&self, cursor: i64, wait: u64) -> Result<ChatSpoolPage> {
        let mut url = format!(
            "{}/_fedi3/chat/spool?user={}&after={}&limit={}&pq={}&wait={}",
            self.relay_base.trim_end_matches('/'),
            urlencoding::encode(&self.state.cfg.username),
            cursor,
            CHAT_SPOOL_PAGE,
            account_keys(&self.state.social)?.id(),
            wait,
        );
        if let Some(seen) = self.account_seen {
            url.push_str(&format!("&account={seen}"));
        }
        let resp = self
            .state
            .http
            .get(&url)
            .timeout(Duration::from_secs(wait + 8))
            .bearer_auth(&self.relay_token)
            .send()
            .await?
            .error_for_status()?;
        Ok(resp.json().await?)
    }

    async fn poll(&mut self, wait: u64) -> PollResult {
        self.retry_deferred().await;
        let cursor = self.meta(CHAT_SPOOL_AFTER_META);
        let fetched = tokio::select! {
            page = self.fetch(cursor, wait) => page,
            // A different power profile wants a different wait.
            _ = crate::power::changed() => return PollResult::Held,
        };
        let page = match fetched {
            Ok(page) => page,
            Err(e) => {
                debug!(error=%e, "chat spool fetch failed");
                return PollResult::Idle;
            }
        };
        let held = page.pq.is_some();
        self.note_relay_state(&page);

        let rescan_until = self.meta(HYBRID_RESCAN_META);
        let received = page.items.len();
        let full = received >= CHAT_SPOOL_PAGE;
        let sent_at = |item: Option<&ChatSpoolItem>| {
            item.and_then(|item| item.envelope["created_at_ms"].as_i64())
        };
        let span = sent_at(page.items.first()).zip(sent_at(page.items.last()));
        let mut highest = cursor.max(page.latest_id);
        for item in page.items {
            highest = highest.max(item.id);
            let env = match serde_json::from_value::<ChatEnvelope>(item.envelope) {
                Ok(env) => env,
                Err(e) => {
                    warn!(spool_id=item.id, error=%e, "chat spool envelope invalid");
                    continue;
                }
            };
            if item.id <= rescan_until && env.kem_alg != crate::pq::ALG {
                continue;
            }
            if let Err(e) = apply_spooled(&self.state, &env).await {
                // The cursor moves on, so an envelope that may still become readable is
                // kept here. Dropping it would lose the message on this device only.
                warn!(spool_id=item.id, error=%e, "chat spool envelope deferred");
                if let Err(e) = self.state.social.defer_chat_envelope(&env, now_ms()) {
                    warn!(spool_id=item.id, error=%e, "chat spool envelope not stored");
                    // Fetch it again with the next page.
                    highest = item.id - 1;
                    break;
                }
            }
        }
        if highest > cursor {
            let _ = self
                .state
                .social
                .set_local_meta(CHAT_SPOOL_AFTER_META, &highest.to_string());
        }
        if let Some((first, last)) = span {
            self.state.sync.chat_page(first, last, now_ms(), received);
        }
        if full && highest > cursor {
            return PollResult::More;
        }
        self.state.sync.chat_done();
        if held {
            PollResult::Held
        } else {
            PollResult::Idle
        }
    }

    fn note_relay_state(&mut self, page: &ChatSpoolPage) {
        let Some(pq) = &page.pq else {
            // The account moved to a relay that would reject hybrid envelopes.
            let _ = self.state.social.set_local_meta(HYBRID_READY_META, "0");
            return;
        };
        let _ = self
            .state
            .social
            .set_local_meta(HYBRID_READY_META, if pq.ready { "1" } else { "0" });
        if pq.ready {
            if let Err(e) = crate::account_sync::enable_hybrid_state(&self.state) {
                warn!(error=%e, "account state upgrade deferred");
            }
        }
        if self
            .account_seen
            .is_some_and(|seen| page.account_cursor > seen)
        {
            self.state.social.account_notify.notify_one();
        }
        self.account_seen = Some(page.account_cursor);
        self.state.sync.account_target(page.account_cursor);
    }

    async fn retry_deferred(&self) {
        let due = match self.state.social.due_chat_envelopes(now_ms(), 20) {
            Ok(due) => due,
            Err(e) => {
                debug!(error=%e, "deferred chat envelopes unavailable");
                return;
            }
        };
        for (id, env) in due {
            let result = match apply_spooled(&self.state, &env).await {
                Ok(()) => self.state.social.remove_deferred_chat_envelope(id),
                Err(_) => self.state.social.postpone_chat_envelope(id, now_ms()),
            };
            if let Err(e) = result {
                debug!(error=%e, "deferred chat envelope not updated");
            }
        }
    }
}

/// UI event of a change that open chats must show and nobody has to be told about.
pub(crate) const SYNC_EVENT: &str = "sync";
/// A change to a friends list or a community that is not a post.
pub(crate) const FEED_EVENT: &str = "feed";

/// Whether a message can be news for whoever uses this device: written by somebody else,
/// after the device was linked.
pub(crate) fn is_news(state: &ApState, sender: &str, created_at_ms: i64) -> bool {
    !is_local_actor(state, sender) && created_at_ms >= crate::notifications::epoch(&state.social)
}

/// The UI event for a stored envelope: the app alerts on `message` and `system`.
pub(crate) fn message_event<'a>(state: &ApState, env: &ChatEnvelope, op: &'a str) -> &'a str {
    if crate::private_posts::is_feed_thread(&env.thread_id) {
        // Private posts have their own page: they neither ring nor count as a chat.
        return if op == crate::private_posts::OP {
            op
        } else {
            FEED_EVENT
        };
    }
    if matches!(op, "message" | "system") && !is_news(state, &env.sender_actor, env.created_at_ms) {
        SYNC_EVENT
    } else {
        op
    }
}

/// Applies one envelope from the spool. An error means it should be tried again;
/// envelopes that can never become valid are logged and count as handled.
async fn apply_spooled(state: &ApState, env: &ChatEnvelope) -> Result<()> {
    let payload = match decrypt_envelope(state, env).await {
        Ok(payload) => payload,
        Err(e) if e.is::<SenderKeyUnavailable>() => return Err(e),
        Err(e) => {
            warn!(message=%env.message_id, error=%e, "chat spool envelope undecryptable");
            return Ok(());
        }
    };
    if crate::ap::is_blocked_actor(state, &env.sender_actor) {
        return Ok(());
    }
    // A message that is already stored came from another path (live delivery, or a
    // previous poll): do not acknowledge it again.
    let already_stored = state
        .social
        .get_chat_message_thread_id(&env.message_id)?
        .is_some();
    store_incoming_payload(state, env, &payload).await?;
    if is_ephemeral(&payload) {
        // Nothing was stored in a thread: open chats have nothing to reload.
        return Ok(());
    }
    if was_refused(&state.social, env, &payload)? {
        return Ok(());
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
        Some(message_event(state, env, &payload.op).to_string()),
        Some(env.thread_id.clone()),
    ));
    Ok(())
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
    /// Stories and reels already watched. Not part of the conversations, but it goes to
    /// the same devices at the same time.
    #[serde(default)]
    pub stories_seen: Vec<crate::story_seen::SeenStory>,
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
        stories_seen: crate::story_seen::snapshot(&state.social)?,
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
    state.social.import_chat_snapshot(snapshot)?;
    crate::story_seen::import(state, &snapshot.stories_seen)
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

/// The sender's public key could not be fetched. It says nothing about the envelope,
/// so the caller must keep the message and try again.
#[derive(Debug)]
struct SenderKeyUnavailable(String);

impl std::fmt::Display for SenderKeyUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sender key unavailable: {}", self.0)
    }
}

impl std::error::Error for SenderKeyUnavailable {}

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
            .await
            .map_err(|error| SenderKeyUnavailable(error.to_string()))?
            .public_key_pem
    };
    verify_bytes_rsa_sha256(&public_key_pem, &bytes, &sig)?;
    // What a contact with a new key writes is still shown, next to the warning.
    if !is_local_actor(state, &env.sender_actor) {
        crate::contact_keys::observe(state, &env.sender_actor, &public_key_pem)?;
    }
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
    fn message_emoji_round_trip_and_optional() {
        // A message carries its custom emoji; the field is absent when unused
        // so older clients see the same payload as before.
        let plain = ChatPayload {
            op: "message".to_string(),
            text: Some("ciao".to_string()),
            reply_to: None,
            message_id: None,
            status: None,
            thread_id: None,
            attachments: None,
            action: None,
            targets: None,
            members: None,
            title: None,
            reaction: None,
            emojis: None,
        };
        let encoded = serde_json::to_value(&plain).unwrap();
        assert!(encoded.get("emojis").is_none());

        let with_emoji: ChatPayload = serde_json::from_value(serde_json::json!({
            "op": "message",
            "text": "ciao :blobcat:",
            "emojis": [{"name": ":blobcat:", "url": "https://a.test/blobcat.png"}]
        }))
        .unwrap();
        let carried = with_emoji.emojis.as_ref().unwrap();
        assert_eq!(carried.len(), 1);
        assert_eq!(carried[0].name, ":blobcat:");
        assert_eq!(carried[0].url, "https://a.test/blobcat.png");

        // An unknown field in a message from a newer client is ignored.
        let forward: ChatPayload =
            serde_json::from_str(r#"{"op":"message","text":"ok","future":true}"#).unwrap();
        assert_eq!(forward.text.as_deref(), Some("ok"));
    }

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

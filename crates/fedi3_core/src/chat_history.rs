/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Chat history exchange between the linked devices of one account.
//!
//! The relay spool delivers new messages at once but forgets them after 90 days and
//! only holds what was sent while the account used it. Every device therefore also
//! keeps an ordered log of the messages it stored or changed, and the others read it
//! from where they left off. Whatever a device missed arrives this way, including the
//! full history on a newly linked one.

use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};

use crate::ap::ApState;
use crate::chat::ChatSnapshot;
use crate::ui_events::UiEvent;

pub const PATH: &str = "/.fedi3/device/chat";
const PAGE_MESSAGES: u32 = 200;
/// Keeps a sealed page well inside one P2P frame.
const PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;

/// One page, encrypted with the key the linked devices share. The request signature
/// alone must not be enough to read somebody's conversations.
#[derive(Debug, Serialize, Deserialize)]
pub struct HistoryPage {
    pub after: i64,
    pub next: i64,
    /// Newest position of the sender, to show how much is missing. Not sent before 0.12.14.
    #[serde(default)]
    pub last: i64,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

fn aad(after: i64, next: i64) -> Vec<u8> {
    format!("fedi3-chat-history/v1\n{after}\n{next}").into_bytes()
}

fn history_key(state: &ApState) -> Result<[u8; 32]> {
    let keys = crate::chat::account_keys(&state.social)?;
    Ok(crate::pq::derive_key(
        keys.state_key(),
        b"fedi3-chat-history/v1",
        &[],
    ))
}

pub fn page(state: &ApState, after: i64) -> Result<HistoryPage> {
    use rand::Rng as _;
    let after = after.max(0);
    let (mut snapshot, next) = state
        .social
        .chat_history_page(after, PAGE_MESSAGES, PAGE_BYTES)?;
    if after == 0 {
        // The first visit of a device: later ones reach it through the spool.
        snapshot.stories_seen = crate::story_seen::snapshot(&state.social)?;
    }
    let mut nonce = [0u8; 12];
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut nonce);
    let sealed = crate::pq::aead_seal(
        &history_key(state)?,
        &nonce,
        &aad(after, next),
        &crate::pq::pack(&serde_json::to_vec(&snapshot)?)?,
    )?;
    Ok(HistoryPage {
        after,
        next,
        last: state.social.chat_history_last()?,
        nonce_b64: B64.encode(nonce),
        ciphertext_b64: B64.encode(sealed),
    })
}

fn open(state: &ApState, after: i64, page: &HistoryPage) -> Result<ChatSnapshot> {
    ensure!(
        page.after == after && page.next >= after,
        "unexpected chat history page"
    );
    let packed = crate::pq::aead_open(
        &history_key(state)?,
        &B64.decode(&page.nonce_b64)?,
        &aad(page.after, page.next),
        &B64.decode(&page.ciphertext_b64)?,
    )?;
    Ok(serde_json::from_slice(&crate::pq::unpack(
        &packed,
        MAX_PAGE_BYTES,
    )?)?)
}

/// Applies a page received from a linked device. Returns the cursor for the next one and
/// how many messages it carried.
pub fn apply(state: &ApState, after: i64, page: &HistoryPage) -> Result<(i64, usize)> {
    let snapshot = open(state, after, page)?;
    let items = snapshot.messages.len();
    crate::story_seen::import(state, &snapshot.stories_seen)?;
    // Messages of others that may still be news here, by conversation.
    let mut news = std::collections::HashSet::new();
    for message in &snapshot.messages {
        if crate::chat::is_news(state, &message.sender_actor, message.created_at_ms) {
            news.insert(message.thread_id.clone());
        }
    }
    let changed = state.social.import_chat_history(snapshot)?;
    for thread in changed {
        let kind = if news.contains(&thread) {
            "message"
        } else {
            crate::chat::SYNC_EVENT
        };
        let _ = state
            .ui_events
            .send(UiEvent::new("chat", Some(kind.into()), Some(thread)));
    }
    Ok((page.next, items))
}

/// Reads everything `peer` stored since the last visit.
pub async fn pull_peer(state: &ApState, peer: &str, did: &str) -> Result<()> {
    let cursor_key = format!("chat_history_after:{peer}");
    let mut after = state
        .social
        .get_local_meta(&cursor_key)?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    loop {
        let request = crate::device_sync::signed_get(state, did, PATH, format!("?after={after}"))?;
        let response = state.delivery.p2p_request(peer, request).await?;
        ensure!(
            response.status == 200,
            "linked device has no chat history: {}",
            response.status
        );
        let page: HistoryPage =
            serde_json::from_slice(&B64.decode(response.body_b64)?).context("chat history page")?;
        let last = page.last;
        let worker = state.clone();
        let (next, items) =
            tokio::task::spawn_blocking(move || apply(&worker, after, &page)).await??;
        if next == after {
            return Ok(());
        }
        state.sync.history_page(after, next, last, items);
        after = next;
        state
            .social
            .set_local_meta(&cursor_key, &after.to_string())?;
    }
}

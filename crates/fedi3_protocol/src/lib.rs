/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use serde::{Deserialize, Serialize};

/// Longest tunnel frame every released core and relay accepts. A longer one makes the
/// receiver close the whole tunnel, so neither side may send it.
pub const MAX_TUNNEL_FRAME_BYTES: usize = 16 * 1024 * 1024;
/// Room for the JSON around the body: identifiers, path, query and headers.
const TUNNEL_FRAME_OVERHEAD: usize = 1024 * 1024;
/// Largest body one tunnel frame can carry. Frames hold it as base64.
pub const MAX_TUNNEL_BODY_BYTES: usize = (MAX_TUNNEL_FRAME_BYTES - TUNNEL_FRAME_OVERHEAD) / 4 * 3;
/// Largest request body a relay may queue: it is delivered later inside an encrypted
/// envelope, which encodes it in base64 once more.
pub const MAX_SPOOLED_BODY_BYTES: usize = (MAX_TUNNEL_BODY_BYTES - TUNNEL_FRAME_OVERHEAD) / 4 * 3;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RelayHttpRequest {
    pub id: String,
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body_b64: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RelayHttpResponse {
    pub id: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body_b64: String,
}

pub mod jsonld;

#[cfg(feature = "net")]
pub mod net;

#[cfg(feature = "webpush")]
pub mod webpush;

pub mod receipts;
pub mod search;

#[cfg(feature = "crypto")]
pub mod crypto;

#[cfg(feature = "crypto")]
pub mod hybrid;

#[cfg(feature = "crypto")]
pub mod message_signature;

#[cfg(feature = "crypto")]
pub mod pqsig;

pub mod chat;

pub mod account_sync;

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::{anyhow, Context, Result};
use axum::body::Body;
use bytes::Bytes;
use fedi3_protocol::{RelayHttpRequest, RelayHttpResponse};
use http::{HeaderMap, Method, Uri};
use tokio::sync::{mpsc, oneshot, watch};
use tracing::{info, warn};

use crate::crypto_envelope::RequestOpener;
use crate::http_retry::send_with_retry;
use crate::http_sig::sign_request_rsa_sha256;
use crate::net_metrics::NetMetrics;
use crate::p2p::P2pConfig;
use crate::relay_bridge::handle_relay_http_request;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use crate::webrtc_transport::{
    Channel as RTCDataChannel, Connection as RTCPeerConnection,
    ConnectionState as RTCPeerConnectionState, DataChannelMessage,
    IceCandidateInit as RTCIceCandidateInit, IceServer as RTCIceServer,
    SessionDescription as RTCSessionDescription,
};

#[derive(Clone)]
pub struct WebrtcHandle {
    tx: mpsc::Sender<OutboundMsg>,
}

impl WebrtcHandle {
    pub async fn request(
        &self,
        peer_actor_url: &str,
        peer_id: &str,
        req: RelayHttpRequest,
    ) -> Result<RelayHttpResponse> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(OutboundMsg::Request {
                peer_actor_url: peer_actor_url.to_string(),
                peer_id: peer_id.to_string(),
                req,
                resp_tx: tx,
            })
            .await
            .context("webrtc send request")?;
        rx.await.context("webrtc response dropped")?
    }
}

enum OutboundMsg {
    Request {
        peer_actor_url: String,
        peer_id: String,
        req: RelayHttpRequest,
        resp_tx: oneshot::Sender<Result<RelayHttpResponse>>,
    },
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "t")]
enum WireMsg {
    #[serde(rename = "req")]
    Req { id: String, req: RelayHttpRequest },
    #[serde(rename = "resp")]
    Resp { id: String, resp: RelayHttpResponse },
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct SignalMsg {
    id: String,
    from_actor: String,
    session_id: String,
    kind: String,
    payload: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
struct PollResp {
    ok: bool,
    messages: Vec<SignalMsg>,
}

#[derive(Clone)]
struct ManagerCfg {
    self_peer_id: String,
    self_relay_base: String,
    private_key_pem: String,
    opener: RequestOpener,
    key_id: String,
    poll_secs: u64,
    connect_timeout_secs: u64,
    idle_ttl_secs: u64,
    ice_urls: Vec<String>,
    ice_username: Option<String>,
    ice_credential: Option<String>,
}

#[allow(dead_code)]
struct Session {
    session_id: String,
    remote_actor: String,
    remote_peer_id: String,
    remote_relay_base: String,
    pc: Arc<RTCPeerConnection>,
    last_used_ms: i64,
    /// Candidates are only accepted once the remote description is in place.
    remote_ready: bool,
    // For offerer flow:
    pending_resp: Option<oneshot::Sender<Result<RelayHttpResponse>>>,
    pending_req_id: Option<String>,
}

type Sessions = Arc<tokio::sync::Mutex<HashMap<String, Session>>>;

/// Requests that may be connecting at the same time. An unreachable peer takes
/// the whole connect timeout, and must not hold back requests to other peers.
const MAX_PARALLEL_REQUESTS: usize = 8;
/// Connections opened by others that are kept at the same time, in all and for each account.
const MAX_INCOMING_SESSIONS: usize = 64;
const MAX_INCOMING_PER_ACTOR: usize = 8;
const MAX_PENDING_SESSIONS: usize = 128;
const MAX_PENDING_PER_SESSION: usize = 64;
const PENDING_CANDIDATE_TTL_MS: i64 = 60_000;

/// ICE candidates received before the remote description they belong to. The two
/// travel as separate signals, so candidates often overtake the offer or answer.
/// They are kept by sender: only the other side of a session adds candidates to it.
#[derive(Default)]
struct PendingCandidates(
    std::sync::Mutex<HashMap<(String, String), (i64, Vec<RTCIceCandidateInit>)>>,
);

fn pending_key(actor: &str, session_id: &str) -> (String, String) {
    (
        actor.trim_end_matches('/').to_string(),
        session_id.to_string(),
    )
}

impl PendingCandidates {
    fn push(&self, actor: &str, session_id: &str, candidate: RTCIceCandidateInit) {
        let mut map = self.0.lock().unwrap();
        let key = pending_key(actor, session_id);
        // Anyone can send signals for sessions that never start.
        if !map.contains_key(&key) && map.len() >= MAX_PENDING_SESSIONS {
            return;
        }
        let (_, list) = map.entry(key).or_insert_with(|| (now_ms(), Vec::new()));
        if list.len() < MAX_PENDING_PER_SESSION {
            list.push(candidate);
        }
    }

    fn take(&self, actor: &str, session_id: &str) -> Vec<RTCIceCandidateInit> {
        self.0
            .lock()
            .unwrap()
            .remove(&pending_key(actor, session_id))
            .map(|(_, list)| list)
            .unwrap_or_default()
    }

    fn cleanup(&self, now: i64) {
        self.0
            .lock()
            .unwrap()
            .retain(|_, (at, _)| now.saturating_sub(*at) < PENDING_CANDIDATE_TTL_MS);
    }
}

impl Session {
    /// Session ids are no secret: only the account the session is with may signal in it.
    fn is_with(&self, actor: &str) -> bool {
        crate::ap::same_actor(&self.remote_actor, actor)
    }
}

/// Whether another connection from `actor` fits. Ours are not counted: we choose them.
async fn accepts_session(sessions: &Sessions, cfg: &ManagerCfg, actor: &str) -> bool {
    let ours = format!("{}-", cfg.self_peer_id);
    let guard = sessions.lock().await;
    let incoming = || guard.values().filter(|s| !s.session_id.starts_with(&ours));
    incoming().count() < MAX_INCOMING_SESSIONS
        && incoming().filter(|s| s.is_with(actor)).count() < MAX_INCOMING_PER_ACTOR
}

/// Removes a session and tells the waiting request, if any, why it ended.
async fn end_session(sessions: &Sessions, metrics: &NetMetrics, session_id: &str, reason: &str) {
    let session = {
        let mut guard = sessions.lock().await;
        let session = guard.remove(session_id);
        metrics.webrtc_sessions_set(guard.len() as u64);
        session
    };
    if let Some(session) = session {
        if let Some(tx) = session.pending_resp {
            let _ = tx.send(Err(anyhow!("{reason}")));
        }
        let _ = session.pc.close().await;
    }
}

/// Releases the session as soon as its connection fails, instead of waiting for
/// a timeout or for the idle cleanup.
fn watch_connection(
    pc: &RTCPeerConnection,
    sessions: &Sessions,
    metrics: &Arc<NetMetrics>,
    session_id: &str,
) {
    let sessions = sessions.clone();
    let metrics = metrics.clone();
    let session_id = session_id.to_string();
    pc.on_peer_connection_state_change(Box::new(move |state: RTCPeerConnectionState| {
        let sessions = sessions.clone();
        let metrics = metrics.clone();
        let session_id = session_id.clone();
        Box::pin(async move {
            if matches!(
                state,
                RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed
            ) {
                end_session(&sessions, &metrics, &session_id, "webrtc connection failed").await;
            }
        })
    }));
}

const FRAME_V1: u8 = 1;
// WebRTC DataChannel messages are practically limited (~16KB). Keep headroom for overhead.
const CHUNK_PAYLOAD_MAX: usize = 12 * 1024;
const ASSEMBLY_TTL_MS: i64 = 60_000;
const MAX_INFLIGHT_ASSEMBLIES: usize = 64;
const MAX_WIRE_BYTES: usize = 2 * 1024 * 1024;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn random_id() -> String {
    let mut b = [0u8; 16];
    use rand::Rng as _;
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut b);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

fn random_msg_id_16() -> [u8; 16] {
    let mut b = [0u8; 16];
    use rand::Rng as _;
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut b);
    b
}

fn msg_id_hex(id: &[u8; 16]) -> String {
    id.iter().map(|v| format!("{v:02x}")).collect()
}

fn build_frame(msg_id: &[u8; 16], total_len: u32, offset: u32, chunk: &[u8]) -> Bytes {
    // Frame format:
    // [0]      = version (1)
    // [1..17)  = msg_id (16 bytes)
    // [17..21) = total_len u32 LE
    // [21..25) = offset u32 LE
    // [25..]   = payload bytes
    let mut out = Vec::with_capacity(25 + chunk.len());
    out.push(FRAME_V1);
    out.extend_from_slice(msg_id);
    out.extend_from_slice(&total_len.to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(chunk);
    Bytes::from(out)
}

fn parse_frame(bytes: &[u8]) -> Option<([u8; 16], u32, u32, &[u8])> {
    if bytes.len() < 25 {
        return None;
    }
    if bytes[0] != FRAME_V1 {
        return None;
    }
    let mut msg_id = [0u8; 16];
    msg_id.copy_from_slice(&bytes[1..17]);
    let total_len = u32::from_le_bytes(bytes[17..21].try_into().ok()?);
    let offset = u32::from_le_bytes(bytes[21..25].try_into().ok()?);
    Some((msg_id, total_len, offset, &bytes[25..]))
}

#[derive(Default)]
struct Assembler {
    parts: HashMap<String, Assembly>,
}

struct Assembly {
    total_len: usize,
    received: usize,
    chunks: HashMap<u32, Vec<u8>>,
    created_at_ms: i64,
}

impl Assembler {
    fn cleanup(&mut self) {
        let now = now_ms();
        self.parts
            .retain(|_, a| now.saturating_sub(a.created_at_ms) < ASSEMBLY_TTL_MS);
        // Bound the number of in-flight assemblies.
        if self.parts.len() > MAX_INFLIGHT_ASSEMBLIES {
            let mut keys = self
                .parts
                .iter()
                .map(|(k, v)| (k.clone(), v.created_at_ms))
                .collect::<Vec<_>>();
            keys.sort_by_key(|(_, ts)| *ts);
            for (k, _) in keys
                .into_iter()
                .take(self.parts.len().saturating_sub(MAX_INFLIGHT_ASSEMBLIES))
            {
                self.parts.remove(&k);
            }
        }
    }

    fn ingest(&mut self, bytes: &[u8]) -> Option<Vec<u8>> {
        self.cleanup();
        let (msg_id, total_len_u32, offset_u32, chunk) = parse_frame(bytes)?;
        let total_len = total_len_u32 as usize;
        if total_len == 0 || total_len > MAX_WIRE_BYTES {
            return None;
        }
        let offset = offset_u32 as usize;
        if offset >= total_len {
            return None;
        }
        let max_write = total_len.saturating_sub(offset);
        let chunk = &chunk[..chunk.len().min(max_write)];

        let key = msg_id_hex(&msg_id);
        let entry = self.parts.entry(key.clone()).or_insert_with(|| Assembly {
            total_len,
            received: 0,
            chunks: HashMap::new(),
            created_at_ms: now_ms(),
        });

        // Reject mismatched total_len.
        if entry.total_len != total_len {
            self.parts.remove(&key);
            return None;
        }

        // Dedup on offset.
        if entry.chunks.contains_key(&offset_u32) {
            return None;
        }
        entry.chunks.insert(offset_u32, chunk.to_vec());
        entry.received = entry.received.saturating_add(chunk.len());

        if entry.received < entry.total_len {
            return None;
        }

        // Reassemble.
        let mut out = vec![0u8; entry.total_len];
        let mut written: usize = 0;
        for (off, data) in entry.chunks.iter() {
            let off = *off as usize;
            if off >= out.len() {
                continue;
            }
            let n = (out.len() - off).min(data.len());
            out[off..off + n].copy_from_slice(&data[..n]);
            written = written.saturating_add(n);
        }
        self.parts.remove(&key);
        if written < out.len() {
            return None;
        }
        Some(out)
    }
}

async fn send_bytes_chunked(dc: &RTCDataChannel, payload: &[u8]) -> Result<()> {
    if payload.len() > MAX_WIRE_BYTES {
        return Err(anyhow!(
            "payload too large for webrtc: {} bytes",
            payload.len()
        ));
    }
    let msg_id = random_msg_id_16();
    let total_len = payload.len() as u32;
    let mut offset: usize = 0;
    while offset < payload.len() {
        let end = (offset + CHUNK_PAYLOAD_MAX).min(payload.len());
        let frame = build_frame(&msg_id, total_len, offset as u32, &payload[offset..end]);
        dc.send(&frame)
            .await
            .map_err(|e| anyhow!("dc send: {e:#}"))?;
        offset = end;
    }
    Ok(())
}

fn relay_base_from_actor(actor_url: &str) -> Option<String> {
    let uri: Uri = actor_url.parse().ok()?;
    let scheme = uri.scheme_str()?;
    let auth = uri.authority()?.as_str();
    Some(format!("{scheme}://{auth}"))
}

async fn signed_json_post(
    http: &reqwest::Client,
    private_key_pem: &str,
    key_id: &str,
    url: &str,
    body_json: serde_json::Value,
) -> Result<serde_json::Value> {
    let body = serde_json::to_vec(&body_json).unwrap_or_default();
    let uri: Uri = url.parse().context("parse url")?;
    let mut headers = HeaderMap::new();
    headers.insert(
        "content-type",
        "application/json".parse().expect("static header"),
    );
    sign_request_rsa_sha256(
        private_key_pem,
        key_id,
        &Method::POST,
        &uri,
        &mut headers,
        &body,
        &["(request-target)", "host", "date", "digest", "content-type"],
    )?;
    let build_req = || {
        let mut req = http.post(url);
        for (k, v) in headers.iter() {
            req = req.header(k.as_str(), v.to_str().unwrap_or_default());
        }
        req.body(body.clone())
    };
    let resp = send_with_retry(build_req, 3).await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("signal post failed: {} {}", status, text));
    }
    serde_json::from_str(&text).context("parse json")
}

async fn signed_get_json(
    http: &reqwest::Client,
    private_key_pem: &str,
    key_id: &str,
    url: &str,
) -> Result<serde_json::Value> {
    let uri: Uri = url.parse().context("parse url")?;
    let mut headers = HeaderMap::new();
    headers.insert("accept", "application/json".parse().expect("static header"));
    sign_request_rsa_sha256(
        private_key_pem,
        key_id,
        &Method::GET,
        &uri,
        &mut headers,
        &[],
        &["(request-target)", "host", "date"],
    )?;
    let build_req = || {
        let mut req = http.get(url);
        for (k, v) in headers.iter() {
            req = req.header(k.as_str(), v.to_str().unwrap_or_default());
        }
        req
    };
    let resp = send_with_retry(build_req, 3).await?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("signal get failed: {} {}", status, text));
    }
    serde_json::from_str(&text).context("parse json")
}

#[allow(clippy::too_many_arguments)]
async fn send_signal(
    http: &reqwest::Client,
    cfg: &ManagerCfg,
    remote_relay_base: &str,
    to_actor: &str,
    to_peer_id: &str,
    session_id: &str,
    kind: &str,
    payload: serde_json::Value,
) -> Result<()> {
    let url = format!(
        "{}/_fedi3/webrtc/send",
        remote_relay_base.trim_end_matches('/')
    );
    let body = serde_json::json!({
      "to_peer_id": to_peer_id,
      "to_actor": to_actor,
      "session_id": session_id,
      "kind": kind,
      "payload": payload,
    });
    let _ = signed_json_post(http, &cfg.private_key_pem, &cfg.key_id, &url, body).await?;
    Ok(())
}

async fn ack_signals(http: &reqwest::Client, cfg: &ManagerCfg, ids: Vec<String>) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let url = format!(
        "{}/_fedi3/webrtc/ack",
        cfg.self_relay_base.trim_end_matches('/')
    );
    let body = serde_json::json!({
      "to_peer_id": cfg.self_peer_id,
      "ids": ids,
    });
    let _ = signed_json_post(http, &cfg.private_key_pem, &cfg.key_id, &url, body).await?;
    Ok(())
}

fn build_ice_servers(cfg: &ManagerCfg) -> Vec<RTCIceServer> {
    if cfg.ice_urls.is_empty() {
        return Vec::new();
    }
    vec![RTCIceServer {
        urls: cfg.ice_urls.clone(),
        username: cfg.ice_username.clone().unwrap_or_default(),
        credential: cfg.ice_credential.clone().unwrap_or_default(),
        ..Default::default()
    }]
}

async fn new_peer_connection(cfg: &ManagerCfg) -> Result<Arc<RTCPeerConnection>> {
    RTCPeerConnection::new(build_ice_servers(cfg))
        .await
        .context("new peer connection")
}

async fn resolve_peer_id_from_actor(actor_url: &str) -> Result<Option<String>> {
    let mut headers = HeaderMap::new();
    headers.insert(
        "accept",
        "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\""
            .parse()
            .expect("static header"),
    );
    let resp = crate::net_policy::get_checked(actor_url, headers).await?;
    let body = crate::net_policy::read_capped(resp, crate::net_policy::MAX_ACTOR_DOC_BYTES).await?;
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    let pid = v
        .get("endpoints")
        .and_then(|e| e.get("fedi3PeerId"))
        .and_then(|s| s.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    Ok(pid)
}

/// Opens a connection to a peer, sends one request over it and leaves the session
/// waiting for the response.
async fn send_request(
    http: &reqwest::Client,
    cfg: &ManagerCfg,
    sessions: &Sessions,
    metrics: &Arc<NetMetrics>,
    msg: OutboundMsg,
) {
    let OutboundMsg::Request {
        peer_actor_url,
        peer_id,
        req,
        resp_tx,
    } = msg;

    let remote_relay_base = match relay_base_from_actor(&peer_actor_url) {
        Some(v) => v,
        None => {
            let _ = resp_tx.send(Err(anyhow!("invalid peer actor url")));
            return;
        }
    };

    if resp_tx.is_closed() {
        return; // The caller gave up while the request was queued.
    }
    let session_id = format!("{}-{}", &cfg.self_peer_id, random_id());
    let pc = match new_peer_connection(cfg).await {
        Ok(v) => v,
        Err(e) => {
            let _ = resp_tx.send(Err(e));
            return;
        }
    };

    // Trickle ICE from us -> remote.
    {
        let http2 = http.clone();
        let cfg2 = cfg.clone();
        let peer_id2 = peer_id.clone();
        let remote_relay_base2 = remote_relay_base.clone();
        let session_id2 = session_id.clone();
        let peer_actor_url2 = peer_actor_url.clone();
        pc.on_ice_candidate(Box::new(move |cand| {
            let http2 = http2.clone();
            let cfg2 = cfg2.clone();
            let peer_id2 = peer_id2.clone();
            let remote_relay_base2 = remote_relay_base2.clone();
            let session_id2 = session_id2.clone();
            let peer_actor_url2 = peer_actor_url2.clone();
            Box::pin(async move {
                let Some(cand) = cand else { return };
                if let Ok(init) = cand.to_json() {
                    let payload = serde_json::to_value(&init).unwrap_or(serde_json::Value::Null);
                    if let Err(e) = send_signal(
                        &http2,
                        &cfg2,
                        &remote_relay_base2,
                        &peer_actor_url2,
                        &peer_id2,
                        &session_id2,
                        "candidate",
                        payload,
                    )
                    .await
                    {
                        warn!(to=%peer_actor_url2, "webrtc send candidate failed: {e:#}");
                    }
                }
            })
        }));
    }

    // Create data channel and wait for open.
    let dc = match pc.create_data_channel("fedi3", None).await {
        Ok(v) => Arc::new(v),
        Err(e) => {
            let _ = resp_tx.send(Err(anyhow!("create datachannel failed: {e:#}")));
            return;
        }
    };
    let (open_tx, open_rx) = oneshot::channel::<()>();
    dc.on_open(Box::new(move || {
        let _ = open_tx.send(());
        Box::pin(async {})
    }));

    // Handle response.
    {
        let sessions2 = sessions.clone();
        let session_id2 = session_id.clone();
        let assembler = Arc::new(tokio::sync::Mutex::new(Assembler::default()));
        let metrics2 = metrics.clone();
        let peer_id2 = peer_id.clone();
        dc.on_message(Box::new(move |m: DataChannelMessage| {
            let sessions2 = sessions2.clone();
            let session_id2 = session_id2.clone();
            let assembler = assembler.clone();
            let metrics2 = metrics2.clone();
            let peer_id2 = peer_id2.clone();
            Box::pin(async move {
                let frame_bytes = m.data;
                metrics2.webrtc_rx_add(frame_bytes.len() as u64);
                metrics2.webrtc_peer_seen(&peer_id2);
                let payload = {
                    let mut a = assembler.lock().await;
                    a.ingest(&frame_bytes)
                };
                let Some(payload) = payload else { return };
                let Ok(w) = serde_json::from_slice::<WireMsg>(&payload) else {
                    return;
                };
                match w {
                    WireMsg::Resp { id: _, resp } => {
                        let waiting = sessions2
                            .lock()
                            .await
                            .get_mut(&session_id2)
                            .and_then(|s| s.pending_resp.take());
                        if let Some(tx) = waiting {
                            let _ = tx.send(Ok(resp));
                        }
                        end_session(&sessions2, &metrics2, &session_id2, "done").await;
                    }
                    _ => {}
                }
            })
        }));
    }

    // Offer / local description.
    let offer = match pc.create_offer(None).await {
        Ok(v) => v,
        Err(e) => {
            let _ = resp_tx.send(Err(anyhow!("create_offer failed: {e:#}")));
            return;
        }
    };
    if let Err(e) = pc.set_local_description(offer.clone()).await {
        let _ = resp_tx.send(Err(anyhow!("set_local_description failed: {e:#}")));
        return;
    }
    // Register the session before the offer leaves: the answer can come back while
    // the signalling request is still completing.
    {
        let mut guard = sessions.lock().await;
        guard.insert(
            session_id.clone(),
            Session {
                session_id: session_id.clone(),
                remote_actor: peer_actor_url.clone(),
                remote_peer_id: peer_id.clone(),
                remote_relay_base: remote_relay_base.clone(),
                pc: pc.clone(),
                last_used_ms: now_ms(),
                remote_ready: false,
                pending_resp: Some(resp_tx),
                pending_req_id: Some(req.id.clone()),
            },
        );
        metrics.webrtc_sessions_set(guard.len() as u64);
    }
    watch_connection(&pc, sessions, metrics, &session_id);

    let payload = serde_json::to_value(&offer).unwrap_or(serde_json::Value::Null);
    if let Err(e) = send_signal(
        http,
        cfg,
        &remote_relay_base,
        &peer_actor_url,
        &peer_id,
        &session_id,
        "offer",
        payload,
    )
    .await
    {
        end_session(sessions, metrics, &session_id, &format!("{e:#}")).await;
        return;
    }

    // Wait for open, then send the request. A failed connection drops the sender.
    let opened = tokio::time::timeout(Duration::from_secs(cfg.connect_timeout_secs), open_rx).await;
    if !matches!(opened, Ok(Ok(()))) {
        end_session(sessions, metrics, &session_id, "webrtc connect timeout").await;
        return;
    }

    let wire = WireMsg::Req {
        id: req.id.clone(),
        req,
    };
    if let Ok(bytes) = serde_json::to_vec(&wire) {
        metrics.webrtc_tx_add(bytes.len() as u64);
        metrics.webrtc_peer_seen(&peer_id);
        if let Err(e) = send_bytes_chunked(&dc, &bytes).await {
            let reason = format!("webrtc send failed: {e:#}");
            end_session(sessions, metrics, &session_id, &reason).await;
        }
    }
}

async fn handle_incoming_wire_message<H>(
    cfg: &ManagerCfg,
    handler: H,
    msg: WireMsg,
    dc: Arc<RTCDataChannel>,
    metrics: Arc<NetMetrics>,
    remote_peer_id: &str,
) where
    H: Clone
        + Send
        + 'static
        + tower::Service<
            http::Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
{
    match msg {
        WireMsg::Req { id, req } => {
            let req = cfg.opener.open(req);
            let resp = handle_relay_http_request(&mut handler.clone(), req).await;
            let out = WireMsg::Resp { id, resp };
            if let Ok(bytes) = serde_json::to_vec(&out) {
                metrics.webrtc_tx_add(bytes.len() as u64);
                metrics.webrtc_peer_seen(remote_peer_id);
                let _ = send_bytes_chunked(&dc, &bytes).await;
            }
        }
        WireMsg::Resp { .. } => {}
    }
}

pub fn start_webrtc<H>(
    p2p_cfg: P2pConfig,
    self_peer_id: String,
    self_relay_base: String,
    private_key_pem: String,
    social: Arc<crate::social_db::SocialDb>,
    key_id: String,
    handler: H,
    http: reqwest::Client,
    mut shutdown: watch::Receiver<bool>,
    metrics: Arc<NetMetrics>,
) -> Result<Option<WebrtcHandle>>
where
    H: Clone
        + Send
        + Sync
        + 'static
        + tower::Service<
            http::Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    <H as tower::Service<http::Request<Body>>>::Future: Send,
{
    let enabled = p2p_cfg.webrtc_enable.unwrap_or(false);
    let ice_urls = p2p_cfg.webrtc_ice_urls.clone().unwrap_or_default();
    if !enabled || ice_urls.is_empty() {
        return Ok(None);
    }

    let cfg = ManagerCfg {
        self_peer_id,
        self_relay_base,
        opener: RequestOpener::new(private_key_pem.clone(), social),
        private_key_pem,
        key_id,
        poll_secs: p2p_cfg.webrtc_poll_secs.unwrap_or(2).max(1).min(30),
        connect_timeout_secs: p2p_cfg
            .webrtc_connect_timeout_secs
            .unwrap_or(20)
            .max(5)
            .min(120),
        idle_ttl_secs: p2p_cfg
            .webrtc_idle_ttl_secs
            .unwrap_or(300)
            .max(30)
            .min(3600),
        ice_urls,
        ice_username: p2p_cfg
            .webrtc_ice_username
            .clone()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        ice_credential: p2p_cfg
            .webrtc_ice_credential
            .clone()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
    };

    let (tx, mut rx) = mpsc::channel::<OutboundMsg>(128);
    let handle = WebrtcHandle { tx };

    let sessions: Sessions = Arc::new(tokio::sync::Mutex::new(HashMap::new()));
    let pending_candidates = Arc::new(PendingCandidates::default());

    // Poller + dispatcher.
    {
        let cfg = cfg.clone();
        let http = http.clone();
        let sessions = sessions.clone();
        let pending_candidates = pending_candidates.clone();
        let handler = handler.clone();
        let metrics = metrics.clone();
        tokio::spawn(async move {
            // Foreground calls need a fast signalling cadence. Backgrounded
            // clients keep the same channel open but poll far less often: an
            // idle relay round-trip every couple of seconds is pure radio
            // drain on a phone. A repeated failure is logged once per minute
            // instead of on every tick.
            let mut last_warn_ms: i64 = 0;
            loop {
                tokio::select! {
                    _ = crate::power::sleep(cfg.poll_secs, 10, 30) => {}
                    changed = shutdown.changed() => {
                        if changed.is_err() || *shutdown.borrow() { break; }
                        continue;
                    }
                }
                if *shutdown.borrow() {
                    break;
                }

                // Cleanup idle sessions.
                {
                    let cutoff = now_ms().saturating_sub((cfg.idle_ttl_secs as i64) * 1000);
                    let mut guard = sessions.lock().await;
                    guard.retain(|_, s| s.last_used_ms >= cutoff);
                    metrics.webrtc_sessions_set(guard.len() as u64);
                }
                pending_candidates.cleanup(now_ms());

                let url = format!(
                    "{}/_fedi3/webrtc/poll?to_peer_id={}&limit=200",
                    cfg.self_relay_base.trim_end_matches('/'),
                    urlencoding::encode(&cfg.self_peer_id)
                );
                let json =
                    match signed_get_json(&http, &cfg.private_key_pem, &cfg.key_id, &url).await {
                        Ok(v) => {
                            last_warn_ms = 0;
                            v
                        }
                        Err(e) => {
                            let now = now_ms();
                            if last_warn_ms == 0 || now.saturating_sub(last_warn_ms) >= 60_000 {
                                warn!("webrtc poll failed: {e:#}");
                                last_warn_ms = now;
                            }
                            continue;
                        }
                    };
                let poll: PollResp = match serde_json::from_value(json) {
                    Ok(v) => v,
                    Err(e) => {
                        warn!("webrtc poll bad json: {e:#}");
                        continue;
                    }
                };
                if !poll.ok || poll.messages.is_empty() {
                    continue;
                }

                let mut ack_ids = Vec::new();
                for m in poll.messages {
                    let kind = m.kind.trim().to_ascii_lowercase();
                    let session_id = m.session_id.trim().to_string();
                    if session_id.is_empty() {
                        continue;
                    }

                    if kind == "offer" {
                        // Create answerer session if absent.
                        let guard = sessions.lock().await;
                        if guard.contains_key(&session_id) {
                            ack_ids.push(m.id);
                            continue;
                        }
                        drop(guard);
                        if !accepts_session(&sessions, &cfg, &m.from_actor).await {
                            warn!(from_actor=%m.from_actor, "webrtc offer refused: too many connections");
                            ack_ids.push(m.id);
                            continue;
                        }

                        // Ensure we know the remote peer id to respond.
                        let remote_peer_id = match resolve_peer_id_from_actor(&m.from_actor).await {
                            Ok(Some(pid)) => pid,
                            _ => {
                                warn!(from_actor=%m.from_actor, "webrtc signal ignored: cannot resolve remote peer id");
                                ack_ids.push(m.id);
                                continue;
                            }
                        };
                        let remote_relay_base = match relay_base_from_actor(&m.from_actor) {
                            Some(v) => v,
                            None => {
                                ack_ids.push(m.id);
                                continue;
                            }
                        };

                        let offer = match serde_json::from_value::<RTCSessionDescription>(
                            m.payload.clone(),
                        ) {
                            Ok(v) => v,
                            Err(_) => {
                                ack_ids.push(m.id);
                                continue;
                            }
                        };

                        let pc = match new_peer_connection(&cfg).await {
                            Ok(v) => v,
                            Err(e) => {
                                warn!("webrtc pc create failed: {e:#}");
                                ack_ids.push(m.id);
                                continue;
                            }
                        };

                        // Candidate trickle from us -> remote.
                        {
                            let http2 = http.clone();
                            let cfg2 = cfg.clone();
                            let remote_peer_id2 = remote_peer_id.clone();
                            let remote_relay_base2 = remote_relay_base.clone();
                            let session_id2 = session_id.clone();
                            let from_actor2 = m.from_actor.clone();
                            pc.on_ice_candidate(Box::new(move |cand| {
                                let http2 = http2.clone();
                                let cfg2 = cfg2.clone();
                                let remote_peer_id2 = remote_peer_id2.clone();
                                let remote_relay_base2 = remote_relay_base2.clone();
                                let session_id2 = session_id2.clone();
                                let from_actor2 = from_actor2.clone();
                                Box::pin(async move {
                                    let Some(cand) = cand else { return };
                            if let Ok(init) = cand.to_json() {
                                let payload = serde_json::to_value(&init).unwrap_or(serde_json::Value::Null);
                                if let Err(e) = send_signal(&http2, &cfg2, &remote_relay_base2, &from_actor2, &remote_peer_id2, &session_id2, "candidate", payload).await {
                                    warn!(to=%from_actor2, "webrtc send candidate failed: {e:#}");
                                }
                            }
                        })
                    }));
                        }

                        // Incoming data channel: respond to requests.
                        {
                            let handler2 = handler.clone();
                            let cfg2 = cfg.clone();
                            let metrics2 = metrics.clone();
                            let remote_peer_id_in = remote_peer_id.clone();
                            pc.on_data_channel(Box::new(move |dc| {
                                let handler2 = handler2.clone();
                                let cfg2 = cfg2.clone();
                                let metrics2 = metrics2.clone();
                                let remote_peer_id_in = remote_peer_id_in.clone();
                                Box::pin(async move {
                                    let dc2 = dc.clone();
                                    let assembler =
                                        Arc::new(tokio::sync::Mutex::new(Assembler::default()));
                                    let handler3 = handler2.clone();
                                    let cfg3 = cfg2.clone();
                                    let metrics3 = metrics2.clone();
                                    let remote_peer_id3 = remote_peer_id_in.clone();
                                    dc.on_message(Box::new(move |m: DataChannelMessage| {
                                        let dc2 = dc2.clone();
                                        let assembler = assembler.clone();
                                        let handler3 = handler3.clone();
                                        let cfg3 = cfg3.clone();
                                        let metrics3 = metrics3.clone();
                                        let remote_peer_id3 = remote_peer_id3.clone();
                                        Box::pin(async move {
                                            let frame_bytes = m.data;
                                            metrics3.webrtc_rx_add(frame_bytes.len() as u64);
                                            metrics3.webrtc_peer_seen(&remote_peer_id3);
                                            let payload = {
                                                let mut a = assembler.lock().await;
                                                a.ingest(&frame_bytes)
                                            };
                                            let Some(payload) = payload else { return };
                                            if let Ok(w) =
                                                serde_json::from_slice::<WireMsg>(&payload)
                                            {
                                                handle_incoming_wire_message(
                                                    &cfg3,
                                                    handler3,
                                                    w,
                                                    dc2.clone(),
                                                    metrics3,
                                                    &remote_peer_id3,
                                                )
                                                .await;
                                            }
                                        })
                                    }));
                                })
                            }));
                        }

                        if let Err(e) = pc.set_remote_description(offer).await {
                            warn!("webrtc set_remote_description failed: {e:#}");
                            ack_ids.push(m.id);
                            continue;
                        }
                        let answer = match pc.create_answer(None).await {
                            Ok(a) => a,
                            Err(e) => {
                                warn!("webrtc create_answer failed: {e:#}");
                                ack_ids.push(m.id);
                                continue;
                            }
                        };
                        if let Err(e) = pc.set_local_description(answer.clone()).await {
                            warn!("webrtc set_local_description failed: {e:#}");
                            ack_ids.push(m.id);
                            continue;
                        }
                        let payload =
                            serde_json::to_value(&answer).unwrap_or(serde_json::Value::Null);
                        if let Err(e) = send_signal(
                            &http,
                            &cfg,
                            &remote_relay_base,
                            &m.from_actor,
                            &remote_peer_id,
                            &session_id,
                            "answer",
                            payload,
                        )
                        .await
                        {
                            warn!("webrtc send answer failed: {e:#}");
                        }

                        for c in pending_candidates.take(&m.from_actor, &session_id) {
                            let _ = pc.add_ice_candidate(c).await;
                        }
                        watch_connection(&pc, &sessions, &metrics, &session_id);

                        let mut guard = sessions.lock().await;
                        guard.insert(
                            session_id.clone(),
                            Session {
                                session_id: session_id.clone(),
                                remote_actor: m.from_actor.clone(),
                                remote_peer_id,
                                remote_relay_base,
                                pc,
                                last_used_ms: now_ms(),
                                remote_ready: true,
                                pending_resp: None,
                                pending_req_id: None,
                            },
                        );
                        metrics.webrtc_sessions_set(guard.len() as u64);
                        ack_ids.push(m.id);
                        continue;
                    }

                    if kind == "answer" {
                        let answer = match serde_json::from_value::<RTCSessionDescription>(
                            m.payload.clone(),
                        ) {
                            Ok(v) => v,
                            Err(_) => {
                                ack_ids.push(m.id);
                                continue;
                            }
                        };
                        let mut guard = sessions.lock().await;
                        if let Some(s) = guard
                            .get_mut(&session_id)
                            .filter(|s| s.is_with(&m.from_actor))
                        {
                            match s.pc.set_remote_description(answer).await {
                                Ok(()) => {
                                    s.remote_ready = true;
                                    for c in pending_candidates.take(&m.from_actor, &session_id) {
                                        let _ = s.pc.add_ice_candidate(c).await;
                                    }
                                }
                                Err(e) => warn!("webrtc answer rejected: {e:#}"),
                            }
                            s.last_used_ms = now_ms();
                        }
                        ack_ids.push(m.id);
                        continue;
                    }

                    if kind == "candidate" {
                        let cand = match serde_json::from_value::<RTCIceCandidateInit>(
                            m.payload.clone(),
                        ) {
                            Ok(v) => v,
                            Err(_) => {
                                ack_ids.push(m.id);
                                continue;
                            }
                        };
                        let mut guard = sessions.lock().await;
                        match guard.get_mut(&session_id) {
                            Some(s) if !s.is_with(&m.from_actor) => {
                                warn!(from_actor=%m.from_actor, "webrtc candidate from a stranger ignored");
                            }
                            Some(s) if s.remote_ready => {
                                let _ = s.pc.add_ice_candidate(cand).await;
                                s.last_used_ms = now_ms();
                            }
                            _ => pending_candidates.push(&m.from_actor, &session_id, cand),
                        }
                        ack_ids.push(m.id);
                        continue;
                    }

                    ack_ids.push(m.id);
                }

                let _ = ack_signals(&http, &cfg, ack_ids).await;
            }
        });
    }

    // Outbound request loop.
    {
        let cfg = cfg.clone();
        let sessions = sessions.clone();
        let metrics = metrics.clone();
        tokio::spawn(async move {
            let slots = Arc::new(tokio::sync::Semaphore::new(MAX_PARALLEL_REQUESTS));
            while let Some(msg) = rx.recv().await {
                let Ok(slot) = slots.clone().acquire_owned().await else {
                    break;
                };
                let http = http.clone();
                let cfg = cfg.clone();
                let sessions = sessions.clone();
                let metrics = metrics.clone();
                tokio::spawn(async move {
                    let _slot = slot;
                    send_request(&http, &cfg, &sessions, &metrics, msg).await;
                });
            }
        });
    }

    info!(peer=%cfg.self_peer_id, "webrtc enabled");
    Ok(Some(handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_candidates_are_kept_in_order_and_bounded() {
        let pending = PendingCandidates::default();
        for n in 0..MAX_PENDING_PER_SESSION + 5 {
            pending.push(
                "https://a.test/users/alice",
                "s",
                RTCIceCandidateInit {
                    candidate: format!("candidate:{n}"),
                    ..Default::default()
                },
            );
        }
        // Somebody else's candidates for the same session stay apart.
        let eve = "https://a.test/users/eve";
        pending.push(eve, "s", RTCIceCandidateInit::default());
        let list = pending.take("https://a.test/users/alice/", "s");
        assert_eq!(list.len(), MAX_PENDING_PER_SESSION);
        assert_eq!(list[0].candidate, "candidate:0");
        assert_eq!(pending.take(eve, "s").len(), 1);
        assert!(pending.take(eve, "s").is_empty());

        for n in 0..MAX_PENDING_SESSIONS + 5 {
            pending.push(eve, &format!("s{n}"), RTCIceCandidateInit::default());
        }
        assert_eq!(pending.0.lock().unwrap().len(), MAX_PENDING_SESSIONS);
        pending.cleanup(now_ms() + PENDING_CANDIDATE_TTL_MS + 1);
        assert!(pending.0.lock().unwrap().is_empty());
    }
}

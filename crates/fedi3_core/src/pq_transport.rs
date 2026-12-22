/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Post-quantum protection for requests between Fedi3 peers.
//!
//! libp2p already negotiates X25519MLKEM768 over QUIC, but Noise, used over TCP,
//! WebSocket and relay circuits, has no post-quantum handshake. Requests are therefore
//! also encrypted to a short-lived hybrid key that the peer hands out over the
//! connection. That connection authenticates the peer, so a recording made today
//! cannot be opened later and nobody in between can substitute the key or claim that
//! the peer does not support it. Discarding the keys gives forward secrecy.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::{RelayHttpRequest, RelayHttpResponse};
use serde::{Deserialize, Serialize};

use crate::pq;

pub const KEY_PATH: &str = "/.fedi3/pq/key";
pub const REQUEST_PATH: &str = "/.fedi3/pq/request";
const KEY_HEADER: &str = "x-fedi3-pq-key";
/// Answer for a key that has been rotated away.
const STATUS_UNKNOWN_KEY: u16 = 421;

const KEY_LIFETIME: Duration = Duration::from_secs(6 * 3600);
const UNSUPPORTED_RETRY: Duration = Duration::from_secs(10 * 60);
const MAX_PEERS: usize = 512;

#[derive(Serialize, Deserialize)]
struct PublishedKey {
    alg: String,
    id: String,
    public_b64: String,
}

struct ServerKey {
    id: String,
    key: x_wing::DecapsulationKey,
    public: Vec<u8>,
    created: Instant,
}

impl ServerKey {
    fn new() -> Self {
        let (key, public) = pq::generate();
        Self {
            id: crate::chat::random_id(),
            key,
            public,
            created: Instant::now(),
        }
    }
}

/// Keys this node hands out. The previous one stays valid for requests in flight.
pub struct Responder {
    keys: Mutex<(ServerKey, Option<ServerKey>)>,
}

impl Default for Responder {
    fn default() -> Self {
        Self {
            keys: Mutex::new((ServerKey::new(), None)),
        }
    }
}

/// A request opened by [`Responder::open`], with the key for its response.
pub struct Opened {
    pub request: RelayHttpRequest,
    response_key: [u8; 32],
    id: String,
}

fn plain_response(id: String, status: u16, body: &[u8]) -> RelayHttpResponse {
    RelayHttpResponse {
        id,
        status,
        headers: Vec::new(),
        body_b64: B64.encode(body),
    }
}

fn directional_key(shared: &[u8; 32], key_id: &str, direction: &[u8]) -> [u8; 32] {
    pq::derive_key(shared, key_id.as_bytes(), &[b"fedi3-p2p/v1\0", direction])
}

/// Every key encrypts exactly one message, so the nonce can be constant.
const NONCE: [u8; 12] = [0; 12];

impl Responder {
    pub fn publish_key(&self, request_id: String) -> RelayHttpResponse {
        let mut keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
        if keys.0.created.elapsed() >= KEY_LIFETIME {
            let old = std::mem::replace(&mut keys.0, ServerKey::new());
            keys.1 = Some(old);
        }
        let published = PublishedKey {
            alg: pq::ALG.to_string(),
            id: keys.0.id.clone(),
            public_b64: B64.encode(&keys.0.public),
        };
        let body = serde_json::to_vec(&published).unwrap_or_default();
        plain_response(request_id, 200, &body)
    }

    /// Opens a sealed request, or returns the answer to send when that is impossible.
    pub fn open(
        &self,
        sealed: &RelayHttpRequest,
    ) -> std::result::Result<Opened, RelayHttpResponse> {
        let key_id = sealed
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(KEY_HEADER))
            .map(|(_, value)| value.as_str())
            .unwrap_or("");
        let key = {
            let keys = self.keys.lock().unwrap_or_else(|e| e.into_inner());
            let found = [Some(&keys.0), keys.1.as_ref()]
                .into_iter()
                .flatten()
                .find(|key| key.id == key_id && key.created.elapsed() < KEY_LIFETIME * 2)
                .map(|key| key.key.clone());
            found
        };
        let Some(key) = key else {
            return Err(plain_response(sealed.id.clone(), STATUS_UNKNOWN_KEY, b""));
        };
        open_request(&key, key_id, sealed).map_err(|error| {
            tracing::debug!(%error, "sealed p2p request rejected");
            plain_response(sealed.id.clone(), 400, b"invalid sealed request")
        })
    }
}

fn open_request(
    key: &x_wing::DecapsulationKey,
    key_id: &str,
    sealed: &RelayHttpRequest,
) -> Result<Opened> {
    let body = B64.decode(&sealed.body_b64)?;
    ensure!(
        body.len() > pq::KEM_HYBRID_CIPHERTEXT_LEN,
        "sealed request too short"
    );
    let (ciphertext, sealed_request) = body.split_at(pq::KEM_HYBRID_CIPHERTEXT_LEN);
    let shared = pq::decapsulate(key, ciphertext)?;
    let packed = pq::aead_open(
        &directional_key(&shared, key_id, b"request"),
        &NONCE,
        b"",
        sealed_request,
    )?;
    let request = serde_json::from_slice(&pq::unpack(&packed, crate::p2p::MAX_P2P_FRAME)?)?;
    Ok(Opened {
        request,
        response_key: directional_key(&shared, key_id, b"response"),
        id: sealed.id.clone(),
    })
}

impl Opened {
    pub fn into_parts(self) -> (RelayHttpRequest, ResponseSealer) {
        (
            self.request,
            ResponseSealer {
                key: self.response_key,
                id: self.id,
            },
        )
    }
}

pub struct ResponseSealer {
    key: [u8; 32],
    id: String,
}

impl ResponseSealer {
    pub fn seal(self, response: &RelayHttpResponse) -> RelayHttpResponse {
        let sealed = serde_json::to_vec(response)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| pq::pack(&bytes))
            .and_then(|packed| pq::aead_seal(&self.key, &NONCE, b"", &packed));
        match sealed {
            Ok(sealed) => plain_response(self.id, 200, &sealed),
            Err(error) => {
                tracing::warn!(%error, "p2p response could not be sealed");
                plain_response(self.id, 500, b"")
            }
        }
    }
}

struct PeerKey {
    id: String,
    public: Vec<u8>,
}

#[derive(Clone)]
enum PeerState {
    Supported(Arc<PeerKey>),
    /// An older client or a node that only speaks the plain protocol.
    Unsupported,
}

/// What this node knows about the peers it sends requests to.
#[derive(Default)]
pub struct Requester {
    peers: Mutex<HashMap<String, (PeerState, Instant)>>,
    /// Requests to an unknown peer wait here while the first one asks for its key.
    /// Each gate holds the time of the last failure.
    gates: Mutex<HashMap<String, Gate>>,
}

type Gate = Arc<tokio::sync::Mutex<Option<Instant>>>;

fn seal_request(
    peer: &PeerKey,
    request: &RelayHttpRequest,
) -> Result<(RelayHttpRequest, [u8; 32])> {
    let (mut body, shared) = pq::encapsulate(&peer.public)?;
    let packed = pq::pack(&serde_json::to_vec(request)?)?;
    body.extend_from_slice(&pq::aead_seal(
        &directional_key(&shared, &peer.id, b"request"),
        &NONCE,
        b"",
        &packed,
    )?);
    let sealed = RelayHttpRequest {
        id: format!("pq-{}", crate::chat::random_id()),
        method: "POST".to_string(),
        path: REQUEST_PATH.to_string(),
        query: String::new(),
        headers: vec![(KEY_HEADER.to_string(), peer.id.clone())],
        body_b64: B64.encode(body),
    };
    Ok((sealed, directional_key(&shared, &peer.id, b"response")))
}

fn open_response(key: &[u8; 32], sealed: &RelayHttpResponse) -> Result<RelayHttpResponse> {
    let packed = pq::aead_open(key, &NONCE, b"", &B64.decode(&sealed.body_b64)?)?;
    Ok(serde_json::from_slice(&pq::unpack(
        &packed,
        crate::p2p::MAX_P2P_FRAME,
    )?)?)
}

fn parse_key(response: &RelayHttpResponse) -> Option<PeerKey> {
    if response.status != 200 {
        return None;
    }
    let key: PublishedKey = serde_json::from_slice(&B64.decode(&response.body_b64).ok()?).ok()?;
    let public = B64.decode(&key.public_b64).ok()?;
    (key.alg == pq::ALG).then_some(PeerKey { id: key.id, public })
}

impl Requester {
    fn cached(&self, peer: &str) -> Option<PeerState> {
        let peers = self.peers.lock().unwrap_or_else(|e| e.into_inner());
        let (state, at) = peers.get(peer)?;
        let lifetime = match state {
            PeerState::Supported(_) => KEY_LIFETIME,
            PeerState::Unsupported => UNSUPPORTED_RETRY,
        };
        (at.elapsed() < lifetime).then(|| state.clone())
    }

    fn remember(&self, peer: &str, state: PeerState) {
        let mut peers = self.peers.lock().unwrap_or_else(|e| e.into_inner());
        if peers.len() >= MAX_PEERS && !peers.contains_key(peer) {
            peers.clear();
        }
        peers.insert(peer.to_string(), (state, Instant::now()));
    }

    fn gate(&self, peer: &str) -> Gate {
        let mut gates = self.gates.lock().unwrap_or_else(|e| e.into_inner());
        if gates.len() >= MAX_PEERS {
            gates.retain(|_, gate| Arc::strong_count(gate) > 1);
        }
        gates.entry(peer.to_string()).or_default().clone()
    }

    /// The peer's key, asked for only once however many requests need it: the key is
    /// larger than most requests and relay circuits carry a limited amount of data.
    async fn peer_state<F, Fut>(&self, peer: &str, send: &F) -> Result<PeerState>
    where
        F: Fn(RelayHttpRequest) -> Fut,
        Fut: std::future::Future<Output = Result<RelayHttpResponse>>,
    {
        if let Some(state) = self.cached(peer) {
            return Ok(state);
        }
        let started = Instant::now();
        let gate = self.gate(peer);
        let mut last_failure = gate.lock().await;
        if let Some(state) = self.cached(peer) {
            return Ok(state);
        }
        // Share a failure instead of making every waiter time out in turn.
        ensure!(
            last_failure.is_none_or(|at| at < started),
            "peer did not answer the key request"
        );
        let ask = RelayHttpRequest {
            id: format!("pq-key-{}", crate::chat::random_id()),
            method: "GET".to_string(),
            path: KEY_PATH.to_string(),
            query: String::new(),
            headers: Vec::new(),
            body_b64: String::new(),
        };
        let response = match send(ask).await {
            Ok(response) => response,
            Err(error) => {
                *last_failure = Some(Instant::now());
                return Err(error);
            }
        };
        let state = match parse_key(&response) {
            Some(key) => PeerState::Supported(Arc::new(key)),
            None => PeerState::Unsupported,
        };
        self.remember(peer, state.clone());
        Ok(state)
    }

    /// Sends `request` through `send`, sealed when the peer supports it.
    pub async fn request<F, Fut>(
        &self,
        peer: &str,
        request: RelayHttpRequest,
        send: F,
    ) -> Result<RelayHttpResponse>
    where
        F: Fn(RelayHttpRequest) -> Fut,
        Fut: std::future::Future<Output = Result<RelayHttpResponse>>,
    {
        // A second round only follows a key that the peer has just rotated.
        for _ in 0..2 {
            let state = self.peer_state(peer, &send).await?;
            let PeerState::Supported(key) = state else {
                return send(request).await;
            };
            let (sealed, response_key) = seal_request(&key, &request)?;
            let response = send(sealed).await?;
            match response.status {
                200 => return open_response(&response_key, &response).context("sealed response"),
                STATUS_UNKNOWN_KEY => {
                    let mut peers = self.peers.lock().unwrap_or_else(|e| e.into_inner());
                    peers.remove(peer);
                }
                // The peer is busy or refused the envelope; pass its answer on.
                _ => return Ok(response),
            }
        }
        anyhow::bail!("peer keeps rejecting its own key")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn request(path: &str, body: &[u8]) -> RelayHttpRequest {
        RelayHttpRequest {
            id: "original".into(),
            method: "POST".into(),
            path: path.into(),
            query: "?q=1".into(),
            headers: vec![("signature".into(), "sig".into())],
            body_b64: B64.encode(body),
        }
    }

    /// What a peer does with an incoming request; `seen` records the wire.
    fn serve(
        responder: &Responder,
        seen: &Mutex<Vec<RelayHttpRequest>>,
        incoming: RelayHttpRequest,
    ) -> RelayHttpResponse {
        seen.lock().unwrap().push(incoming.clone());
        match incoming.path.as_str() {
            KEY_PATH => responder.publish_key(incoming.id),
            REQUEST_PATH => match responder.open(&incoming) {
                Ok(opened) => {
                    let (inner, sealer) = opened.into_parts();
                    assert_eq!(inner.path, "/inbox");
                    assert_eq!(inner.headers[0].1, "sig");
                    sealer.seal(&plain_response(inner.id, 202, b"private answer"))
                }
                Err(response) => response,
            },
            _ => plain_response(incoming.id, 404, b"not found"),
        }
    }

    #[tokio::test]
    async fn requests_and_responses_are_opaque_and_the_key_is_fetched_once() {
        let responder = Responder::default();
        let seen = Mutex::new(Vec::new());
        let requester = Requester::default();
        for _ in 0..2 {
            let response = requester
                .request("peer", request("/inbox", b"followers only"), |r| {
                    let response = serve(&responder, &seen, r);
                    assert!(!response.body_b64.contains(&B64.encode(b"private answer")));
                    async { Ok(response) }
                })
                .await
                .unwrap();
            assert_eq!((response.status, response.id.as_str()), (202, "original"));
            assert_eq!(B64.decode(response.body_b64).unwrap(), b"private answer");
        }
        let seen = seen.into_inner().unwrap();
        let paths: Vec<_> = seen.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, [KEY_PATH, REQUEST_PATH, REQUEST_PATH]);
        let wire = serde_json::to_string(&seen).unwrap();
        assert!(!wire.contains("/inbox") && !wire.contains(&B64.encode(b"followers only")));
    }

    #[tokio::test]
    async fn a_restarted_peer_is_asked_for_its_new_key() {
        let responders = [Responder::default(), Responder::default()];
        let current = AtomicUsize::new(0);
        let seen = Mutex::new(Vec::new());
        let requester = Requester::default();
        for round in 0..2 {
            current.store(round, Ordering::SeqCst);
            let response = requester
                .request("peer", request("/inbox", b"x"), |r| {
                    let response = serve(&responders[current.load(Ordering::SeqCst)], &seen, r);
                    async { Ok(response) }
                })
                .await
                .unwrap();
            assert_eq!(response.status, 202);
        }
        // Key, request; then rejected request, new key, request.
        assert_eq!(seen.into_inner().unwrap().len(), 5);
    }

    #[tokio::test]
    async fn older_peers_receive_the_plain_request() {
        let seen = Mutex::new(Vec::new());
        let requester = Requester::default();
        for _ in 0..2 {
            let response = requester
                .request("old", request("/inbox", b"x"), |r| {
                    seen.lock().unwrap().push(r.path.clone());
                    let status = if r.path == "/inbox" { 200 } else { 404 };
                    async move { Ok(plain_response(r.id, status, b"")) }
                })
                .await
                .unwrap();
            assert_eq!(response.status, 200);
        }
        assert_eq!(seen.into_inner().unwrap(), [KEY_PATH, "/inbox", "/inbox"]);
        // An unreachable peer is not an old one: it must be asked again.
        assert!(requester
            .request("down", request("/inbox", b"x"), |_| async {
                Err(anyhow::anyhow!("offline"))
            })
            .await
            .is_err());
        assert!(requester.cached("down").is_none());
    }

    #[tokio::test]
    async fn concurrent_requests_share_one_key_request_and_its_failure() {
        for online in [true, false] {
            let responder = Responder::default();
            let seen = Mutex::new(Vec::new());
            let requester = Requester::default();
            let send = |r: RelayHttpRequest| {
                let response = serve(&responder, &seen, r);
                async move {
                    tokio::task::yield_now().await;
                    if online {
                        Ok(response)
                    } else {
                        Err(anyhow::anyhow!("offline"))
                    }
                }
            };
            let results = futures_util::future::join_all(
                (0..8).map(|_| requester.request("peer", request("/inbox", b"x"), send)),
            )
            .await;
            assert!(results.iter().all(|result| result.is_ok() == online));
            let seen = seen.into_inner().unwrap();
            let keys = seen.iter().filter(|r| r.path == KEY_PATH).count();
            assert_eq!((keys, seen.len()), (1, if online { 9 } else { 1 }));
        }
    }

    #[test]
    fn tampered_requests_are_refused() {
        let responder = Responder::default();
        let key = parse_key(&responder.publish_key("k".into())).unwrap();
        let (mut sealed, _) = seal_request(&key, &request("/inbox", b"x")).unwrap();
        let mut body = B64.decode(&sealed.body_b64).unwrap();
        *body.last_mut().unwrap() ^= 1;
        sealed.body_b64 = B64.encode(body);
        assert_eq!(responder.open(&sealed).err().unwrap().status, 400);
    }
}

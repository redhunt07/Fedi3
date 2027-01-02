/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use crate::relay_bridge::handle_relay_http_request;
use anyhow::{Context, Result};
use axum::body::Body;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::{RelayHttpRequest, RelayHttpResponse};
use futures_util::{future::Either, StreamExt};
use http::Request;
use libp2p::kad::store::RecordStore;
use libp2p::kad::{Quorum, Record};
use libp2p::multiaddr::Protocol;
use libp2p::Transport;
use libp2p::{
    autonat, connection_limits,
    core::muxing::StreamMuxerBox,
    core::upgrade,
    dcutr, gossipsub, identify, identity, kad, mdns, noise, ping, quic, relay, request_response,
    swarm::{derive_prelude::*, SwarmEvent},
    tcp, upnp, websocket, yamux, Multiaddr, PeerId, Swarm,
};
use std::sync::Arc;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use tokio::sync::watch;
use tokio::sync::{mpsc, oneshot};
use tower::util::ServiceExt;
use tracing::{error, info};

use crate::net_metrics::NetMetrics;
use crate::social_db::SocialDb;

mod dial_backoff;
mod discovery;
mod lookups;
mod mailbox;
mod reservations;
use discovery::{PeerBook, SignedContact};
use lookups::{Lookup, Lookups, Progress};
use reservations::RelayReservations;

/// Maximum accepted P2P frame size (H-06).
pub const MAX_P2P_FRAME: usize = 4 * 1024 * 1024;
/// A sealed frame carries a complete plain frame plus its encryption overhead.
const MAX_SEALED_P2P_FRAME: usize = 6 * 1024 * 1024;

/// Pause before the next mailbox page, so that the acknowledgement arrives first.
const MAILBOX_NEXT_PAGE_DELAY: Duration = Duration::from_secs(1);

const MIN_RESTART_DELAY: Duration = Duration::from_secs(5);
const MAX_RESTART_DELAY: Duration = Duration::from_secs(300);

/// Relay peer ID encoded in a circuit multiaddress, when present.
fn relay_peer_of(addr: &Multiaddr) -> Option<PeerId> {
    addr.iter()
        .filter_map(|p| match p {
            Protocol::P2p(peer) => Some(peer),
            _ => None,
        })
        .last()
}

/// Below this many connected peers the public DHT is queried on every public tick.
const PUBLIC_FEW_PEERS: usize = 4;
/// Public ticks (five minutes each) between IPFS routing-table bootstraps.
const PUBLIC_BOOTSTRAP_EVERY: u64 = 6;
/// Public ticks between announcements of this node as a Fedi3 provider.
const PUBLIC_PROVIDE_EVERY: u64 = 12;
/// Public ticks between lookups of other Fedi3 providers.
const PUBLIC_PROVIDERS_EVERY: u64 = 3;

/// Cached IPv6 route probe. A phone with no global IPv6 route cannot reach
/// `/ip6/...` peers: dialling them only burns radio and floods the log with
/// `NetworkUnreachable` retries until the dial timeout expires.
fn ipv6_available() -> bool {
    static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        std::net::UdpSocket::bind("[::]:0")
            .and_then(|socket| socket.connect("[2001:4860:4860::8888]:53"))
            .is_ok()
    })
}

/// True when an address is worth dialling/listening on this device.
fn dialable(addr: &Multiaddr) -> bool {
    ipv6_available() || !addr.iter().any(|p| matches!(p, Protocol::Ip6(_)))
}

/// mDNS keeps a multicast socket open; on Android that holds a WiFi multicast
/// wakelock for hours. Mobile clients discover peers through relays and the
/// DHT, so local discovery is opt-in there and off by default.
fn mdns_default_enabled() -> bool {
    !cfg!(any(target_os = "android", target_os = "ios"))
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct P2pConfig {
    pub enable: bool,
    pub listen: Option<String>,
    pub bootstrap: Option<Vec<String>>,
    /// Independent public IPFS provider discovery (never stores Fedi3 records).
    pub public_discovery_enable: Option<bool>,
    /// Override IPFS bootstrap multiaddresses; an empty list disables seeds.
    pub public_bootstrap: Option<Vec<String>>,
    /// Persist and reconnect known Fedi3 peers, and exchange signed contacts.
    pub peer_exchange_enable: Option<bool>,
    pub mdns_enable: Option<bool>,
    pub announce: Option<Vec<String>>,
    /// Multiaddr dei relay (server) su cui chiedere una reservation (circuit relay v2).
    /// Deve includere anche `/p2p/<relay_peer_id>`, es:
    /// `/ip4/1.2.3.4/tcp/4001/p2p/12D3KooW...`
    pub relay_reserve: Option<Vec<String>>,
    /// Poll interval (seconds) for P2P mailbox store-and-forward.
    pub mailbox_poll_secs: Option<u64>,
    /// Enable global timeline gossip (best-effort).
    pub gossip_enable: Option<bool>,
    /// Enable DHT discovery record publishing and lookups.
    pub discovery_enable: Option<bool>,
    /// Enable P2P outbox sync worker (pull from followed peers).
    pub sync_enable: Option<bool>,
    /// Sync interval seconds.
    pub sync_poll_secs: Option<u64>,
    /// Max items fetched per peer per tick.
    pub sync_batch_limit: Option<u32>,
    /// Prefer relay circuit addresses (skip publishing observed external addrs).
    pub prefer_relay_addrs: Option<bool>,
    /// Force relay-circuit-only connectivity (TURN-like): skip direct listen + publish only relayed addrs.
    pub force_relay_only: Option<bool>,
    /// If true and relays are configured, switch to relay-preferred mode when AutoNAT reports non-public status.
    pub auto_force_relay_only: Option<bool>,
    /// Enable device-sync between peers with same DID (requires shared identity key).
    pub device_sync_enable: Option<bool>,
    /// Device-sync interval seconds.
    pub device_sync_poll_secs: Option<u64>,

    /// Enable WebRTC (ICE/TURN) as NAT traversal fallback for P2P request/response delivery.
    pub webrtc_enable: Option<bool>,
    /// Poll interval seconds for relay signaling inbox.
    pub webrtc_poll_secs: Option<u64>,
    /// ICE server URLs (e.g. `stun:stun.l.google.com:19302`, `turn:turn.example:3478?transport=udp`).
    pub webrtc_ice_urls: Option<Vec<String>>,
    /// Optional ICE username (TURN).
    pub webrtc_ice_username: Option<String>,
    /// Optional ICE credential (TURN).
    pub webrtc_ice_credential: Option<String>,
    /// Connection timeout seconds (offer/answer + datachannel open).
    pub webrtc_connect_timeout_secs: Option<u64>,
    /// Idle TTL seconds for open sessions.
    pub webrtc_idle_ttl_secs: Option<u64>,
    /// Enable the SFU-lite conference host; the E2E mesh stays the default.
    pub conference_enable: Option<bool>,
}

impl Default for P2pConfig {
    fn default() -> Self {
        Self {
            enable: false,
            listen: Some("/ip4/0.0.0.0/tcp/0,/ip4/0.0.0.0/udp/0/quic-v1".to_string()),
            bootstrap: Some(Vec::new()),
            public_discovery_enable: Some(true),
            public_bootstrap: None,
            peer_exchange_enable: Some(true),
            mdns_enable: Some(true),
            announce: Some(Vec::new()),
            relay_reserve: Some(Vec::new()),
            mailbox_poll_secs: Some(15),
            gossip_enable: Some(true),
            discovery_enable: Some(true),
            sync_enable: Some(true),
            sync_poll_secs: Some(30),
            sync_batch_limit: Some(50),
            prefer_relay_addrs: Some(false),
            force_relay_only: Some(false),
            auto_force_relay_only: Some(true),
            device_sync_enable: Some(false),
            device_sync_poll_secs: Some(30),
            webrtc_enable: Some(false),
            webrtc_poll_secs: Some(2),
            webrtc_ice_urls: Some(Vec::new()),
            webrtc_ice_username: None,
            webrtc_ice_credential: None,
            webrtc_connect_timeout_secs: Some(20),
            webrtc_idle_ttl_secs: Some(300),
            conference_enable: Some(false),
        }
    }
}

impl P2pConfig {
    fn validate_bootstraps(&self) -> Result<()> {
        for (name, seeds, limit) in [
            ("bootstrap", self.bootstrap.as_ref(), 32),
            ("public_bootstrap", self.public_bootstrap.as_ref(), 8),
        ] {
            if let Some(seeds) = seeds {
                anyhow::ensure!(seeds.len() <= limit, "p2p.{name}: at most {limit} seeds");
                for seed in seeds {
                    let addr: Multiaddr = seed
                        .trim()
                        .parse()
                        .with_context(|| format!("invalid p2p.{name} multiaddress"))?;
                    anyhow::ensure!(
                        matches!(addr.iter().last(), Some(Protocol::P2p(_))),
                        "p2p.{name}: each seed must end with /p2p/<peer-id>"
                    );
                }
            }
        }
        Ok(())
    }
}

/// Discovery records are signed with the account RSA key and expire quickly:
/// a DHT record with `publisher: None` is otherwise writable by any peer.
pub const RECORD_TTL_MS: i64 = 10 * 60 * 1000;
const RECORD_CLOCK_SKEW_MS: i64 = 60 * 1000;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PeerDiscoveryRecord {
    pub peer_id: String,
    pub actor: String,
    pub addrs: Vec<String>,
    pub updated_at_ms: i64,
    /// Record expiry (ms).
    #[serde(default)]
    pub expires_at_ms: i64,
    /// Account RSA public key (SPKI PEM) that signed this record.
    #[serde(default)]
    pub public_key_pem: String,
    /// Base64 RSA-SHA256 signature over the record with this field cleared.
    #[serde(default)]
    pub signature_b64: Option<String>,
    pub v: u32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct DidDiscoveryRecord {
    pub did: String,
    pub actor: String,
    pub peers: Vec<DidPeer>,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub expires_at_ms: i64,
    #[serde(default)]
    pub public_key_pem: String,
    #[serde(default)]
    pub signature_b64: Option<String>,
    pub v: u32,
}

fn peer_record_payload(rec: &PeerDiscoveryRecord) -> Result<Vec<u8>> {
    let mut clone = rec.clone();
    clone.signature_b64 = None;
    Ok(serde_json::to_vec(&clone)?)
}

fn did_record_payload(rec: &DidDiscoveryRecord) -> Result<Vec<u8>> {
    let mut clone = rec.clone();
    clone.signature_b64 = None;
    Ok(serde_json::to_vec(&clone)?)
}

/// Sign a peer discovery record with the account key. Sets `expires_at_ms`,
/// `public_key_pem` and `signature_b64`.
pub fn sign_peer_record(rec: &mut PeerDiscoveryRecord, private_key_pem: &str) -> Result<()> {
    rec.expires_at_ms = now_ms() + RECORD_TTL_MS;
    rec.public_key_pem = fedi3_protocol::crypto::rsa_public_pem(private_key_pem)?;
    rec.signature_b64 = None;
    let payload = peer_record_payload(rec)?;
    let sig = crate::http_sig::sign_bytes_rsa_sha256(private_key_pem, &payload)?;
    rec.signature_b64 = Some(B64.encode(sig));
    Ok(())
}

pub fn sign_did_record(rec: &mut DidDiscoveryRecord, private_key_pem: &str) -> Result<()> {
    rec.expires_at_ms = now_ms() + RECORD_TTL_MS;
    rec.public_key_pem = fedi3_protocol::crypto::rsa_public_pem(private_key_pem)?;
    rec.signature_b64 = None;
    let payload = did_record_payload(rec)?;
    let sig = crate::http_sig::sign_bytes_rsa_sha256(private_key_pem, &payload)?;
    rec.signature_b64 = Some(B64.encode(sig));
    Ok(())
}

/// Verify integrity and freshness. The unsigned records of versions before 0.12.17
/// are refused: anybody could have written them.
pub fn verify_peer_record(rec: &PeerDiscoveryRecord, now: i64) -> bool {
    if rec.v < 2 {
        return false;
    }
    let Some(sig_b64) = rec.signature_b64.as_deref() else {
        return false;
    };
    if rec.expires_at_ms <= now.saturating_sub(RECORD_CLOCK_SKEW_MS) {
        return false;
    }
    let Ok(sig) = B64.decode(sig_b64.as_bytes()) else {
        return false;
    };
    let Ok(payload) = peer_record_payload(rec) else {
        return false;
    };
    crate::http_sig::verify_bytes_rsa_sha256(&rec.public_key_pem, &payload, &sig).is_ok()
}

pub fn verify_did_record(rec: &DidDiscoveryRecord, now: i64) -> bool {
    if rec.v < 2 {
        return false;
    }
    let Some(sig_b64) = rec.signature_b64.as_deref() else {
        return false;
    };
    if rec.expires_at_ms <= now.saturating_sub(RECORD_CLOCK_SKEW_MS) {
        return false;
    }
    let Ok(sig) = B64.decode(sig_b64.as_bytes()) else {
        return false;
    };
    let Ok(payload) = did_record_payload(rec) else {
        return false;
    };
    crate::http_sig::verify_bytes_rsa_sha256(&rec.public_key_pem, &payload, &sig).is_ok()
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct DidPeer {
    pub peer_id: String,
    pub addrs: Vec<String>,
    pub last_seen_ms: i64,
}

#[derive(Clone)]
pub struct P2pHandle {
    pub peer_id: String,
    tx: mpsc::Sender<OutboundMsg>,
    sealed: std::sync::Arc<crate::pq_transport::Requester>,
}

impl P2pHandle {
    pub async fn request(&self, peer_id: &str, req: RelayHttpRequest) -> Result<RelayHttpResponse> {
        self.sealed
            .request(peer_id, req, |req| self.request_plain(peer_id, req))
            .await
    }

    async fn request_plain(
        &self,
        peer_id: &str,
        req: RelayHttpRequest,
    ) -> Result<RelayHttpResponse> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(OutboundMsg::Request {
                peer_id: peer_id.to_string(),
                req,
                resp_tx: tx,
            })
            .await
            .context("p2p send outbound")?;
        rx.await.context("p2p response dropped")?
    }

    pub async fn add_peer_addrs(&self, peer_id: &str, addrs: Vec<String>) -> Result<()> {
        self.tx
            .send(OutboundMsg::AddAddrs {
                peer_id: peer_id.to_string(),
                addrs,
            })
            .await
            .context("p2p send add_addrs")?;
        Ok(())
    }

    pub async fn publish(&self, topic: &str, data: Vec<u8>) -> Result<()> {
        self.tx
            .send(OutboundMsg::Publish {
                topic: topic.to_string(),
                data,
            })
            .await
            .context("p2p send publish")?;
        Ok(())
    }

    pub async fn kad_get_peer(&self, peer_id: &str) -> Result<Option<PeerDiscoveryRecord>> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(OutboundMsg::KadGetPeer {
                peer_id: peer_id.to_string(),
                resp_tx: tx,
            })
            .await
            .context("p2p send kad_get_peer")?;
        rx.await.context("p2p kad response dropped")?
    }

    pub async fn kad_get_did(&self, did: &str) -> Result<Option<DidDiscoveryRecord>> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(OutboundMsg::KadGetDid {
                did: did.to_string(),
                resp_tx: tx,
            })
            .await
            .context("p2p send kad_get_did")?;
        rx.await.context("p2p kad response dropped")?
    }
}

enum OutboundMsg {
    Request {
        peer_id: String,
        req: RelayHttpRequest,
        resp_tx: oneshot::Sender<Result<RelayHttpResponse>>,
    },
    AddAddrs {
        peer_id: String,
        addrs: Vec<String>,
    },
    Publish {
        topic: String,
        data: Vec<u8>,
    },
    KadGetPeer {
        peer_id: String,
        resp_tx: oneshot::Sender<Result<Option<PeerDiscoveryRecord>>>,
    },
    KadGetDid {
        did: String,
        resp_tx: oneshot::Sender<Result<Option<DidDiscoveryRecord>>>,
    },
}

#[derive(Clone)]
struct Fedi3Protocol;

impl AsRef<str> for Fedi3Protocol {
    fn as_ref(&self) -> &str {
        "/fedi3/relay-http/1"
    }
}

#[derive(Clone, Default)]
struct Fedi3Codec;

impl request_response::Codec for Fedi3Codec {
    type Protocol = Fedi3Protocol;
    type Request = RelayHttpRequest;
    type Response = RelayHttpResponse;

    async fn read_request<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
    ) -> std::io::Result<Self::Request>
    where
        T: futures_util::AsyncRead + Unpin + Send,
    {
        read_len_prefixed_json(io).await
    }

    async fn read_response<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
    ) -> std::io::Result<Self::Response>
    where
        T: futures_util::AsyncRead + Unpin + Send,
    {
        read_len_prefixed_json(io).await
    }

    async fn write_request<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
        req: Self::Request,
    ) -> std::io::Result<()>
    where
        T: futures_util::AsyncWrite + Unpin + Send,
    {
        write_len_prefixed_json(io, &req).await
    }

    async fn write_response<T>(
        &mut self,
        _: &Self::Protocol,
        io: &mut T,
        resp: Self::Response,
    ) -> std::io::Result<()>
    where
        T: futures_util::AsyncWrite + Unpin + Send,
    {
        write_len_prefixed_json(io, &resp).await
    }
}

async fn read_len_prefixed_json<T, V>(io: &mut T) -> std::io::Result<V>
where
    T: futures_util::AsyncRead + Unpin + Send,
    V: serde::de::DeserializeOwned,
{
    read_json_with_limit(io, MAX_SEALED_P2P_FRAME).await
}

async fn read_json_with_limit<T, V>(io: &mut T, limit: usize) -> std::io::Result<V>
where
    T: futures_util::AsyncRead + Unpin + Send,
    V: serde::de::DeserializeOwned,
{
    use futures_util::AsyncReadExt as _;
    let mut len_buf = [0u8; 4];
    io.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;
    // H-06/P-01: never allocate the length declared by the peer before validating it.
    if len > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("p2p frame too large: {len} bytes (max {limit})"),
        ));
    }
    let mut buf = vec![0u8; len];
    io.read_exact(&mut buf).await?;
    serde_json::from_slice(&buf)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

async fn write_len_prefixed_json<T, V>(io: &mut T, value: &V) -> std::io::Result<()>
where
    T: futures_util::AsyncWrite + Unpin + Send,
    V: serde::Serialize,
{
    use futures_util::AsyncWriteExt as _;
    let bytes = serde_json::to_vec(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    if bytes.len() > MAX_SEALED_P2P_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("p2p frame too large: {} bytes", bytes.len()),
        ));
    }
    let len = (bytes.len() as u32).to_be_bytes();
    io.write_all(&len).await?;
    io.write_all(&bytes).await?;
    io.flush().await?;
    Ok(())
}

fn random_id() -> String {
    let mut b = [0u8; 16];
    use rand::Rng as _;
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut b);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

/// A request that waits for its peer to connect, and where its answer goes.
type WaitingRequest = (RelayHttpRequest, oneshot::Sender<Result<RelayHttpResponse>>);

#[derive(Debug)]
#[allow(dead_code)]
enum BehaviourEvent {
    Mdns(mdns::Event),
    Identify(Box<identify::Event>),
    Ping(ping::Event),
    Rr(request_response::Event<RelayHttpRequest, RelayHttpResponse>),
    Kad(kad::Event),
    PublicKad(kad::Event),
    Exchange(request_response::Event<Vec<SignedContact>, Vec<SignedContact>>),
    Autonat(autonat::Event),
    Upnp(upnp::Event),
    Relay(relay::client::Event),
    Dcutr(dcutr::Event),
    Gossip(gossipsub::Event),
}

impl From<mdns::Event> for BehaviourEvent {
    fn from(v: mdns::Event) -> Self {
        Self::Mdns(v)
    }
}
impl From<identify::Event> for BehaviourEvent {
    fn from(v: identify::Event) -> Self {
        Self::Identify(Box::new(v))
    }
}
impl From<ping::Event> for BehaviourEvent {
    fn from(v: ping::Event) -> Self {
        Self::Ping(v)
    }
}
impl From<request_response::Event<RelayHttpRequest, RelayHttpResponse>> for BehaviourEvent {
    fn from(v: request_response::Event<RelayHttpRequest, RelayHttpResponse>) -> Self {
        Self::Rr(v)
    }
}
impl From<kad::Event> for BehaviourEvent {
    fn from(v: kad::Event) -> Self {
        Self::Kad(v)
    }
}
impl From<request_response::Event<Vec<SignedContact>, Vec<SignedContact>>> for BehaviourEvent {
    fn from(v: request_response::Event<Vec<SignedContact>, Vec<SignedContact>>) -> Self {
        Self::Exchange(v)
    }
}

// A wrapper gives the second DHT a distinct event type. Both DHTs use the
// standard libp2p implementation, with separate protocols and record stores.
#[derive(NetworkBehaviour)]
#[behaviour(to_swarm = "PublicDhtEvent")]
struct PublicDht {
    kad: kad::Behaviour<kad::store::MemoryStore>,
}
enum PublicDhtEvent {
    Kad(kad::Event),
}
impl From<kad::Event> for PublicDhtEvent {
    fn from(v: kad::Event) -> Self {
        Self::Kad(v)
    }
}
impl From<PublicDhtEvent> for BehaviourEvent {
    fn from(v: PublicDhtEvent) -> Self {
        match v {
            PublicDhtEvent::Kad(e) => Self::PublicKad(e),
        }
    }
}
impl From<autonat::Event> for BehaviourEvent {
    fn from(v: autonat::Event) -> Self {
        Self::Autonat(v)
    }
}
impl From<upnp::Event> for BehaviourEvent {
    fn from(v: upnp::Event) -> Self {
        Self::Upnp(v)
    }
}
impl From<relay::client::Event> for BehaviourEvent {
    fn from(v: relay::client::Event) -> Self {
        Self::Relay(v)
    }
}
impl From<dcutr::Event> for BehaviourEvent {
    fn from(v: dcutr::Event) -> Self {
        Self::Dcutr(v)
    }
}
impl From<gossipsub::Event> for BehaviourEvent {
    fn from(v: gossipsub::Event) -> Self {
        Self::Gossip(v)
    }
}
// Connection limits and dial pauses never emit events; the derive still requires the conversion.
impl From<std::convert::Infallible> for BehaviourEvent {
    fn from(v: std::convert::Infallible) -> Self {
        match v {}
    }
}

// libp2p's derive expands to calls on handlers that never emit an event;
// rustc 1.100 reports them as unreachable. The module keeps the allowance to
// the generated code alone.
#[allow(unreachable_code)]
mod behaviour {
    use super::*;

    #[derive(NetworkBehaviour)]
    #[behaviour(to_swarm = "BehaviourEvent")]
    pub(super) struct Behaviour {
        /// Hard cap on libp2p connections. Without it the public DHT keeps dialing
        /// every peer it learns about and the swarm grows without bound (observed
        /// >130 established connections on a phone), which burns CPU and battery.
        pub(super) connection_limits: connection_limits::Behaviour,
        pub(super) dial_backoff: dial_backoff::Behaviour,
        pub(super) mdns: libp2p::swarm::behaviour::toggle::Toggle<mdns::tokio::Behaviour>,
        pub(super) identify: identify::Behaviour,
        pub(super) ping: ping::Behaviour,
        pub(super) rr: request_response::Behaviour<Fedi3Codec>,
        pub(super) kad: kad::Behaviour<kad::store::MemoryStore>,
        pub(super) public_dht: libp2p::swarm::behaviour::toggle::Toggle<PublicDht>,
        pub(super) exchange: libp2p::swarm::behaviour::toggle::Toggle<
            request_response::Behaviour<discovery::ExchangeCodec>,
        >,
        pub(super) autonat: autonat::Behaviour,
        pub(super) upnp: upnp::tokio::Behaviour,
        pub(super) relay: relay::client::Behaviour,
        pub(super) dcutr: dcutr::Behaviour,
        pub(super) gossip: gossipsub::Behaviour,
    }
}
use behaviour::Behaviour;

enum InboundResult {
    Response {
        peer: PeerId,
        channel: request_response::ResponseChannel<RelayHttpResponse>,
        response: RelayHttpResponse,
    },
    Mailbox {
        peer: PeerId,
        batch: mailbox::Batch,
    },
    Gossip,
}

#[allow(clippy::too_many_arguments)]
async fn run_p2p_with_shutdown<S>(
    cfg: P2pConfig,
    keypair: identity::Keypair,
    did: String,
    self_actor_url: String,
    internal_token: String,
    private_key_pem: String,
    social: Arc<SocialDb>,
    metrics: Arc<NetMetrics>,
    out_rx: &mut mpsc::Receiver<OutboundMsg>,
    relay_updates: &mut Option<mpsc::Receiver<Vec<String>>>,
    handler: S,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()>
where
    S: Clone
        + Send
        + 'static
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    S::Future: Send,
{
    if !cfg.enable {
        return Ok(());
    }

    metrics.set_p2p_enabled(true);
    let opener =
        crate::crypto_envelope::RequestOpener::new(private_key_pem.clone(), social.clone());
    let peer_id = PeerId::from(keypair.public());
    info!(%peer_id, "p2p task starting");
    let exchange_enabled = cfg.peer_exchange_enable.unwrap_or(true);
    let public_enabled = cfg.public_discovery_enable.unwrap_or(true);
    let mut peer_book = PeerBook::load(social.data_dir(), peer_id, now_ms());
    metrics
        .p2p_known_peers
        .store(peer_book.len() as u64, std::sync::atomic::Ordering::Relaxed);
    let mut connected_peers: std::collections::HashSet<PeerId> = std::collections::HashSet::new();
    let mut mailbox_sent_at: HashMap<request_response::OutboundRequestId, i64> = HashMap::new();

    let pq_responder = std::sync::Arc::new(crate::pq_transport::Responder::default());
    let (relay_transport, relay_behaviour) = relay::client::new(peer_id);
    let force_relay_only = cfg.force_relay_only.unwrap_or(false);
    let auto_force_relay_only = cfg.auto_force_relay_only.unwrap_or(true);
    // Relays that hold our mailbox and our circuit reservations.
    let relay_addrs = relay_addresses(cfg.relay_reserve.as_deref().unwrap_or_default());
    let mut relay_peers: HashSet<PeerId> = relay_addrs.iter().filter_map(relay_peer_of).collect();
    if force_relay_only && relay_peers.is_empty() {
        anyhow::bail!("p2p.force_relay_only=true requires at least one relay_reserve");
    }

    // Circuit relay transport must be combined at the "raw" (pre-upgrade) layer, then upgraded.
    let raw_tcp = || tcp::tokio::Transport::new(tcp::Config::default().nodelay(true));
    // Resolve TCP inside the WebSocket layer so TLS retains the original host
    // and SNI, rather than validating the relay's IP against its DNS certificate.
    let dns_tcp = || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            libp2p::dns::tokio::Transport::system(raw_tcp())
        }));
        match result {
            Ok(Ok(transport)) => transport.boxed(),
            Ok(Err(error)) => {
                tracing::warn!(%error, "system DNS unavailable; using IP multiaddresses only");
                raw_tcp().boxed()
            }
            Err(_) => {
                tracing::warn!("system DNS resolver panicked; using IP multiaddresses only");
                raw_tcp().boxed()
            }
        }
    };
    let raw_ws = websocket::Config::new(dns_tcp());
    let raw_ws_or_tcp =
        libp2p::core::transport::choice::OrTransport::new(raw_ws, dns_tcp()).boxed();
    let relay_transport = relay_transport.boxed();
    let raw_stream =
        libp2p::core::transport::choice::OrTransport::new(relay_transport, raw_ws_or_tcp);
    let tcp_transport = raw_stream
        .upgrade(upgrade::Version::V1)
        .authenticate(noise::Config::new(&keypair)?)
        .multiplex(yamux::Config::default())
        .timeout(Duration::from_secs(20))
        .boxed();

    info!("p2p transport ready");
    let quic_transport = quic::tokio::Transport::new(quic::Config::new(&keypair));
    let transport =
        libp2p::core::transport::choice::OrTransport::new(quic_transport, tcp_transport)
            .map(|either, _| match either {
                Either::Left((peer, conn)) => (peer, StreamMuxerBox::new(conn)),
                Either::Right((peer, muxer)) => (peer, muxer),
            })
            .boxed();

    let mdns = if cfg.mdns_enable.unwrap_or_else(mdns_default_enabled) {
        match mdns::tokio::Behaviour::new(mdns::Config::default(), peer_id) {
            Ok(behaviour) => Some(behaviour),
            Err(e) => {
                // Android may refuse the multicast socket; local discovery is
                // optional and must not take the whole P2P stack down.
                tracing::warn!(error = %e, "mDNS unavailable; continuing without local discovery");
                None
            }
        }
    } else {
        None
    }
    .into();
    let identify = identify::Behaviour::new(identify::Config::new(
        "/fedi3/identify/1".to_string(),
        keypair.public(),
    ));
    let ping = ping::Behaviour::new(ping::Config::new());
    let rr = request_response::Behaviour::new(
        [(Fedi3Protocol, request_response::ProtocolSupport::Full)],
        request_response::Config::default(),
    );
    let mut kad = discovery::private_kad(peer_id);
    // Fedi3 discovery records must be stored and served by this node even
    // when it has no upstream peers; client mode would skip the local store.
    kad.set_mode(Some(kad::Mode::Server));
    let public_dht = public_enabled
        .then(|| {
            let mut cfg = kad::Config::new(kad::PROTOCOL_NAME);
            // The public tick below decides when the IPFS routing table needs a
            // refresh. Kademlia's own five-minute bootstrap ran on top of it, and
            // each bootstrap of the public DHT dials dozens of IPFS peers with a
            // full TLS/QUIC handshake: on a phone that kept the core near a fifth
            // of a CPU core while the app sat idle.
            cfg.set_periodic_bootstrap_interval(None);
            let mut kad =
                kad::Behaviour::with_config(peer_id, kad::store::MemoryStore::new(peer_id), cfg);
            // This node is a public-DHT client, not an IPFS storage/record server.
            kad.set_mode(Some(kad::Mode::Client));
            PublicDht { kad }
        })
        .into();
    let exchange = exchange_enabled
        .then(|| {
            request_response::Behaviour::with_codec(
                discovery::ExchangeCodec,
                [(
                    libp2p::StreamProtocol::new(discovery::EXCHANGE_PROTOCOL),
                    request_response::ProtocolSupport::Full,
                )],
                request_response::Config::default().with_request_timeout(Duration::from_secs(10)),
            )
        })
        .into();
    let autonat = autonat::Behaviour::new(peer_id, Default::default());
    let dcutr = dcutr::Behaviour::new(peer_id);

    let gossip = {
        // The default 1 s heartbeat wakes the runtime every second forever.
        // Global gossip is best-effort: a slower mesh maintenance cadence cuts
        // idle wakeups fivefold without changing message propagation, which is
        // push-based.
        let cfg = gossipsub::ConfigBuilder::default()
            .max_transmit_size(256 * 1024)
            .heartbeat_interval(Duration::from_secs(5))
            .build()
            .expect("gossipsub config");
        let auth = gossipsub::MessageAuthenticity::Signed(keypair.clone());
        gossipsub::Behaviour::new(auth, cfg).expect("gossipsub")
    };

    // Mobile devices must not behave like full DHT nodes: cap the swarm so a
    // long-running client cannot accumulate hundreds of idle connections.
    let connection_limits = connection_limits::Behaviour::new(
        connection_limits::ConnectionLimits::default()
            .with_max_established(Some(48))
            .with_max_established_per_peer(Some(2))
            .with_max_pending_outgoing(Some(16))
            .with_max_pending_incoming(Some(8)),
    );

    let behaviour = Behaviour {
        connection_limits,
        dial_backoff: dial_backoff::Behaviour::new(relay_peers.clone()),
        mdns,
        identify,
        ping,
        rr,
        kad,
        public_dht,
        exchange,
        autonat,
        upnp: upnp::tokio::Behaviour::default(),
        relay: relay_behaviour,
        dcutr,
        gossip,
    };

    let swarm_config = libp2p::swarm::Config::with_tokio_executor()
        .with_idle_connection_timeout(Duration::from_secs(120));
    let mut swarm = Swarm::new(transport, behaviour, peer_id, swarm_config);

    if !force_relay_only {
        // Deserializing an omitted Option does not use P2pConfig::default().
        // The Flutter payload omits listen; still open direct TCP/QUIC ports.
        let mut listens: Vec<String> = cfg
            .listen
            .as_deref()
            .unwrap_or("/ip4/0.0.0.0/tcp/0,/ip4/0.0.0.0/udp/0/quic-v1")
            .split(',')
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        // A QUIC/TCP socket bound to IPv4 cannot send to `/ip6/` peers. When
        // the device really has an IPv6 route, listen on both families so
        // discovered IPv6 addresses are reachable instead of failing.
        if ipv6_available() {
            for addr in ["/ip6/::/tcp/0", "/ip6/::/udp/0/quic-v1"] {
                if !listens.iter().any(|v| v == addr) {
                    listens.push(addr.to_string());
                }
            }
        }
        for s in listens {
            // A single bad listen address (for example an IPv6 bind on a
            // device without IPv6) must not abort the whole P2P stack.
            match s.parse::<Multiaddr>() {
                Ok(addr) if dialable(&addr) => {
                    if let Err(e) = swarm.listen_on(addr.clone()) {
                        tracing::warn!(%addr, error = %e, "p2p listen failed");
                    }
                }
                Ok(_) => {}
                Err(e) => tracing::warn!(listen = s, error = %e, "invalid p2p listen address"),
            }
        }
    }

    // The relay transport dials on listen_on itself. Sleeping here prevents
    // the swarm from being polled and cannot establish a connection.
    let mut reservations = RelayReservations::default();
    reservations.reserve(&mut swarm, &relay_addrs);
    let mut relay_tick = tokio::time::interval(Duration::from_secs(5));
    relay_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // Request handlers can use this same swarm (e.g. chat delivery receipts).
    // Keep them outside the event loop so nested requests can make progress.
    let mut inbound = tokio::task::JoinSet::new();

    let mut boot: HashSet<Multiaddr> = HashSet::new();
    if let Some(items) = &cfg.bootstrap {
        for s in items {
            if let Ok(a) = s.parse::<Multiaddr>() {
                if dialable(&a) {
                    boot.insert(a);
                }
            }
        }
    }
    // Persisted Fedi3 peers are valid private-DHT seeds: discovery must not
    // depend on one configured relay bootstrap. A peer learned in an earlier
    // session can still answer a record lookup when the relay is unreachable.
    for (_seed_peer, addrs) in peer_book.seed_candidates(now_ms()) {
        for s in addrs {
            if let Ok(a) = s.parse::<Multiaddr>() {
                if dialable(&a) {
                    boot.insert(a);
                }
            }
        }
    }
    for addr in boot {
        // If the multiaddr includes /p2p/<peer>, register it for kad.
        let mut peer_for_kad: Option<PeerId> = None;
        for p in addr.iter() {
            if let libp2p::multiaddr::Protocol::P2p(h) = p {
                peer_for_kad = Some(h);
            }
        }
        if let Some(pid) = peer_for_kad {
            swarm.behaviour_mut().kad.add_address(&pid, addr.clone());
        }
        let _ = swarm.dial(addr);
    }

    info!(%peer_id, "p2p enabled");
    let gossip_enabled = cfg.gossip_enable.unwrap_or(true);
    let discovery_enabled = cfg.discovery_enable.unwrap_or(true);
    let gossip_topic_global: gossipsub::IdentTopic = gossipsub::IdentTopic::new("/fedi3/global/1");
    if gossip_enabled {
        let _ = swarm.behaviour_mut().gossip.subscribe(&gossip_topic_global);
        info!(%peer_id, "gossip enabled");
    }

    // DHT self discovery record (best-effort).
    let mut self_addrs: Vec<String> = if force_relay_only {
        Vec::new()
    } else {
        cfg.announce.clone().unwrap_or_default()
    };
    if let Some(relays) = cfg.relay_reserve.as_ref() {
        for r in relays {
            let r = r.trim();
            if r.is_empty() {
                continue;
            }
            self_addrs.push(format!("{r}/p2p-circuit/p2p/{peer_id}"));
        }
    }
    self_addrs.retain(|s| {
        s.parse::<Multiaddr>()
            .map(|addr| dialable(&addr))
            .unwrap_or(false)
    });
    self_addrs.sort();
    self_addrs.dedup();
    let mut self_record = PeerDiscoveryRecord {
        peer_id: peer_id.to_string(),
        actor: self_actor_url,
        addrs: self_addrs,
        updated_at_ms: now_ms(),
        expires_at_ms: 0,
        public_key_pem: String::new(),
        signature_b64: None,
        v: 2,
    };
    let prefer_relay_addrs_cfg = cfg.prefer_relay_addrs.unwrap_or(false);
    let mut dynamic_relay_only = force_relay_only;
    let mut prefer_relay_addrs = prefer_relay_addrs_cfg || dynamic_relay_only;
    let mut base_self_addrs = self_record.addrs.clone();
    let mut observed_addrs: HashSet<Multiaddr> = HashSet::new();
    let mut discovery_tick = tokio::time::interval(Duration::from_secs(600));
    discovery_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    // Mailbox targets: infra peers that provide store-and-forward.
    let mailbox_poll_secs = cfg.mailbox_poll_secs.unwrap_or(15).clamp(5, 300);
    // Store-and-forward can wait while the client is backgrounded: the relay
    // holds the mailbox, and each poll is a full request/response round-trip.
    let mailbox_background_secs = mailbox_poll_secs.saturating_mul(8).min(1200);
    let mailbox_doze_secs = mailbox_poll_secs.saturating_mul(16).min(3600);
    for addr in &relay_addrs {
        connect_relay(&mut swarm, addr);
    }
    // First mailbox poll runs immediately (previous interval behaviour); the
    // cadence after that follows the power profile.
    let mut mailbox_next = tokio::time::Instant::now();
    let mut mailbox_pending: HashMap<request_response::OutboundRequestId, PeerId> = HashMap::new();
    let mut mailbox_refusals = mailbox::Refusals::default();

    let mut pending: HashMap<
        request_response::OutboundRequestId,
        oneshot::Sender<Result<RelayHttpResponse>>,
    > = HashMap::new();
    // Only one dial per peer while disconnected. request_response treats any
    // concurrent dial failure as failure of every pending request for that peer.
    let mut connecting: HashMap<PeerId, Vec<WaitingRequest>> = HashMap::new();
    let mut lookups = Lookups::default();
    let mut kad_bootstrapped = false;
    let mut self_republished = false;
    let public_seeds: Vec<String> = cfg.public_bootstrap.clone().unwrap_or_else(|| {
        discovery::PUBLIC_BOOTSTRAPS
            .iter()
            .map(|s| s.to_string())
            .collect()
    });
    let mut public_tick = tokio::time::interval(Duration::from_secs(300));
    // Counts public ticks so the expensive public-DHT queries run on a slower
    // cadence than the cheap seed reconnect check (see the public tick arm).
    let mut public_round: u64 = 0;
    public_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut peers_tick = tokio::time::interval(Duration::from_secs(30));
    peers_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut persist_tick = tokio::time::interval(Duration::from_secs(60));
    persist_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut exchange_last: HashMap<PeerId, i64> = HashMap::new();
    let mut exchange_requested: HashMap<PeerId, i64> = HashMap::new();
    let mut fedi_peers = HashSet::new();
    let mut public_ready = false;
    let mut provider_candidates = HashSet::new();
    // While the UI is away the swarm keeps only the relay connections that
    // carry the mailbox and our relay reservations. The DHT/gossip mesh is
    // dropped: dozens of idle libp2p connections were the largest background
    // CPU cost on a phone, and the relay covers delivery meanwhile.
    // A core started by the keep-alive isolate is already in the background:
    // do not open the DHT/gossip mesh until the UI comes back.
    let mut swarm_suspended = !crate::power::is_foreground() && crate::power::relay_available();

    if discovery_enabled {
        // Try to publish immediately (will replicate when peers are known).
        publish_peer_record(&mut swarm, &mut self_record, &private_key_pem);
        info!(record_peer = %self_record.peer_id, "kad self peer record stored");
        find_own_devices(&mut swarm, &mut lookups, &did);
    }

    loop {
        tokio::select! {
            _ = persist_tick.tick(), if exchange_enabled => {
                metrics.p2p_known_peers.store(peer_book.len() as u64, std::sync::atomic::Ordering::Relaxed);
                let snapshot = peer_book.snapshot();
                match tokio::task::spawn_blocking(move || discovery::save_snapshot(snapshot)).await {
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) => tracing::warn!(error=%e, "could not save known P2P peers"),
                    Err(e) => tracing::warn!(error=%e, "could not save known P2P peers"),
                }
            }
            _ = peers_tick.tick(), if exchange_enabled => {
                let now = now_ms();
                exchange_last.retain(|id, _| connected_peers.contains(id));
                exchange_requested.retain(|id, _| connected_peers.contains(id));
                if !swarm_suspended && connected_peers.len() < 32 {
                    for (peer, addrs) in peer_book.candidates(now, &connected_peers) {
                        for addr in addrs
                            .into_iter()
                            .filter_map(|s| s.parse::<Multiaddr>().ok())
                            .filter(dialable)
                        {
                            swarm.add_peer_address(peer, addr);
                        }
                        let opts = libp2p::swarm::dial_opts::DialOpts::peer_id(peer)
                            .condition(libp2p::swarm::dial_opts::PeerCondition::DisconnectedAndNotDialing).build();
                        let _ = swarm.dial(opts);
                    }
                }
                let mut contacts = peer_book.contacts(now);
                if let Some(own) = SignedContact::create(&keypair, &self_record.addrs, now) { contacts.insert(0, own); }
                let targets: Vec<_> = fedi_peers.iter().filter(|id| connected_peers.contains(id)
                    && exchange_requested.get(id).map(|at| now - at >= 120_000).unwrap_or(true)).take(4).copied().collect();
                for peer in targets {
                    if let Some(exchange) = swarm.behaviour_mut().exchange.as_mut() {
                        exchange.send_request(&peer, contacts.clone());
                        exchange_requested.insert(peer, now);
                    }
                }
            }
            _ = public_tick.tick(), if public_enabled => {
                if !swarm_suspended {
                    for seed in public_seeds.iter().take(8) {
                    if let Ok(addr) = seed.parse::<Multiaddr>() {
                        if !dialable(&addr) {
                            continue;
                        }
                        if let Some(Protocol::P2p(peer)) = addr.iter().last() {
                            if let Some(public) = swarm.behaviour_mut().public_dht.as_mut() {
                                public.kad.add_address(&peer, addr.clone());
                            }
                            if !swarm.is_connected(&peer) {
                                let _ = swarm.dial(libp2p::swarm::dial_opts::DialOpts::peer_id(peer)
                                    .condition(libp2p::swarm::dial_opts::PeerCondition::DisconnectedAndNotDialing)
                                    .addresses(vec![addr]).build());
                            }
                        }
                    }
                }
                    if public_ready {
                        let round = public_round;
                        public_round = public_round.wrapping_add(1);
                        let few_peers = connected_peers.len() < PUBLIC_FEW_PEERS;
                        if let Some(public) = swarm.behaviour_mut().public_dht.as_mut() {
                            // Bootstrap refreshes every bucket of the IPFS routing
                            // table; once it is filled, every 30 minutes is plenty.
                            if few_peers || round.is_multiple_of(PUBLIC_BOOTSTRAP_EVERY) {
                                let _ = public.kad.bootstrap();
                            }
                            // Provider records live for a day and a half on IPFS and
                            // Kademlia republishes the local one on its own; announce
                            // once per hour instead of every five minutes.
                            if round.is_multiple_of(PUBLIC_PROVIDE_EVERY) {
                                let _ = public.kad.start_providing(discovery::public_provider_key());
                            }
                            // Looking for other Fedi3 nodes matters while the mesh is
                            // small; with enough peers, every 15 minutes keeps it fresh.
                            if few_peers || round.is_multiple_of(PUBLIC_PROVIDERS_EVERY) {
                                public.kad.get_providers(discovery::public_provider_key());
                            }
                        }
                    }
                }
                provider_candidates.clear();
            }
            result = inbound.join_next(), if !inbound.is_empty() => {
                match result {
                    Some(Ok(InboundResult::Response { peer, channel, response })) => {
                        if let Ok(bytes) = serde_json::to_vec(&response) {
                            metrics.p2p_tx_add(bytes.len() as u64);
                        }
                        if swarm.behaviour_mut().rr.send_response(channel, response).is_err() {
                            error!(peer=%peer, "p2p send_response failed");
                        }
                    }
                    Some(Ok(InboundResult::Mailbox { peer, batch })) => {
                        let ids = mailbox_refusals.settle(batch, Instant::now());
                        if !ids.is_empty() {
                            let ack_req = mailbox::ack_request(&peer_id, &ids);
                            metrics.mailbox_tx_add(ack_req.body_b64.len() as u64);
                            let id = swarm.behaviour_mut().rr.send_request(&peer, ack_req);
                            mailbox_pending.insert(id, peer);
                            mailbox_sent_at.insert(id, now_ms());
                            // A poll returns one page: more may be waiting.
                            mailbox_next = mailbox_next
                                .min(tokio::time::Instant::now() + MAILBOX_NEXT_PAGE_DELAY);
                        }
                    }
                    Some(Err(e)) => tracing::warn!(error=%e, "p2p inbound handler failed"),
                    _ => {}
                }
            }
            update = next_relay_update(relay_updates) => {
                // Without a sender there will be no other update.
                let Some(addrs) = update else {
                    *relay_updates = None;
                    continue;
                };
                let addrs = relay_addresses(&addrs);
                reservations.reserve(&mut swarm, &addrs);
                for addr in &addrs {
                    let Some(relay) = relay_peer_of(addr) else { continue };
                    if relay_peers.contains(&relay) {
                        swarm.add_peer_address(relay, addr.clone());
                    } else {
                        // A device that started offline learns its relay only
                        // now, and with it where its mailbox is.
                        relay_peers.insert(relay);
                        connect_relay(&mut swarm, addr);
                        mailbox_next = tokio::time::Instant::now();
                    }
                }
            }
            _ = relay_tick.tick() => {
                reservations.tick(&mut swarm);
                pending.retain(|_, tx| !tx.is_closed());
                connecting.retain(|_, requests| {
                    requests.retain(|(_, tx)| !tx.is_closed());
                    !requests.is_empty()
                });
                lookups.drop_abandoned();
            }
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    if exchange_enabled {
                        let snapshot = peer_book.snapshot();
                        let _ = tokio::task::spawn_blocking(move || discovery::save_snapshot(snapshot)).await;
                    }
                    break;
                }
            }
            _ = discovery_tick.tick() => {
                if discovery_enabled && !swarm_suspended {
                    self_record.addrs = base_self_addrs.clone();
                    if !prefer_relay_addrs && !observed_addrs.is_empty() {
                        // Publish a bounded set of observed external addrs (best-effort).
                        let mut extra = observed_addrs.iter().take(8).map(|a| a.to_string()).collect::<Vec<_>>();
                        extra.sort();
                        for a in extra {
                            if !self_record.addrs.contains(&a) {
                                self_record.addrs.push(a);
                            }
                        }
                        self_record.addrs.sort();
                        self_record.addrs.dedup();
                        if self_record.addrs.len() > 32 {
                            self_record.addrs.truncate(32);
                        }
                    }
                    publish_peer_record(&mut swarm, &mut self_record, &private_key_pem);
                    find_own_devices(&mut swarm, &mut lookups, &did);
                }
            }
            _ = tokio::time::sleep_until(mailbox_next) => {
                mailbox_next = tokio::time::Instant::now()
                    + Duration::from_secs(crate::power::interval_secs(
                        mailbox_poll_secs,
                        mailbox_background_secs,
                        mailbox_doze_secs,
                    ));
                for pid in &relay_peers {
                    let poll_req = mailbox::poll_request(&peer_id);
                    metrics.mailbox_tx_add(poll_req.body_b64.len() as u64);
                    metrics.mailbox_peer_seen(&pid.to_string());
                    let req_id = swarm.behaviour_mut().rr.send_request(pid, poll_req);
                    mailbox_pending.insert(req_id, *pid);
                    mailbox_sent_at.insert(req_id, now_ms());
                }
            }
            _ = crate::power::changed() => {
                let background = !crate::power::is_foreground();
                if background && crate::power::relay_available() && !swarm_suspended {
                    // Keep the relay peers that serve the mailbox and our
                    // reservations; drop the rest of the mesh.
                    let drop: Vec<PeerId> = connected_peers
                        .iter()
                        .filter(|peer| !relay_peers.contains(*peer) && !reservations.contains(peer))
                        .copied()
                        .collect();
                    for peer in &drop {
                        let _ = swarm.disconnect_peer_id(*peer);
                    }
                    swarm_suspended = true;
                    info!(
                        kept = connected_peers.len() - drop.len(),
                        closed = drop.len(),
                        "p2p swarm suspended in background"
                    );
                } else if !background && swarm_suspended {
                    // Rebuild the mesh: bootstrap the DHTs and let the peer
                    // tick redial the known Fedi3 peers immediately.
                    let _ = swarm.behaviour_mut().kad.bootstrap();
                    if public_enabled {
                        if let Some(public) = swarm.behaviour_mut().public_dht.as_mut() {
                            let _ = public.kad.bootstrap();
                        }
                    }
                    peers_tick.reset_immediately();
                    swarm_suspended = false;
                    info!("p2p swarm resumed in foreground");
                }
                // Returning to the foreground must resume the mailbox cadence
                // immediately instead of waiting out a background sleep.
                mailbox_next = tokio::time::Instant::now();
            }
            msg = out_rx.recv() => {
                let Some(msg) = msg else { break; };
                match msg {
                    OutboundMsg::Request { peer_id, req, resp_tx } => {
                        let peer: PeerId = match peer_id.parse() {
                            Ok(peer) => peer,
                            Err(e) => {
                                let _ = resp_tx.send(Err(anyhow::anyhow!("invalid peer ID: {e}")));
                                continue;
                            }
                        };
                        if let Ok(bytes) = serde_json::to_vec(&req) {
                            metrics.p2p_tx_add(bytes.len() as u64);
                        }
                        metrics.p2p_peer_seen(&peer.to_string());
                        if swarm.is_connected(&peer) {
                            let req_id = swarm.behaviour_mut().rr.send_request(&peer, req);
                            pending.insert(req_id, resp_tx);
                        } else {
                            let queue = connecting.entry(peer).or_default();
                            queue.push((req, resp_tx));
                            if queue.len() == 1 {
                                let opts = libp2p::swarm::dial_opts::DialOpts::peer_id(peer)
                                    .condition(libp2p::swarm::dial_opts::PeerCondition::NotDialing).build();
                                if let Err(e) = swarm.dial(opts) {
                                    if !matches!(e, libp2p::swarm::DialError::DialPeerConditionFalse(_)) {
                                        for (_, tx) in connecting.remove(&peer).unwrap_or_default() {
                                            let _ = tx.send(Err(anyhow::anyhow!("p2p dial failed: {e}")));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    OutboundMsg::AddAddrs { peer_id, addrs } => {
                        let Ok(peer) = peer_id.parse::<PeerId>() else { continue; };
                        for a in addrs {
                            if let Ok(addr) = a.parse::<Multiaddr>() {
                                if !dialable(&addr) {
                                    continue;
                                }
                                if dynamic_relay_only {
                                    let ok = addr.iter().any(|p| matches!(p, Protocol::P2pCircuit));
                                    if !ok {
                                        continue;
                                    }
                                }
                                // request_response dials when needed. An eager
                                // dial here races its dial and fails pending requests.
                                swarm.add_peer_address(peer, addr);
                            }
                        }
                    }
                    OutboundMsg::Publish { topic, data } => {
                        if !gossip_enabled {
                            continue;
                        }
                        let t = gossipsub::IdentTopic::new(topic);
                        metrics.p2p_tx_add(data.len() as u64);
                        let _ = swarm.behaviour_mut().gossip.publish(t, data);
                    }
                    OutboundMsg::KadGetPeer { peer_id, resp_tx } => {
                        let id = swarm.behaviour_mut().kad.get_record(kad_key_for_peer(&peer_id));
                        lookups.insert(id, Lookup::Peer { peer_id, resp_tx });
                    }
                    OutboundMsg::KadGetDid { did, resp_tx } => {
                        let id = swarm.behaviour_mut().kad.get_record(kad_key_for_did(&did));
                        lookups.insert(id, Lookup::Did { did, resp_tx, unsigned: None });
                    }
                }
            }
            ev = swarm.select_next_some() => {
                match ev {
                    SwarmEvent::ListenerClosed { listener_id, addresses, reason } => {
                        // Stop announcing what no longer reaches this device.
                        let mut gone: Vec<_> = addresses.iter().map(ToString::to_string).collect();
                        gone.extend(reservations.closed(listener_id, &reason).map(|a| a.to_string()));
                        let reachable = |addr: &String| !gone.iter().any(|g| addr.starts_with(g.as_str()));
                        base_self_addrs.retain(reachable);
                        self_record.addrs.retain(reachable);
                    }
                    SwarmEvent::ListenerError { listener_id, error } => {
                        tracing::warn!(?listener_id, %error, "p2p listener error");
                    }
                    SwarmEvent::OutgoingConnectionError { peer_id, error, .. } => {
                        tracing::debug!(?peer_id, %error, "p2p dial failed");
                        if let Some(peer) = peer_id {
                            if !swarm.is_connected(&peer) && !matches!(error, libp2p::swarm::DialError::DialPeerConditionFalse(_)) {
                                for (_, tx) in connecting.remove(&peer).unwrap_or_default() {
                                    let _ = tx.send(Err(anyhow::anyhow!("p2p dial failed: {error}")));
                                }
                            }
                        }
                    }
                    SwarmEvent::NewListenAddr { address, .. } => {
                        info!(%peer_id, %address, "p2p listening");
                        // Includes reservations discovered on community relays.
                        let normalized = discovery::sanitize_addrs(peer_id, &[address.to_string()], true);
                        for addr in normalized {
                            if !base_self_addrs.contains(&addr) { base_self_addrs.push(addr.clone()); }
                            if !self_record.addrs.contains(&addr) { self_record.addrs.push(addr); }
                        }
                    }
                    SwarmEvent::ExternalAddrConfirmed { address } => {
                        if !prefer_relay_addrs {
                            observed_addrs.insert(address);
                        }
                    }
                    SwarmEvent::ConnectionEstablished { peer_id: remote_peer, endpoint, .. } => {
                        connected_peers.insert(remote_peer);
                        // Debug diagnostics: tells a relay circuit apart from a
                        // direct connection, which is what survives relay loss.
                        tracing::debug!(peer = %remote_peer, ?endpoint, "p2p connection established");
                        // While suspended, drop connections we opened for DHT
                        // discovery, but keep inbound ones: they are peers
                        // delivering traffic through the relay, and closing
                        // them makes senders retry in a loop.
                        // Also keep a connection dialled for a request that
                        // is waiting: background delivery depends on it.
                        if swarm_suspended
                            && matches!(endpoint, libp2p::core::ConnectedPoint::Dialer { .. })
                            && !connecting.contains_key(&remote_peer)
                            && !relay_peers.contains(&remote_peer)
                            && !reservations.contains(&remote_peer)
                        {
                            let _ = swarm.disconnect_peer_id(remote_peer);
                        }
                        for (req, tx) in connecting.remove(&remote_peer).unwrap_or_default() {
                            if !tx.is_closed() {
                                let id = swarm.behaviour_mut().rr.send_request(&remote_peer, req);
                                pending.insert(id, tx);
                            }
                        }
                        metrics.p2p_connected_peers_set(connected_peers.len() as u64);
                        if !kad_bootstrapped && !swarm_suspended {
                            kad_bootstrapped = swarm.behaviour_mut().kad.bootstrap().is_ok();
                            // The record published before any peer existed is only
                            // local. Republish it once the DHT has peers so remote
                            // lookups can find it (the DID record already follows
                            // the same post-merge path).
                            if kad_bootstrapped && !self_republished {
                                self_republished = true;
                                publish_peer_record(&mut swarm, &mut self_record, &private_key_pem);
                                info!(
                                    record_peer = %self_record.peer_id,
                                    "kad self peer record republished after bootstrap"
                                );
                            }
                        }
                    }
                    SwarmEvent::ConnectionClosed { peer_id: remote_peer, num_established, .. } => {
                        if num_established == 0 {
                            connected_peers.remove(&remote_peer);
                            fedi_peers.remove(&remote_peer);
                            exchange_last.remove(&remote_peer);
                            exchange_requested.remove(&remote_peer);
                        }
                        metrics.p2p_connected_peers_set(connected_peers.len() as u64);
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Identify(event)) => {
                        let identify::Event::Received { peer_id: remote_peer, info, .. } = *event else { continue; };
                        let is_fedi = info.protocols.iter().any(|p| p.as_ref() == "/fedi3/relay-http/1");
                        if is_fedi && exchange_enabled {
                            fedi_peers.insert(remote_peer);
                            let addrs = info.listen_addrs.iter().map(ToString::to_string).collect::<Vec<_>>();
                            peer_book.learned(remote_peer, addrs, now_ms(), true);
                            // Start exchange immediately after Identify, not only after the next tick.
                            if info.protocols.iter().any(|p| p.as_ref() == discovery::EXCHANGE_PROTOCOL)
                                && !exchange_requested.contains_key(&remote_peer) {
                                let now = now_ms();
                                let mut contacts = peer_book.contacts(now);
                                if let Some(own) = SignedContact::create(&keypair, &self_record.addrs, now) { contacts.insert(0, own); }
                                if let Some(exchange) = swarm.behaviour_mut().exchange.as_mut() {
                                    exchange.send_request(&remote_peer, contacts);
                                    exchange_requested.insert(remote_peer, now);
                                }
                            }
                        }
                        if info.protocols.iter().any(|p| p.as_ref() == discovery::PRIVATE_DHT) {
                            for addr in info.listen_addrs.iter().filter(|a| dialable(a)) {
                                swarm.behaviour_mut().kad.add_address(&remote_peer, addr.clone());
                            }
                            if !kad_bootstrapped { kad_bootstrapped = swarm.behaviour_mut().kad.bootstrap().is_ok(); }
                            if discovery_enabled {
                                discovery_tick.reset_immediately();
                            }
                        }
                        if info.protocols.iter().any(|p| p.as_ref() == discovery::PRIVATE_DHT) {
                            // Our infrastructure also speaks the old IPFS-named
                            // protocol for old Fedi3 clients. It is not a public
                            // IPFS router: don't join the two routing tables.
                            if let Some(public) = swarm.behaviour_mut().public_dht.as_mut() { public.kad.remove_peer(&remote_peer); }
                        } else if info.protocols.iter().any(|p| p.as_ref() == "/ipfs/kad/1.0.0") {
                            if let Some(public) = swarm.behaviour_mut().public_dht.as_mut() {
                                for addr in info.listen_addrs.iter().filter(|a| dialable(a)) {
                                    public.kad.add_address(&remote_peer, addr.clone());
                                }
                                if !public_ready {
                                    public_ready = public.kad.bootstrap().is_ok();
                                    if public_ready { info!(peer=%remote_peer, "public IPFS discovery bootstrap connected"); }
                                    public_tick.reset_immediately();
                                }
                            }
                        }
                        // Public relay reservations are opportunistic and bounded.
                        // Never assume that an IPFS bootstrap is also a relay.
                        if public_enabled && reservations.wants_community(&remote_peer)
                            && info.protocols.iter().any(|p| p.as_ref() == "/libp2p/circuit/relay/0.2.0/hop") {
                            let addrs = info.listen_addrs.iter().map(ToString::to_string).collect::<Vec<_>>();
                            let relay_addr = discovery::sanitize_addrs(remote_peer, &addrs, true)
                                .first()
                                .and_then(|addr| addr.parse::<Multiaddr>().ok());
                            if let Some(addr) = relay_addr {
                                reservations.reserve_community(&mut swarm, remote_peer, addr);
                            }
                        }
                        if !prefer_relay_addrs && dialable(&info.observed_addr) {
                            swarm.add_external_address(info.observed_addr.clone());
                            observed_addrs.insert(info.observed_addr);
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Mdns(mdns::Event::Discovered(list))) => {
                        for (p, addr) in list {
                            if !dialable(&addr) {
                                continue;
                            }
                            info!(peer=%p, %addr, "p2p discovered");
                            swarm.add_peer_address(p, addr);
                            if connected_peers.len() < 32 {
                                let _ = swarm.dial(libp2p::swarm::dial_opts::DialOpts::peer_id(p)
                                    .condition(libp2p::swarm::dial_opts::PeerCondition::DisconnectedAndNotDialing).build());
                            }
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Mdns(mdns::Event::Expired(_list))) => {}
                    SwarmEvent::Behaviour(BehaviourEvent::Exchange(request_response::Event::Message { peer, message, .. })) => {
                        let now = now_ms();
                        match message {
                            request_response::Message::Request { request, channel, .. } => {
                                // Bound signature work and response amplification per authenticated peer.
                                if exchange_last.get(&peer).map(|at| now - at < 30_000).unwrap_or(false) {
                                    if let Some(exchange) = swarm.behaviour_mut().exchange.as_mut() { let _ = exchange.send_response(channel, Vec::new()); }
                                    continue;
                                }
                                exchange_last.insert(peer, now);
                                let learned = learn_contacts(request, &mut peer_book, &mut swarm, now);
                                metrics.p2p_peer_exchange_contacts.fetch_add(learned as u64, std::sync::atomic::Ordering::Relaxed);
                                let mut contacts = peer_book.contacts(now);
                                if let Some(own) = SignedContact::create(&keypair, &self_record.addrs, now) { contacts.insert(0, own); }
                                if let Some(exchange) = swarm.behaviour_mut().exchange.as_mut() { let _ = exchange.send_response(channel, contacts); }
                            }
                            request_response::Message::Response { response, .. } => {
                                let learned = learn_contacts(response, &mut peer_book, &mut swarm, now);
                                metrics.p2p_peer_exchange_contacts.fetch_add(learned as u64, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::PublicKad(kad::Event::OutboundQueryProgressed {
                        result: kad::QueryResult::Bootstrap(Ok(_)), ..
                    })) => {
                        metrics.p2p_public_discovery_ready.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::PublicKad(kad::Event::OutboundQueryProgressed {
                        result: kad::QueryResult::GetProviders(Ok(kad::GetProvidersOk::FoundProviders { providers, .. })), ..
                    })) => {
                        for peer in providers {
                            if peer == peer_id || provider_candidates.len() >= 8 || connected_peers.len() >= 32 || !provider_candidates.insert(peer) { continue; }
                            let _ = swarm.dial(libp2p::swarm::dial_opts::DialOpts::peer_id(peer)
                                .condition(libp2p::swarm::dial_opts::PeerCondition::DisconnectedAndNotDialing).build());
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Rr(request_response::Event::Message { peer, message, .. })) => {
                        match message {
                            request_response::Message::Request { request, channel, .. } => {
                                if let Ok(bytes) = serde_json::to_vec(&request) {
                                    metrics.p2p_rx_add(bytes.len() as u64);
                                }
                                metrics.p2p_peer_seen(&peer.to_string());
                                let request = opener.open(request);
                                if inbound.len() >= 64 {
                                    let _ = swarm.behaviour_mut().rr.send_response(channel, RelayHttpResponse {
                                        id: request.id, status: 503, headers: Vec::new(), body_b64: String::new(),
                                    });
                                    continue;
                                }
                                let mut handler = handler.clone();
                                let responder = pq_responder.clone();
                                let opener = opener.clone();
                                inbound.spawn(async move {
                                    let response = match request.path.as_str() {
                                        crate::pq_transport::KEY_PATH => responder.publish_key(request.id),
                                        crate::pq_transport::REQUEST_PATH => match responder.open(&request) {
                                            Ok(opened) => {
                                                let (request, sealer) = opened.into_parts();
                                                let request = opener.open(request);
                                                sealer.seal(&handle_relay_http_request(&mut handler, request).await)
                                            }
                                            Err(response) => response,
                                        },
                                        _ => handle_relay_http_request(&mut handler, request).await,
                                    };
                                    InboundResult::Response { peer, channel, response }
                                });
                            }
                            request_response::Message::Response { request_id, response } => {
                                if let Ok(bytes) = serde_json::to_vec(&response) {
                                    metrics.p2p_rx_add(bytes.len() as u64);
                                }
                                metrics.p2p_peer_seen(&peer.to_string());
                                if let Some(tx) = pending.remove(&request_id) {
                                    let _ = tx.send(Ok(response));
                                } else if let Some(mbx_peer) = mailbox_pending.remove(&request_id) {
                                    metrics.mailbox_peer_seen(&mbx_peer.to_string());
                                    if let Some(sent) = mailbox_sent_at.remove(&request_id) {
                                        let rtt = now_ms().saturating_sub(sent);
                                        if rtt > 0 {
                                            metrics.mailbox_rtt_update(rtt as u64);
                                        }
                                    }
                                    if !(200..300).contains(&response.status) {
                                        continue;
                                    }
                                    metrics.mailbox_rx_add(response.body_b64.len() as u64);
                                    let body = match B64.decode(response.body_b64.as_bytes()) {
                                        Ok(b) => b,
                                        Err(_) => continue,
                                    };
                                    let poll: mailbox::PollResponse = match serde_json::from_slice(&body) {
                                        Ok(v) => v,
                                        Err(_) => continue,
                                    };
                                    if poll.messages.is_empty() {
                                        continue;
                                    }
                                    if inbound.len() >= 64 { continue; }
                                    let social = social.clone();
                                    let opener = opener.clone();
                                    let mut handler = handler.clone();
                                    inbound.spawn(async move {
                                        let batch = mailbox::deliver(
                                            poll.messages,
                                            &mut handler,
                                            &social,
                                            &opener,
                                        )
                                        .await;
                                        InboundResult::Mailbox { peer: mbx_peer, batch }
                                    });
                                }
                            }
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Rr(request_response::Event::OutboundFailure { request_id, error, .. })) => {
                        tracing::debug!(?request_id, %error, "p2p outbound request failed");
                        if let Some(tx) = pending.remove(&request_id) {
                            let _ = tx.send(Err(anyhow::anyhow!("p2p outbound failure: {error:?}")));
                        } else {
                            let _ = mailbox_pending.remove(&request_id);
                            let _ = mailbox_sent_at.remove(&request_id);
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Gossip(gossipsub::Event::Message { message, .. })) => {
                        if !gossip_enabled {
                            continue;
                        }
                        metrics.p2p_rx_add(message.data.len() as u64);
                        metrics.p2p_peer_seen("gossip");
                        // Best-effort: only accept global topic (we subscribe only to it anyway).
                        if message.topic != gossip_topic_global.hash() { continue; }
                        // Ingest via internal endpoint to store & apply policy.
                        let req = http::Request::builder()
                            .method(http::Method::POST)
                            .uri("http://localhost/_fedi3/global/ingest")
                            .header("Content-Type", "application/activity+json")
                            .header("X-Fedi3-Internal", internal_token.clone())
                            .body(Body::from(message.data))
                            .unwrap();
                         if inbound.len() < 64 {
                             let handler = handler.clone();
                             inbound.spawn(async move {
                                 let _ = handler.oneshot(req).await;
                                 InboundResult::Gossip
                             });
                         }
                     }
                    SwarmEvent::Behaviour(BehaviourEvent::Ping(ev)) => {
                        if let Ok(rtt) = ev.result {
                            metrics.p2p_rtt_update(rtt.as_millis() as u64);
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Kad(kad::Event::OutboundQueryProgressed {
                        id, result: kad::QueryResult::GetRecord(result), step, ..
                    })) => {
                        let value = match &result {
                            Ok(kad::GetRecordOk::FoundRecord(found)) => Some(found.record.value.as_slice()),
                            _ => None,
                        };
                        match lookups.progress(&id, value, step.last, &did, now_ms()) {
                            Progress::Waiting => {}
                            Progress::Answered => {
                                if let Some(mut query) = swarm.behaviour_mut().kad.query_mut(&id) {
                                    query.finish();
                                }
                            }
                            Progress::OwnDevices(known) => {
                                let mut merged = merge_did_record(known.as_ref(), &did, &self_record);
                                if sign_did_record(&mut merged, &private_key_pem).is_ok() {
                                    put_record(&mut swarm, kad_key_for_did(&did), &merged);
                                }
                            }
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Autonat(ev)) => {
                        if force_relay_only || !auto_force_relay_only || relay_peers.is_empty() {
                            continue;
                        }
                        if let autonat::Event::StatusChanged { new, .. } = ev {
                            let want_relay = !matches!(new, autonat::NatStatus::Public(_));
                            if want_relay != dynamic_relay_only {
                                dynamic_relay_only = want_relay;
                                prefer_relay_addrs = prefer_relay_addrs_cfg || dynamic_relay_only;
                                if dynamic_relay_only {
                                    observed_addrs.clear();
                                }
                                info!(%peer_id, dynamic_relay_only, "p2p auto relay-only toggled");
                            }
                        }
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Upnp(ev)) => match ev {
                        upnp::Event::NewExternalAddr { external_addr, .. } => {
                            swarm.add_external_address(external_addr.clone());
                            observed_addrs.insert(external_addr.clone());
                            info!(%external_addr, "upnp external address mapped");
                        }
                        upnp::Event::ExpiredExternalAddr { external_addr, .. } => {
                            swarm.remove_external_address(&external_addr);
                            observed_addrs.remove(&external_addr);
                            info!(%external_addr, "upnp external address expired");
                        }
                        other => tracing::info!(?other, "upnp event"),
                    },
                    SwarmEvent::Behaviour(BehaviourEvent::Relay(ev)) => {
                        tracing::info!(?ev, "relay client event");
                    }
                    SwarmEvent::Behaviour(BehaviourEvent::Dcutr(event)) => {
                        // A successful hole punch means this peer no longer
                        // depends on the relay circuit for direct traffic.
                        match &event.result {
                            Ok(connection_id) => tracing::debug!(
                                peer = %event.remote_peer_id,
                                ?connection_id,
                                "dcutr direct connection established"
                            ),
                            Err(error) => tracing::debug!(
                                peer = %event.remote_peer_id,
                                %error,
                                "dcutr hole punch failed"
                            ),
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    Ok(())
}

/// Usable relay multiaddresses among the configured or advertised ones.
fn relay_addresses(addrs: &[String]) -> Vec<Multiaddr> {
    addrs
        .iter()
        .filter_map(|s| s.trim().parse().ok())
        .filter(dialable)
        .collect()
}

fn connect_relay(swarm: &mut Swarm<Behaviour>, addr: &Multiaddr) {
    if let Some(relay) = relay_peer_of(addr) {
        swarm.add_peer_address(relay, addr.clone());
        let _ = swarm.dial(addr.clone());
    }
}

/// Stores a discovery record locally and replicates it (best-effort).
fn put_record(swarm: &mut Swarm<Behaviour>, key: kad::RecordKey, value: &impl serde::Serialize) {
    let Ok(value) = serde_json::to_vec(value) else {
        return;
    };
    let record = Record {
        key,
        value,
        publisher: None,
        expires: Some(Instant::now() + Duration::from_millis(RECORD_TTL_MS as u64)),
    };
    let kad = &mut swarm.behaviour_mut().kad;
    let _ = kad.store_mut().put(record.clone());
    let _ = kad.put_record(record, Quorum::One);
}

fn publish_peer_record(
    swarm: &mut Swarm<Behaviour>,
    record: &mut PeerDiscoveryRecord,
    private_key_pem: &str,
) {
    record.updated_at_ms = now_ms();
    let _ = sign_peer_record(record, private_key_pem);
    put_record(swarm, kad_key_for_peer(&record.peer_id), record);
}

/// Looks for the devices already announced for this account. This one is
/// announced together with them, so several devices can share an identity.
fn find_own_devices(swarm: &mut Swarm<Behaviour>, lookups: &mut Lookups, did: &str) {
    let id = swarm.behaviour_mut().kad.get_record(kad_key_for_did(did));
    lookups.insert(id, Lookup::OwnDevices { known: None });
}

#[allow(clippy::too_many_arguments)]
pub fn start_p2p<S>(
    cfg: P2pConfig,
    keypair: identity::Keypair,
    did: String,
    self_actor_url: String,
    internal_token: String,
    private_key_pem: String,
    social: Arc<SocialDb>,
    metrics: Arc<NetMetrics>,
    handler: S,
    shutdown: watch::Receiver<bool>,
) -> Result<Option<P2pHandle>>
where
    S: Clone
        + Send
        + 'static
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    S::Future: Send,
{
    start_p2p_with_relay_updates(
        cfg,
        keypair,
        did,
        self_actor_url,
        internal_token,
        private_key_pem,
        social,
        metrics,
        handler,
        shutdown,
        None,
    )
}

/// Starts P2P with an optional channel of relay multiaddresses.
///
/// The relay infrastructure address is discovered over HTTP, which can fail
/// while a mobile device is still bringing its network up. The channel lets
/// the runtime keep retrying that discovery and hand new addresses to the
/// running swarm instead of requiring an app restart.
#[allow(clippy::too_many_arguments)]
pub fn start_p2p_with_relay_updates<S>(
    mut cfg: P2pConfig,
    keypair: identity::Keypair,
    did: String,
    self_actor_url: String,
    internal_token: String,
    private_key_pem: String,
    social: Arc<SocialDb>,
    metrics: Arc<NetMetrics>,
    handler: S,
    mut shutdown: watch::Receiver<bool>,
    mut relay_updates: Option<mpsc::Receiver<Vec<String>>>,
) -> Result<Option<P2pHandle>>
where
    S: Clone
        + Send
        + 'static
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    S::Future: Send,
{
    if !cfg.enable {
        return Ok(None);
    }
    cfg.validate_bootstraps()?;
    let peer_id = PeerId::from(keypair.public()).to_string();
    let (tx, mut rx) = mpsc::channel::<OutboundMsg>(64);
    tokio::spawn(async move {
        // Supervisor: a failure must not leave the device without P2P until
        // the app is restarted.
        let mut delay = MIN_RESTART_DELAY;
        while !*shutdown.borrow() {
            let started = Instant::now();
            let result = run_p2p_with_shutdown(
                cfg.clone(),
                keypair.clone(),
                did.clone(),
                self_actor_url.clone(),
                internal_token.clone(),
                private_key_pem.clone(),
                social.clone(),
                metrics.clone(),
                &mut rx,
                &mut relay_updates,
                handler.clone(),
                shutdown.clone(),
            )
            .await;
            let Err(e) = result else { break };
            if started.elapsed() > MAX_RESTART_DELAY {
                delay = MIN_RESTART_DELAY;
            }
            error!(retry_in_secs = delay.as_secs(), "p2p task stopped: {e:#}");
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = shutdown.changed() => {}
                // Relay-only mode cannot start before a relay is known.
                Some(addrs) = next_relay_update(&mut relay_updates) => {
                    let known = cfg.relay_reserve.get_or_insert_default();
                    known.extend(addrs);
                    known.sort();
                    known.dedup();
                }
            }
            delay = (delay * 2).min(MAX_RESTART_DELAY);
        }
    });
    Ok(Some(P2pHandle {
        peer_id,
        tx,
        sealed: Default::default(),
    }))
}

/// Next set of relay addresses found by the runtime; never resolves without a source.
async fn next_relay_update(
    updates: &mut Option<mpsc::Receiver<Vec<String>>>,
) -> Option<Vec<String>> {
    match updates {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

fn learn_contacts(
    contacts: Vec<SignedContact>,
    book: &mut PeerBook,
    swarm: &mut Swarm<Behaviour>,
    now: i64,
) -> usize {
    let mut learned = 0;
    for contact in contacts.into_iter().take(discovery::MAX_CONTACTS) {
        if let Some((peer, addrs)) = book.introduce(contact, now) {
            learned += 1;
            for addr in addrs
                .into_iter()
                .filter_map(|a| a.parse::<Multiaddr>().ok())
                .filter(dialable)
            {
                swarm.add_peer_address(peer, addr);
            }
        }
    }
    learned
}

fn kad_key_for_peer(peer_id: &str) -> kad::RecordKey {
    // Stable key namespace for peer discovery.
    kad::RecordKey::new(&format!("/fedi3/peer/{peer_id}"))
}

fn kad_key_for_did(did: &str) -> kad::RecordKey {
    // Stable key namespace for DID discovery.
    kad::RecordKey::new(&format!("/fedi3/did/{did}"))
}

fn merge_did_record(
    existing: Option<&DidDiscoveryRecord>,
    did: &str,
    self_record: &PeerDiscoveryRecord,
) -> DidDiscoveryRecord {
    let now = now_ms();
    let mut peers: Vec<DidPeer> = Vec::new();
    let mut actor: Option<String> = None;
    let mut updated_at_ms: Option<i64> = None;
    if let Some(r) = existing {
        peers = r.peers.clone();
        actor = Some(r.actor.clone());
        updated_at_ms = Some(r.updated_at_ms);
    }

    // Keep only relatively recent peers to reduce staleness.
    let cutoff_ms: i64 = now.saturating_sub(7 * 24 * 3600 * 1000);
    peers.retain(|p| !p.peer_id.trim().is_empty() && p.last_seen_ms >= cutoff_ms);

    // Upsert self peer.
    if let Some(p) = peers.iter_mut().find(|p| p.peer_id == self_record.peer_id) {
        p.addrs = self_record.addrs.clone();
        p.last_seen_ms = now;
    } else {
        peers.push(DidPeer {
            peer_id: self_record.peer_id.clone(),
            addrs: self_record.addrs.clone(),
            last_seen_ms: now,
        });
    }

    // This device was just seen, so the limit never drops it.
    peers.sort_by_key(|p| std::cmp::Reverse(p.last_seen_ms));
    peers.truncate(16);
    peers.sort_by(|a, b| a.peer_id.cmp(&b.peer_id));
    peers.dedup_by(|a, b| a.peer_id == b.peer_id);

    // Keep actor stable to avoid oscillations across devices.
    // If the existing record is stale and has no peers, prefer our current actor URL.
    let actor = match actor {
        Some(a) if !a.trim().is_empty() => {
            let stale_cutoff_ms: i64 = now.saturating_sub(7 * 24 * 3600 * 1000);
            let is_stale = updated_at_ms.unwrap_or(0) < stale_cutoff_ms;
            if is_stale && peers.is_empty() {
                self_record.actor.clone()
            } else {
                a
            }
        }
        _ => self_record.actor.clone(),
    };

    DidDiscoveryRecord {
        did: did.to_string(),
        actor,
        peers,
        updated_at_ms: now,
        expires_at_ms: 0,
        public_key_pem: String::new(),
        signature_b64: None,
        v: 2,
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn load_or_generate_keypair(
    data_dir: &std::path::Path,
    storage_key: Option<&crate::keys::StorageKey>,
) -> Result<identity::Keypair> {
    let file = &crate::keys::P2P_KEYPAIR_FILE;
    let decode = |bytes: &[u8]| {
        identity::Keypair::from_protobuf_encoding(bytes).context("decode p2p keypair")
    };
    if let Some(bytes) = file.load(data_dir, storage_key, |bytes| decode(bytes).map(|_| ()))? {
        return decode(&bytes);
    }
    let kp = identity::Keypair::generate_ed25519();
    let bytes = kp.to_protobuf_encoding().context("encode p2p keypair")?;
    file.store(data_dir, storage_key, &bytes)
        .context("write p2p keypair")?;
    Ok(kp)
}

pub fn peer_id_string(keypair: &identity::Keypair) -> String {
    PeerId::from(keypair.public()).to_string()
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[tokio::test]
    async fn oversized_frame_header_is_rejected_without_allocation() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&u32::MAX.to_be_bytes());
        let mut cursor = futures_util::io::Cursor::new(buf);
        let res: std::io::Result<serde_json::Value> = read_len_prefixed_json(&mut cursor).await;
        assert!(res.is_err());
        let err = res.unwrap_err().to_string();
        assert!(err.contains("too large"), "{err}");
    }

    #[tokio::test]
    async fn valid_frame_round_trips() {
        let value = serde_json::json!({"hello": "world"});
        let mut writer = futures_util::io::Cursor::new(Vec::<u8>::new());
        write_len_prefixed_json(&mut writer, &value).await.unwrap();
        let bytes = writer.into_inner();
        let mut reader = futures_util::io::Cursor::new(bytes);
        let out: serde_json::Value = read_len_prefixed_json(&mut reader).await.unwrap();
        assert_eq!(out, value);
    }
}

#[cfg(test)]
mod connectivity_tests {
    use super::*;
    use axum::{routing::get, Router};

    #[derive(NetworkBehaviour)]
    struct TestRelay {
        relay: relay::Behaviour,
        identify: identify::Behaviour,
    }

    fn port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    fn request(path: &str) -> RelayHttpRequest {
        RelayHttpRequest {
            id: random_id(),
            method: "GET".into(),
            path: path.into(),
            query: String::new(),
            headers: vec![],
            body_b64: String::new(),
        }
    }

    fn task_node(
        cfg: P2pConfig,
        key: identity::Keypair,
        dir: &std::path::Path,
    ) -> (
        P2pHandle,
        watch::Sender<bool>,
        tokio::task::JoinHandle<Result<()>>,
        Arc<NetMetrics>,
    ) {
        let db = Arc::new(SocialDb::open(dir.join("social.db")).unwrap());
        let metrics = Arc::new(NetMetrics::new());
        let (stop, shutdown) = watch::channel(false);
        let (tx, mut rx) = mpsc::channel(64);
        let handle = P2pHandle {
            peer_id: key.public().to_peer_id().to_string(),
            tx,
            sealed: Default::default(),
        };
        let task_metrics = metrics.clone();
        let task = tokio::spawn(async move {
            run_p2p_with_shutdown(
                cfg,
                key,
                "did:fedi3:test".into(),
                "https://test.invalid/users/test".into(),
                "internal-test-token".into(),
                String::new(),
                db,
                task_metrics,
                &mut rx,
                &mut None,
                Router::new().route("/echo", get(|| async { "echo" })),
                shutdown,
            )
            .await
        });
        (handle, stop, task, metrics)
    }

    #[tokio::test]
    async fn peers_exchange_signed_contacts_and_reconnect_after_restart_without_seeds() {
        use std::sync::atomic::Ordering;
        let a_dir = crate::test_support::TempDir::new("bootstrap-a");
        let b_dir = crate::test_support::TempDir::new("bootstrap-b");
        let a_key = identity::Keypair::generate_ed25519();
        let b_key = identity::Keypair::generate_ed25519();
        let a_id = a_key.public().to_peer_id();
        let a_port = port();
        let base = P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            gossip_enable: Some(false),
            ..Default::default()
        };
        let a_cfg = P2pConfig {
            listen: Some(format!("/ip4/127.0.0.1/tcp/{a_port}")),
            // Public announcements here are signature fixtures only; the test
            // connects through the loopback bootstrap, never these addresses.
            announce: Some(vec!["/ip4/8.8.8.8/tcp/4001".into()]),
            ..base.clone()
        };
        let (_a, a_stop, a_task, _) = task_node(a_cfg, a_key, a_dir.path());
        let b_cfg = P2pConfig {
            listen: None,
            bootstrap: Some(vec![format!("/ip4/127.0.0.1/tcp/{a_port}/p2p/{a_id}")]),
            ..base.clone()
        };
        let (b, b_stop, b_task, b_metrics) = task_node(b_cfg, b_key.clone(), b_dir.path());
        tokio::time::timeout(Duration::from_secs(12), async {
            while b_metrics.p2p_peer_exchange_contacts.load(Ordering::Relaxed) == 0 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("signed contact was not exchanged over the network");
        assert_eq!(
            b.request(&a_id.to_string(), request("/echo"))
                .await
                .unwrap()
                .status,
            200
        );
        b_stop.send(true).unwrap();
        b_task.await.unwrap().unwrap();
        drop(b);
        let cached = std::fs::read_to_string(b_dir.path().join("p2p_known_peers.json")).unwrap();
        assert!(cached.contains(&a_id.to_string()));
        // Remove the public signature fixture before the autonomous redial:
        // tests must not attempt a connection to an unrelated public service.
        let mut cache: serde_json::Value = serde_json::from_str(&cached).unwrap();
        for entry in cache.as_array_mut().unwrap() {
            entry["addrs"]
                .as_array_mut()
                .unwrap()
                .retain(|addr| !addr.as_str().unwrap().contains("8.8.8.8"));
        }
        std::fs::write(
            b_dir.path().join("p2p_known_peers.json"),
            serde_json::to_vec(&cache).unwrap(),
        )
        .unwrap();
        // No bootstrap, mDNS, public IPFS, or relay is available to the restarted
        // node. Its only route to A is the endpoint cache learned via Identify.
        let (b, stop, task, metrics) = task_node(base, b_key, b_dir.path());
        tokio::time::timeout(Duration::from_secs(8), async {
            while metrics.p2p_connected_peers.load(Ordering::Relaxed) == 0 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("cached peer did not reconnect without bootstrap");
        assert_eq!(
            b.request(&a_id.to_string(), request("/echo"))
                .await
                .unwrap()
                .status,
            200
        );
        stop.send(true).unwrap();
        task.await.unwrap().unwrap();
        a_stop.send(true).unwrap();
        a_task.await.unwrap().unwrap();
    }

    #[tokio::test]
    #[ignore = "contacts public IPFS bootstrap infrastructure; run explicitly"]
    async fn public_ipfs_bootstrap_smoke() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter("fedi3_core::p2p=debug,libp2p_dns=debug,libp2p_kad=debug")
            .with_test_writer()
            .try_init();
        use std::sync::atomic::Ordering;
        let dir = crate::test_support::TempDir::new("public-ipfs-smoke");
        let cfg = P2pConfig {
            enable: true,
            mdns_enable: Some(false),
            discovery_enable: Some(false),
            gossip_enable: Some(false),
            ..Default::default()
        };
        let (_handle, stop, task, metrics) =
            task_node(cfg, identity::Keypair::generate_ed25519(), dir.path());
        let result = tokio::time::timeout(Duration::from_secs(120), async {
            while !metrics.p2p_public_discovery_ready.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await;
        stop.send(true).unwrap();
        task.await.unwrap().unwrap();
        result.expect("no public IPFS bootstrap identified a compatible DHT");
    }

    fn node(
        cfg: P2pConfig,
        router: Router,
        shutdown: watch::Receiver<bool>,
    ) -> (P2pHandle, crate::test_support::TempDir) {
        let dir = crate::test_support::TempDir::new("p2p-connectivity");
        let db = Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap());
        let key = identity::Keypair::generate_ed25519();
        let handle = start_p2p(
            cfg,
            key,
            "did:fedi3:test".into(),
            "https://test.invalid/users/test".into(),
            "internal-test-token".into(),
            String::new(),
            db,
            Arc::new(NetMetrics::new()),
            router,
            shutdown,
        )
        .unwrap()
        .unwrap();
        (handle, dir)
    }

    /// A node that serves one mailbox message until it is acknowledged.
    fn mailbox_node(
        shutdown: watch::Receiver<bool>,
    ) -> (String, P2pHandle, crate::test_support::TempDir) {
        let acked = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ack = acked.clone();
        let router = Router::new()
            .route(
                "/.fedi3/mailbox/poll",
                axum::routing::post(move || {
                    let acked = acked.load(std::sync::atomic::Ordering::SeqCst);
                    async move {
                        let mut message = request("/inbox");
                        message.method = "POST".into();
                        let waiting = serde_json::json!([{ "id": "m1", "req": message }]);
                        let messages = if acked {
                            serde_json::json!([])
                        } else {
                            waiting
                        };
                        axum::Json(serde_json::json!({ "messages": messages }))
                    }
                }),
            )
            .route(
                "/.fedi3/mailbox/ack",
                axum::routing::post(move || async move {
                    ack.store(true, std::sync::atomic::Ordering::SeqCst);
                    "{}"
                }),
            );
        let listen = format!("/ip4/127.0.0.1/tcp/{}", port());
        let (node, dir) = node(
            P2pConfig {
                enable: true,
                listen: Some(listen.clone()),
                public_discovery_enable: Some(false),
                mdns_enable: Some(false),
                ..Default::default()
            },
            router,
            shutdown,
        );
        (format!("{listen}/p2p/{}", node.peer_id), node, dir)
    }

    /// Starts a device that knows no relay, then tells it about one.
    async fn exercise_late_relay(force_relay_only: bool) {
        let (stop, shutdown) = watch::channel(false);
        let (relay_addr, _relay, _relay_dir) = mailbox_node(shutdown.clone());
        let dir = crate::test_support::TempDir::new("p2p-late-relay");
        let (delivered_tx, mut delivered) = mpsc::channel(8);
        let router = Router::new().route(
            "/inbox",
            axum::routing::post(move || {
                let delivered = delivered_tx.clone();
                async move {
                    delivered.send(()).await.unwrap();
                    "ok"
                }
            }),
        );
        let (updates, relay_updates) = mpsc::channel(4);
        let _device = start_p2p_with_relay_updates(
            P2pConfig {
                force_relay_only: Some(force_relay_only),
                enable: true,
                public_discovery_enable: Some(false),
                mdns_enable: Some(false),
                mailbox_poll_secs: Some(300),
                ..Default::default()
            },
            identity::Keypair::generate_ed25519(),
            "did:fedi3:test".into(),
            "https://test.invalid/users/test".into(),
            "internal-test-token".into(),
            String::new(),
            Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap()),
            Arc::new(NetMetrics::new()),
            router,
            shutdown,
            Some(relay_updates),
        )
        .unwrap();
        // The first attempt, or the first mailbox poll, runs without a relay.
        tokio::time::sleep(Duration::from_millis(300)).await;
        updates.send(vec![relay_addr]).await.unwrap();
        tokio::time::timeout(Duration::from_secs(20), delivered.recv())
            .await
            .expect("the mailbox of a relay found after the start was not read");
        stop.send(true).unwrap();
    }

    #[tokio::test]
    async fn a_relay_found_after_the_start_delivers_its_mailbox() {
        exercise_late_relay(false).await;
    }

    #[tokio::test]
    async fn relay_only_mode_recovers_when_its_relay_is_found() {
        exercise_late_relay(true).await;
    }

    #[tokio::test]
    async fn public_gossip_replicates_to_disk_without_a_relay() {
        let (stop, shutdown) = watch::channel(false);
        let db_dir = crate::test_support::TempDir::new("gossip-replica");
        let replica = Arc::new(SocialDb::open(db_dir.path().join("replica.db")).unwrap());
        let db = replica.clone();
        let router = Router::new().route(
            "/_fedi3/global/ingest",
            axum::routing::post(move |body: axum::body::Bytes| {
                let db = db.clone();
                async move {
                    db.insert_global_feed_item(
                        "gossip-test",
                        Some("https://test.invalid/users/a"),
                        body.to_vec(),
                    )
                    .unwrap();
                    "ok"
                }
            }),
        );
        let listen = port();
        let base = P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            discovery_enable: Some(false),
            gossip_enable: Some(true),
            ..Default::default()
        };
        let (a, _a_dir) = node(
            P2pConfig {
                listen: Some(format!("/ip4/127.0.0.1/tcp/{listen}")),
                ..base.clone()
            },
            router,
            shutdown.clone(),
        );
        let (b, _b_dir) = node(
            P2pConfig {
                bootstrap: Some(vec![format!(
                    "/ip4/127.0.0.1/tcp/{listen}/p2p/{}",
                    a.peer_id
                )]),
                ..base
            },
            Router::new(),
            shutdown,
        );
        let payload = br#"{"id":"https://test.invalid/notes/gossip-test","type":"Create","to":["https://www.w3.org/ns/activitystreams#Public"]}"#.to_vec();
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                b.publish("/fedi3/global/1", payload.clone()).await.unwrap();
                if replica
                    .global_feed_actor_stats_since("https://test.invalid/users/a", 0)
                    .unwrap()
                    .0
                    > 0
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        })
        .await
        .expect("gossip did not reach the other core over its direct TCP connection");
        let reopened = SocialDb::open(db_dir.path().join("replica.db")).unwrap();
        assert_eq!(
            reopened
                .global_feed_actor_stats_since("https://test.invalid/users/a", 0)
                .unwrap()
                .0,
            1
        );
        stop.send(true).unwrap();
    }

    // Both nodes have no direct listener. The relay initially does not exist;
    // reservations must recover, including resolving its DNS multiaddress.
    // The remote handler then makes a request back through the same swarm.
    #[tokio::test]
    async fn circuit_recovers_from_unavailable_relay_and_handles_nested_requests() {
        exercise_circuit(false).await;
    }

    #[tokio::test]
    async fn websocket_circuit_handles_nested_requests() {
        exercise_circuit(true).await;
    }

    async fn exercise_circuit(use_websocket: bool) {
        let _ = tracing_subscriber::fmt()
            .with_env_filter("fedi3_core::p2p=debug,libp2p_relay=debug")
            .with_test_writer()
            .try_init();
        let (stop, shutdown) = watch::channel(false);
        let relay_key = identity::Keypair::generate_ed25519();
        let relay_peer = PeerId::from(relay_key.public());
        let relay_port = port();
        let ws = if use_websocket { "/ws" } else { "" };
        let relay_addr = format!("/dns4/localhost/tcp/{relay_port}{ws}/p2p/{relay_peer}");
        let cfg = P2pConfig {
            enable: true,
            force_relay_only: Some(true),
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            relay_reserve: Some(vec![relay_addr.clone()]),
            gossip_enable: Some(false),
            discovery_enable: Some(false),
            mailbox_poll_secs: Some(300),
            ..Default::default()
        };
        let (a, _a_dir) = node(
            cfg.clone(),
            Router::new().route("/echo", get(|| async { "echo" })),
            shutdown.clone(),
        );
        let callback = Arc::new(tokio::sync::OnceCell::<P2pHandle>::new());
        let slot = callback.clone();
        let a_id = a.peer_id.clone();
        let (b, _b_dir) = node(
            cfg,
            Router::new().route(
                "/nested",
                get(move || {
                    let slot = slot.clone();
                    let a_id = a_id.clone();
                    async move {
                        let response = slot
                            .get()
                            .unwrap()
                            .request(&a_id, request("/echo"))
                            .await
                            .unwrap();
                        assert_eq!(response.status, 200);
                        B64.decode(response.body_b64).unwrap()
                    }
                }),
            ),
            shutdown.clone(),
        );
        callback
            .set(b.clone())
            .unwrap_or_else(|_| panic!("callback already set"));
        // Let the first reservation attempt fail before bringing up the relay.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let transport = libp2p::core::transport::choice::OrTransport::new(
            websocket::Config::new(tcp::tokio::Transport::new(tcp::Config::default())),
            tcp::tokio::Transport::new(tcp::Config::default()),
        )
        .upgrade(upgrade::Version::V1)
        .authenticate(noise::Config::new(&relay_key).unwrap())
        .multiplex(yamux::Config::default())
        .boxed();
        let behaviour = TestRelay {
            relay: relay::Behaviour::new(relay_peer, Default::default()),
            identify: identify::Behaviour::new(identify::Config::new(
                "/test/1".into(),
                relay_key.public(),
            )),
        };
        let mut swarm = Swarm::new(
            transport,
            behaviour,
            relay_peer,
            libp2p::swarm::Config::with_tokio_executor()
                .with_idle_connection_timeout(Duration::from_secs(60)),
        );
        let listen_addr: Multiaddr = format!("/ip4/127.0.0.1/tcp/{relay_port}{ws}")
            .parse()
            .unwrap();
        swarm.add_external_address(listen_addr.clone());
        swarm.listen_on(listen_addr).unwrap();
        let (reserved_tx, mut reserved_rx) = mpsc::channel(8);
        let relay_task = tokio::spawn(async move {
            loop {
                if let SwarmEvent::Behaviour(TestRelayEvent::Relay(
                    relay::Event::ReservationReqAccepted { src_peer_id, .. },
                )) = swarm.select_next_some().await
                {
                    let _ = reserved_tx.send(src_peer_id).await;
                }
            }
        });
        let mut reserved = HashSet::new();
        tokio::time::timeout(Duration::from_secs(25), async {
            while reserved.len() < 2 {
                reserved.insert(reserved_rx.recv().await.unwrap());
            }
        })
        .await
        .expect("relay reservations did not recover");
        a.add_peer_addrs(
            &b.peer_id,
            vec![format!("{relay_addr}/p2p-circuit/p2p/{}", b.peer_id)],
        )
        .await
        .unwrap();
        b.add_peer_addrs(
            &a.peer_id,
            vec![format!("{relay_addr}/p2p-circuit/p2p/{}", a.peer_id)],
        )
        .await
        .unwrap();
        assert!(a.request("invalid-peer", request("/echo")).await.is_err());
        let responses = tokio::time::timeout(Duration::from_secs(8), async {
            futures_util::future::join_all(
                (0..16).map(|_| a.request(&b.peer_id, request("/nested"))),
            )
            .await
        })
        .await
        .expect("concurrent nested P2P requests deadlocked");
        for response in responses {
            let response = response.expect("cold-peer concurrent request failed");
            assert_eq!(response.status, 200);
            assert_eq!(B64.decode(response.body_b64).unwrap(), b"echo");
        }
        stop.send(true).unwrap();
        relay_task.abort();
    }
}

#[cfg(test)]
mod discovery_record_tests {
    use super::*;

    fn test_key() -> String {
        fedi3_protocol::crypto::rsa_generate_private_pem().unwrap()
    }

    fn peer_record(now: i64) -> PeerDiscoveryRecord {
        PeerDiscoveryRecord {
            peer_id: "12D3KooWTestPeer".to_string(),
            actor: "https://relay.example/users/alice".to_string(),
            addrs: vec!["/ip4/203.0.113.5/tcp/4001".to_string()],
            updated_at_ms: now,
            expires_at_ms: 0,
            public_key_pem: String::new(),
            signature_b64: None,
            v: 2,
        }
    }

    fn did_record(now: i64) -> DidDiscoveryRecord {
        DidDiscoveryRecord {
            did: "did:key:test".to_string(),
            actor: "https://relay.example/users/alice".to_string(),
            peers: vec![DidPeer {
                peer_id: "12D3KooWTestPeer".to_string(),
                addrs: vec!["/ip4/203.0.113.5/tcp/4001".to_string()],
                last_seen_ms: now,
            }],
            updated_at_ms: now,
            expires_at_ms: 0,
            public_key_pem: String::new(),
            signature_b64: None,
            v: 2,
        }
    }

    #[test]
    fn signed_peer_record_roundtrip_and_tamper() {
        let pem = test_key();
        let now = now_ms();
        let mut rec = peer_record(now);
        sign_peer_record(&mut rec, &pem).unwrap();
        assert!(rec.expires_at_ms > now);
        assert!(!rec.public_key_pem.is_empty());
        assert!(verify_peer_record(&rec, now));

        let mut tampered = rec.clone();
        tampered
            .addrs
            .push("/ip4/198.51.100.9/tcp/4001".to_string());
        assert!(!verify_peer_record(&tampered, now));

        let mut wrong_key = rec.clone();
        wrong_key.public_key_pem = fedi3_protocol::crypto::rsa_public_pem(&test_key()).unwrap();
        assert!(!verify_peer_record(&wrong_key, now));
    }

    #[test]
    fn expired_and_unsigned_peer_records_are_rejected() {
        let pem = test_key();
        let now = now_ms();
        let mut rec = peer_record(now);
        sign_peer_record(&mut rec, &pem).unwrap();
        rec.expires_at_ms = now - 120_000;
        assert!(!verify_peer_record(&rec, now));

        let legacy = PeerDiscoveryRecord {
            v: 1,
            ..peer_record(now)
        };
        assert!(!verify_peer_record(&legacy, now));
        let unsigned_v2 = peer_record(now);
        assert!(!verify_peer_record(&unsigned_v2, now));
    }

    #[test]
    fn signed_did_record_roundtrip_and_tamper() {
        let pem = test_key();
        let now = now_ms();
        let mut rec = did_record(now);
        sign_did_record(&mut rec, &pem).unwrap();
        assert!(verify_did_record(&rec, now));

        let mut tampered = rec.clone();
        tampered.peers[0]
            .addrs
            .push("/ip4/198.51.100.9/tcp/4001".to_string());
        assert!(!verify_did_record(&tampered, now));

        let mut expired = rec.clone();
        expired.expires_at_ms = now - 120_000;
        assert!(!verify_did_record(&expired, now));
    }

    #[test]
    fn merge_did_record_ignores_invalid_existing_and_keeps_peers() {
        let now = now_ms();
        let self_rec = peer_record(now);
        let mut existing = did_record(now);
        existing.peers.push(DidPeer {
            peer_id: "12D3KooWOther".to_string(),
            addrs: vec!["/ip4/203.0.113.6/tcp/4001".to_string()],
            last_seen_ms: now,
        });
        let merged = merge_did_record(Some(&existing), "did:key:test", &self_rec);
        assert_eq!(merged.v, 2);
        assert_eq!(merged.peers.len(), 2);
        assert!(merged.peers.iter().any(|p| p.peer_id == "12D3KooWOther"));
        assert!(merged.peers.iter().any(|p| p.peer_id == "12D3KooWTestPeer"));
    }
}

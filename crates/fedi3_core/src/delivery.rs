/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use crate::crypto_envelope::encrypt_relay_http_request_body;
use crate::http_retry::send_with_retry;
use crate::http_sig::sign_request_rsa_sha256;
use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::{RelayHttpRequest, RelayHttpResponse};
use http::{HeaderMap, Method, Uri};
use reqwest::header::ACCEPT;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::p2p::DidDiscoveryRecord;
use crate::p2p::P2pHandle;
use crate::p2p::PeerDiscoveryRecord;
use crate::webrtc_p2p::WebrtcHandle;

#[derive(Clone)]
pub struct Delivery {
    client: reqwest::Client,
    p2p: Arc<RwLock<Option<P2pHandle>>>,
    webrtc: Arc<RwLock<Option<WebrtcHandle>>>,
    mailbox_targets: Arc<RwLock<Vec<MailboxTarget>>>,
    /// Local identity used when a server only shows its accounts to signed requests.
    signer: Option<crate::object_fetch::SignedFetchConfig>,
}

impl Delivery {
    pub fn with_signer(signer: crate::object_fetch::SignedFetchConfig) -> Self {
        Self {
            signer: Some(signer),
            ..Self::new()
        }
    }

    pub fn new() -> Self {
        Self {
            client: crate::net_policy::federation_client(),
            p2p: Arc::new(RwLock::new(None)),
            webrtc: Arc::new(RwLock::new(None)),
            mailbox_targets: Arc::new(RwLock::new(Vec::new())),
            signer: None,
        }
    }

    pub async fn set_p2p(&self, handle: Option<P2pHandle>) {
        *self.p2p.write().await = handle;
    }

    pub async fn set_webrtc(&self, handle: Option<WebrtcHandle>) {
        *self.webrtc.write().await = handle;
    }

    pub async fn set_mailbox_targets_from_relay_reserve(&self, relay_reserve: Vec<String>) {
        let mut by_peer: HashMap<String, Vec<String>> = HashMap::new();
        for s in relay_reserve {
            let s = s.trim().to_string();
            if s.is_empty() {
                continue;
            }
            let Some(peer_id) = parse_peer_id_from_multiaddr_str(&s) else {
                continue;
            };
            by_peer.entry(peer_id).or_default().push(s);
        }
        let mut out = Vec::new();
        for (peer_id, addrs) in by_peer {
            out.push(MailboxTarget { peer_id, addrs });
        }
        *self.mailbox_targets.write().await = out;
    }

    pub async fn p2p_add_peer_addrs(&self, peer_id: &str, addrs: Vec<String>) -> Result<()> {
        let Some(handle) = self.p2p.read().await.clone() else {
            return Ok(());
        };
        handle.add_peer_addrs(peer_id, addrs).await?;
        Ok(())
    }

    pub async fn resolve_actor_info(&self, actor_url: &str) -> Result<ActorInfo> {
        // H-03: the actor URL is attacker-controlled, never fetch private addresses.
        crate::net_policy::check_url_allowed(actor_url).await?;
        let resp = self
            .client
            .get(actor_url)
            .header(
                ACCEPT,
                "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\"",
            )
            .send()
            .await
            .with_context(|| format!("fetch actor: {actor_url}"))?;
        if let (401 | 403, Some(signer)) = (resp.status().as_u16(), &self.signer) {
            return self
                .resolve_actor_info_signed(&signer.private_key_pem, &signer.key_id, actor_url)
                .await;
        }
        let resp = resp
            .error_for_status()
            .with_context(|| format!("actor not ok: {actor_url}"))?;

        read_actor_info(resp, actor_url).await
    }

    pub async fn resolve_actor_info_signed(
        &self,
        private_key_pem: &str,
        key_id: &str,
        actor_url: &str,
    ) -> Result<ActorInfo> {
        // H-03: guard before the signed GET, the URL comes from a peer.
        crate::net_policy::check_url_allowed(actor_url).await?;
        let uri: Uri = actor_url.parse().context("parse actor url")?;

        let mut headers = HeaderMap::new();
        headers.insert(
            "Accept",
            "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\""
                .parse()
                .expect("static header"),
        );

        sign_request_rsa_sha256(
            private_key_pem,
            key_id,
            &Method::GET,
            &uri,
            &mut headers,
            &[],
            &["(request-target)", "host", "date"],
        )?;

        let mut req = self.client.get(actor_url).header(
            ACCEPT,
            "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\"",
        );
        for (k, v) in headers.iter() {
            req = req.header(k.as_str(), v.to_str().unwrap_or_default());
        }

        let resp = req
            .send()
            .await
            .with_context(|| format!("fetch actor (signed): {actor_url}"))?
            .error_for_status()
            .with_context(|| format!("actor not ok (signed): {actor_url}"))?;

        read_actor_info(resp, actor_url).await
    }

    pub async fn deliver_json(
        &self,
        private_key_pem: &str,
        key_id: &str,
        inbox_url: &str,
        body: &[u8],
    ) -> Result<()> {
        // H-03: the inbox URL comes from a remote actor document.
        crate::net_policy::check_url_allowed(inbox_url).await?;
        let uri: Uri = inbox_url.parse().context("parse inbox url")?;

        let mut headers = HeaderMap::new();
        headers.insert(
            "Accept",
            "application/activity+json".parse().expect("static header"),
        );
        headers.insert(
            "Content-Type",
            "application/activity+json".parse().expect("static header"),
        );

        sign_request_rsa_sha256(
            private_key_pem,
            key_id,
            &Method::POST,
            &uri,
            &mut headers,
            body,
            &["(request-target)", "host", "date", "digest", "content-type"],
        )?;

        let mut req = self
            .client
            .post(inbox_url)
            .header(ACCEPT, "application/activity+json");
        for (k, v) in headers.iter() {
            req = req.header(k.as_str(), v.to_str().unwrap_or_default());
        }

        let resp = send_with_retry(|| req.try_clone().unwrap().body(body.to_vec()), 3).await?;
        let status = resp.status();
        if !status.is_success() && status.as_u16() != 202 {
            // H-04: the error body of a remote server is unbounded too.
            let text = crate::net_policy::read_capped(resp, 8 * 1024)
                .await
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            return Err(anyhow::Error::new(RemoteDeliveryStatus(status.as_u16()))
                .context(format!("remote delivery rejected: {text}")));
        }
        Ok(())
    }

    pub async fn deliver_json_p2p(
        &self,
        peer_id: &str,
        private_key_pem: &str,
        key_id: &str,
        inbox_url: &str,
        hybrid_key: Option<&[u8]>,
        body: &[u8],
    ) -> Result<()> {
        let Some(handle) = self.p2p.read().await.clone() else {
            return Err(anyhow!("p2p not enabled"));
        };

        let mut req = build_signed_post_relay_http_request(
            format!("p2p-{}", random_id()),
            private_key_pem,
            key_id,
            inbox_url,
            body,
        )?;
        if let Some(key) = hybrid_key {
            req = encrypt_relay_http_request_body(key, req)?;
        }
        let resp = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            handle.request(peer_id, req),
        )
        .await
        .map_err(|_| anyhow!("p2p request timeout"))??;
        if (200..300).contains(&resp.status) || resp.status == 202 {
            return Ok(());
        }
        Err(anyhow::Error::new(RemoteDeliveryStatus(resp.status)))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn deliver_json_webrtc(
        &self,
        peer_actor_url: &str,
        peer_id: &str,
        private_key_pem: &str,
        key_id: &str,
        inbox_url: &str,
        hybrid_key: &[u8],
        body: &[u8],
    ) -> Result<()> {
        let Some(handle) = self.webrtc.read().await.clone() else {
            return Err(anyhow!("webrtc not enabled"));
        };
        // The DTLS handshake of a data channel is not post-quantum: the body is sealed.
        let req = encrypt_relay_http_request_body(
            hybrid_key,
            build_signed_post_relay_http_request(
                format!("wrtc-{}", random_id()),
                private_key_pem,
                key_id,
                inbox_url,
                body,
            )?,
        )?;
        let resp = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            handle.request(peer_actor_url, peer_id, req),
        )
        .await
        .map_err(|_| anyhow!("webrtc request timeout"))??;
        if (200..300).contains(&resp.status) || resp.status == 202 {
            return Ok(());
        }
        Err(anyhow::Error::new(RemoteDeliveryStatus(resp.status)))
    }

    pub async fn store_in_mailboxes(
        &self,
        to_peer_id: &str,
        signed_req: RelayHttpRequest,
        ttl_secs: u64,
    ) -> Result<()> {
        let Some(handle) = self.p2p.read().await.clone() else {
            return Err(anyhow!("p2p not enabled"));
        };
        let targets = self.mailbox_targets.read().await.clone();
        if targets.is_empty() {
            return Err(anyhow!("no mailbox targets configured"));
        }

        for t in targets {
            if !t.addrs.is_empty() {
                let _ = handle.add_peer_addrs(&t.peer_id, t.addrs.clone()).await;
            }

            let put_body = serde_json::json!({
                "to_peer_id": to_peer_id,
                "req": signed_req,
                "ttl_secs": ttl_secs,
            });
            let put_bytes = serde_json::to_vec(&put_body).unwrap_or_default();
            let put_req = RelayHttpRequest {
                id: format!("mbx-put-{}", random_id()),
                method: "POST".to_string(),
                path: "/.fedi3/mailbox/put".to_string(),
                query: "".to_string(),
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_b64: B64.encode(put_bytes),
            };

            let resp = match tokio::time::timeout(
                std::time::Duration::from_secs(10),
                handle.request(&t.peer_id, put_req),
            )
            .await
            {
                Ok(Ok(r)) => r,
                _ => continue,
            };
            if (200..300).contains(&resp.status) || resp.status == 202 {
                return Ok(());
            }
        }
        Err(anyhow!("all mailboxes failed"))
    }

    pub async fn publish_gossip(&self, topic: &str, data: Vec<u8>) -> Result<()> {
        let Some(handle) = self.p2p.read().await.clone() else {
            return Ok(());
        };
        let _ = handle.publish(topic, data).await;
        Ok(())
    }

    pub async fn p2p_resolve_peer(&self, peer_id: &str) -> Result<Option<PeerDiscoveryRecord>> {
        let Some(handle) = self.p2p.read().await.clone() else {
            tracing::debug!(%peer_id, "p2p resolve peer: no handle");
            return Ok(None);
        };
        let res = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            handle.kad_get_peer(peer_id),
        )
        .await
        .map_err(|_| anyhow!("p2p peer discovery timeout"))??;
        tracing::debug!(%peer_id, found = res.is_some(), "p2p resolve peer result");
        Ok(res)
    }

    pub async fn p2p_resolve_did(&self, did: &str) -> Result<Option<DidDiscoveryRecord>> {
        let Some(handle) = self.p2p.read().await.clone() else {
            return Ok(None);
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), handle.kad_get_did(did))
            .await
            .map_err(|_| anyhow!("p2p DID discovery timeout"))?
    }

    pub async fn p2p_request(
        &self,
        peer_id: &str,
        req: RelayHttpRequest,
    ) -> Result<RelayHttpResponse> {
        let Some(handle) = self.p2p.read().await.clone() else {
            return Err(anyhow!("p2p not enabled"));
        };
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            handle.request(peer_id, req),
        )
        .await
        .map_err(|_| anyhow!("p2p request timeout"))?
    }
}

impl Default for Delivery {
    fn default() -> Self {
        Self::new()
    }
}

pub fn extract_recipients(activity: &Value) -> Vec<String> {
    let mut out = Vec::new();
    collect_field(activity, "to", &mut out);
    collect_field(activity, "cc", &mut out);
    out.retain(|v| !crate::ap::is_public_address(v));
    out.sort();
    out.dedup();
    out
}

fn collect_field(activity: &Value, field: &str, out: &mut Vec<String>) {
    let Some(v) = activity.get(field) else { return };
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(arr) => {
            for item in arr {
                if let Value::String(s) = item {
                    out.push(s.clone());
                }
            }
        }
        _ => {}
    }
}

pub fn is_public_activity(activity: &Value) -> bool {
    fn has_public(v: &Value) -> bool {
        match v {
            Value::String(s) => crate::ap::is_public_address(s),
            Value::Array(arr) => arr.iter().any(has_public),
            _ => false,
        }
    }
    activity.get("to").map(has_public).unwrap_or(false)
        || activity.get("cc").map(has_public).unwrap_or(false)
}

#[derive(Debug, Deserialize)]
#[allow(non_snake_case)]
struct ActorDoc {
    inbox: Option<String>,
    endpoints: Option<ActorEndpoints>,
    publicKey: Option<ActorPublicKey>,
    #[serde(rename = "fedi3PeerId")]
    fedi3_peer_id: Option<String>,
    #[serde(rename = "fedi3PeerAddrs")]
    fedi3_peer_addrs: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct ActorPublicKey {
    #[serde(rename = "publicKeyPem")]
    public_key_pem: String,
}

#[derive(Debug, Default, Deserialize)]
struct ActorEndpoints {
    #[serde(rename = "sharedInbox")]
    shared_inbox: Option<String>,
    #[serde(rename = "fedi3PeerId")]
    fedi3_peer_id: Option<String>,
    #[serde(rename = "fedi3PeerAddrs")]
    fedi3_peer_addrs: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct ActorInfo {
    pub inbox: String,
    pub p2p_peer_id: Option<String>,
    pub p2p_peer_addrs: Vec<String>,
    pub public_key_pem: Option<String>,
    /// Hybrid post-quantum key of a Fedi3 account, from its chat bundle.
    pub hybrid_key: Option<Vec<u8>>,
}

async fn read_actor_info(resp: reqwest::Response, actor_url: &str) -> Result<ActorInfo> {
    // H-04: capped streaming read instead of an unbounded `text()`.
    let body = crate::net_policy::read_capped(resp, crate::net_policy::MAX_ACTOR_DOC_BYTES).await?;
    parse_actor_info(&body).with_context(|| format!("parse actor json from {actor_url}"))
}

fn parse_actor_info(body: &[u8]) -> Result<ActorInfo> {
    let actor: ActorDoc = serde_json::from_slice(body)?;
    let endpoints = actor.endpoints.unwrap_or_default();
    Ok(ActorInfo {
        inbox: endpoints
            .shared_inbox
            .or(actor.inbox)
            .ok_or_else(|| anyhow!("actor missing inbox"))?,
        p2p_peer_id: endpoints.fedi3_peer_id.or(actor.fedi3_peer_id),
        p2p_peer_addrs: endpoints
            .fedi3_peer_addrs
            .or(actor.fedi3_peer_addrs)
            .unwrap_or_default(),
        public_key_pem: actor.publicKey.map(|key| key.public_key_pem),
        hybrid_key: serde_json::from_slice::<serde_json::Value>(body)
            .ok()
            .and_then(|doc| fedi3_protocol::hybrid::actor_public_key(&doc)),
    })
}

fn headers_to_vec(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|vs| (k.to_string(), vs.to_string())))
        .collect()
}

fn random_id() -> String {
    // 16 random bytes -> 32 hex chars
    let mut b = [0u8; 16];
    use rand::Rng as _;
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut b);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

#[derive(Debug, Clone)]
struct MailboxTarget {
    peer_id: String,
    addrs: Vec<String>,
}

fn parse_peer_id_from_multiaddr_str(addr: &str) -> Option<String> {
    let ma: libp2p::Multiaddr = addr.parse().ok()?;
    for p in ma.iter() {
        if let libp2p::multiaddr::Protocol::P2p(h) = p {
            return Some(h.to_string());
        }
    }
    None
}

pub fn build_signed_post_relay_http_request(
    id: String,
    private_key_pem: &str,
    key_id: &str,
    inbox_url: &str,
    body: &[u8],
) -> Result<RelayHttpRequest> {
    let uri: Uri = inbox_url.parse().context("parse inbox url")?;
    let mut headers = HeaderMap::new();
    headers.insert(
        "Accept",
        "application/activity+json".parse().expect("static header"),
    );
    headers.insert(
        "Content-Type",
        "application/activity+json".parse().expect("static header"),
    );
    sign_request_rsa_sha256(
        private_key_pem,
        key_id,
        &Method::POST,
        &uri,
        &mut headers,
        body,
        &["(request-target)", "host", "date", "digest", "content-type"],
    )?;

    let path = uri.path().to_string();
    let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
    Ok(RelayHttpRequest {
        id,
        method: "POST".to_string(),
        path,
        query,
        headers: headers_to_vec(&headers),
        body_b64: B64.encode(body),
    })
}

/// A remote HTTP/P2P status, kept separate from attacker-controlled body text.
#[derive(Debug)]
pub(crate) struct RemoteDeliveryStatus(pub u16);
impl std::fmt::Display for RemoteDeliveryStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "remote delivery status {}", self.0)
    }
}
impl std::error::Error for RemoteDeliveryStatus {}

pub(crate) fn remote_failure_status(error: &anyhow::Error) -> Option<u16> {
    error.chain().find_map(|source| {
        source
            .downcast_ref::<RemoteDeliveryStatus>()
            .map(|s| s.0)
            .or_else(|| {
                source
                    .downcast_ref::<reqwest::Error>()
                    .and_then(|e| e.status())
                    .map(|s| s.as_u16())
            })
    })
}

pub(crate) fn permanent_failure(error: &anyhow::Error) -> bool {
    matches!(remote_failure_status(error), Some(404 | 410))
}

#[cfg(test)]
mod actor_info_tests {
    use super::*;

    #[test]
    fn peer_hints_are_found_with_or_without_a_shared_inbox() {
        let peer = "12D3KooWTestPeer";
        for doc in [
            serde_json::json!({ "inbox": "https://a.test/inbox", "fedi3PeerId": peer }),
            serde_json::json!({ "inbox": "https://a.test/inbox", "endpoints": { "fedi3PeerId": peer } }),
            serde_json::json!({ "endpoints": { "sharedInbox": "https://a.test/inbox" }, "fedi3PeerId": peer }),
        ] {
            let info = parse_actor_info(doc.to_string().as_bytes()).unwrap();
            assert_eq!(info.inbox, "https://a.test/inbox");
            assert_eq!(info.p2p_peer_id.as_deref(), Some(peer), "{doc}");
        }
        assert!(parse_actor_info(b"{}").is_err());
    }
}

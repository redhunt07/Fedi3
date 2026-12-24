/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Guarded requests to other servers.
use super::*;

pub(super) async fn ensure_user_cached(state: &AppState, user: &str) -> Result<()> {
    // Prefer the tunnel: the canonical actor may live on a static anchor that is unreachable
    // from the relay, and the tunnel is also the only source of the freshest key material.
    if state.tunnels.read().await.contains_key(user) {
        let resp = forward_to_user(
            state.clone(),
            user.to_string(),
            Method::GET,
            &format!("/users/{user}"),
            String::new(),
            HeaderMap::new(),
            Bytes::new(),
        )
        .await;
        if resp.status().is_success() {
            if let Ok(bytes) = axum::body::to_bytes(resp.into_body(), MAX_PEER_PAGE_BYTES).await {
                if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if let Ok(json) = serde_json::to_string(&value) {
                        let db = state.db.clone();
                        let _ = db.upsert_actor_cache(user, &json).await;
                        return Ok(());
                    }
                }
            }
        }
    }
    let url = format!("{}/users/{user}", user_base_url(&state.cfg, user));
    let _ = fetch_json_url(state, &url).await;
    Ok(())
}

pub(super) const ACCEPT_ACTIVITY: &str = "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\", application/json";

pub(super) async fn fetch_json_url(state: &AppState, url: &str) -> Option<serde_json::Value> {
    match fetch_peer_json::<serde_json::Value>(state, url, ACCEPT_ACTIVITY, MAX_PEER_PAGE_BYTES)
        .await
    {
        Ok(value) => Some(value),
        Err(e) => {
            debug!(%url, "peer JSON fetch skipped: {e:#}");
            None
        }
    }
}

/// Maximum redirects followed by any relay-initiated fetch.
pub(super) const MAX_PEER_FETCH_REDIRECTS: usize = 3;

/// Cap for paginated ActivityPub collections (sync pages, outbox pages).
pub(super) const MAX_PEER_PAGE_BYTES: usize = 2 * 1024 * 1024;

/// Cap for small peer metadata (actor documents, telemetry, receipts).
pub(super) const MAX_PEER_METADATA_BYTES: usize = 256 * 1024;

/// True only for addresses that are globally routable. Conservative on
/// purpose: a single non-public resolution result is enough to reject a URL.
pub(super) fn is_public_ip(ip: &IpAddr) -> bool {
    fedi3_protocol::net::is_public_ip(ip)
}

/// Redirect policy shared by every relay-initiated HTTP client: at most three
/// hops, http(s) only, and no hop to a literal non-public address.
pub(super) fn peer_fetch_redirect_policy(allow_private: bool) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_PEER_FETCH_REDIRECTS {
            return attempt.error("too many redirects");
        }
        let url = attempt.url();
        if !matches!(url.scheme(), "http" | "https") {
            return attempt.error("redirect to unsupported scheme");
        }
        if !allow_private {
            if let Some(host) = url.host_str() {
                let host = host.trim_start_matches('[').trim_end_matches(']');
                if let Ok(ip) = host.parse::<IpAddr>() {
                    if !is_public_ip(&ip) {
                        return attempt.error("redirect to non-public address");
                    }
                }
            }
        }
        attempt.follow()
    })
}

/// SSRF guard for URLs announced by remote peers (H-35): only http(s), and
/// unless the escape hatch is set, every resolved address must be public.
pub(super) async fn ensure_fetch_target_allowed(url: &str, allow_private: bool) -> Result<()> {
    let uri: http::Uri = url
        .parse()
        .map_err(|e| anyhow::anyhow!("invalid fetch URL {url:?}: {e}"))?;
    let scheme = uri.scheme_str().unwrap_or("");
    if scheme != "http" && scheme != "https" {
        anyhow::bail!("unsupported fetch scheme {scheme:?} for {url:?}");
    }
    if allow_private {
        return Ok(());
    }
    let host = uri
        .host()
        .ok_or_else(|| anyhow::anyhow!("fetch URL has no host: {url:?}"))?;
    // `http::Uri::host` keeps IPv6 brackets; strip them before parsing.
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public_ip(&ip) {
            anyhow::bail!("fetch URL {url:?} points to non-public address {ip}");
        }
        return Ok(());
    }
    let port = uri
        .port_u16()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });
    let mut resolved = false;
    for addr in tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| anyhow::anyhow!("failed to resolve {host:?}: {e}"))?
    {
        resolved = true;
        if !is_public_ip(&addr.ip()) {
            anyhow::bail!(
                "fetch URL {url:?} resolves to non-public address {}",
                addr.ip()
            );
        }
    }
    if !resolved {
        anyhow::bail!("fetch URL host {host:?} did not resolve");
    }
    Ok(())
}

/// The peer answered with more than the caller accepts: asking for less can work.
#[derive(Debug)]
pub(super) struct BodyTooLarge {
    max_bytes: usize,
}

impl std::fmt::Display for BodyTooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "response body exceeds {} bytes", self.max_bytes)
    }
}

impl std::error::Error for BodyTooLarge {}

/// Read a response body with a hard streaming cap. `Content-Length` is checked
/// first, but the streaming limit is authoritative (a peer can lie or omit it).
pub(super) async fn read_body_capped(resp: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>> {
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(BodyTooLarge { max_bytes }.into());
        }
    }
    let mut body = Vec::new();
    let mut resp = resp;
    while let Some(chunk) = resp.chunk().await? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(BodyTooLarge { max_bytes }.into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Fetch and parse JSON from a peer URL under the shared SSRF/body policy.
pub(super) async fn fetch_peer_json<T: serde::de::DeserializeOwned>(
    state: &AppState,
    url: &str,
    accept: &str,
    max_bytes: usize,
) -> Result<T> {
    let resp = send_peer_get(state, url, accept, None).await?;
    read_peer_json(url, resp, max_bytes).await
}

/// Sends a guarded GET, conditional when `known_etag` is given.
pub(super) async fn send_peer_get(
    state: &AppState,
    url: &str,
    accept: &str,
    known_etag: Option<&str>,
) -> Result<reqwest::Response> {
    ensure_fetch_target_allowed(url, state.cfg.allow_private_remote_fetch).await?;
    let mut request = state.http.get(url).header(header::ACCEPT, accept);
    if let Some(etag) = known_etag {
        request = request.header(header::IF_NONE_MATCH, etag);
    }
    Ok(request.send().await?)
}

pub(super) async fn read_peer_json<T: serde::de::DeserializeOwned>(
    url: &str,
    resp: reqwest::Response,
    max_bytes: usize,
) -> Result<T> {
    let status = resp.status();
    if !status.is_success() {
        anyhow::bail!("fetch {url:?} failed with status {status}");
    }
    let body = read_body_capped(resp, max_bytes).await?;
    FETCH_REQUESTS.fetch_add(1, Ordering::Relaxed);
    FETCH_BYTES.fetch_add(body.len() as u64, Ordering::Relaxed);
    serde_json::from_slice(&body).map_err(|e| anyhow::anyhow!("invalid JSON from {url:?}: {e}"))
}

/// Fetch an actor document for key resolution, rejecting non-public targets
/// (SSRF, SEC-07) and capping the response size. The legacy
/// `FEDI3_RELAY_ALLOW_PRIVATE_ACTOR_FETCH` flag still applies here so existing
/// deployments keep working; the new global escape hatch also unlocks it.
pub(super) async fn fetch_actor_document(state: &AppState, url: &str) -> Result<String> {
    let allow_private = state.cfg.allow_private_remote_fetch || state.cfg.allow_private_actor_fetch;
    ensure_fetch_target_allowed(url, allow_private).await?;
    let resp = state
        .http
        .get(url)
        .header(
            "Accept",
            "application/activity+json, application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\"",
        )
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("actor fetch failed with status {}", resp.status());
    }
    let bytes = read_body_capped(resp, MAX_PEER_METADATA_BYTES).await?;
    Ok(String::from_utf8(bytes)?)
}

/// How long the document of a signer is used again. A changed key does not wait for
/// it: a signature that does not fit makes the relay read the document anew.
const SIGNER_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_SIGNERS: usize = 1024;
const MAX_SIGNER_BYTES: usize = 64 * 1024;

/// Actor documents whose keys signed a recent request.
///
/// The app asks for signals every second and a call sends dozens of them. Reading the
/// signer's document for each one goes through the tunnel of that same person, and all
/// these requests come from the address of the relay: its own rate limit refused them.
#[derive(Default)]
pub(super) struct SignerDocuments(std::sync::Mutex<HashMap<String, (Instant, Arc<str>)>>);

impl SignerDocuments {
    fn documents(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, Arc<str>)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn known(&self, actor: &str) -> Option<Arc<str>> {
        self.documents()
            .get(actor)
            .filter(|(at, _)| at.elapsed() < SIGNER_TTL)
            .map(|(_, doc)| doc.clone())
    }

    fn keep(&self, actor: &str, doc: Arc<str>) {
        if doc.len() > MAX_SIGNER_BYTES {
            return;
        }
        let mut documents = self.documents();
        if documents.len() >= MAX_SIGNERS {
            documents.retain(|_, (at, _)| at.elapsed() < SIGNER_TTL);
        }
        if documents.len() < MAX_SIGNERS || documents.contains_key(actor) {
            documents.insert(actor.to_string(), (Instant::now(), doc));
        }
    }

    /// The document turned out to be old.
    pub(super) fn forget(&self, actor: &str) {
        self.documents().remove(actor);
    }
}

/// The document of `actor` for which `signed` is true: the known one or, when it does
/// not fit, a fresh one. `None` when the signature fits neither.
pub(super) async fn signer_document(
    state: &AppState,
    actor: &str,
    signed: impl Fn(&str) -> Result<bool>,
) -> Result<Option<Arc<str>>> {
    if let Some(doc) = state.signers.known(actor) {
        if signed(&doc).unwrap_or(false) {
            return Ok(Some(doc));
        }
    }
    let doc: Arc<str> = fetch_actor_document(state, actor).await?.into();
    if !signed(&doc)? {
        return Ok(None);
    }
    state.signers.keep(actor, doc.clone());
    Ok(Some(doc))
}

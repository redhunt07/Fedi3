/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What relays tell each other about themselves.
use super::*;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct RelayTelemetry {
    pub(super) relay_url: String,
    pub(super) timestamp_ms: i64,
    pub(super) online_users: u64,
    pub(super) online_peers: u64,
    pub(super) total_users: u64,
    pub(super) total_peers_seen: u64,
    pub(super) peers_seen_window_ms: i64,
    pub(super) peers_seen_cutoff_ms: i64,
    pub(super) base_domain: Option<String>,
    pub(super) relays: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_indexed_users: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_total_users: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_last_index_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_window_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_relays_total: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_relays_synced: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_relays_last_sync_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) search_relay_sync_window_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sign_pubkey_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) signature_b64: Option<String>,
    /// The ML-DSA-65 key of the relay and its signature. Relays before 1.0 send none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) pq_sign_pubkey_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) pq_signature_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) users: Vec<RelayUserEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) peers: Vec<RelayPeerEntry>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct RelayUserEntry {
    pub(super) username: String,
    pub(super) actor_url: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct RelayPeerEntry {
    pub(super) peer_id: String,
    pub(super) username: String,
    pub(super) actor_url: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct RelayTelemetryQuery {
    pub(super) limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub(super) struct RelayPeersQuery {
    pub(super) q: Option<String>,
    pub(super) limit: Option<u32>,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct RelayP2pInfraResponse {
    pub(super) peer_id: Option<String>,
    pub(super) multiaddrs: Vec<String>,
}

pub(super) fn relay_p2p_infra_multiaddrs(cfg: &RelayConfig) -> Vec<String> {
    if !cfg.p2p_infra_multiaddrs.is_empty() {
        return cfg.p2p_infra_multiaddrs.clone();
    }
    let Some(peer_id) = cfg.p2p_infra_peer_id.as_ref() else {
        return Vec::new();
    };
    let host = if let Some(host) = cfg.p2p_infra_host.as_ref() {
        host.to_string()
    } else if let Some((_, host)) = canonical_origin(cfg) {
        normalize_host(host.split(':').next().unwrap_or(&host).to_string())
    } else {
        return Vec::new();
    };
    if host.is_empty() {
        return Vec::new();
    }
    let port = cfg.p2p_infra_port;
    let mut addrs = Vec::new();
    if cfg.p2p_infra_wss_enable {
        addrs.push(format!(
            "/dns4/{host}/tcp/443/tls/sni/{host}/x-parity-ws/%2F_fedi3%2Fp2p/p2p/{peer_id}"
        ));
    }
    addrs.extend([
        format!("/dns4/{host}/tcp/{port}/p2p/{peer_id}"),
        format!("/dns4/{host}/udp/{port}/quic-v1/p2p/{peer_id}"),
    ]);
    addrs
}

pub(super) async fn relay_p2p_infra(State(state): State<AppState>) -> impl IntoResponse {
    let mut cfg = state.cfg.clone();
    if std::env::var("FEDI3_P2P_INFRA_PEER_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .is_none()
    {
        let path = std::env::var("FEDI3_P2P_INFRA_PEER_ID_FILE")
            .unwrap_or_else(|_| "/p2p_infra/fedi3_p2p_peer_id".into());
        if let Ok(Ok(value)) =
            tokio::time::timeout(Duration::from_millis(200), tokio::fs::read_to_string(path)).await
        {
            let value = value.trim();
            if (32..=128).contains(&value.len()) && value.bytes().all(|c| c.is_ascii_alphanumeric())
            {
                cfg.p2p_infra_peer_id = Some(value.to_owned());
            }
        }
    }
    let multiaddrs = relay_p2p_infra_multiaddrs(&cfg);
    axum::Json(RelayP2pInfraResponse {
        peer_id: cfg.p2p_infra_peer_id.clone(),
        multiaddrs,
    })
    .into_response()
}

pub(super) async fn relay_list(
    State(state): State<AppState>,
    Query(q): Query<RelayTelemetryQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(200).min(500);
    let db = state.db.clone();
    let rows = match db.list_relays(limit).await {
        Ok(v) => v,
        Err(e) => return db_unavailable(&e),
    };
    drop(db);

    let mut relays = Vec::new();
    for (url, base_domain, last_seen_ms, last_json, sign_pubkey_b64) in rows {
        let parsed: Option<serde_json::Value> = last_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok());
        relays.push(serde_json::json!({
          "relay_url": url,
          "base_domain": base_domain,
          "last_seen_ms": last_seen_ms,
          "sign_pubkey_b64": sign_pubkey_b64,
          "telemetry": parsed,
        }));
    }
    axum::Json(serde_json::json!({ "relays": relays })).into_response()
}

/// How long a device that no longer connects stays in the list of known devices. The
/// directory keeps it longer, for the day it comes back.
const PEER_LISTED_MS: i64 = 7 * 24 * 60 * 60 * 1000;

pub(super) async fn relay_peers(
    State(state): State<AppState>,
    Query(q): Query<RelayPeersQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(200).min(500);
    let query = q.q.unwrap_or_default();
    let online_peers = online_peer_sessions(&*state.peer_sessions.read().await, now_ms());
    let db = state.db.clone();
    let since = now_ms().saturating_sub(PEER_LISTED_MS);
    let rows = match db.list_recent_peer_directory(&query, limit, since).await {
        Ok(v) => v,
        Err(e) => return db_unavailable(&e),
    };
    // The other relay may still name a device of an account deleted here.
    let local: std::collections::HashSet<String> = db
        .list_local_usernames()
        .await
        .unwrap_or_default()
        .into_iter()
        .collect();
    let base = relay_self_base(&state.cfg);
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .filter(|(_, username, actor_url)| account_exists(&base, &local, username, actor_url))
        .map(|(peer_id, username, actor_url)| {
            serde_json::json!({
              "peer_id": peer_id,
              "username": username,
              "actor_url": actor_url,
              "online": online_peers.contains(&(actor_url.clone(), peer_id.clone())),
            })
        })
        .collect();
    axum::Json(serde_json::json!({ "items": items })).into_response()
}

/// Whether the account of a known device is still there: one of this relay must be
/// among its accounts, one of another relay is taken on trust.
pub(super) fn account_exists(
    relay_base: &str,
    local: &std::collections::HashSet<String>,
    username: &str,
    actor_url: &str,
) -> bool {
    let ours = format!("{}/users/", relay_base.trim_end_matches('/'));
    !actor_url.starts_with(&ours) || local.contains(username)
}

pub(super) async fn relay_telemetry_post(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(input): axum::Json<RelayTelemetry>,
) -> impl IntoResponse {
    // Optional auth.
    if let Some(expected) = &state.cfg.telemetry_token {
        let got = headers
            .get("X-Fedi3-Telemetry-Token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !ct_eq_str(got, expected) {
            return (StatusCode::UNAUTHORIZED, "telemetry token required").into_response();
        }
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "telemetry",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    if !(input.relay_url.starts_with("http://") || input.relay_url.starts_with("https://")) {
        return (StatusCode::BAD_REQUEST, "invalid relay_url").into_response();
    }

    // Verify relay telemetry signature (TOFU pinning per relay_url).
    let provided_pk = match input.sign_pubkey_b64.as_deref() {
        Some(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => return (StatusCode::BAD_REQUEST, "missing sign_pubkey_b64").into_response(),
    };
    if input
        .signature_b64
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        return (StatusCode::BAD_REQUEST, "missing signature_b64").into_response();
    }

    match state.db.get_relay_pubkey_b64(&input.relay_url).await {
        Ok(Some(pinned)) if pinned.trim() != provided_pk => {
            return (StatusCode::UNAUTHORIZED, "relay pubkey mismatch").into_response()
        }
        Ok(_) => {}
        Err(e) => return db_unavailable(&e),
    }
    match state.db.get_relay_pq_pubkey_b64(&input.relay_url).await {
        Ok(pinned) => {
            if relay_pq::check_pin(pinned.as_deref(), input.pq_sign_pubkey_b64.as_deref()).is_err()
            {
                return (StatusCode::UNAUTHORIZED, "relay pubkey mismatch").into_response();
            }
        }
        Err(e) => return db_unavailable(&e),
    }
    if let Err(_e) = verify_telemetry_signature(&input) {
        return (StatusCode::UNAUTHORIZED, "bad telemetry signature").into_response();
    }

    // A self-signed payload alone does not prove control of its claimed origin.
    let origin = match reqwest::Url::parse(&input.relay_url) {
        Ok(url)
            if url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && (url.scheme() == "https" || state.cfg.allow_private_remote_fetch) =>
        {
            url
        }
        _ => return (StatusCode::BAD_REQUEST, "invalid relay origin").into_response(),
    };
    let proof_url = format!(
        "{}/_fedi3/relay/stats",
        origin.as_str().trim_end_matches('/')
    );
    let proof = fetch_peer_json::<RelayTelemetry>(
        &state,
        &proof_url,
        "application/json",
        MAX_PEER_PAGE_BYTES,
    )
    .await;
    match proof {
        Ok(proof)
            if proof.relay_url.trim_end_matches('/') == input.relay_url.trim_end_matches('/')
                && proof.sign_pubkey_b64.as_deref() == Some(provided_pk.as_str())
                && proof.pq_sign_pubkey_b64 == input.pq_sign_pubkey_b64
                && verify_telemetry_signature(&proof).is_ok() => {}
        _ => return (StatusCode::UNAUTHORIZED, "relay origin proof failed").into_response(),
    }

    store_verified_telemetry(&state, &input).await;

    // Reply with our telemetry snapshot (includes our known relays list).
    match build_self_telemetry(&state).await {
        Ok(t) => axum::Json(t).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response(),
    }
}

pub(super) async fn build_self_telemetry(state: &AppState) -> Result<RelayTelemetry> {
    let online_users = state.tunnels.read().await.len() as u64;
    let online_now = online_peer_sessions(&*state.peer_sessions.read().await, now_ms());
    let online_peers = online_now.len() as u64;

    let peers_seen_window_ms: i64 = 30 * 24 * 3600 * 1000;
    let cutoff_ms = now_ms().saturating_sub(peers_seen_window_ms);
    let search_window_ms: i64 = 24 * 3600 * 1000;
    let search_cutoff_ms = now_ms().saturating_sub(search_window_ms);
    let relay_sync_window_ms: i64 = 24 * 3600 * 1000;
    let relay_sync_cutoff_ms = now_ms().saturating_sub(relay_sync_window_ms);
    let (
        total_users,
        total_peers_seen,
        relays,
        users,
        peers,
        search_indexed_users,
        search_last_index_ms,
        search_relays_total,
        search_relays_synced,
        search_relays_last_sync_ms,
    ) = {
        let db = state.db.clone();
        let total_users = db.count_users_total().await.unwrap_or(0);
        let total_peers_seen = db.count_peers_seen_since(cutoff_ms).await.unwrap_or(0);
        // Only the relays that answered us. Repeating the others would keep a relay that
        // no longer exists in every registry for ever.
        let relays = db
            .list_relays(500)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, _, _, telemetry, _)| telemetry.is_some())
            .map(|(url, ..)| url)
            .collect::<Vec<_>>();
        let relay_sync = db.list_relay_sync_state().await.unwrap_or_default();
        let mut relays_total = 0u64;
        let mut relays_synced = 0u64;
        let mut last_sync_ms = None;
        for (relay_url, last_ms) in relay_sync {
            let _ = relay_url;
            relays_total += 1;
            if last_ms >= relay_sync_cutoff_ms {
                relays_synced += 1;
            }
            if last_sync_ms.map(|v| last_ms > v).unwrap_or(true) {
                last_sync_ms = Some(last_ms);
            }
        }
        let search_indexed_users = db
            .count_outbox_indexed_since(search_cutoff_ms)
            .await
            .unwrap_or(0);
        let search_last_index_ms = db
            .relay_meta_get("search_index_last_ms")
            .await
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok());
        let users = db
            .list_users(state.cfg.telemetry_users_limit, 0)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(username, _, _)| RelayUserEntry {
                actor_url: format!(
                    "{}/users/{}",
                    user_base_url(&state.cfg, &username),
                    username
                ),
                username,
            })
            .collect::<Vec<_>>();
        let peers = db
            .list_peer_directory("", state.cfg.telemetry_peers_limit)
            .await
            .unwrap_or_default()
            .into_iter()
            // Only the devices connected here now: the other relay counts each as seen
            // when it hears of it, and two relays repeating old devices to each other
            // would keep them forever.
            .filter(|(peer_id, _, actor_url)| {
                online_now.contains(&(actor_url.clone(), peer_id.clone()))
            })
            .map(|(peer_id, username, actor_url)| RelayPeerEntry {
                peer_id,
                username,
                actor_url,
            })
            .collect::<Vec<_>>();
        (
            total_users,
            total_peers_seen,
            relays,
            users,
            peers,
            search_indexed_users,
            search_last_index_ms,
            relays_total,
            relays_synced,
            last_sync_ms,
        )
    };

    let mut telemetry = RelayTelemetry {
        relay_url: state
            .cfg
            .public_url
            .clone()
            .unwrap_or_else(|| "unknown".to_string()),
        timestamp_ms: now_ms(),
        online_users,
        online_peers,
        total_users,
        total_peers_seen,
        peers_seen_window_ms,
        peers_seen_cutoff_ms: cutoff_ms,
        base_domain: state.cfg.base_domain.clone(),
        relays,
        search_indexed_users: Some(search_indexed_users),
        search_total_users: Some(total_users),
        search_last_index_ms,
        search_window_ms: Some(search_window_ms),
        search_relays_total: Some(search_relays_total),
        search_relays_synced: Some(search_relays_synced),
        search_relays_last_sync_ms,
        search_relay_sync_window_ms: Some(relay_sync_window_ms),
        sign_pubkey_b64: None,
        signature_b64: None,
        pq_sign_pubkey_b64: None,
        pq_signature_b64: None,
        users,
        peers,
    };

    // Sign telemetry with our relay keypair.
    if state.cfg.public_url.is_some() {
        let db = state.db.clone();
        let (pk_b64, sk_b64) = db.load_or_create_signing_keypair_b64().await?;
        telemetry.sign_pubkey_b64 = Some(pk_b64);
        sign_telemetry(&mut telemetry, &sk_b64)?;
    }

    Ok(telemetry)
}

/// What the Ed25519 key signs: the message as a relay before 1.0 reads it, without
/// the post-quantum fields it does not know.
pub(super) fn telemetry_bytes_for_signing(t: &RelayTelemetry) -> Result<Vec<u8>> {
    let mut clone = t.clone();
    clone.signature_b64 = None;
    clone.pq_sign_pubkey_b64 = None;
    clone.pq_signature_b64 = None;
    let bytes = serde_json::to_vec(&clone)?;
    Ok(bytes)
}

/// What the ML-DSA key signs: everything, both keys included, except the signatures.
pub(super) fn telemetry_bytes_for_pq_signing(t: &RelayTelemetry) -> Result<Vec<u8>> {
    let mut clone = t.clone();
    clone.signature_b64 = None;
    clone.pq_signature_b64 = None;
    Ok(serde_json::to_vec(&clone)?)
}

/// Signs with both keys of the relay: Ed25519, and the ML-DSA-65 key derived from it.
pub(super) fn sign_telemetry(t: &mut RelayTelemetry, sk_b64: &str) -> Result<()> {
    t.signature_b64 = Some(sign_telemetry_b64(t, sk_b64)?);
    let pq = relay_pq::RelayPqKey::of_secret_b64(sk_b64)?;
    t.pq_sign_pubkey_b64 = Some(pq.public_b64());
    t.pq_signature_b64 = Some(pq.sign_b64(&telemetry_bytes_for_pq_signing(t)?)?);
    Ok(())
}

pub(super) fn sign_telemetry_b64(t: &RelayTelemetry, sk_b64: &str) -> Result<String> {
    let sk_bytes = B64.decode(sk_b64.as_bytes())?;
    if sk_bytes.len() != 32 {
        return Err(anyhow::anyhow!("bad signing key length"));
    }
    let mut sk = [0u8; 32];
    sk.copy_from_slice(&sk_bytes);
    let signing = ed25519_dalek::SigningKey::from_bytes(&sk);

    let bytes = telemetry_bytes_for_signing(t)?;
    let sig: ed25519_dalek::Signature = signing.sign(&bytes);
    Ok(B64.encode(sig.to_bytes()))
}

pub(super) fn verify_telemetry_signature(t: &RelayTelemetry) -> Result<()> {
    let pk_b64 = t
        .sign_pubkey_b64
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing pubkey"))?
        .trim();
    let sig_b64 = t
        .signature_b64
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("missing signature"))?
        .trim();

    let pk_bytes = B64.decode(pk_b64.as_bytes())?;
    if pk_bytes.len() != 32 {
        return Err(anyhow::anyhow!("bad pubkey length"));
    }
    let mut pk = [0u8; 32];
    pk.copy_from_slice(&pk_bytes);
    let verifying = ed25519_dalek::VerifyingKey::from_bytes(&pk)?;

    let sig_bytes = B64.decode(sig_b64.as_bytes())?;
    if sig_bytes.len() != 64 {
        return Err(anyhow::anyhow!("bad signature length"));
    }
    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);
    let sig = ed25519_dalek::Signature::from_bytes(&sig_arr);

    // Basic freshness check (best-effort): reject extremely old/future telemetry to reduce replay abuse.
    let now = now_ms();
    if t.timestamp_ms.abs_diff(now) > 24 * 3600 * 1000 {
        return Err(anyhow::anyhow!("telemetry timestamp out of range"));
    }

    let bytes = telemetry_bytes_for_signing(t)?;
    verifying.verify(&bytes, &sig)?;
    // A relay that shows a post-quantum key must have signed with it as well.
    if let Some(pq_key) = t.pq_sign_pubkey_b64.as_deref() {
        let signature = t
            .pq_signature_b64
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("missing post-quantum signature"))?;
        relay_pq::verify_b64(pq_key, &telemetry_bytes_for_pq_signing(t)?, signature)?;
    }
    Ok(())
}

/// Relays contacted at the same time. Most of the known ones can be offline, and each
/// costs a full connection timeout.
pub(super) const RELAY_PARALLEL: usize = 8;

/// Every other relay this one knows, with the configured ones.
pub(super) async fn known_relays(state: &AppState) -> Vec<String> {
    let mut relays: Vec<String> = state
        .db
        .list_relays(500)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|(url, ..)| url)
        .chain(state.cfg.seed_relays.iter().cloned())
        .map(|url| url.trim_end_matches('/').to_string())
        .collect();
    relays.sort();
    relays.dedup();
    if let Some(own) = &state.cfg.public_url {
        relays.retain(|url| url != own.trim_end_matches('/'));
    }
    relays
}

pub(super) async fn push_telemetry_once(state: &AppState) -> Result<()> {
    if state.cfg.public_url.is_none() {
        return Ok(());
    }
    let telemetry = build_self_telemetry(state).await?;
    futures_util::stream::iter(known_relays(state).await)
        .for_each_concurrent(RELAY_PARALLEL, |relay_url| {
            let telemetry = &telemetry;
            async move {
                match exchange_telemetry(state, &relay_url, telemetry).await {
                    Ok(remote) => store_verified_telemetry(state, &remote).await,
                    Err(e) => debug!(%relay_url, "telemetry exchange skipped: {e:#}"),
                }
            }
        })
        .await;
    Ok(())
}

/// Sends our telemetry to `relay_url` and returns its own, once verified.
async fn exchange_telemetry(
    state: &AppState,
    relay_url: &str,
    telemetry: &RelayTelemetry,
) -> Result<RelayTelemetry> {
    let url = format!("{relay_url}/_fedi3/relay/telemetry");
    ensure_fetch_target_allowed(&url, state.cfg.allow_private_remote_fetch).await?;
    let mut request = state.http.post(url).json(telemetry);
    // The other relays are known from hearsay and must not learn the shared token.
    let configured = state.cfg.seed_relays.iter().any(|seed| {
        seed.trim_end_matches('/')
            .eq_ignore_ascii_case(relay_url.trim_end_matches('/'))
    });
    if let Some(token) = state.cfg.telemetry_token.as_ref().filter(|_| configured) {
        request = request.header("X-Fedi3-Telemetry-Token", token);
    }
    let response = request.send().await?.error_for_status()?;
    // Telemetry replies can carry hundreds of relay/user/peer entries, so
    // treat them as a collection page rather than tiny metadata.
    let body = read_body_capped(response, MAX_PEER_PAGE_BYTES).await?;
    let remote: RelayTelemetry = serde_json::from_slice(&body)?;
    anyhow::ensure!(
        remote.relay_url.trim_end_matches('/') == relay_url,
        "the answer is about another relay"
    );
    verify_telemetry_signature(&remote)?;
    if let Some(pinned) = state.db.get_relay_pubkey_b64(relay_url).await? {
        anyhow::ensure!(
            Some(pinned.as_str()) == remote.sign_pubkey_b64.as_deref(),
            "the signing key changed"
        );
    }
    relay_pq::check_pin(
        state
            .db
            .get_relay_pq_pubkey_b64(relay_url)
            .await?
            .as_deref(),
        remote.pq_sign_pubkey_b64.as_deref(),
    )?;
    Ok(remote)
}

/// How much of one telemetry message is stored. A relay sends far less than this.
const MAX_TELEMETRY_RELAYS: usize = 500;
const MAX_TELEMETRY_ACCOUNTS: usize = 2000;

/// An account that another relay may introduce: a plausible one, and not hosted here.
fn introduced_account<'a>(
    state: &AppState,
    username: &'a str,
    actor_url: &'a str,
) -> Option<(&'a str, &'a str)> {
    let (username, actor_url) = (username.trim(), actor_url.trim());
    let plausible = !username.is_empty()
        && username.len() <= 128
        && actor_url.len() <= 2048
        && (actor_url.starts_with("https://") || actor_url.starts_with("http://"));
    (plausible && !note_visibility::relay_hosts_note(&relay_self_base(&state.cfg), actor_url))
        .then_some((username, actor_url))
}

/// Stores what a relay says about itself, its users and the relays it knows. The caller has
/// checked the signature, the pinned key and the origin.
async fn store_verified_telemetry(state: &AppState, remote: &RelayTelemetry) {
    let stored = state
        .db
        .upsert_relay(
            &remote.relay_url,
            remote.base_domain.clone(),
            serde_json::to_string(remote).ok(),
            remote.sign_pubkey_b64.clone(),
        )
        .await;
    if let Err(e) = stored {
        warn!(relay_url = %remote.relay_url, "telemetry not stored: {e:#}");
        return;
    }
    if let Some(key) = remote.pq_sign_pubkey_b64.as_deref() {
        if let Err(e) = state
            .db
            .pin_relay_pq_pubkey_b64(&remote.relay_url, key)
            .await
        {
            warn!(relay_url = %remote.relay_url, "post-quantum key not pinned: {e:#}");
        }
    }
    for url in remote.relays.iter().take(MAX_TELEMETRY_RELAYS) {
        if url.len() > 2048 {
            continue;
        }
        if url.starts_with("http://") || url.starts_with("https://") {
            // Hearsay: it makes the relay known, not alive.
            let _ = state.db.add_relay_if_unknown(url).await;
        }
    }
    for user in remote.users.iter().take(MAX_TELEMETRY_ACCOUNTS) {
        let Some((username, actor_url)) =
            introduced_account(state, &user.username, &user.actor_url)
        else {
            continue;
        };
        let _ = state
            .db
            .upsert_relay_user_directory(username, actor_url, &remote.relay_url)
            .await;
        index_remote_user(state, username, actor_url);
    }
    let connected: std::collections::HashSet<String> = state
        .peer_sessions
        .read()
        .await
        .values()
        .map(|session| session.peer_id.clone())
        .collect();
    for peer in remote.peers.iter().take(MAX_TELEMETRY_ACCOUNTS) {
        let peer_id = peer.peer_id.trim();
        let Some((username, actor_url)) =
            introduced_account(state, &peer.username, &peer.actor_url)
        else {
            continue;
        };
        if peer_id.is_empty() || peer_id.len() > 128 || connected.contains(peer_id) {
            continue;
        }
        let _ = state
            .db
            .upsert_peer_directory(peer_id, username, actor_url)
            .await;
        index_remote_user(state, username, actor_url);
    }
}

fn index_remote_user(state: &AppState, username: &str, actor_url: &str) {
    let stub = actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
    state.meili_index_user(MeiliUserDoc {
        id: meili_doc_id(actor_url),
        username: username.to_string(),
        actor_url: actor_url.to_string(),
        actor_json: Some(stub.to_string()),
        updated_at_ms: now_ms(),
    });
}

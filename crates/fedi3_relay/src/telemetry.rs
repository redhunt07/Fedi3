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
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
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

pub(super) async fn relay_peers(
    State(state): State<AppState>,
    Query(q): Query<RelayPeersQuery>,
) -> impl IntoResponse {
    let limit = q.limit.unwrap_or(200).min(500);
    let query = q.q.unwrap_or_default();
    let online_peers = online_peer_sessions(&*state.peer_sessions.read().await, now_ms());
    let db = state.db.clone();
    let rows = match db.list_peer_directory(&query, limit).await {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("db error: {e}")).into_response(),
    };
    let items: Vec<serde_json::Value> = rows
        .into_iter()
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

    // Store incoming relay + its advertised relays.
    let db = state.db.clone();

    if let Ok(Some(existing)) = db.get_relay_pubkey_b64(&input.relay_url).await {
        if existing.trim() != provided_pk {
            return (StatusCode::UNAUTHORIZED, "relay pubkey mismatch").into_response();
        }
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
                && verify_telemetry_signature(&proof).is_ok() => {}
        _ => return (StatusCode::UNAUTHORIZED, "relay origin proof failed").into_response(),
    }

    let telemetry_json = serde_json::to_string(&input).ok();
    let _ = db
        .upsert_relay(
            &input.relay_url,
            input.base_domain.clone(),
            telemetry_json,
            Some(provided_pk.clone()),
        )
        .await;
    for r in &input.relays {
        if r.starts_with("http://") || r.starts_with("https://") {
            let _ = db.upsert_relay(r, None, None, None).await;
        }
    }
    for u in &input.users {
        let username = u.username.trim();
        let actor_url = u.actor_url.trim();
        if username.is_empty() || actor_url.is_empty() {
            continue;
        }
        let _ = db
            .upsert_relay_user_directory(username, actor_url, &input.relay_url)
            .await;
        let stub = actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
        let doc = MeiliUserDoc {
            id: meili_doc_id(actor_url),
            username: username.to_string(),
            actor_url: actor_url.to_string(),
            actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
            updated_at_ms: now_ms(),
        };
        state.meili_index_user(doc);
    }
    for p in &input.peers {
        let peer_id = p.peer_id.trim();
        let username = p.username.trim();
        let actor_url = p.actor_url.trim();
        if peer_id.is_empty() || username.is_empty() || actor_url.is_empty() {
            continue;
        }
        let _ = db.upsert_peer_directory(peer_id, username, actor_url).await;
        let stub = actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
        let doc = MeiliUserDoc {
            id: meili_doc_id(actor_url),
            username: username.to_string(),
            actor_url: actor_url.to_string(),
            actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
            updated_at_ms: now_ms(),
        };
        state.meili_index_user(doc);
    }
    drop(db);

    // Reply with our telemetry snapshot (includes our known relays list).
    match build_self_telemetry(&state).await {
        Ok(t) => axum::Json(t).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, format!("telemetry error: {e}")).into_response(),
    }
}

pub(super) async fn build_self_telemetry(state: &AppState) -> Result<RelayTelemetry> {
    let online_users = state.tunnels.read().await.len() as u64;
    let online_peers =
        online_peer_sessions(&*state.peer_sessions.read().await, now_ms()).len() as u64;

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
        let relays = db
            .list_relays(500)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _, _, _, _)| url)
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
        users,
        peers,
    };

    // Sign telemetry with our relay keypair.
    if state.cfg.public_url.is_some() {
        let db = state.db.clone();
        let (pk_b64, sk_b64) = db.load_or_create_signing_keypair_b64().await?;
        telemetry.sign_pubkey_b64 = Some(pk_b64);
        telemetry.signature_b64 = Some(sign_telemetry_b64(&telemetry, &sk_b64)?);
    }

    Ok(telemetry)
}

pub(super) fn telemetry_bytes_for_signing(t: &RelayTelemetry) -> Result<Vec<u8>> {
    let mut clone = t.clone();
    clone.signature_b64 = None;
    let bytes = serde_json::to_vec(&clone)?;
    Ok(bytes)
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
    Ok(())
}

pub(super) async fn push_telemetry_once(state: &AppState) -> Result<()> {
    let Some(self_url) = state.cfg.public_url.clone() else {
        return Ok(());
    };
    let telemetry = build_self_telemetry(state).await?;

    let targets = {
        let db = state.db.clone();
        let mut out = db
            .list_relays(500)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(url, _, _, _, _)| url)
            .collect::<Vec<_>>();
        // Ensure seeds are included.
        for r in &state.cfg.seed_relays {
            out.push(r.clone());
        }
        out.sort();
        out.dedup();
        out.retain(|u| u != &self_url);
        out
    };

    for relay_url in targets {
        let url = format!("{}/_fedi3/relay/telemetry", relay_url.trim_end_matches('/'));
        if let Err(e) =
            ensure_fetch_target_allowed(&url, state.cfg.allow_private_remote_fetch).await
        {
            debug!(relay_url = %relay_url, "telemetry push skipped: {e:#}");
            continue;
        }
        let mut req = state.http.post(url).json(&telemetry);
        if let Some(tok) = &state.cfg.telemetry_token {
            req = req.header("X-Fedi3-Telemetry-Token", tok);
        }
        let resp = match req.send().await {
            Ok(r) => r,
            Err(_) => continue,
        };
        if !resp.status().is_success() {
            continue;
        }
        // Telemetry replies can carry hundreds of relay/user/peer entries, so
        // treat them as a collection page rather than tiny metadata.
        let body = match read_body_capped(resp, MAX_PEER_PAGE_BYTES).await {
            Ok(body) => body,
            Err(e) => {
                debug!(relay_url = %relay_url, "telemetry response skipped: {e:#}");
                continue;
            }
        };
        if let Ok(remote) = serde_json::from_slice::<RelayTelemetry>(&body) {
            if remote.relay_url.trim_end_matches('/') != relay_url.trim_end_matches('/')
                || verify_telemetry_signature(&remote).is_err()
            {
                continue;
            }
            match state.db.get_relay_pubkey_b64(&relay_url).await {
                Ok(Some(pinned)) if Some(pinned.as_str()) != remote.sign_pubkey_b64.as_deref() => {
                    continue
                }
                Err(_) => continue,
                _ => {}
            }
            let telemetry_json = serde_json::to_string(&remote).ok();
            let db = state.db.clone();
            let _ = db
                .upsert_relay(
                    &remote.relay_url,
                    remote.base_domain.clone(),
                    telemetry_json,
                    remote.sign_pubkey_b64.clone(),
                )
                .await;
            for r in remote.relays {
                if r.starts_with("http://") || r.starts_with("https://") {
                    let _ = db.upsert_relay(&r, None, None, None).await;
                }
            }
            for u in &remote.users {
                let username = u.username.trim();
                let actor_url = u.actor_url.trim();
                if username.is_empty() || actor_url.is_empty() {
                    continue;
                }
                let _ = db
                    .upsert_relay_user_directory(username, actor_url, &remote.relay_url)
                    .await;
                let stub =
                    actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
                let doc = MeiliUserDoc {
                    id: meili_doc_id(actor_url),
                    username: username.to_string(),
                    actor_url: actor_url.to_string(),
                    actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
                    updated_at_ms: now_ms(),
                };
                state.meili_index_user(doc);
            }
            for p in &remote.peers {
                let peer_id = p.peer_id.trim();
                let username = p.username.trim();
                let actor_url = p.actor_url.trim();
                if peer_id.is_empty() || username.is_empty() || actor_url.is_empty() {
                    continue;
                }
                let _ = db.upsert_peer_directory(peer_id, username, actor_url).await;
                let stub =
                    actor_stub_from_actor_url(username, actor_url, &user_base_template(&state.cfg));
                let doc = MeiliUserDoc {
                    id: meili_doc_id(actor_url),
                    username: username.to_string(),
                    actor_url: actor_url.to_string(),
                    actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
                    updated_at_ms: now_ms(),
                };
                state.meili_index_user(doc);
            }
        }
    }
    Ok(())
}

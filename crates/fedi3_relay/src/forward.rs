/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Forwarding of requests to a user's device, with the answers for offline users.
use super::*;

pub(super) async fn forward_host_any(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    Path(rest): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &method,
        &format!("/{rest}"),
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }

    // Don't shadow reserved endpoints.
    if rest.starts_with("tunnel/")
        || rest == "register"
        || rest == "healthz"
        || rest == "readyz"
        || rest.starts_with(".well-known/")
    {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }

    let Some(user) = user_from_host(&state.cfg, &headers) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };

    let path = format!("/{rest}");
    let query = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    forward_to_user(state, user, method, &path, query, headers, body).await
}

pub(super) async fn forward_user_root(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    RawQuery(raw_query): RawQuery,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &method,
        &format!("/users/{user}"),
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    if method == Method::GET {
        let cached = {
            let db = state.db.clone();
            db.get_actor_cache(&user).await.ok().flatten()
        };
        if let Some(actor_id) = anchor_actor_id(&state, &user, cached.as_deref()) {
            // Identity lives on a static anchor: send remote servers to the canonical URL.
            return Redirect::temporary(&actor_id).into_response();
        }
    }

    let path = format!("/users/{user}");
    let query = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    match state.db.user_exists(&user).await {
        Ok(true) => {}
        Ok(false) => {
            if let Some(resp) =
                forward_to_peer(&state, &user, &method, &path, &query, &headers, &body).await
            {
                return resp;
            }
        }
        Err(e) => return user_lookup_failed(&user, &e),
    }
    forward_to_user(state, user, method, &path, query, headers, body).await
}

pub(super) async fn forward_user_rest(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((user, rest)): Path<(String, String)>,
    RawQuery(raw_query): RawQuery,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &method,
        &format!("/users/{user}/{rest}"),
        raw_query.as_deref(),
    ) {
        return resp.into_response();
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    // Per-user moderation on the inbox path: a blocked sender is acknowledged and dropped
    // before it reaches the core, so the relay enforces the user's blocklist as well. The
    // answer is the one of a delivered activity: a block is nobody else's business.
    if method == Method::POST && rest == "inbox" && sender_blocked(&state, &user, &body).await {
        return (StatusCode::ACCEPTED, "accepted").into_response();
    }

    // Allow internal UI/core endpoints to be accessed via the relay when the client
    // chooses to talk "through" the relay (e.g. UI-only device). We rewrite:
    //   /users/<user>/_fedi3/...  ->  /_fedi3/...
    // so the core's internal router matches.
    let path = if rest == "_fedi3" || rest.starts_with("_fedi3/") {
        format!("/{rest}")
    } else {
        format!("/users/{user}/{rest}")
    };
    let query = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
    let local = match state.db.user_exists(&user).await {
        Ok(local) => local,
        Err(e) => return user_lookup_failed(&user, &e),
    };
    if !local {
        if let Some(resp) =
            forward_to_peer(&state, &user, &method, &path, &query, &headers, &body).await
        {
            return resp;
        }
    } else if method == Method::POST && rest == "_fedi3/chat/inbox" {
        // The spool is the durable copy for every client of the account. Store
        // before forwarding so an offline client still receives the envelope.
        return spool_chat_envelope(state, user, method, path, query, headers, body).await;
    }
    forward_to_user(state, user, method, &path, query, headers, body).await
}

/// Answer when the database cannot say whether a user exists. Senders take a 404 for a
/// deleted account and stop delivering, so it must never stand for a temporary fault.
pub(super) fn user_lookup_failed(user: &str, error: &anyhow::Error) -> Response {
    error!(%user, "user lookup failed: {error:#}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "user lookup temporarily unavailable",
    )
        .into_response()
}

/// Answer when the database fails. What it says goes to the log only: it can name tables,
/// paths and hosts that a client has no reason to know.
pub(super) fn db_unavailable(error: &dyn std::fmt::Display) -> Response {
    error!("db error: {error:#}");
    (StatusCode::BAD_GATEWAY, "db error").into_response()
}

/// Route a request for a user hosted on a peer relay (relay mesh). Returns `None` when no
/// peer is known to host the user or the hop budget is exhausted. A peer that cannot be
/// reached answers 502: the user exists, and the sender must try again.
pub(super) async fn forward_to_peer(
    state: &AppState,
    user: &str,
    method: &Method,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
) -> Option<Response> {
    let relay_url = match state.db.get_remote_user_relay(user).await {
        Ok(relay_url) => relay_url?,
        Err(e) => return Some(user_lookup_failed(user, &e)),
    };
    let hops = headers
        .get("x-fedi3-hops")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if hops >= state.cfg.peer_max_hops {
        return None;
    }
    let mut url = format!("{}{}", relay_url.trim_end_matches('/'), path);
    // Callers pass the query with its leading `?`, as the tunnel expects it.
    let query = query.trim_start_matches('?');
    if !query.is_empty() {
        url.push('?');
        url.push_str(query);
    }
    match send_to_peer(state, &url, hops + 1, method, headers, body).await {
        Ok(response) => Some(response),
        Err(e) => {
            warn!(%user, %relay_url, "home relay unreachable: {e:#}");
            Some((StatusCode::BAD_GATEWAY, "home relay unreachable").into_response())
        }
    }
}

async fn send_to_peer(
    state: &AppState,
    url: &str,
    hops: u32,
    method: &Method,
    headers: &HeaderMap,
    body: &Bytes,
) -> Result<Response> {
    ensure_fetch_target_allowed(url, state.cfg.allow_private_remote_fetch).await?;
    let mut req = state
        .http
        .request(method.clone(), url)
        .header("x-fedi3-hops", hops.to_string());
    for (k, v) in headers.iter() {
        if !peer_forward_header_allowed(k.as_str(), headers) {
            continue;
        }
        req = req.header(k, v);
    }
    let resp = req.body(body.clone()).send().await?;
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    let bytes = read_body_capped(resp, state.cfg.max_body_bytes).await?;
    let mut out = Response::builder().status(status);
    for (k, v) in resp_headers.iter() {
        if k == header::CONTENT_LENGTH
            || !peer_forward_header_allowed(k.as_str(), &resp_headers)
            || !user_response_header_allowed(k)
        {
            continue;
        }
        out = out.header(k, v);
    }
    let mut response = out.body(axum::body::Body::from(bytes))?;
    isolate_user_content(response.headers_mut());
    Ok(response)
}

/// Policy of what users serve through the relay. It has the relay's own address, so a page
/// among it must not run scripts there; pictures, audio and video still open.
const USER_CONTENT_CSP: &str = "default-src 'none'; img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'; sandbox";

/// Headers that would act on the whole address of the relay, not on the answer.
fn user_response_header_allowed(name: &HeaderName) -> bool {
    !matches!(
        name.as_str(),
        "set-cookie"
            | "clear-site-data"
            | "service-worker-allowed"
            | "strict-transport-security"
            | "alt-svc"
            | "refresh"
            | "content-security-policy"
            | "x-content-type-options"
    )
}

fn isolate_user_content(headers: &mut HeaderMap) {
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(USER_CONTENT_CSP),
    );
}

pub(super) fn peer_forward_header_allowed(name: &str, headers: &HeaderMap) -> bool {
    let name = name.to_ascii_lowercase();
    if matches!(
        name.as_str(),
        "authorization"
            | "cookie"
            | "proxy-authorization"
            | "proxy-authenticate"
            | "connection"
            | "keep-alive"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
            | "host"
            | "x-fedi3-hops"
            | "x-fedi3-internal"
            | "x-fedi3-telemetry-token"
    ) {
        return false;
    }
    !headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|v| v.trim().eq_ignore_ascii_case(&name))
}

/// Extract the sender actor of an activity body (string or embedded object form).
pub(super) fn sender_from_body(body: &Bytes) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let actor = v.get("actor")?;
    if let Some(s) = actor.as_str() {
        return Some(s.trim().to_string());
    }
    actor
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
}

pub(super) async fn sender_blocked(state: &AppState, user: &str, body: &Bytes) -> bool {
    let Some(actor) = sender_from_body(body) else {
        return false;
    };
    let db = state.db.clone();
    db.is_blocked(user, &actor).await.unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn forward_to_user(
    state: AppState,
    user: String,
    method: Method,
    path: &str,
    query: String,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    receipts::forward(state, user, method, path, query, headers, body, true, None).await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn forward_to_user_inner(
    state: AppState,
    user: String,
    method: Method,
    path: &str,
    query: String,
    headers: HeaderMap,
    body: Bytes,
    allow_spool: bool,
    selected_tunnel: Option<TunnelHandle>,
) -> Response {
    if !is_valid_username(&user) {
        return (StatusCode::BAD_REQUEST, "invalid user").into_response();
    }
    match state.db.user_exists(&user).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::NOT_FOUND, "not found").into_response(),
        Err(e) => return user_lookup_failed(&user, &e),
    }
    // A frame that is too long closes the tunnel, for every other request as well.
    if body.len() > fedi3_protocol::MAX_TUNNEL_BODY_BYTES {
        return (StatusCode::PAYLOAD_TOO_LARGE, "body too large").into_response();
    }

    // If the user is offline, still serve cached profile/collections/posts to improve
    // legacy compatibility (profile/key discovery + collection fetches).
    if method == Method::GET && !state.tunnels.read().await.contains_key(&user) {
        if let Some(answer) = offline_answer(&state, &user, path, &query, &headers).await {
            return answer;
        }
        if path == format!("/users/{user}") {
            return (StatusCode::SERVICE_UNAVAILABLE, "user offline").into_response();
        }
    }

    let sem = get_user_semaphore(&state, &user).await;
    let Ok(_permit) = sem.try_acquire_owned() else {
        return forward_failure(
            &state,
            &user,
            &method,
            path,
            &query,
            &headers,
            &body,
            StatusCode::TOO_MANY_REQUESTS,
            "user inflight limit",
            allow_spool,
        )
        .await;
    };

    if state.shutdown.is_cancelled() {
        return forward_failure(
            &state,
            &user,
            &method,
            path,
            &query,
            &headers,
            &body,
            StatusCode::SERVICE_UNAVAILABLE,
            "relay shutting down",
            allow_spool,
        )
        .await;
    }

    // Clone the sender and release the tunnels lock *before* awaiting. Holding
    // the read guard across `tx.send().await` blocked every other forward and
    // tunnel upgrade behind one slow client (H-10 / C4).
    let (tunnel_tx, tunnel_inflight) = if let Some(tunnel) = selected_tunnel {
        (tunnel.tx, tunnel.inflight)
    } else {
        let tunnels = state.tunnels.read().await;
        let Some(tunnel) = tunnels.get(&user) else {
            drop(tunnels);
            return forward_failure(
                &state,
                &user,
                &method,
                path,
                &query,
                &headers,
                &body,
                StatusCode::SERVICE_UNAVAILABLE,
                "user offline",
                allow_spool,
            )
            .await;
        };
        (tunnel.tx.clone(), tunnel.inflight.clone())
    };

    let headers_vec = headers_to_vec(&headers);
    let id = format!("{user}-{}", REQ_ID.fetch_add(1, Ordering::Relaxed));
    let req = RelayHttpRequest {
        id: id.clone(),
        method: method.to_string(),
        path: path.to_string(),
        query: query.clone(),
        headers: headers_vec,
        body_b64: B64.encode(&body),
    };
    let (resp_tx, resp_rx) = oneshot::channel();
    let msg = TunnelRequest {
        id: id.clone(),
        req,
        resp_tx,
    };
    // The tunnel carries base64 payloads inside JSON frames, so the encoded
    // length is the real wire cost of this request.
    let request_wire_bytes = msg.req.body_b64.len() as u64;

    // Bounded send: a full channel means the client stopped reading.
    match tokio::time::timeout(
        Duration::from_millis(state.cfg.forward_send_timeout_ms),
        tunnel_tx.send(msg),
    )
    .await
    {
        Err(_) => {
            tunnel_inflight.write().await.remove(&id);
            return forward_failure(
                &state,
                &user,
                &method,
                path,
                &query,
                &headers,
                &body,
                StatusCode::SERVICE_UNAVAILABLE,
                "tunnel send timeout",
                allow_spool,
            )
            .await;
        }
        Ok(Err(_)) => {
            tunnel_inflight.write().await.remove(&id);
            return forward_failure(
                &state,
                &user,
                &method,
                path,
                &query,
                &headers,
                &body,
                StatusCode::SERVICE_UNAVAILABLE,
                "tunnel send failed",
                allow_spool,
            )
            .await;
        }
        Ok(Ok(())) => {
            FORWARD_REQUESTS.fetch_add(1, Ordering::Relaxed);
            TUNNEL_REQUEST_BYTES.fetch_add(request_wire_bytes, Ordering::Relaxed);
        }
    }

    let resp =
        match tokio::time::timeout(Duration::from_secs(state.cfg.tunnel_timeout_secs), resp_rx)
            .await
        {
            Err(_) => {
                // Drop the stale inflight entry so a client that stops answering
                // cannot leak one oneshot sender per request forever (H-31 / RT-09).
                tunnel_inflight.write().await.remove(&id);
                return forward_failure(
                    &state,
                    &user,
                    &method,
                    path,
                    &query,
                    &headers,
                    &body,
                    StatusCode::GATEWAY_TIMEOUT,
                    "tunnel timeout",
                    allow_spool,
                )
                .await;
            }
            Ok(Err(_)) => {
                tunnel_inflight.write().await.remove(&id);
                return forward_failure(
                    &state,
                    &user,
                    &method,
                    path,
                    &query,
                    &headers,
                    &body,
                    StatusCode::BAD_GATEWAY,
                    "tunnel response dropped",
                    allow_spool,
                )
                .await;
            }
            Ok(Ok(resp)) => resp,
        };
    let mut resp = resp;
    TUNNEL_RESPONSE_BYTES.fetch_add(resp.body_b64.len() as u64, Ordering::Relaxed);

    // Any retryable failure is queued for the next reconnect instead of being
    // lost (H-11 / C4). GETs are cache/fetch probes and are not spooled, so a
    // slow client cannot flood the spool with background cache reads.
    if allow_spool
        && method != Method::GET
        && (resp.status == 429 || resp.status >= 500)
        && spool_request(&state, &user, &method, path, &query, &headers, &body).await
        && is_inbox_path(&user, path)
    {
        return queued_for_delivery();
    }

    if method == Method::GET && resp.status == 200 {
        if let Ok(bytes) = B64.decode(resp.body_b64.as_bytes()) {
            if let Ok(mut actor_json) = String::from_utf8(bytes) {
                if let Some(kind) = collection_kind_from_path(&user, path) {
                    if kind == "outbox" {
                        let base = user_base_url(&state.cfg, &user);
                        let actor_url = format!("{}/users/{user}", base.trim_end_matches('/'));
                        if let Some(normalized) = normalize_outbox_actors(&actor_json, &actor_url) {
                            actor_json = normalized;
                            resp.body_b64 = B64.encode(actor_json.as_bytes());
                        }
                    }
                }
                let db = state.db.clone();
                if path == format!("/users/{user}") {
                    let _ = db.upsert_actor_cache(&user, &actor_json).await;
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&actor_json) {
                        let actor_url = v
                            .get("id")
                            .and_then(|id| id.as_str())
                            .unwrap_or("")
                            .to_string();
                        let meili_raw_id = if actor_url.is_empty() {
                            format!("user:{user}")
                        } else {
                            actor_url.clone()
                        };
                        let doc = MeiliUserDoc {
                            id: meili_doc_id(&meili_raw_id),
                            username: user.clone(),
                            actor_url,
                            actor_json: Some(actor_json.clone()),
                            updated_at_ms: now_ms(),
                        };
                        state.meili_index_user(doc);
                    }
                } else if let Some(kind) = collection_kind_from_path(&user, path).filter(|_| {
                    !note_visibility::request_is_authenticated(&headers)
                        && !query.contains("cursor=")
                }) {
                    // A signed answer can hold followers-only posts, while this copy is
                    // served to anyone when the user is offline. Later pages would replace
                    // the newest posts with older ones.
                    let copy = if kind == "outbox" {
                        note_visibility::public_outbox(&actor_json)
                    } else {
                        Some(actor_json)
                    };
                    if let Some(copy) = copy {
                        let _ = db.upsert_collection_cache(&user, kind, &copy).await;
                    }
                    if kind == "outbox" {
                        if let Ok(page) = serde_json::from_slice(
                            &B64.decode(resp.body_b64.as_bytes()).unwrap_or_default(),
                        ) {
                            note_visibility::OutboxScan::default()
                                .index_page(&state, &user, &page)
                                .await;
                        }
                    }
                }
            }
        }
    }

    build_response(resp)
}

/// Pseudo-headers that mark a spooled row as end-to-end encrypted. The relay stores only
/// ciphertext and forwards it as an envelope; the private key never leaves the user's core.
pub(super) const SPOOL_ENC_HEADER: &str = "x-fedi3-spool-enc";

/// Bodies stored for a core that predates the hybrid key. Read by every core.
pub(super) const SPOOL_ENC_ALG_RSA: &str = "aes256gcm+rsa-oaep-sha256";

/// Bodies sealed to the hybrid post-quantum key of the account (X25519 + ML-KEM-768).
pub(super) const SPOOL_ENC_ALG: &str = "aes256gcm+x-wing-768";

/// Names the use of the hybrid key, so a sealed body fits nothing else.
pub(super) const SPOOL_PURPOSE: &[u8] = b"fedi3-spool/v2";

pub(super) const SPOOL_ENC_KEY: &str = "x-fedi3-spool-key";

pub(super) const SPOOL_ENC_NONCE: &str = "x-fedi3-spool-nonce";

pub(super) const SPOOL_ENC_LEN: &str = "x-fedi3-spool-len";

pub(super) fn user_public_key_pem(actor_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    let pem = v
        .get("publicKey")
        .and_then(|k| k.get("publicKeyPem"))
        .and_then(|p| p.as_str())?;
    let pem = pem.trim();
    if pem.is_empty() {
        None
    } else {
        Some(pem.to_string())
    }
}

/// The key a body is stored under until the device of the user takes it.
pub(super) enum SpoolKey {
    /// Published by cores from 1.0 on. A recording of the spool stays closed to a
    /// quantum computer.
    Hybrid(Vec<u8>),
    /// The account key, for cores that publish nothing else.
    Rsa(String),
}

impl SpoolKey {
    pub(super) fn of_actor(actor_json: &str) -> Option<Self> {
        let actor: serde_json::Value = serde_json::from_str(actor_json).ok()?;
        match fedi3_protocol::hybrid::actor_public_key(&actor) {
            Some(public) => Some(Self::Hybrid(public)),
            None => user_public_key_pem(actor_json).map(Self::Rsa),
        }
    }
}

pub(super) struct SpoolBody {
    pub(super) alg: &'static str,
    pub(super) ciphertext: Vec<u8>,
    pub(super) key_b64: String,
    pub(super) nonce_b64: String,
}

/// AES-256-GCM for the body, under a one-time key that only the device can recover.
pub(super) fn encrypt_spool_body(key: &SpoolKey, plaintext: &[u8]) -> Option<SpoolBody> {
    match key {
        SpoolKey::Hybrid(public) => {
            let sealed =
                fedi3_protocol::hybrid::seal(public, SPOOL_PURPOSE, &[], plaintext).ok()?;
            Some(SpoolBody {
                alg: SPOOL_ENC_ALG,
                ciphertext: sealed.ciphertext,
                key_b64: B64.encode(sealed.kem_ciphertext),
                nonce_b64: B64.encode(sealed.nonce),
            })
        }
        SpoolKey::Rsa(pub_pem) => {
            use aes_gcm::aead::Aead;
            use rand::Rng;
            let mut key = [0u8; 32];
            let mut nonce = [0u8; 12];
            rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut key);
            rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut nonce);
            let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
            let ciphertext = cipher.encrypt(&Nonce::from(nonce), plaintext).ok()?;
            let wrapped = fedi3_protocol::crypto::rsa_oaep_encrypt(pub_pem, &key).ok()?;
            Some(SpoolBody {
                alg: SPOOL_ENC_ALG_RSA,
                ciphertext,
                key_b64: B64.encode(wrapped),
                nonce_b64: B64.encode(nonce),
            })
        }
    }
}

/// Whether `path` is an ActivityPub inbox, where accepting an activity for later delivery
/// is a complete answer.
fn is_inbox_path(user: &str, path: &str) -> bool {
    path == "/inbox"
        || path
            .strip_prefix("/users/")
            .and_then(|rest| rest.strip_suffix("/inbox"))
            == Some(user)
}

/// The relay keeps the activity until the device takes it. Any other answer would make the
/// sender repeat it, and every repetition would be stored and delivered again.
fn queued_for_delivery() -> Response {
    (StatusCode::ACCEPTED, "queued for delivery").into_response()
}

/// Queue a request for delivery on the next tunnel reconnect (spool).
/// Returns false when spooling itself failed.
pub(super) async fn spool_request(
    state: &AppState,
    user: &str,
    method: &Method,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
) -> bool {
    if body.len() > fedi3_protocol::MAX_SPOOLED_BODY_BYTES {
        warn!(%user, bytes = body.len(), "request too large for the spool");
        return false;
    }
    let actor_json = {
        let db = state.db.clone();
        db.get_actor_cache(user).await.ok().flatten()
    };
    let mut stored_headers = headers_to_vec(headers);
    let stored_body = match actor_json
        .as_deref()
        .and_then(SpoolKey::of_actor)
        .and_then(|key| encrypt_spool_body(&key, body))
    {
        Some(sealed) => {
            stored_headers.push((SPOOL_ENC_HEADER.to_string(), sealed.alg.to_string()));
            stored_headers.push((SPOOL_ENC_KEY.to_string(), sealed.key_b64));
            stored_headers.push((SPOOL_ENC_NONCE.to_string(), sealed.nonce_b64));
            stored_headers.push((SPOOL_ENC_LEN.to_string(), body.len().to_string()));
            B64.encode(sealed.ciphertext)
        }
        None => B64.encode(body),
    };
    let db = state.db.clone();
    let queued = db
        .enqueue_spool(
            &state.cfg,
            user,
            method.as_str(),
            path,
            query,
            &stored_headers,
            &stored_body,
            body.len() as i64,
        )
        .await
        .is_ok();
    let counter = if queued {
        &SPOOL_QUEUED
    } else {
        &SPOOL_REFUSED
    };
    counter.fetch_add(1, Ordering::Relaxed);
    if queued {
        receipts::spooled(state, user, method, path, query, body, headers).await;
        push::notify_spooled(state, user);
    }
    queued
}

fn activity_answer(body: String) -> Response {
    (
        StatusCode::OK,
        [("Content-Type", "application/activity+json; charset=utf-8")],
        body,
    )
        .into_response()
}

/// What the relay can say in the place of a user whose device is not connected. `None`
/// when it has no copy.
async fn offline_answer(
    state: &AppState,
    user: &str,
    path: &str,
    query: &str,
    headers: &HeaderMap,
) -> Option<Response> {
    let is_actor = path == format!("/users/{user}");
    let kind = collection_kind_from_path(user, path);
    if is_actor || kind.is_some() {
        if let Ok(Some((moved_to, _moved_at_ms))) = state.db.get_user_move(user).await {
            if !is_actor {
                // For collections, redirect to the new actor URL + same suffix.
                let suffix = path.strip_prefix(&format!("/users/{user}")).unwrap_or("");
                let location = format!("{}{}", moved_to.trim_end_matches('/'), suffix);
                return Some(
                    (StatusCode::PERMANENT_REDIRECT, [("Location", location)], "").into_response(),
                );
            }
            if !wants_activity_json(headers) {
                return Some(
                    (StatusCode::PERMANENT_REDIRECT, [("Location", moved_to)], "").into_response(),
                );
            }
            // Prefer serving a movedTo stub actor so legacy servers can pick up the migration.
            let patched = match state.db.get_actor_cache(user).await {
                Ok(Some(actor_json)) => patch_actor_with_moved_to(&actor_json, &moved_to),
                _ => None,
            };
            return Some(activity_answer(patched.unwrap_or_else(|| {
                moved_actor_stub_json(&state.cfg, headers, user, &moved_to)
            })));
        }
    }
    if let Some(kind) = kind {
        return Some(activity_answer(
            match state.db.get_collection_cache(user, kind).await {
                Ok(Some(json)) if kind == "outbox" => {
                    visible_cached_outbox(state, user, json).await
                }
                Ok(Some(json)) => json,
                _ => collection_stub_json(user, kind, headers),
            },
        ));
    }
    // Every core publishes these two empty. Servers read them with the profile.
    if let Some(kind) = ["collections/featured", "collections/featuredTags"]
        .into_iter()
        .find(|kind| path == format!("/users/{user}/{kind}"))
    {
        let id = format!("{}/users/{user}/{kind}", user_base_url(&state.cfg, user));
        let mut answer = serde_json::json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": id,
            "type": "OrderedCollection",
            "totalItems": 0,
            "orderedItems": [],
        });
        if query.contains("page=") {
            answer["id"] = format!("{id}?page=true").into();
            answer["type"] = "OrderedCollectionPage".into();
            answer["partOf"] = id.into();
        }
        return Some(activity_answer(answer.to_string()));
    }
    copy_of_single_document(state, user, path).await
}

/// The copy of a profile or of a public post, which stands on its own. Unlike a page of a
/// collection, nobody can take it for the whole of something.
async fn copy_of_single_document(state: &AppState, user: &str, path: &str) -> Option<Response> {
    if path == format!("/users/{user}") {
        let actor_json = state.db.get_actor_cache(user).await.ok()??;
        return Some(activity_answer(actor_json));
    }
    note_visibility::public_copy(state, user, path)
        .await
        .map(activity_answer)
}

/// Failure path for a forward: spool the request so it is retried after the
/// user reconnects (H-11 / C4). The sender of a queued activity gets 202; every other
/// caller gets the failure, because it waits for an answer the relay does not have.
#[allow(clippy::too_many_arguments)]
pub(super) async fn forward_failure(
    state: &AppState,
    user: &str,
    method: &Method,
    path: &str,
    query: &str,
    headers: &HeaderMap,
    body: &Bytes,
    status: StatusCode,
    reason: &'static str,
    allow_spool: bool,
) -> Response {
    if allow_spool
        && *method != Method::GET
        && spool_request(state, user, method, path, query, headers, body).await
        && is_inbox_path(user, path)
    {
        return queued_for_delivery();
    }
    // A device that is suspended or busy still looks connected: its public posts are here.
    if *method == Method::GET {
        if let Some(copy) = copy_of_single_document(state, user, path).await {
            return copy;
        }
    }
    (status, reason).into_response()
}

pub(super) fn collection_kind_from_path<'a>(user: &str, path: &'a str) -> Option<&'a str> {
    if path == format!("/users/{user}/outbox") {
        return Some("outbox");
    }
    if path == format!("/users/{user}/followers") {
        return Some("followers");
    }
    if path == format!("/users/{user}/following") {
        return Some("following");
    }
    None
}

pub(super) fn collection_stub_json(user: &str, kind: &str, headers: &HeaderMap) -> String {
    let host = host_only(headers);
    let scheme = scheme_from_headers(headers);
    let id = format!("{scheme}://{host}/users/{user}/{kind}");
    serde_json::json!({
      "@context": "https://www.w3.org/ns/activitystreams",
      "id": id,
      "type": "OrderedCollection",
      "totalItems": 0,
      "first": format!("{id}?page=true")
    })
    .to_string()
}

pub(super) fn wants_activity_json(headers: &HeaderMap) -> bool {
    let accept = headers
        .get("Accept")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let accept = accept.to_ascii_lowercase();
    accept.contains("application/activity+json")
        || accept.contains("application/ld+json")
        || accept.contains("application/json")
        || accept.contains("*/*")
        || accept.is_empty()
}

pub(super) fn moved_actor_stub_json(
    cfg: &RelayConfig,
    headers: &HeaderMap,
    user: &str,
    moved_to_actor: &str,
) -> String {
    let (scheme, host) = origin_for_links_with_cfg(cfg, headers);
    let id = format!("{scheme}://{host}/users/{user}");
    let inbox = format!("{scheme}://{host}/inbox");
    serde_json::json!({
      "@context": [
        "https://www.w3.org/ns/activitystreams",
        "https://w3id.org/security/v1"
      ],
      "id": id,
      "type": "Person",
      "preferredUsername": user,
      "inbox": inbox,
      "movedTo": moved_to_actor,
      "alsoKnownAs": [moved_to_actor],
    })
    .to_string()
}

pub(super) fn patch_actor_with_moved_to(actor_json: &str, moved_to_actor: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    if !v.is_object() {
        return None;
    }
    v["movedTo"] = serde_json::Value::String(moved_to_actor.to_string());
    let aka = v.get_mut("alsoKnownAs");
    match aka {
        Some(serde_json::Value::Array(arr)) => {
            if !arr.iter().any(|x| x.as_str() == Some(moved_to_actor)) {
                arr.push(serde_json::Value::String(moved_to_actor.to_string()));
            }
        }
        Some(_) => {
            v["alsoKnownAs"] = serde_json::Value::Array(vec![serde_json::Value::String(
                moved_to_actor.to_string(),
            )]);
        }
        None => {
            v["alsoKnownAs"] = serde_json::Value::Array(vec![serde_json::Value::String(
                moved_to_actor.to_string(),
            )]);
        }
    }
    serde_json::to_string(&v).ok()
}

#[cfg(test)]
pub(super) async fn flush_spool_for_user(state: AppState, user: String) {
    spool_delivery::flush(state, user).await;
}

/// What anyone may read of the outbox copy kept for when the user is offline.
pub(super) async fn visible_cached_outbox(state: &AppState, user: &str, json: String) -> String {
    let base = user_base_url(&state.cfg, user);
    let actor_url = format!("{}/users/{user}", base.trim_end_matches('/'));
    let visible = filter_expired_outbox(normalize_outbox_actors(&json, &actor_url).unwrap_or(json));
    note_visibility::without_deleted_items(state, visible).await
}

/// Migrated accounts can keep activities authored by their previous actor URL
/// in the outbox. The relay serves the current actor, so rewrite authorship
/// before caching and forwarding to classic instances.
pub(super) fn normalize_outbox_actors(json: &str, actor_url: &str) -> Option<String> {
    fn rewrite(activity: &mut serde_json::Value, actor_url: &str) {
        if !activity.is_object() {
            return;
        }
        let ty = activity.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if ty != "Create" && ty != "Announce" {
            return;
        }
        activity["actor"] = serde_json::Value::String(actor_url.to_string());
        if let Some(obj) = activity.get_mut("object") {
            if obj.is_object() {
                obj["attributedTo"] = serde_json::Value::String(actor_url.to_string());
            }
        }
    }

    let mut value: serde_json::Value = serde_json::from_str(json).ok()?;
    if let Some(items) = value.get_mut("orderedItems").and_then(|v| v.as_array_mut()) {
        for item in items {
            rewrite(item, actor_url);
        }
    }
    serde_json::to_string(&value).ok()
}

pub(super) fn build_response(resp: RelayHttpResponse) -> Response {
    let status = StatusCode::from_u16(resp.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut headers = HeaderMap::new();
    for (k, v) in resp.headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&v),
        ) {
            if user_response_header_allowed(&name) {
                headers.append(name, value);
            }
        }
    }
    isolate_user_content(&mut headers);
    let body = B64.decode(resp.body_b64.as_bytes()).unwrap_or_default();
    (status, headers, body).into_response()
}

pub(super) fn headers_to_vec(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|vs| (k.to_string(), vs.to_string())))
        .collect()
}

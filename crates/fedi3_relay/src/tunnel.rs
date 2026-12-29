/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! WebSocket tunnels that connect the users' devices.
use super::*;

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct PeerHello {
    pub(super) username: String,
    pub(super) actor: String,
    #[allow(dead_code)]
    pub(super) core_version: String,
    pub(super) p2p: Option<PeerHelloP2p>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub(super) struct PeerHelloP2p {
    pub(super) peer_id: Option<String>,
    #[allow(dead_code)]
    pub(super) addrs: Option<Vec<String>>,
}

#[derive(Clone)]
pub(super) struct PeerSession {
    pub(super) actor_url: String,
    pub(super) peer_id: String,
    pub(super) last_seen_ms: i64,
}

pub(super) const PEER_ONLINE_TTL_MS: i64 = 150_000;

pub(super) fn online_peer_sessions(
    sessions: &HashMap<u64, PeerSession>,
    now: i64,
) -> std::collections::HashSet<(String, String)> {
    sessions
        .values()
        .filter(|s| now.saturating_sub(s.last_seen_ms) <= PEER_ONLINE_TTL_MS)
        .map(|s| (s.actor_url.clone(), s.peer_id.clone()))
        .collect()
}

#[cfg(test)]
mod peer_session_tests {
    use super::*;
    #[test]
    fn online_state_is_per_device_and_expires_without_heartbeats() {
        let actor = "https://relay.example/users/alice".to_string();
        let mut sessions = HashMap::new();
        sessions.insert(
            1,
            PeerSession {
                actor_url: actor.clone(),
                peer_id: "old-phone".into(),
                last_seen_ms: 1,
            },
        );
        sessions.insert(
            2,
            PeerSession {
                actor_url: actor.clone(),
                peer_id: "new-phone".into(),
                last_seen_ms: 200_000,
            },
        );
        sessions.insert(
            3,
            PeerSession {
                actor_url: actor.clone(),
                peer_id: "desktop".into(),
                last_seen_ms: 200_000,
            },
        );
        let online = online_peer_sessions(&sessions, 200_001);
        assert!(!online.contains(&(actor.clone(), "old-phone".into())));
        assert!(online.contains(&(actor.clone(), "new-phone".into())));
        assert!(online.contains(&(actor.clone(), "desktop".into())));
        assert!(!online.contains(&("https://else.example/users/alice".into(), "desktop".into())));
        sessions.remove(&2);
        assert!(!online_peer_sessions(&sessions, 200_002).contains(&(actor, "new-phone".into())));
    }
}

#[derive(Clone)]
pub(super) struct TunnelHandle {
    pub(super) tx: mpsc::Sender<TunnelRequest>,
    pub(super) conn_id: u64,
    pub(super) inflight: Arc<RwLock<HashMap<String, oneshot::Sender<RelayHttpResponse>>>>,
}

#[derive(Clone)]
pub(super) struct RegisteredTunnel {
    pub(super) user: String,
    pub(super) handle: TunnelHandle,
    pub(super) closed: CancellationToken,
}

pub(super) struct TunnelRequest {
    pub(super) id: String,
    pub(super) req: RelayHttpRequest,
    pub(super) resp_tx: oneshot::Sender<RelayHttpResponse>,
}

#[derive(Debug, Deserialize)]
pub(super) struct TunnelQuery {
    pub(super) token: Option<String>,
}

pub(super) async fn get_user_semaphore(state: &AppState, user: &str) -> Arc<Semaphore> {
    if let Some(sem) = state.inflight_per_user.read().await.get(user).cloned() {
        return sem;
    }
    let mut map = state.inflight_per_user.write().await;
    map.entry(user.to_string())
        .or_insert_with(|| Arc::new(Semaphore::new(state.cfg.max_inflight_per_user)))
        .clone()
}

pub(super) async fn tunnel_ws(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    Query(q): Query<TunnelQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    // Prefer Authorization: Bearer over the legacy query-string token so the
    // long-lived credential does not end up in proxy access logs (H-16).
    let token = bearer_token(&headers).or(q.token);
    // Order connections before upgrade/authentication can complete out of order.
    let conn_id = TUNNEL_CONN_ID.fetch_add(1, Ordering::Relaxed);
    ws.on_upgrade(move |socket| handle_tunnel(state, peer, user, token, headers, socket, conn_id))
}

pub(super) async fn install_tunnel(state: &AppState, user: String, tunnel: TunnelHandle) -> bool {
    // Keep this lock order for registration, disconnect and credential revocation.
    let mut connections = state.tunnel_connections.write().await;
    let mut tunnels = state.tunnels.write().await;
    if tunnels
        .get(&user)
        .is_some_and(|current| current.conn_id > tunnel.conn_id)
    {
        return false;
    }
    connections.insert(
        tunnel.conn_id,
        RegisteredTunnel {
            user: user.clone(),
            handle: tunnel.clone(),
            closed: CancellationToken::new(),
        },
    );
    tunnels.insert(user, tunnel);
    true
}

pub(super) async fn remove_tunnel(state: &AppState, user: &str, conn_id: u64) {
    let changed = {
        let mut connections = state.tunnel_connections.write().await;
        connections.remove(&conn_id);
        let mut tunnels = state.tunnels.write().await;
        if tunnels.get(user).map(|t| t.conn_id) != Some(conn_id) {
            false
        } else {
            let survivor = connections
                .values()
                .filter(|t| t.user == user && !t.closed.is_cancelled() && !t.handle.tx.is_closed())
                .max_by_key(|t| t.handle.conn_id)
                .map(|t| t.handle.clone());
            if let Some(survivor) = survivor {
                tunnels.insert(user.to_owned(), survivor);
            } else {
                tunnels.remove(user);
            }
            true
        }
    };
    if changed {
        state.peer_hello.write().await.remove(user);
    }
}

pub(super) async fn disconnect_user_tunnels(state: &AppState, user: &str) {
    {
        let mut connections = state.tunnel_connections.write().await;
        let mut tunnels = state.tunnels.write().await;
        connections.retain(|_, t| {
            if t.user == user {
                t.closed.cancel();
                false
            } else {
                true
            }
        });
        tunnels.remove(user);
    }
    state.peer_hello.write().await.remove(user);
}

/// A core pings at least once a minute, also while its device sleeps.
pub(super) const TUNNEL_SILENCE_LIMIT: Duration = Duration::from_secs(200);

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_tunnel(
    state: AppState,
    peer: SocketAddr,
    user: String,
    token: Option<String>,
    headers: HeaderMap,
    mut socket: WebSocket,
    conn_id: u64,
) {
    if state.shutdown.is_cancelled() {
        return;
    }
    let token = match token {
        Some(t) if !t.is_empty() => t,
        _ => {
            error!(%user, "tunnel rejected: missing token");
            return;
        }
    };
    if token.len() < 16 {
        error!(%user, "tunnel rejected: token too short");
        return;
    }
    // The tunnel is the only path that registers self-service users, so it must
    // apply the same username rules as every other handler (H-29 / RT-03).
    if !is_valid_username(&user) {
        error!(%user, "tunnel rejected: invalid username");
        return;
    }

    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "tunnel",
            state.cfg.rate_limit_tunnel_per_min,
        )
        .await
    {
        error!(%user, "tunnel rejected: rate limited");
        return;
    }

    // Auth / registration
    let db = state.db.clone();
    match db.verify_or_register(&state.cfg, &user, &token).await {
        Ok(()) => {}
        Err(e) => {
            error!(%user, "tunnel rejected: {e}");
            return;
        }
    }
    drop(db);

    let encoded = headers
        .get("X-Fedi3-Account-Proof")
        .and_then(|v| v.to_str().ok());
    let proof = encoded
        .filter(|s| s.len() < 16384)
        .and_then(|s| B64.decode(s).ok())
        .and_then(|b| serde_json::from_slice::<fedi3_protocol::account_sync::TunnelProof>(&b).ok());
    if let Some(proof) = proof {
        let nonce = headers
            .get("Sec-WebSocket-Key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let valid = proof.user == user
            && proof.nonce == nonce
            && proof.timestamp.abs_diff(now_ms()) <= 120_000
            && proof
                .signature_b64
                .as_ref()
                .and_then(|s| B64.decode(s).ok())
                .is_some_and(|sig| {
                    fedi3_protocol::crypto::rsa_verify_sha256(
                        &proof.public_key_pem,
                        &proof.signing_bytes().unwrap_or_default(),
                        &sig,
                    )
                    .is_ok()
                });
        if !valid {
            warn!(%user,"tunnel identity proof invalid");
            return;
        }
        let check_user = user.clone();
        if state
            .db
            .run(move |db| {
                db.bind_account_key(&check_user, &proof.actor, &proof.public_key_pem)?;
                db.claim_account_nonce(&check_user, &proof.nonce)
            })
            .await
            .is_err()
        {
            warn!(%user,"tunnel identity mismatch or replay");
            return;
        }
    } else {
        let check_user = user.clone();
        if let Ok(Some((actor, pem))) = state.db.run(move |db| db.account_key(&check_user)).await {
            if std::env::var("FEDI3_RELAY_ALLOW_LEGACY_TUNNELS")
                .ok()
                .as_deref()
                != Some("true")
            {
                let nonce = receipts::random_nonce();
                let id = format!("account-key-proof-{nonce}");
                let path = "/_fedi3/account/key-proof";
                let request = RelayHttpRequest {
                    id: id.clone(),
                    method: "POST".into(),
                    path: path.into(),
                    query: String::new(),
                    headers: vec![(
                        fedi3_protocol::receipts::FORWARD_NONCE_HEADER.into(),
                        nonce.clone(),
                    )],
                    body_b64: String::new(),
                };
                if socket
                    .send(Message::Text(
                        serde_json::to_string(&request).unwrap().into(),
                    ))
                    .await
                    .is_err()
                {
                    return;
                }
                let response = tokio::time::timeout(Duration::from_secs(10), async {
                    loop {
                        match socket.recv().await {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(response) =
                                    serde_json::from_str::<RelayHttpResponse>(&text)
                                {
                                    if response.id == id {
                                        return Some(response);
                                    }
                                }
                            }
                            Some(Ok(Message::Ping(bytes))) => {
                                let _ = socket.send(Message::Pong(bytes)).await;
                            }
                            Some(Ok(_)) => {}
                            _ => return None,
                        }
                    }
                })
                .await
                .ok()
                .flatten();
                let valid = response.is_some_and(|r| {
                    let encoded = r
                        .headers
                        .iter()
                        .find(|(name, _)| {
                            name.eq_ignore_ascii_case(fedi3_protocol::receipts::CORE_ACK_HEADER)
                        })
                        .map(|(_, v)| v);
                    let body = B64.decode(r.body_b64).unwrap_or_default();
                    encoded.is_some_and(|ack| {
                        receipts::checked_core_ack(
                            ack,
                            &pem,
                            &actor,
                            &fedi3_protocol::receipts::request_digest(
                                "POST", path, "", &nonce, b"",
                            ),
                            r.status,
                            &body,
                        )
                        .is_ok()
                    })
                });
                if !valid {
                    warn!(%user,"tunnel identity could not be verified; existing connection preserved");
                    return;
                }
            }
        }
    }

    info!(%user, "tunnel connected");

    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::channel::<TunnelRequest>(64);
    let tx_for_hello = tx.clone();
    // The routing map selects a public forward target, while each paired
    // device retains its authenticated socket and independent liveness.
    let connection_lifetime = tx.clone();

    // A connection id makes the disconnect cleanup safe under reconnects: the
    // old socket must not remove the new tunnel entry (H-30 / RT-04).
    let inflight: Arc<RwLock<HashMap<String, oneshot::Sender<RelayHttpResponse>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    if !install_tunnel(
        &state,
        user.clone(),
        TunnelHandle {
            tx,
            conn_id,
            inflight: inflight.clone(),
        },
    )
    .await
    {
        return; // A newer authenticated connection already owns this account.
    }

    let Some(session_closed) = state
        .tunnel_connections
        .read()
        .await
        .get(&conn_id)
        .map(|t| t.closed.clone())
    else {
        return;
    };
    let hello_closed = session_closed.clone();
    // Fetch peer hello (best-effort) and store it for telemetry/online peer id.
    let hello_state = state.clone();
    let hello_user = user.clone();
    tokio::spawn(async move {
        if let Ok(Some(hello)) = fetch_peer_hello(&hello_state, &hello_user, tx_for_hello).await {
            if let Some(p) = hello.p2p.as_ref().and_then(|p| p.peer_id.clone()) {
                let db = hello_state.db.clone();
                let _ = db.upsert_peer_seen(&p).await;
                let actor_url = hello.actor.trim().to_string();
                if !actor_url.is_empty() && hello.username == hello_user {
                    let mut sessions = hello_state.peer_sessions.write().await;
                    if !hello_closed.is_cancelled() {
                        sessions.insert(
                            conn_id,
                            PeerSession {
                                actor_url: actor_url.clone(),
                                peer_id: p.clone(),
                                last_seen_ms: now_ms(),
                            },
                        );
                    }
                    drop(sessions);
                    let _ = db
                        .upsert_peer_directory(&p, &hello.username, &actor_url)
                        .await;
                    let stub = actor_stub_from_actor_url(
                        &hello.username,
                        &actor_url,
                        &user_base_template(&hello_state.cfg),
                    );
                    let doc = MeiliUserDoc {
                        id: meili_doc_id(&actor_url),
                        username: hello.username.clone(),
                        actor_url: actor_url.clone(),
                        actor_json: Some(serde_json::to_string(&stub).unwrap_or_default()),
                        updated_at_ms: now_ms(),
                    };
                    hello_state.meili_index_user(doc);
                }
            }
            hello_state
                .peer_hello
                .write()
                .await
                .insert(hello_user, hello);
        }
    });

    let cache_state = state.clone();
    let cache_user = user.clone();
    tokio::spawn(async move {
        let _ = ensure_user_cached(&cache_state, &cache_user).await;
        let _ = outbox_index::index_user(&cache_state, &cache_user).await;
    });

    spool_pull::register(&state, &user, conn_id, &headers).await;

    let inflight_writer = inflight.clone();
    let user_writer = user.clone();
    let mut writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            // The caller gave up while the request was in the queue, and it may already be
            // in the spool: sending it now would deliver it twice.
            if msg.resp_tx.is_closed() {
                continue;
            }
            let json = match serde_json::to_string(&msg.req) {
                Ok(v) => v,
                Err(e) => {
                    error!(%user_writer, "serialize request failed: {e}");
                    continue;
                }
            };
            {
                let mut inflight = inflight_writer.write().await;
                // Callers that stopped waiting without removing their entry.
                inflight.retain(|_, waiting| !waiting.is_closed());
                inflight.insert(msg.id, msg.resp_tx);
            }
            if ws_tx.send(Message::Text(json.into())).await.is_err() {
                break;
            }
        }
    });

    let reader_sessions = state.peer_sessions.clone();
    let inflight_reader = inflight.clone();
    let user_reader = user.clone();
    let service_shutdown = state.shutdown.clone();
    let mut reader = tokio::spawn(async move {
        let mut drain_deadline = None;
        let mut silent_since = tokio::time::Instant::now();
        loop {
            let next = tokio::select! {
                _ = service_shutdown.cancelled(), if drain_deadline.is_none() => {
                    drain_deadline = Some(tokio::time::Instant::now() + Duration::from_secs(5));
                    continue;
                },
                _ = tokio::time::sleep(Duration::from_millis(20)), if drain_deadline.is_some() => {
                    if inflight_reader.read().await.is_empty()
                        || tokio::time::Instant::now() >= drain_deadline.unwrap() { break; }
                    continue;
                },
                next = ws_rx.next() => next,
                // The network of a phone can vanish without closing the socket.
                // Requests must not keep going to it: they belong in the spool.
                _ = tokio::time::sleep_until(silent_since + TUNNEL_SILENCE_LIMIT) => {
                    info!(user = %user_reader, "tunnel silent; closing it");
                    break;
                }
            };
            silent_since = tokio::time::Instant::now();
            let Some(Ok(msg)) = next else {
                break;
            };
            if let Some(session) = reader_sessions.write().await.get_mut(&conn_id) {
                session.last_seen_ms = now_ms();
            }
            let Message::Text(text) = msg else { continue };
            let resp: RelayHttpResponse = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    error!(%user_reader, "deserialize response failed: {e}");
                    continue;
                }
            };
            let tx = inflight_reader.write().await.remove(&resp.id);
            if let Some(tx) = tx {
                let _ = tx.send(resp);
            }
        }
    });

    tokio::select! {
        _ = &mut writer => { reader.abort(); let _ = reader.await; },
        _ = &mut reader => { writer.abort(); let _ = writer.await; },
        _ = session_closed.cancelled() => { writer.abort(); reader.abort(); let _ = writer.await; let _ = reader.await; },
    }
    drop(connection_lifetime);
    session_closed.cancel();
    state.peer_sessions.write().await.remove(&conn_id);
    // Dropping senders wakes requests whose core did not answer by the deadline.
    inflight.write().await.clear();

    state.spool_sessions.lock().await.remove(&conn_id);
    remove_tunnel(&state, &user, conn_id).await;
    info!(%user, "tunnel disconnected");
}

pub(super) async fn fetch_peer_hello(
    state: &AppState,
    user: &str,
    tunnel_tx: mpsc::Sender<TunnelRequest>,
) -> Result<Option<PeerHello>> {
    let id = format!("{user}-hello-{}", REQ_ID.fetch_add(1, Ordering::Relaxed));
    let req = RelayHttpRequest {
        id: id.clone(),
        method: Method::GET.to_string(),
        path: "/_fedi3/hello".to_string(),
        query: "".to_string(),
        headers: vec![("accept".to_string(), "application/json".to_string())],
        body_b64: "".to_string(),
    };
    let (resp_tx, resp_rx) = oneshot::channel();
    let msg = TunnelRequest {
        id: id.clone(),
        req,
        resp_tx,
    };
    if tunnel_tx.send(msg).await.is_err() {
        return Ok(None);
    }
    let Ok(resp) =
        tokio::time::timeout(Duration::from_secs(state.cfg.tunnel_timeout_secs), resp_rx).await
    else {
        return Ok(None);
    };
    let Ok(resp) = resp else { return Ok(None) };
    if resp.status != 200 {
        return Ok(None);
    }
    let bytes = match B64.decode(resp.body_b64.as_bytes()) {
        Ok(b) => b,
        Err(_) => return Ok(None),
    };
    let hello: PeerHello = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    Ok(Some(hello))
}

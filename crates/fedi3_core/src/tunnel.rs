/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use crate::net_metrics::NetMetrics;
use crate::relay_bridge::handle_relay_http_request;
use axum::body::Body;
use fedi3_protocol::{RelayHttpRequest, RelayHttpResponse};
use futures_util::{SinkExt, StreamExt};
use http::Request;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite;
use tracing::{error, info, warn};

/// Reconnection policy for the relay tunnel. Defaults are production-safe; tests use shorter
/// values via `TunnelOptions`.
#[derive(Clone, Copy, Debug)]
pub struct TunnelOptions {
    pub connect_timeout: std::time::Duration,
    pub pong_timeout: std::time::Duration,
    pub ping_interval: std::time::Duration,
    pub backoff_base: std::time::Duration,
    pub backoff_max: std::time::Duration,
    /// A connection that stayed up at least this long resets the backoff counter.
    pub stable_after: std::time::Duration,
}

impl Default for TunnelOptions {
    fn default() -> Self {
        Self {
            connect_timeout: std::time::Duration::from_secs(10),
            pong_timeout: std::time::Duration::from_secs(30),
            ping_interval: std::time::Duration::from_secs(5),
            backoff_base: std::time::Duration::from_secs(1),
            backoff_max: std::time::Duration::from_secs(30),
            stable_after: std::time::Duration::from_secs(60),
        }
    }
}

pub async fn run_tunnel<C>(
    user: &str,
    relay_ws_url: &str,
    relay_token: &str,
    handler: C,
) -> anyhow::Result<()>
where
    C: Clone
        + Send
        + 'static
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    C::Future: Send + 'static,
{
    let (_tx, rx) = watch::channel(false);
    run_tunnel_with_shutdown(
        user,
        relay_ws_url,
        relay_token,
        handler,
        rx,
        std::sync::Arc::new(NetMetrics::new()),
    )
    .await
}

pub async fn run_tunnel_with_shutdown<C>(
    user: &str,
    relay_ws_url: &str,
    relay_token: &str,
    handler: C,
    shutdown: watch::Receiver<bool>,
    metrics: std::sync::Arc<NetMetrics>,
) -> anyhow::Result<()>
where
    C: Clone
        + Send
        + 'static
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    C::Future: Send + 'static,
{
    run_tunnel_with_options(
        user,
        relay_ws_url,
        relay_token,
        handler,
        shutdown,
        metrics,
        TunnelOptions::default(),
    )
    .await
}

pub async fn run_tunnel_with_options<C>(
    user: &str,
    relay_ws_url: &str,
    relay_token: &str,
    handler: C,
    shutdown: watch::Receiver<bool>,
    metrics: std::sync::Arc<NetMetrics>,
    options: TunnelOptions,
) -> anyhow::Result<()>
where
    C: Clone
        + Send
        + 'static
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    C::Future: Send + 'static,
{
    run_tunnel_with_options_identity(
        user,
        relay_ws_url,
        relay_token,
        handler,
        shutdown,
        metrics,
        options,
        false,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn run_tunnel_with_options_identity<C>(
    user: &str,
    relay_ws_url: &str,
    relay_token: &str,
    handler: C,
    mut shutdown: watch::Receiver<bool>,
    metrics: std::sync::Arc<NetMetrics>,
    options: TunnelOptions,
    sign_identity: bool,
) -> anyhow::Result<()>
where
    C: Clone
        + Send
        + 'static
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    C::Future: Send + 'static,
{
    crate::init_tls_provider();
    use tungstenite::client::IntoClientRequest;
    let url = format!("{relay_ws_url}/tunnel/{user}");

    let mut attempt: u32 = 0;
    loop {
        if *shutdown.borrow() {
            break;
        }

        info!(%url, attempt, "connecting tunnel");
        let mut request = url.as_str().into_client_request()?;
        request
            .headers_mut()
            .insert("Authorization", format!("Bearer {relay_token}").parse()?);
        // The core signs a fresh connection nonce using the account identity.
        // Generic/mock handlers can omit the proof; production relays reject
        // such legacy connections once an account key has been pinned.
        use base64::Engine as _;
        use tower::ServiceExt;
        // tungstenite generates a fresh random key for every handshake. It is the
        // nonce of the proof too, so it stays a valid RFC 6455 key that strict
        // proxies accept.
        let nonce = request
            .headers()
            .get("Sec-WebSocket-Key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let proof_request = Request::builder()
            .method("POST")
            .uri("/_fedi3/account/proof")
            .body(Body::from(serde_json::to_vec(
                &serde_json::json!({"nonce":nonce}),
            )?))?;
        if sign_identity {
            // A slow core (busy database at start) must not end the tunnel task:
            // without a proof the relay asks for one over the open connection.
            let response = tokio::time::timeout(
                options.connect_timeout,
                handler.clone().oneshot(proof_request),
            )
            .await;
            match response {
                Ok(Ok(response)) if response.status().is_success() => {
                    if let Ok(bytes) = axum::body::to_bytes(response.into_body(), 16384).await {
                        if serde_json::from_slice::<fedi3_protocol::account_sync::TunnelProof>(
                            &bytes,
                        )
                        .is_ok()
                        {
                            request.headers_mut().insert(
                                "X-Fedi3-Account-Proof",
                                base64::engine::general_purpose::STANDARD
                                    .encode(bytes)
                                    .parse()?,
                            );
                        }
                    }
                }
                Ok(Ok(_)) => {}
                Ok(Err(never)) => match never {},
                Err(_) => warn!("tunnel identity proof timed out; connecting without it"),
            }
        }
        request
            .headers_mut()
            .insert("X-Fedi3-Spool-Envelope", "2".parse()?);
        let connect = tokio::time::timeout(
            options.connect_timeout,
            tokio_tungstenite::connect_async(request),
        )
        .await;
        let connected_at = std::time::Instant::now();
        match connect {
            Err(_) => {
                metrics.set_relay_error("tunnel connect timeout".to_string());
                warn!(
                    "tunnel connect timed out after {:?}",
                    options.connect_timeout
                );
            }
            Ok(Err(e)) => {
                metrics.set_relay_error(e.to_string());
                warn!("tunnel connect failed: {e}");
            }
            Ok(Ok((ws, _))) => {
                metrics.set_relay_connected(true);
                info!("tunnel connected");
                let pull =
                    spawn_spool_pull(relay_ws_url, user, relay_token, &nonce, shutdown.clone());
                let reason = run_connection(
                    ws,
                    &mut shutdown,
                    handler.clone(),
                    metrics.clone(),
                    &options,
                )
                .await;
                pull.abort();
                metrics.set_relay_connected(false);

                if *shutdown.borrow() {
                    break;
                }
                match reason {
                    Ok(()) => {
                        // Connection closed cleanly by the relay: reconnect after backoff.
                        metrics.set_relay_error("relay closed the tunnel".to_string());
                        warn!("relay closed the tunnel; reconnecting");
                    }
                    Err(e) => {
                        metrics.set_relay_error(e.to_string());
                        warn!("tunnel connection lost: {e}");
                    }
                }

                // Reset the backoff only after a connection that stayed up long enough.
                if connected_at.elapsed() >= options.stable_after {
                    attempt = 0;
                }
            }
        }

        attempt = attempt.saturating_add(1);
        let delay = backoff_delay(attempt, &options);
        info!("tunnel reconnect in {:?}", delay);
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            // Opening the app is the moment the user is waiting for the network.
            _ = foregrounded() => attempt = 0,
            _ = shutdown.changed() => {
                if *shutdown.borrow() { break; }
            }
        }
    }

    metrics.set_relay_connected(false);
    Ok(())
}

/// Completes when the app returns to the foreground.
async fn foregrounded() {
    loop {
        crate::power::changed().await;
        if crate::power::is_foreground() {
            return;
        }
    }
}

/// Outbound websocket frames produced by the tunnel.
enum TunnelOut {
    Text(String),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close,
}

/// Longest time a single frame may take to leave the device.
const WRITE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
/// Longest time a request may occupy one of the parallel slots. The relay stopped waiting
/// long before; without a limit a few stuck requests would block the tunnel until restart.
const HANDLER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
/// How fast the relay must answer the ping sent when the app is reopened. The
/// network often changed meanwhile and the old socket is silently dead.
const RESUME_PONG_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

async fn run_connection<S>(
    ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    shutdown: &mut watch::Receiver<bool>,
    handler: S,
    metrics: std::sync::Arc<NetMetrics>,
    options: &TunnelOptions,
) -> anyhow::Result<()>
where
    S: tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        > + Clone
        + Send
        + 'static,
    S::Future: Send + 'static,
{
    let (mut ws_tx, mut ws_rx) = ws.split();
    // All writes go through a single writer task: requests are handled concurrently (a nested
    // federation fetch must never block the tunnel read loop, otherwise two peers fetching each
    // other's keys deadlock until the relay timeout), while the websocket sink stays single-owner.
    let (out_tx, mut out_rx) = tokio::sync::mpsc::channel::<TunnelOut>(128);
    // Set while a frame is being written: a ping queued behind a large media
    // response on a slow uplink cannot be answered yet.
    let writing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writing_flag = writing.clone();
    let mut writer = tokio::spawn(async move {
        while let Some(out) = out_rx.recv().await {
            let msg = match out {
                TunnelOut::Text(t) => tungstenite::Message::Text(t.into()),
                TunnelOut::Ping(p) => tungstenite::Message::Ping(p.into()),
                TunnelOut::Pong(p) => tungstenite::Message::Pong(p.into()),
                TunnelOut::Close => tungstenite::Message::Close(None),
            };
            // On a dead link the socket buffer fills up and a write never ends.
            writing_flag.store(true, std::sync::atomic::Ordering::Relaxed);
            let sent = tokio::time::timeout(WRITE_TIMEOUT, ws_tx.send(msg)).await;
            writing_flag.store(false, std::sync::atomic::Ordering::Relaxed);
            match sent {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    error!("tunnel write failed: {e}");
                    break;
                }
                Err(_) => {
                    error!("tunnel write stalled for {WRITE_TIMEOUT:?}");
                    break;
                }
            }
        }
    });

    // The tunnel ping is the main radio wakeup while the app is backgrounded:
    // a 5 s heartbeat keeps the phone's modem busy all day. Stretch it when
    // the UI is away; a pong timeout above the interval keeps the watchdog
    // meaningful without dropping a healthy tunnel.
    fn scaled(
        base: std::time::Duration,
        background_secs: u64,
        doze_secs: u64,
    ) -> std::time::Duration {
        let secs = match crate::power::mode() {
            crate::power::FOREGROUND => return base,
            crate::power::BACKGROUND => background_secs,
            _ => doze_secs,
        };
        std::time::Duration::from_secs(secs).max(base)
    }
    let mut next_ping = tokio::time::Instant::now() + scaled(options.ping_interval, 30, 60);
    // Deadline for an answer to the oldest unanswered ping. Measuring from the
    // ping, and not from the last pong, keeps a healthy tunnel alive when the
    // cadence shortens after a long background interval.
    let mut pong_deadline: Option<tokio::time::Instant> = None;

    let mut result: anyhow::Result<()> = Ok(());
    let capacity = std::sync::Arc::new(tokio::sync::Semaphore::new(64));
    let mut handlers = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            _ = handlers.join_next(), if !handlers.is_empty() => {},
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    let _ = out_tx.try_send(TunnelOut::Close);
                    break;
                }
            }
            _ = &mut writer => {
                result = Err(anyhow::anyhow!("tunnel writer stopped"));
                break;
            }
            _ = async { tokio::time::sleep_until(pong_deadline.unwrap()).await }, if pong_deadline.is_some() => {
                if writing.load(std::sync::atomic::Ordering::Relaxed) {
                    // Bounded by the write timeout.
                    pong_deadline = Some(tokio::time::Instant::now() + options.pong_timeout);
                    continue;
                }
                result = Err(anyhow::anyhow!("no answer to the tunnel ping (watchdog)"));
                break;
            }
            _ = foregrounded() => {
                next_ping = tokio::time::Instant::now();
                let deadline = next_ping + options.pong_timeout.min(RESUME_PONG_TIMEOUT);
                pong_deadline = Some(pong_deadline.map_or(deadline, |d| d.min(deadline)));
            }
            _ = tokio::time::sleep_until(next_ping) => {
                let now = tokio::time::Instant::now();
                next_ping = now + scaled(options.ping_interval, 30, 60);
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                // A full queue means responses are still being written: the
                // write timeout covers that case.
                if out_tx.try_send(TunnelOut::Ping(now_ms.to_be_bytes().to_vec())).is_ok() {
                    pong_deadline.get_or_insert(now + scaled(options.pong_timeout, 60, 120));
                }
            }
            msg = ws_rx.next() => {
                let Some(msg) = msg else {
                    break;
                };
                let msg = match msg {
                    Ok(m) => m,
                    Err(e) => {
                        result = Err(anyhow::anyhow!("tunnel read failed: {e}"));
                        break;
                    }
                };
                // Any frame proves that the relay is still there.
                pong_deadline = None;
                let text = match msg {
                    tungstenite::Message::Text(t) => t,
                    tungstenite::Message::Pong(p) => {
                        if p.len() == 8 {
                            let mut a = [0u8; 8];
                            a.copy_from_slice(&p);
                            let sent_ms = u64::from_be_bytes(a);
                            let now_ms = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_millis() as u64;
                            metrics.relay_rtt_update(now_ms.saturating_sub(sent_ms));
                        }
                        continue;
                    }
                    tungstenite::Message::Ping(p) => {
                        let _ = out_tx.try_send(TunnelOut::Pong(p.to_vec()));
                        continue;
                    }
                    tungstenite::Message::Close(_) => break,
                    _ => continue,
                };
                metrics.relay_rx_add(text.len() as u64);
                let req: RelayHttpRequest = match serde_json::from_str(&text) {
                    Ok(v) => v,
                    Err(e) => {
                        error!("bad request json: {e}");
                        continue;
                    }
                };

                // Dispatch concurrently: a request handler may itself perform a federation
                // fetch that comes back through this tunnel.
                let permit = match capacity.clone().try_acquire_owned() {
                    Ok(permit) => permit,
                    Err(_) => {
                        let response = RelayHttpResponse { id: req.id, status: 503, headers: Vec::new(), body_b64: String::new() };
                        if let Ok(json) = serde_json::to_string(&response) { let _ = out_tx.try_send(TunnelOut::Text(json)); }
                        continue;
                    }
                };
                let mut h = handler.clone();
                let out = out_tx.clone();
                let metrics_task = metrics.clone();
                handlers.spawn(async move {
                    let _permit = permit;
                    let id = req.id.clone();
                    let Ok(response) = tokio::time::timeout(
                        HANDLER_TIMEOUT,
                        handle_relay_http_request(&mut h, req),
                    )
                    .await
                    else {
                        warn!(%id, "tunnel request abandoned after {HANDLER_TIMEOUT:?}");
                        return;
                    };
                    match serde_json::to_string(&response) {
                        Ok(json) => {
                            metrics_task.relay_tx_add(json.len() as u64);
                            let _ = out.send(TunnelOut::Text(json)).await;
                        }
                        Err(e) => error!("encode tunnel response: {e}"),
                    }
                });
            }
        }
    }
    handlers.abort_all();
    while handlers.join_next().await.is_some() {}
    drop(out_tx);
    // Let the close frame out, but never wait on a dead socket: the reconnect
    // must start now.
    if !writer.is_finished()
        && tokio::time::timeout(std::time::Duration::from_secs(1), &mut writer)
            .await
            .is_err()
    {
        writer.abort();
    }
    result
}

fn backoff_delay(attempt: u32, options: &TunnelOptions) -> std::time::Duration {
    let pow = attempt.saturating_sub(1).min(20);
    let mut millis = (options.backoff_base.as_millis() as u64)
        .max(1)
        .saturating_mul(1u64 << pow);
    let max = (options.backoff_max.as_millis() as u64).max(1);
    if millis > max {
        millis = max;
    }
    // A relay that restarts loses every client at once: spread their return over a
    // quarter of the delay.
    use rand::RngExt as _;
    let jitter_ms = rand::rng().random_range(0..=(millis / 4).max(100));
    std::time::Duration::from_millis(millis.saturating_add(jitter_ms))
}

fn spawn_spool_pull(
    base: &str,
    user: &str,
    token: &str,
    nonce: &str,
    mut shutdown: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    let base = base
        .replacen("wss://", "https://", 1)
        .replacen("ws://", "http://", 1);
    let url = format!("{}/_fedi3/spool/pull", base.trim_end_matches('/'));
    let user = user.to_owned();
    let token = token.to_owned();
    let nonce = nonce.to_owned();
    tokio::spawn(async move {
        let Ok(http) = fedi3_protocol::net::trust_roots(reqwest::Client::builder())
            .user_agent(concat!("Fedi3/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(8))
            .build()
        else {
            return;
        };
        let mut not_ready_attempts = 0u32;
        loop {
            if *shutdown.borrow() {
                return;
            }
            let result = http
                .post(&url)
                .bearer_auth(&token)
                .json(&serde_json::json!({"user":user,"tunnel_nonce":nonce}))
                .send()
                .await;
            let pause = match result {
                Ok(response) if matches!(response.status().as_u16(), 401 | 403 | 404 | 405) => {
                    return
                }
                Ok(response) if response.status().as_u16() == 409 => {
                    not_ready_attempts = not_ready_attempts.saturating_add(1);
                    (1u64 << not_ready_attempts.min(6)).min(60)
                }
                Ok(response) if response.status().is_success() => response
                    .json::<serde_json::Value>()
                    .await
                    .ok()
                    .and_then(|v| v["retry_after_secs"].as_u64())
                    .unwrap_or(60)
                    .clamp(15, 3600),
                _ => 60,
            };
            tokio::select! {
                _=crate::power::sleep(pause,pause.max(60),pause.max(120))=>{},
                _=shutdown.changed()=>return,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_is_capped() {
        let opts = TunnelOptions {
            backoff_base: std::time::Duration::from_millis(100),
            backoff_max: std::time::Duration::from_secs(2),
            ..Default::default()
        };
        let d1 = backoff_delay(1, &opts);
        let d3 = backoff_delay(3, &opts);
        let d20 = backoff_delay(20, &opts);
        assert!(d1 >= std::time::Duration::from_millis(100));
        assert!(d3 >= d1);
        assert!(d20 <= std::time::Duration::from_secs(2) + std::time::Duration::from_millis(500));
    }
}

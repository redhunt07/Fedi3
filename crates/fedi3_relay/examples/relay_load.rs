/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Measures how much traffic a test relay sustains. It creates accounts and fills
//! queues, so never point it at a relay in use. See `docs/deploy_relay.md`.
//!
//! `relay_load <http://127.0.0.1:8787> [users] [parallel requests] [seconds] [queued]`

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::{RelayHttpRequest, RelayHttpResponse};
use futures_util::{stream::FuturesUnordered, SinkExt, StreamExt};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};

const TOKEN: &str = "relay-load-test-token-0123456789";

/// Run-specific names: a second run must not find the queues of the first one.
struct Load {
    base: String,
    run: u64,
    http: reqwest::Client,
}

impl Load {
    fn user(&self, index: usize) -> String {
        format!("load{:x}-{index}", self.run)
    }

    async fn register(&self, user: &str) {
        let response = self
            .http
            .post(format!("{}/register", self.base))
            .json(&serde_json::json!({ "username": user, "token": TOKEN }))
            .send()
            .await
            .expect("register request");
        assert!(
            response.status().is_success(),
            "register {user}: {}. Raise the FEDI3_RELAY_RL_* limits and allow self registration",
            response.status()
        );
    }

    /// Connects a device that answers 200 to everything. `received` counts inbox posts.
    async fn connect(&self, user: &str, received: Arc<AtomicU64>) -> Option<String> {
        let url = format!("{}/tunnel/{user}", self.base.replacen("http", "ws", 1));
        let mut request = url.into_client_request().expect("tunnel url");
        let headers = request.headers_mut();
        headers.insert(
            "authorization",
            format!("Bearer {TOKEN}").parse().expect("token header"),
        );
        headers.insert("x-fedi3-spool-envelope", "2".parse().expect("header"));
        let nonce = headers["sec-websocket-key"].to_str().ok()?.to_owned();
        let (socket, _) = tokio_tungstenite::connect_async(request).await.ok()?;
        let (mut tx, mut rx) = socket.split();
        tokio::spawn(async move {
            while let Some(Ok(message)) = rx.next().await {
                let Message::Text(text) = message else {
                    continue;
                };
                let Ok(request) = serde_json::from_str::<RelayHttpRequest>(&text) else {
                    continue;
                };
                if request.method == "POST" {
                    received.fetch_add(1, Ordering::Relaxed);
                }
                let response = RelayHttpResponse {
                    id: request.id,
                    status: 200,
                    headers: vec![("content-type".into(), "application/json".into())],
                    body_b64: B64.encode(b"{}"),
                };
                let text = serde_json::to_string(&response).expect("response");
                if tx.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
        });
        Some(nonce)
    }

    async fn post(&self, user: &str, sequence: u64) -> u16 {
        let body = serde_json::json!({
            "id": format!("https://remote.example/activities/{:x}-{sequence}", self.run),
            "type": "Create",
            "actor": "https://remote.example/users/bob",
            "object": { "type": "Note", "content": "x".repeat(1500) },
        });
        self.http
            .post(format!("{}/users/{user}/inbox", self.base))
            .json(&body)
            .send()
            .await
            .map_or(0, |response| response.status().as_u16())
    }

    /// Keeps `parallel` posts in flight for `duration` and prints what came back.
    async fn posts(&self, label: &str, users: &[String], parallel: usize, duration: Duration) {
        let started = Instant::now();
        let mut sequence = 0;
        let mut waiting = FuturesUnordered::new();
        let mut times = Vec::new();
        let mut statuses = std::collections::BTreeMap::<u16, u64>::new();
        loop {
            while waiting.len() < parallel && started.elapsed() < duration {
                sequence += 1;
                let user = &users[sequence as usize % users.len()];
                waiting.push(async move {
                    let sent = Instant::now();
                    let status = self.post(user, sequence).await;
                    (status, sent.elapsed())
                });
            }
            let Some((status, time)) = waiting.next().await else {
                break;
            };
            *statuses.entry(status).or_default() += 1;
            times.push(time);
        }
        let elapsed = started.elapsed().as_secs_f64();
        times.sort();
        let percentile = |p: usize| times[(times.len() * p / 100).min(times.len() - 1)];
        println!(
            "{label}: {:.0} requests/s, median {:.1?}, p99 {:.1?}, answers {statuses:?}",
            times.len() as f64 / elapsed,
            percentile(50),
            percentile(99),
        );
    }

    async fn pull(&self, user: &str, nonce: &str) -> Option<(u64, u64)> {
        let response = self
            .http
            .post(format!("{}/_fedi3/spool/pull", self.base))
            .bearer_auth(TOKEN)
            .json(&serde_json::json!({ "user": user, "tunnel_nonce": nonce }))
            .send()
            .await
            .ok()?;
        let answer: serde_json::Value = response.json().await.ok()?;
        Some((
            answer["pending"].as_u64()?,
            answer["retry_after_secs"].as_u64()?,
        ))
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize, default: usize| {
        args.get(index)
            .map_or(default, |v| v.parse().expect("arguments are numbers"))
    };
    let base = args.first().expect("relay address").clone();
    let (users, parallel, queued) = (number(1, 200), number(2, 64), number(4, 1000));
    let duration = Duration::from_secs(number(3, 10) as u64);
    let load = Load {
        base: base.trim_end_matches('/').to_owned(),
        run: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_secs(),
        http: reqwest::Client::new(),
    };

    let received = Arc::new(AtomicU64::new(0));
    let names: Vec<String> = (0..users).map(|index| load.user(index)).collect();
    let started = Instant::now();
    let connected = futures_util::stream::iter(&names)
        .map(|name| {
            let (load, received) = (&load, received.clone());
            async move {
                load.register(name).await;
                load.connect(name, received).await.is_some()
            }
        })
        .buffer_unordered(32)
        .filter(|connected| std::future::ready(*connected))
        .count()
        .await;
    println!(
        "connected {connected}/{users} devices in {:.1?}",
        started.elapsed()
    );
    // Lets the relay finish the first reads of each profile.
    tokio::time::sleep(Duration::from_secs(3)).await;
    load.posts("online", &names, parallel, duration).await;

    let offline: Vec<String> = (0..users).map(|index| load.user(users + index)).collect();
    for name in &offline {
        load.register(name).await;
    }
    load.posts("offline", &offline, parallel, duration).await;

    let sleeper = load.user(2 * users);
    load.register(&sleeper).await;
    let mut stored = 0;
    for sequence in 0..queued {
        stored += u64::from(load.post(&sleeper, sequence as u64).await == 202);
    }
    let received = Arc::new(AtomicU64::new(0));
    let nonce = load
        .connect(&sleeper, received.clone())
        .await
        .expect("tunnel");
    let started = Instant::now();
    let limit = Duration::from_secs(60);
    let mut next_pull = Instant::now();
    while received.load(Ordering::Relaxed) < stored && started.elapsed() < limit {
        if Instant::now() >= next_pull {
            // The pace of the app, which obeys the relay's answer.
            let pause = match load.pull(&sleeper, &nonce).await {
                Some((_, seconds)) => Duration::from_secs(seconds),
                None => Duration::from_secs(1),
            };
            next_pull = Instant::now() + pause;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    println!(
        "queue: {}/{stored} delivered in {:.1?}",
        received.load(Ordering::Relaxed),
        started.elapsed()
    );
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::Result;
use rand::{thread_rng, Rng};
use reqwest::{RequestBuilder, Response, StatusCode};
use std::time::Duration;

use crate::net_metrics::NetMetrics;

pub async fn send_with_retry<F>(build: F, attempts: u32) -> Result<Response>
where
    F: FnMut() -> RequestBuilder,
{
    retry(build, attempts, None).await
}

pub async fn send_with_retry_metrics<F>(
    build: F,
    attempts: u32,
    metrics: &NetMetrics,
) -> Result<Response>
where
    F: FnMut() -> RequestBuilder,
{
    retry(build, attempts, Some(metrics)).await
}

/// Sends the request until it gets a final answer. The last answer or error is returned as
/// it is, also when it is a temporary one.
async fn retry<F>(mut build: F, attempts: u32, metrics: Option<&NetMetrics>) -> Result<Response>
where
    F: FnMut() -> RequestBuilder,
{
    let mut remaining = attempts.clamp(1, 5);
    let mut backoff = Duration::from_millis(200);
    loop {
        remaining -= 1;
        let result = build().send().await;
        let temporary = match &result {
            Ok(response) => should_retry_status(response.status()),
            Err(_) => true,
        };
        if let Some(metrics) = metrics.filter(|_| temporary) {
            match &result {
                Err(e) if e.is_timeout() => metrics.http_timeout(),
                _ => metrics.http_error(),
            }
        }
        if !temporary || remaining == 0 {
            return Ok(result?);
        }
        sleep_with_jitter(backoff).await;
        backoff = backoff.saturating_mul(2).min(Duration::from_secs(5));
    }
}

fn should_retry_status(status: StatusCode) -> bool {
    status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error()
}

async fn sleep_with_jitter(base: Duration) {
    let jitter_ms: u64 = thread_rng().gen_range(0..=200);
    let jitter = Duration::from_millis(jitter_ms);
    tokio::time::sleep(base + jitter).await;
}

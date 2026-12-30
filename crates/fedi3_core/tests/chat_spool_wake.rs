/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A core started in the background for a call must read the spool at once. In a
//! file of its own, because the power profile belongs to the whole process.
#![allow(clippy::field_reassign_with_default)]

mod common;

use common::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[tokio::test(flavor = "multi_thread")]
async fn a_new_profile_or_a_failed_start_does_not_delay_the_spool() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay = listener.local_addr().unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let (asked, mut asks) = tokio::sync::mpsc::unbounded_channel();
    let router = axum::Router::new().route(
        "/_fedi3/chat/spool",
        axum::routing::get(move || {
            let number = count.fetch_add(1, Ordering::Relaxed);
            asked.send(()).ok();
            async move {
                if number == 0 {
                    std::future::pending::<()>().await;
                }
                axum::http::StatusCode::SERVICE_UNAVAILABLE
            }
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, router).await });

    let core = tokio::task::spawn_blocking(move || {
        TestCore::with_config(|cfg| {
            cfg.public_base_url = format!("http://{relay}");
            cfg.relay_ws = format!("ws://{relay}");
            cfg.relay_token = Some("test-relay-token-0123456789abcdef".to_string());
        })
        .unwrap()
    })
    .await
    .unwrap();

    let mut next = async |within: u64, what: &str| {
        tokio::time::timeout(Duration::from_secs(within), asks.recv())
            .await
            .unwrap_or_else(|_| panic!("{what}"));
    };
    next(20, "the first request").await;
    assert!(fedi3_core::power::set_mode(fedi3_core::power::BACKGROUND));
    // The pause of the background is ten seconds.
    next(5, "asked again after the change of profile").await;
    next(5, "asked again after a failure").await;

    tokio::task::spawn_blocking(move || drop(core))
        .await
        .unwrap();
    server.abort();
}

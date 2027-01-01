/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! A list of feeds brought in from another reader, with a site that does not answer.

mod common;

use axum::{extract::Path, routing::get, Router};
use common::*;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const HANGS: usize = 3;

async fn feed(Path(n): Path<usize>) -> String {
    if n == HANGS {
        tokio::time::sleep(Duration::from_secs(600)).await;
    }
    // Il Post starts its feed with an empty line.
    format!(
        "\n<?xml version=\"1.0\" encoding=\"UTF-8\"?><rss version=\"2.0\"><channel>\
         <title>Site {n}</title><item><title>Article of {n}</title>\
         <link>https://site.test/{n}</link></item></channel></rss>"
    )
}

async fn news(core: &TestCore, path: &str) -> Value {
    let answer = core.get(path).await;
    assert!(answer.status().is_success(), "{}", answer.status());
    answer.json().await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_imported_list_fills_without_waiting_for_the_slowest_site() {
    let core = TestCore::new().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let site = Router::new().route("/{n}", get(feed));
    tokio::spawn(async move { axum::serve(listener, site).await.unwrap() });

    let outlines: String = (0..30)
        .map(|n| format!("<outline text=\"Feed {n}\" xmlUrl=\"{base}/{n}?a=1&b=2\"/>"))
        .collect();
    let opml = format!("<opml><body><outline text=\"Tech\">{outlines}</outline></body></opml>");
    let import = || async {
        let body = json_body(&json!({ "opml": opml }));
        let answer = core.post_internal("/_fedi3/news/import", &body).await;
        assert!(answer.status().is_success(), "{}", answer.status());
        answer.json::<Value>().await.unwrap()
    };
    let started = Instant::now();
    let answer = import().await;
    assert_eq!(
        (&answer["added"], &answer["skipped"]),
        (&json!(30), &json!(0))
    );
    // Again, as after an answer that got lost: nothing is added twice.
    assert_eq!(import().await["added"], 0);

    loop {
        let items = news(&core, "/_fedi3/news/items?limit=100").await;
        if items["items"].as_array().unwrap().len() == 29 {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(15), "{items}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let state = news(&core, "/_fedi3/news").await;
    assert_eq!(state["refreshing"], true);
    assert_eq!(state["feeds"][0]["folder"], "Tech");
}

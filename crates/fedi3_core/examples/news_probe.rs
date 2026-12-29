/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reads feed files and prints what the news reader takes from them, to try the
//! parser on what real sites publish: `cargo run --example news_probe -- a.xml b.xml`.
//! With `--json` it prints the articles as the app receives them.
use fedi3_core::news::parse::parse_feed;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let mut all = Vec::new();
    for path in args.iter().filter(|a| !a.starts_with("--")) {
        let bytes = std::fs::read(path).expect("readable file");
        match parse_feed(&bytes, None) {
            Ok(feed) => {
                let with = |f: fn(&fedi3_core::news::parse::ParsedItem) -> bool| {
                    feed.items.iter().filter(|i| f(i)).count()
                };
                if json {
                    for item in &feed.items {
                        all.push(serde_json::json!({
                            "feed_title": feed.title, "icon_url": feed.icon_url,
                            "title": item.title, "link": item.link, "author": item.author,
                            "summary": item.summary, "image_url": item.image_url,
                            "published_ms": item.published_ms, "content_html": item.content_html,
                        }));
                    }
                    continue;
                }
                println!(
                    "{path}: \"{}\" site={} icon={} items={} dated={} images={} links={} authors={} long_text={}",
                    feed.title,
                    feed.site_url,
                    !feed.icon_url.is_empty(),
                    feed.items.len(),
                    with(|i| i.published_ms.is_some()),
                    with(|i| !i.image_url.is_empty()),
                    with(|i| !i.link.is_empty()),
                    with(|i| !i.author.is_empty()),
                    with(|i| i.content_html.len() > 1500),
                );
                if let Some(item) = feed.items.first() {
                    println!("   {} | {}", item.title, item.summary);
                }
            }
            Err(e) => println!("{path}: NOT READ: {e:#}"),
        }
    }
    if json {
        println!("{}", serde_json::to_string(&all).expect("json"));
    }
}

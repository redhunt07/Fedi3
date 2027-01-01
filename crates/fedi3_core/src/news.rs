/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! News reader: finding the feed of a site and downloading the followed feeds.
//!
//! The device reads the feeds by itself, straight from the sites: the relay never
//! learns which ones the account follows. A download happens when the app asks for
//! it, never from what the user reads.
use crate::{
    ap::ApState,
    net_policy,
    social_db::{NewsFeedState, NewsItemInput, SocialDb},
    ui_events::UiEvent,
};
use anyhow::{anyhow, bail, Result};
use futures_util::StreamExt;
use reqwest::{header, Url};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

pub mod parse;

use parse::ParsedFeed;

/// A feed with a hundred long articles stays under this.
const MAX_FEED_BYTES: usize = 4 * 1024 * 1024;
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
/// A feed is not asked again sooner than this, unless the user asks.
pub const MIN_CHECK_INTERVAL_MS: i64 = 15 * 60_000;
const PARALLEL_DOWNLOADS: usize = 8;
/// What one feed can take, redirects included: a site that does not answer must not
/// hold back the others.
const FEED_TIMEOUT: Duration = Duration::from_secs(30);
/// While feeds are read for the first time the app is told this often.
const PROGRESS_EVERY: Duration = Duration::from_secs(1);
/// Where sites keep their feed when the page does not say.
const USUAL_PATHS: &[&str] = &[
    "/feed",
    "/rss.xml",
    "/atom.xml",
    "/feed.xml",
    "/index.xml",
    "/rss",
];

/// Why a feed could not be followed, as the app shows it.
#[derive(Debug, PartialEq, Eq)]
pub enum AddError {
    InvalidUrl,
    Unreachable,
    NoFeed,
    TooMany,
}

impl AddError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidUrl => "invalid_url",
            Self::Unreachable => "unreachable",
            Self::NoFeed => "no_feed",
            Self::TooMany => "too_many_feeds",
        }
    }
}

enum Download {
    NotModified,
    Body {
        bytes: Vec<u8>,
        etag: String,
        last_modified: String,
    },
}

fn header_text(response: &reqwest::Response, name: header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .chars()
        .take(256)
        .collect()
}

async fn download(url: &str, known: &NewsFeedState, max_bytes: usize) -> Result<Download> {
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::ACCEPT,
        header::HeaderValue::from_static(
            "application/rss+xml, application/atom+xml, application/feed+json, application/xml;q=0.9, text/xml;q=0.9, text/html;q=0.7, */*;q=0.5",
        ),
    );
    for (name, value) in [
        (header::IF_NONE_MATCH, &known.etag),
        (header::IF_MODIFIED_SINCE, &known.last_modified),
    ] {
        if let Ok(value) = header::HeaderValue::from_str(value) {
            if !value.is_empty() {
                headers.insert(name, value);
            }
        }
    }
    let response = net_policy::get_checked(url, headers).await?;
    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(Download::NotModified);
    }
    if !response.status().is_success() {
        bail!("http_{}", response.status().as_u16());
    }
    let etag = header_text(&response, header::ETAG);
    let last_modified = header_text(&response, header::LAST_MODIFIED);
    let bytes = net_policy::read_capped(response, max_bytes).await?;
    Ok(Download::Body {
        bytes,
        etag,
        last_modified,
    })
}

/// A short reason for the app, without what the site answered.
fn error_code(error: &anyhow::Error) -> String {
    let text = error.to_string();
    if text.starts_with("http_") {
        text
    } else if text.contains("not a feed") || text.contains("not well formed") {
        "not_a_feed".into()
    } else if text.contains("too large") || text.contains("exceeds") {
        "too_large".into()
    } else {
        "unreachable".into()
    }
}

fn inputs(feed: ParsedFeed) -> Vec<NewsItemInput> {
    feed.items
        .into_iter()
        .map(|item| NewsItemInput {
            guid: item.guid,
            link: item.link,
            title: item.title,
            author: item.author,
            summary: item.summary,
            content_html: item.content_html,
            image_url: item.image_url,
            published_ms: item.published_ms,
        })
        .collect()
}

/// The address the user typed, with `https://` when it has no scheme.
pub fn normalize_input(input: &str) -> Option<Url> {
    let input = input.trim();
    if input.is_empty() || input.len() > 2048 || input.contains(char::is_whitespace) {
        return None;
    }
    let with_scheme = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let url = Url::parse(&with_scheme).ok()?;
    let host = url.host_str()?;
    (matches!(url.scheme(), "http" | "https") && host.contains('.')).then_some(url)
}

/// Finds the feed behind what the user typed: the address of a feed, or of a site
/// that declares one or keeps it in a usual place.
async fn find_feed(input: &Url) -> std::result::Result<(Url, ParsedFeed, Download), AddError> {
    let none = NewsFeedState::default();
    let first = download(input.as_str(), &none, MAX_FEED_BYTES)
        .await
        .map_err(|_| AddError::Unreachable)?;
    let Download::Body { bytes, .. } = &first else {
        return Err(AddError::Unreachable);
    };
    if let Ok(feed) = parse::parse_feed(bytes, Some(input)) {
        return Ok((input.clone(), feed, first));
    }
    let page = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_PAGE_BYTES)]);
    let declared = parse::discover_feeds(&page, input);
    let usual = USUAL_PATHS
        .iter()
        .filter_map(|path| parse::web_url(path, Some(input)));
    for candidate in declared.into_iter().take(3).chain(usual) {
        let Ok(url) = Url::parse(&candidate) else {
            continue;
        };
        let Ok(found) = download(url.as_str(), &none, MAX_FEED_BYTES).await else {
            continue;
        };
        if let Download::Body { bytes, .. } = &found {
            if let Ok(feed) = parse::parse_feed(bytes, Some(&url)) {
                return Ok((url, feed, found));
            }
        }
    }
    Err(AddError::NoFeed)
}

/// Follows the feed of `input` and stores its articles. Returns the address of the
/// feed, which is what the other devices of the account will follow too.
pub async fn add_feed(
    state: &ApState,
    input: &str,
    folder: &str,
) -> std::result::Result<String, AddError> {
    let input = normalize_input(input).ok_or(AddError::InvalidUrl)?;
    let (url, feed, found) = find_feed(&input).await?;
    let feed_url = url.to_string();
    let title = if feed.title.is_empty() {
        url.host_str().unwrap_or("feed").to_string()
    } else {
        parse::clip(&feed.title, crate::social_db::MAX_NEWS_TITLE_CHARS - 1)
    };
    // A feed that does not say where its site is: the site it is served from.
    let site_url = if feed.site_url.is_empty() {
        parse::web_url("/", Some(&url)).unwrap_or_default()
    } else {
        feed.site_url.clone()
    };
    let db = state.social.clone();
    let folder = folder.to_string();
    let stored = feed_url.clone();
    let added = tokio::task::spawn_blocking(move || -> Result<bool> {
        if !db.add_news_feed(&stored, &title, &site_url, &folder)? {
            return Ok(false);
        }
        store(&db, &stored, feed, &found)?;
        Ok(true)
    })
    .await
    .map_err(|_| AddError::Unreachable)
    .and_then(|r| r.map_err(|_| AddError::Unreachable))?;
    if !added {
        return Err(AddError::TooMany);
    }
    let _ = state.ui_events.send(UiEvent::new("news", None, None));
    Ok(feed_url)
}

fn store(db: &SocialDb, feed_url: &str, feed: ParsedFeed, found: &Download) -> Result<usize> {
    let validators = match found {
        Download::Body {
            etag,
            last_modified,
            ..
        } => Some((etag.as_str(), last_modified.as_str())),
        Download::NotModified => None,
    };
    let icon = feed.icon_url.clone();
    let added = db.store_news_items(feed_url, &inputs(feed))?;
    db.set_news_feed_state(feed_url, validators, Some(&icon), "")?;
    Ok(added)
}

async fn refresh_feed(db: Arc<SocialDb>, feed_url: String, known: NewsFeedState) -> usize {
    let outcome: Result<usize> = async {
        let found = tokio::time::timeout(FEED_TIMEOUT, download(&feed_url, &known, MAX_FEED_BYTES))
            .await??;
        let db = db.clone();
        let url = feed_url.clone();
        tokio::task::spawn_blocking(move || match &found {
            Download::NotModified => {
                db.set_news_feed_state(&url, None, None, "")?;
                Ok(0)
            }
            Download::Body { bytes, .. } => {
                let base = Url::parse(&url).ok();
                let feed = parse::parse_feed(bytes, base.as_ref())?;
                store(&db, &url, feed, &found)
            }
        })
        .await?
    }
    .await;
    match outcome {
        Ok(added) => added,
        Err(e) => {
            tracing::debug!("feed {feed_url} not read: {e:#}");
            let code = error_code(&e);
            let _ = tokio::task::spawn_blocking(move || {
                db.set_news_feed_state(&feed_url, None, None, &code)
            })
            .await;
            0
        }
    }
}

/// One download of the feeds at a time, for the whole process.
static REFRESHING: AtomicBool = AtomicBool::new(false);

pub fn is_refreshing() -> bool {
    REFRESHING.load(Ordering::Relaxed)
}

/// Downloads the feeds that are due, or all of them with `force`, and tells the app
/// when it is done. Returns `false` when a download is already running.
pub fn start_refresh(state: &ApState, force: bool) -> bool {
    if REFRESHING.swap(true, Ordering::AcqRel) {
        return false;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let result = refresh(&state, force).await;
        REFRESHING.store(false, Ordering::Release);
        if let Err(e) = result {
            tracing::debug!("feeds not refreshed: {e:#}");
        }
        let _ = state
            .ui_events
            .send(UiEvent::new("news", Some("refreshed".into()), None));
    });
    true
}

/// Downloads the feeds that are due now, or as soon as the running download ends: it
/// chose its feeds before the ones just added.
pub fn refresh_next(state: &ApState) {
    if start_refresh(state, false) {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        while !start_refresh(&state, false) {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });
}

async fn refresh(state: &ApState, force: bool) -> Result<usize> {
    let db = state.social.clone();
    let due = tokio::task::spawn_blocking(move || {
        db.prune_news()?;
        let before = (!force).then(|| crate::social_db::now_ms() - MIN_CHECK_INTERVAL_MS);
        db.news_feeds_to_check(before)
    })
    .await
    .map_err(|e| anyhow!("{e}"))??;
    let mut downloads = futures_util::stream::iter(due)
        .map(|(url, known)| async move {
            let first = known.checked_at_ms == 0;
            (first, refresh_feed(state.social.clone(), url, known).await)
        })
        .buffer_unordered(PARALLEL_DOWNLOADS);
    let mut total = 0;
    let mut told: Option<Instant> = None;
    while let Some((first, added)) = downloads.next().await {
        total += added;
        // A list just imported fills as it arrives, not when its slowest site gives up.
        if first && added > 0 && told.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) {
            told = Some(Instant::now());
            let _ = state.ui_events.send(UiEvent::new("news", None, None));
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_user_types_becomes_an_address() {
        for (typed, url) in [
            ("blog.example", "https://blog.example/"),
            (
                " https://blog.example/feed.xml ",
                "https://blog.example/feed.xml",
            ),
            ("http://blog.example/rss", "http://blog.example/rss"),
            ("blog.example/a?b=c", "https://blog.example/a?b=c"),
        ] {
            assert_eq!(normalize_input(typed).unwrap().as_str(), url);
        }
        for invalid in [
            "",
            "blog",
            "two words.example",
            "ftp://x.example/",
            "file:///etc/passwd",
            "javascript:alert(1)",
        ] {
            assert!(normalize_input(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn failures_are_told_without_the_answer_of_the_site() {
        assert_eq!(error_code(&anyhow!("http_404")), "http_404");
        assert_eq!(error_code(&anyhow!("not a feed")), "not_a_feed");
        assert_eq!(
            error_code(&anyhow!("response exceeds 4 bytes")),
            "too_large"
        );
        assert_eq!(
            error_code(&anyhow!("dns error: secret.internal")),
            "unreachable"
        );
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! News reader: the feeds the user follows, their articles and what was read or
//! saved. Only the app of the owner reaches these routes.
//!
//! Articles are in order of time and nothing is chosen from what the user reads.
use super::*;
use crate::news::{self, parse};
use crate::social_db::{
    news_label, NewsFeed, NewsFilter, NewsItem, NewsScope, MAX_NEWS_FOLDER_CHARS,
    MAX_NEWS_TITLE_CHARS,
};

/// An OPML list with a few hundred feeds stays well under this.
const MAX_IMPORT_BYTES: usize = 2 * 1024 * 1024;

/// Tells the open screens that feeds, articles or marks changed.
fn changed(state: &ApState) -> Response<Body> {
    let _ = state.ui_events.send(UiEvent::new("news", None, None));
    axum::Json(serde_json::json!({ "ok": true })).into_response()
}

fn news_error(status: StatusCode, error: &str) -> Response<Body> {
    (status, axum::Json(serde_json::json!({ "error": error }))).into_response()
}

fn feed_value(feed: &NewsFeed) -> serde_json::Value {
    serde_json::json!({
        "url": feed.feed_url,
        "title": feed.title,
        "site_url": feed.site_url,
        "folder": feed.folder,
        "unread": feed.unread,
        "icon_url": feed.icon_url,
        "error": feed.error,
        "checked_at_ms": feed.checked_at_ms,
    })
}

fn item_value(item: &NewsItem) -> serde_json::Value {
    let mut value = serde_json::json!({
        "id": item.item_id,
        "feed_url": item.feed_url,
        "feed_title": item.feed_title,
        "link": item.link,
        "title": item.title,
        "author": item.author,
        "summary": item.summary,
        "image_url": item.image_url,
        "published_ms": item.published_ms,
        "read": item.read,
        "saved": item.saved,
    });
    if let Some(content) = &item.content_html {
        value["content_html"] = content.as_str().into();
    }
    value
}

/// `GET /_fedi3/news`: the followed feeds with how much of each is still to read.
pub(super) fn news_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let load = || -> anyhow::Result<serde_json::Value> {
        let feeds = state.social.list_news_feeds()?;
        Ok(serde_json::json!({
            "unread": feeds.iter().map(|f| f.unread).sum::<u64>(),
            "saved": state.social.count_saved_news()?,
            "refreshing": news::is_refreshing(),
            "feeds": feeds.iter().map(feed_value).collect::<Vec<_>>(),
        }))
    };
    match load() {
        Ok(body) => axum::Json(body).into_response(),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize)]
struct AddRequest {
    url: String,
    #[serde(default)]
    folder: String,
}

/// `POST /_fedi3/news/feeds/add`: follows the feed of a site. `url` is what the
/// user typed: a feed, or a page that says where its feed is.
pub(super) async fn news_feed_add(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: AddRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let Some(folder) = news_label(&request.folder, MAX_NEWS_FOLDER_CHARS) else {
        return news_error(StatusCode::BAD_REQUEST, "invalid_folder");
    };
    match news::add_feed(state, &request.url, &folder).await {
        Ok(url) => axum::Json(serde_json::json!({ "ok": true, "url": url })).into_response(),
        Err(e) => {
            let status = match e {
                news::AddError::InvalidUrl => StatusCode::BAD_REQUEST,
                news::AddError::TooMany => StatusCode::CONFLICT,
                _ => StatusCode::UNPROCESSABLE_ENTITY,
            };
            news_error(status, e.code())
        }
    }
}

#[derive(serde::Deserialize)]
struct FeedRequest {
    url: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    delete: bool,
}

/// `POST /_fedi3/news/feeds`: renames a feed (`title`), moves it to a folder
/// (`folder`, empty for none) or stops following it (`delete`).
pub(super) async fn news_feed_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: FeedRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    if request.delete {
        return match state.social.remove_news_feed(&request.url) {
            Ok(()) => changed(state),
            Err(e) => db_error(e),
        };
    }
    let title = match request.title.as_deref() {
        Some(title) => match news_label(title, MAX_NEWS_TITLE_CHARS).filter(|t| !t.is_empty()) {
            Some(title) => Some(title),
            None => return news_error(StatusCode::BAD_REQUEST, "invalid_title"),
        },
        None => None,
    };
    let folder = match request.folder.as_deref() {
        Some(folder) => match news_label(folder, MAX_NEWS_FOLDER_CHARS) {
            Some(folder) => Some(folder),
            None => return news_error(StatusCode::BAD_REQUEST, "invalid_folder"),
        },
        None => None,
    };
    match state
        .social
        .update_news_feed(&request.url, title.as_deref(), folder.as_deref())
    {
        Ok(true) => changed(state),
        Ok(false) => news_error(StatusCode::NOT_FOUND, "unknown_feed"),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize)]
struct FolderRequest {
    from: String,
    #[serde(default)]
    to: String,
}

/// `POST /_fedi3/news/folders`: renames a folder; without `to`, its feeds leave it.
pub(super) async fn news_folder_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: FolderRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let Some(to) = news_label(&request.to, MAX_NEWS_FOLDER_CHARS) else {
        return news_error(StatusCode::BAD_REQUEST, "invalid_folder");
    };
    match state.social.rename_news_folder(&request.from, &to) {
        Ok(()) => changed(state),
        Err(e) => db_error(e),
    }
}

/// `GET /_fedi3/news/items[?filter=all|unread|saved][&feed=][&folder=][&cursor=]`:
/// articles, the latest first.
pub(super) fn news_items_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let query = req.uri().query().unwrap_or("");
    let filter = match query_param(query, "filter").unwrap_or("all") {
        "all" => NewsFilter::All,
        "unread" => NewsFilter::Unread,
        "saved" => NewsFilter::Saved,
        _ => return simple(StatusCode::BAD_REQUEST, "invalid filter"),
    };
    let feed = query_text(query, "feed").filter(|f| !f.is_empty());
    let folder = query_text(query, "folder").filter(|f| !f.is_empty());
    let limit = query_number::<u32>(query, "limit").unwrap_or(30);
    let cursor_text = query_text(query, "cursor").filter(|c| !c.is_empty());
    let cursor = match cursor_text.as_deref().map(|c| {
        let (at, id) = c.split_once(':')?;
        Some((at.parse::<i64>().ok()?, id))
    }) {
        Some(None) => return simple(StatusCode::BAD_REQUEST, "invalid cursor"),
        Some(cursor) => cursor,
        None => None,
    };
    let scope = NewsScope {
        feed: feed.as_deref(),
        folder: folder.as_deref(),
    };
    match state.social.list_news_items(filter, scope, limit, cursor) {
        Ok(page) => axum::Json(serde_json::json!({
            "items": page.items.iter().map(item_value).collect::<Vec<_>>(),
            "next": page.next,
        }))
        .into_response(),
        Err(e) => db_error(e),
    }
}

/// `GET /_fedi3/news/item?id=`: one article with its text.
pub(super) fn news_item_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let id = query_text(req.uri().query().unwrap_or(""), "id").unwrap_or_default();
    match state.social.get_news_item(id.trim()) {
        Ok(Some(item)) => axum::Json(item_value(&item)).into_response(),
        Ok(None) => news_error(StatusCode::NOT_FOUND, "unknown_item"),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize)]
struct MarkRequest {
    id: String,
    #[serde(default)]
    read: Option<bool>,
    #[serde(default)]
    saved: Option<bool>,
}

/// `POST /_fedi3/news/marks`: marks an article as read or not, saved or not.
pub(super) async fn news_mark_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: MarkRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    match state
        .social
        .set_news_mark(request.id.trim(), request.read, request.saved)
    {
        Ok(true) => changed(state),
        Ok(false) => news_error(StatusCode::NOT_FOUND, "unknown_item"),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize)]
struct ReadRequest {
    #[serde(default)]
    feed: Option<String>,
    #[serde(default)]
    folder: Option<String>,
}

/// `POST /_fedi3/news/read`: marks as read everything published until now, by one
/// feed, by the feeds of a folder, or by all.
pub(super) async fn news_read_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: ReadRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let scope = NewsScope {
        feed: request.feed.as_deref().filter(|f| !f.is_empty()),
        folder: request.folder.as_deref().filter(|f| !f.is_empty()),
    };
    match state.social.mark_news_read(scope) {
        Ok(()) => changed(state),
        Err(e) => db_error(e),
    }
}

#[derive(serde::Deserialize, Default)]
struct RefreshRequest {
    #[serde(default)]
    force: bool,
}

/// `POST /_fedi3/news/refresh`: downloads the feeds that are due, all of them with
/// `force`. Answers at once; a `news` event follows when the download ends.
pub(super) async fn news_refresh_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: RefreshRequest = match internal_json(state, req).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let started = news::start_refresh(state, request.force);
    axum::Json(serde_json::json!({ "ok": true, "started": started })).into_response()
}

#[derive(serde::Deserialize)]
struct ImportRequest {
    opml: String,
}

/// `POST /_fedi3/news/import`: follows the feeds of an OPML list, in its folders,
/// then downloads them.
pub(super) async fn news_import_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    let request: ImportRequest = match internal_json_within(state, req, MAX_IMPORT_BYTES).await {
        Ok(request) => request,
        Err(resp) => return resp,
    };
    let Ok(feeds) = parse::parse_opml(request.opml.as_bytes()) else {
        return news_error(StatusCode::BAD_REQUEST, "invalid_opml");
    };
    let import = || -> anyhow::Result<(usize, usize)> {
        let (mut added, mut skipped) = (0, 0);
        for feed in &feeds {
            let title = news_label(&feed.title, MAX_NEWS_TITLE_CHARS)
                .filter(|t| !t.is_empty())
                .or_else(|| {
                    reqwest::Url::parse(&feed.feed_url)
                        .ok()?
                        .host_str()
                        .map(str::to_string)
                });
            let folder = news_label(
                &parse::clip(&feed.folder, MAX_NEWS_FOLDER_CHARS - 1),
                MAX_NEWS_FOLDER_CHARS,
            );
            let (Some(title), Some(folder)) = (title, folder) else {
                skipped += 1;
                continue;
            };
            if state.social.has_news_feed(&feed.feed_url)? {
                continue;
            }
            if state
                .social
                .add_news_feed(&feed.feed_url, &title, &feed.site_url, &folder)?
            {
                added += 1;
            } else {
                skipped += 1;
            }
        }
        Ok((added, skipped))
    };
    match import() {
        Ok((added, skipped)) => {
            if added > 0 {
                news::start_refresh(state, false);
            }
            let _ = state.ui_events.send(UiEvent::new("news", None, None));
            axum::Json(serde_json::json!({ "ok": true, "added": added, "skipped": skipped }))
                .into_response()
        }
        Err(e) => db_error(e),
    }
}

/// `GET /_fedi3/news/export`: the followed feeds as an OPML list.
pub(super) fn news_export_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match state.social.list_news_feeds() {
        Ok(feeds) => {
            let feeds: Vec<_> = feeds
                .into_iter()
                .map(|f| parse::OpmlFeed {
                    feed_url: f.feed_url,
                    title: f.title,
                    site_url: f.site_url,
                    folder: f.folder,
                })
                .collect();
            (
                [(http::header::CONTENT_TYPE, "text/x-opml; charset=utf-8")],
                parse::write_opml(&feeds),
            )
                .into_response()
        }
        Err(e) => db_error(e),
    }
}

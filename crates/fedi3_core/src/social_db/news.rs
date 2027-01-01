/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! News reader: the feeds the user follows, their folders, and what was read or saved.
//!
//! `news_feeds` and `news_marks` belong to the account and reach its other devices
//! (see `account_sync::EXTENDED_TABLES`). The articles and what is known about the
//! last download stay on this device: every device reads the feeds by itself.
//!
//! Nothing here is written from what the user reads, except the marks the user asks
//! for; articles are always in order of time.
use super::*;
use crate::news::parse::OpmlFeed;

pub const MAX_NEWS_FEEDS: usize = 200;
pub const MAX_NEWS_FOLDER_CHARS: usize = 40;
pub const MAX_NEWS_TITLE_CHARS: usize = 120;
/// Articles kept for each feed, beside the saved ones.
const MAX_STORED_PER_FEED: i64 = 200;
/// An article older than this is not new, whatever the marks say.
pub const NEWS_UNREAD_DAYS: i64 = 30;
/// When a feed is added, what it published before this is not counted as new.
const NEWS_BACKLOG_DAYS: i64 = 7;
/// Marks of read articles are forgotten after this: by then the article is too old
/// to be new again.
const NEWS_MARK_DAYS: i64 = 45;
const DAY_MS: i64 = 86_400_000;

/// A followed feed with what this device knows about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewsFeed {
    pub feed_url: String,
    pub title: String,
    pub site_url: String,
    pub folder: String,
    pub unread: u64,
    pub icon_url: String,
    /// Why the last download failed, empty when it did not.
    pub error: String,
    pub checked_at_ms: i64,
}

/// What a download needs to ask only for what changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewsFeedState {
    pub etag: String,
    pub last_modified: String,
    pub checked_at_ms: i64,
}

/// An article as the lists show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewsItem {
    pub item_id: String,
    pub feed_url: String,
    pub feed_title: String,
    pub link: String,
    pub title: String,
    pub author: String,
    pub summary: String,
    pub image_url: String,
    pub published_ms: i64,
    pub read: bool,
    pub saved: bool,
    /// Text of the article, only when one article is asked for.
    pub content_html: Option<String>,
}

/// An article that a download found.
#[derive(Debug, Clone, Default)]
pub struct NewsItemInput {
    pub guid: String,
    pub link: String,
    pub title: String,
    pub author: String,
    pub summary: String,
    pub content_html: String,
    pub image_url: String,
    pub published_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewsFilter {
    All,
    Unread,
    Saved,
}

/// Which feeds a request is about.
#[derive(Debug, Clone, Copy, Default)]
pub struct NewsScope<'a> {
    pub feed: Option<&'a str>,
    pub folder: Option<&'a str>,
}

/// The same on every device: it is the key of the marks.
pub fn news_item_id(feed_url: &str, guid: &str) -> String {
    let mut id = fedi3_protocol::receipts::sha256(format!("{feed_url}\n{guid}").as_bytes());
    id.truncate(32);
    id
}

/// A name as it is shown: one line, without spaces around it.
pub fn news_label(input: &str, max_chars: usize) -> Option<String> {
    let label = input.split_whitespace().collect::<Vec<_>>().join(" ");
    (label.chars().count() <= max_chars).then_some(label)
}

pub(crate) fn create_news_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS news_feeds (
           feed_url TEXT PRIMARY KEY,
           title TEXT NOT NULL,
           site_url TEXT NOT NULL DEFAULT '',
           folder TEXT NOT NULL DEFAULT '',
           read_before_ms INTEGER NOT NULL DEFAULT 0,
           created_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS news_marks (
           item_id TEXT PRIMARY KEY,
           feed_url TEXT NOT NULL,
           read INTEGER NOT NULL DEFAULT 0,
           saved INTEGER NOT NULL DEFAULT 0,
           title TEXT NOT NULL DEFAULT '',
           link TEXT NOT NULL DEFAULT '',
           summary TEXT NOT NULL DEFAULT '',
           image_url TEXT NOT NULL DEFAULT '',
           feed_title TEXT NOT NULL DEFAULT '',
           published_ms INTEGER NOT NULL DEFAULT 0,
           updated_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_news_marks_saved ON news_marks(published_ms)
           WHERE saved=1;
         CREATE TABLE IF NOT EXISTS news_items (
           item_id TEXT PRIMARY KEY,
           feed_url TEXT NOT NULL,
           link TEXT NOT NULL,
           title TEXT NOT NULL,
           author TEXT NOT NULL,
           summary TEXT NOT NULL,
           content_html TEXT NOT NULL,
           image_url TEXT NOT NULL,
           published_ms INTEGER NOT NULL,
           fetched_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_news_items_time ON news_items(published_ms);
         CREATE INDEX IF NOT EXISTS idx_news_items_feed ON news_items(feed_url, published_ms);
         CREATE TABLE IF NOT EXISTS news_feed_state (
           feed_url TEXT PRIMARY KEY,
           etag TEXT NOT NULL DEFAULT '',
           last_modified TEXT NOT NULL DEFAULT '',
           checked_at_ms INTEGER NOT NULL DEFAULT 0,
           error TEXT NOT NULL DEFAULT '',
           icon_url TEXT NOT NULL DEFAULT ''
         );",
    )?;
    Ok(())
}

/// Whether an article `i` of feed `f`, with mark `m` if any, is still to read.
const UNREAD: &str = "CASE WHEN m.item_id IS NULL
    THEN i.published_ms > f.read_before_ms AND i.published_ms > ?1
    ELSE m.read=0 END";

fn scope_sql(scope: NewsScope<'_>, args: &mut Vec<rusqlite::types::Value>) -> String {
    let mut sql = String::new();
    if let Some(feed) = scope.feed {
        args.push(feed.to_string().into());
        sql.push_str(&format!(" AND f.feed_url=?{}", args.len()));
    }
    if let Some(folder) = scope.folder {
        args.push(folder.to_string().into());
        sql.push_str(&format!(" AND f.folder=?{}", args.len()));
    }
    sql
}

impl SocialDb {
    /// Followed feeds, by folder and name: the same order on every device.
    pub fn list_news_feeds(&self) -> Result<Vec<NewsFeed>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT f.feed_url, f.title, f.site_url, f.folder,
               (SELECT COUNT(*) FROM news_items i LEFT JOIN news_marks m ON m.item_id=i.item_id
                 WHERE i.feed_url=f.feed_url AND {UNREAD}),
               COALESCE(s.icon_url,''), COALESCE(s.error,''), COALESCE(s.checked_at_ms,0)
             FROM news_feeds f LEFT JOIN news_feed_state s ON s.feed_url=f.feed_url
             ORDER BY f.folder COLLATE NOCASE, f.title COLLATE NOCASE, f.feed_url"
        ))?;
        let rows = stmt.query_map([now_ms() - NEWS_UNREAD_DAYS * DAY_MS], |r| {
            Ok(NewsFeed {
                feed_url: r.get(0)?,
                title: r.get(1)?,
                site_url: r.get(2)?,
                folder: r.get(3)?,
                unread: r.get::<_, i64>(4)? as u64,
                icon_url: r.get(5)?,
                error: r.get(6)?,
                checked_at_ms: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn has_news_feed(&self, feed_url: &str) -> Result<bool> {
        Ok(self.connect()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM news_feeds WHERE feed_url=?1)",
            [feed_url],
            |r| r.get(0),
        )?)
    }

    /// Follows a feed. Returns `false` when there is no room for another one; a feed
    /// that is already followed stays as it is.
    pub fn add_news_feed(
        &self,
        feed_url: &str,
        title: &str,
        site_url: &str,
        folder: &str,
    ) -> Result<bool> {
        let now = now_ms();
        let conn = self.connect()?;
        let added = conn.execute(
            "INSERT OR IGNORE INTO news_feeds(feed_url, title, site_url, folder, read_before_ms, created_at_ms)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE (SELECT COUNT(*) FROM news_feeds) < ?7",
            params![
                feed_url,
                title,
                site_url,
                folder,
                now - NEWS_BACKLOG_DAYS * DAY_MS,
                now,
                MAX_NEWS_FEEDS as i64
            ],
        )?;
        Ok(added > 0 || self.has_news_feed(feed_url)?)
    }

    /// Follows the feeds of a list in one go. Returns how many are new and how many
    /// found no room; those already followed stay as they are and count as neither.
    pub fn add_news_feeds(&self, feeds: &[OpmlFeed]) -> Result<(usize, usize)> {
        let now = now_ms();
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let mut room = MAX_NEWS_FEEDS.saturating_sub(tx.query_row(
            "SELECT COUNT(*) FROM news_feeds",
            [],
            |r| r.get::<_, i64>(0),
        )? as usize);
        let (mut added, mut skipped) = (0, 0);
        {
            let mut known = tx.prepare_cached("SELECT 1 FROM news_feeds WHERE feed_url=?1")?;
            let mut insert = tx.prepare_cached(
                "INSERT INTO news_feeds(feed_url, title, site_url, folder, read_before_ms, created_at_ms)
                 VALUES(?1,?2,?3,?4,?5,?6)",
            )?;
            for feed in feeds {
                if known.exists([&feed.feed_url])? {
                    continue;
                }
                if room == 0 {
                    skipped += 1;
                    continue;
                }
                insert.execute(params![
                    feed.feed_url,
                    feed.title,
                    feed.site_url,
                    feed.folder,
                    now - NEWS_BACKLOG_DAYS * DAY_MS,
                    now
                ])?;
                room -= 1;
                added += 1;
            }
        }
        tx.commit()?;
        Ok((added, skipped))
    }

    /// Changes the name or the folder of a feed. Returns whether it is followed.
    pub fn update_news_feed(
        &self,
        feed_url: &str,
        title: Option<&str>,
        folder: Option<&str>,
    ) -> Result<bool> {
        let changed = self.connect()?.execute(
            "UPDATE news_feeds SET title=COALESCE(?2, title), folder=COALESCE(?3, folder)
             WHERE feed_url=?1",
            params![feed_url, title, folder],
        )?;
        Ok(changed > 0)
    }

    /// Stops following a feed. Its saved articles stay saved.
    pub fn remove_news_feed(&self, feed_url: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM news_feeds WHERE feed_url=?1", [feed_url])?;
        tx.execute("DELETE FROM news_feed_state WHERE feed_url=?1", [feed_url])?;
        tx.execute(
            "DELETE FROM news_items WHERE feed_url=?1 AND item_id NOT IN
               (SELECT item_id FROM news_marks WHERE saved=1)",
            [feed_url],
        )?;
        tx.execute(
            "DELETE FROM news_marks WHERE feed_url=?1 AND saved=0",
            [feed_url],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Renames a folder; an empty `to` takes its feeds out of it.
    pub fn rename_news_folder(&self, from: &str, to: &str) -> Result<()> {
        self.connect()?.execute(
            "UPDATE news_feeds SET folder=?2 WHERE folder=?1",
            params![from, to],
        )?;
        Ok(())
    }

    /// Feeds to download now: all of them, or those not checked since `checked_before_ms`.
    pub fn news_feeds_to_check(
        &self,
        checked_before_ms: Option<i64>,
    ) -> Result<Vec<(String, NewsFeedState)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT f.feed_url, COALESCE(s.etag,''), COALESCE(s.last_modified,''),
               COALESCE(s.checked_at_ms,0)
             FROM news_feeds f LEFT JOIN news_feed_state s ON s.feed_url=f.feed_url
             WHERE COALESCE(s.checked_at_ms,0) < ?1 ORDER BY 4",
        )?;
        let rows = stmt.query_map([checked_before_ms.unwrap_or(i64::MAX)], |r| {
            Ok((
                r.get(0)?,
                NewsFeedState {
                    etag: r.get(1)?,
                    last_modified: r.get(2)?,
                    checked_at_ms: r.get(3)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records how a download went. `validators` are kept as they were when `None`.
    pub fn set_news_feed_state(
        &self,
        feed_url: &str,
        validators: Option<(&str, &str)>,
        icon_url: Option<&str>,
        error: &str,
    ) -> Result<()> {
        let (etag, last_modified) = validators.unzip();
        self.connect()?.execute(
            "INSERT INTO news_feed_state(feed_url, etag, last_modified, checked_at_ms, error, icon_url)
             VALUES(?1, COALESCE(?2,''), COALESCE(?3,''), ?4, ?5, COALESCE(?6,''))
             ON CONFLICT(feed_url) DO UPDATE SET
               etag=COALESCE(?2, etag), last_modified=COALESCE(?3, last_modified),
               checked_at_ms=?4, error=?5, icon_url=COALESCE(NULLIF(?6,''), icon_url)",
            params![feed_url, etag, last_modified, now_ms(), error, icon_url],
        )?;
        Ok(())
    }

    /// Stores what a download found and returns how many articles are new. An article
    /// without a date keeps the time it was first seen here.
    pub fn store_news_items(&self, feed_url: &str, items: &[NewsItemInput]) -> Result<usize> {
        let now = now_ms();
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let mut added = 0;
        {
            let mut insert = tx.prepare_cached(
                "INSERT INTO news_items(item_id, feed_url, link, title, author, summary,
                   content_html, image_url, published_ms, fetched_at_ms)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                 ON CONFLICT(item_id) DO UPDATE SET link=excluded.link, title=excluded.title,
                   author=excluded.author, summary=excluded.summary,
                   content_html=excluded.content_html, image_url=excluded.image_url,
                   published_ms=CASE WHEN ?11 THEN excluded.published_ms ELSE published_ms END",
            )?;
            let mut known = tx.prepare_cached("SELECT 1 FROM news_items WHERE item_id=?1")?;
            // Without dates the first of the feed is the newest: it gets the latest time.
            for (position, item) in items.iter().enumerate() {
                let id = news_item_id(feed_url, &item.guid);
                if !known.exists([&id])? {
                    added += 1;
                }
                let published = item
                    .published_ms
                    .map(|at| at.clamp(0, now))
                    .unwrap_or(now - position as i64);
                insert.execute(params![
                    id,
                    feed_url,
                    item.link,
                    item.title,
                    item.author,
                    item.summary,
                    item.content_html,
                    item.image_url,
                    published,
                    now,
                    item.published_ms.is_some()
                ])?;
            }
        }
        tx.execute(
            "DELETE FROM news_items WHERE feed_url=?1
               AND item_id NOT IN (SELECT item_id FROM news_marks WHERE saved=1)
               AND item_id NOT IN (SELECT item_id FROM news_items WHERE feed_url=?1
                 ORDER BY published_ms DESC, item_id LIMIT ?2)",
            params![feed_url, MAX_STORED_PER_FEED],
        )?;
        tx.commit()?;
        Ok(added)
    }

    /// Articles, the latest first. `cursor` is where the page before ended.
    pub fn list_news_items(
        &self,
        filter: NewsFilter,
        scope: NewsScope<'_>,
        limit: u32,
        cursor: Option<(i64, &str)>,
    ) -> Result<CollectionPage<NewsItem>> {
        let conn = self.connect()?;
        let limit = i64::from(limit.clamp(1, 100));
        let (cursor_ms, cursor_id) = cursor.unwrap_or((i64::MAX, ""));
        let mut args: Vec<rusqlite::types::Value> = vec![
            (now_ms() - NEWS_UNREAD_DAYS * DAY_MS).into(),
            cursor_ms.into(),
            cursor_id.to_string().into(),
            limit.into(),
        ];
        let sql = if filter == NewsFilter::Saved {
            // A saved article may be of a feed that is not followed any more, or not
            // downloaded on this device yet: the mark carries what the list shows.
            let scope = scope_sql(scope, &mut args);
            let scope = if scope.is_empty() {
                String::new()
            } else {
                format!(" AND f.feed_url IS NOT NULL{scope}")
            };
            format!(
                "SELECT m.item_id, m.feed_url, COALESCE(f.title, m.feed_title),
                   COALESCE(i.link, m.link), COALESCE(i.title, m.title), COALESCE(i.author,''),
                   COALESCE(i.summary, m.summary), COALESCE(i.image_url, m.image_url),
                   m.published_ms, m.read, 1
                 FROM news_marks m
                 LEFT JOIN news_items i ON i.item_id=m.item_id
                 LEFT JOIN news_feeds f ON f.feed_url=m.feed_url
                 WHERE m.saved=1 AND ?1=?1{scope}
                   AND (m.published_ms < ?2 OR (m.published_ms = ?2 AND m.item_id > ?3))
                 ORDER BY m.published_ms DESC, m.item_id LIMIT ?4"
            )
        } else {
            let scope = scope_sql(scope, &mut args);
            let unread = if filter == NewsFilter::Unread {
                format!(" AND {UNREAD}")
            } else {
                String::new()
            };
            format!(
                "SELECT i.item_id, i.feed_url, f.title, i.link, i.title, i.author, i.summary,
                   i.image_url, i.published_ms, NOT ({UNREAD}), COALESCE(m.saved,0)
                 FROM news_items i
                 JOIN news_feeds f ON f.feed_url=i.feed_url
                 LEFT JOIN news_marks m ON m.item_id=i.item_id
                 WHERE (i.published_ms < ?2 OR (i.published_ms = ?2 AND i.item_id > ?3)){scope}{unread}
                 ORDER BY i.published_ms DESC, i.item_id LIMIT ?4"
            )
        };
        let mut stmt = conn.prepare_cached(&sql)?;
        let items = stmt
            .query_map(rusqlite::params_from_iter(args), |r| {
                Ok(NewsItem {
                    item_id: r.get(0)?,
                    feed_url: r.get(1)?,
                    feed_title: r.get(2)?,
                    link: r.get(3)?,
                    title: r.get(4)?,
                    author: r.get(5)?,
                    summary: r.get(6)?,
                    image_url: r.get(7)?,
                    published_ms: r.get(8)?,
                    read: r.get(9)?,
                    saved: r.get(10)?,
                    content_html: None,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = items
            .last()
            .filter(|_| items.len() as i64 == limit)
            .map(|item| format!("{}:{}", item.published_ms, item.item_id));
        Ok(CollectionPage {
            total: items.len() as u64,
            items,
            next,
        })
    }

    /// One article with its text, if this device has it.
    pub fn get_news_item(&self, item_id: &str) -> Result<Option<NewsItem>> {
        let conn = self.connect()?;
        let found = conn
            .prepare_cached(&format!(
                "SELECT i.item_id, i.feed_url, COALESCE(f.title, m.feed_title, ''), i.link, i.title,
                   i.author, i.summary, i.image_url, i.published_ms,
                   CASE WHEN f.feed_url IS NULL THEN COALESCE(m.read,1) ELSE NOT ({UNREAD}) END,
                   COALESCE(m.saved,0), i.content_html
                 FROM news_items i
                 LEFT JOIN news_feeds f ON f.feed_url=i.feed_url
                 LEFT JOIN news_marks m ON m.item_id=i.item_id
                 WHERE i.item_id=?2"
            ))?
            .query_row(
                params![now_ms() - NEWS_UNREAD_DAYS * DAY_MS, item_id],
                |r| {
                    Ok(NewsItem {
                        item_id: r.get(0)?,
                        feed_url: r.get(1)?,
                        feed_title: r.get(2)?,
                        link: r.get(3)?,
                        title: r.get(4)?,
                        author: r.get(5)?,
                        summary: r.get(6)?,
                        image_url: r.get(7)?,
                        published_ms: r.get(8)?,
                        read: r.get(9)?,
                        saved: r.get(10)?,
                        content_html: Some(r.get(11)?),
                    })
                },
            )
            .optional()?;
        if found.is_some() {
            return Ok(found);
        }
        // Saved on another device and not downloaded here.
        let bare = conn
            .prepare_cached(
                "SELECT m.item_id, m.feed_url, COALESCE(f.title, m.feed_title), m.link, m.title,
                   m.summary, m.image_url, m.published_ms, m.read
                 FROM news_marks m LEFT JOIN news_feeds f ON f.feed_url=m.feed_url
                 WHERE m.item_id=?1 AND m.saved=1",
            )?
            .query_row([item_id], |r| {
                Ok(NewsItem {
                    item_id: r.get(0)?,
                    feed_url: r.get(1)?,
                    feed_title: r.get(2)?,
                    link: r.get(3)?,
                    title: r.get(4)?,
                    author: String::new(),
                    summary: r.get(5)?,
                    image_url: r.get(6)?,
                    published_ms: r.get(7)?,
                    read: r.get(8)?,
                    saved: true,
                    content_html: None,
                })
            })
            .optional()?;
        Ok(bare)
    }

    /// Marks an article as read or not, saved or not. Returns `false` for an article
    /// this device does not know. A mark that says nothing more than the feed is
    /// removed, so that it does not travel.
    pub fn set_news_mark(
        &self,
        item_id: &str,
        read: Option<bool>,
        saved: Option<bool>,
    ) -> Result<bool> {
        let Some(item) = self.get_news_item(item_id)? else {
            return Ok(false);
        };
        let read = read.unwrap_or(item.read);
        let saved = saved.unwrap_or(item.saved);
        let conn = self.connect()?;
        // Without a mark the article would be read or not by its date alone.
        let read_by_date: bool = conn
            .query_row(
                "SELECT i.published_ms <= f.read_before_ms OR i.published_ms <= ?2
                 FROM news_items i JOIN news_feeds f ON f.feed_url=i.feed_url WHERE i.item_id=?1",
                params![item_id, now_ms() - NEWS_UNREAD_DAYS * DAY_MS],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(true);
        if !saved && read == read_by_date {
            conn.execute("DELETE FROM news_marks WHERE item_id=?1", [item_id])?;
            return Ok(true);
        }
        // What the list of the saved shows where the article was never downloaded.
        let kept = |text: &str| {
            if saved {
                text.to_string()
            } else {
                String::new()
            }
        };
        conn.execute(
            "INSERT INTO news_marks(item_id, feed_url, read, saved, title, link, summary,
               image_url, feed_title, published_ms, updated_at_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(item_id) DO UPDATE SET read=excluded.read, saved=excluded.saved,
               title=excluded.title, link=excluded.link, summary=excluded.summary,
               image_url=excluded.image_url, feed_title=excluded.feed_title,
               published_ms=excluded.published_ms, updated_at_ms=excluded.updated_at_ms",
            params![
                item_id,
                item.feed_url,
                read,
                saved,
                kept(&item.title),
                kept(&item.link),
                kept(&item.summary),
                kept(&item.image_url),
                kept(&item.feed_title),
                item.published_ms,
                now_ms()
            ],
        )?;
        Ok(true)
    }

    /// Marks as read everything the feeds of `scope` published until now.
    pub fn mark_news_read(&self, scope: NewsScope<'_>) -> Result<()> {
        let now = now_ms();
        let mut args: Vec<rusqlite::types::Value> = vec![now.into()];
        let scope = scope_sql(scope, &mut args);
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            &format!(
                "UPDATE news_feeds AS f SET read_before_ms=?1 WHERE read_before_ms < ?1{scope}"
            ),
            rusqlite::params_from_iter(args.iter()),
        )?;
        // Marks that only said that an article was read, or not yet, say nothing now.
        tx.execute(
            &format!(
                "DELETE FROM news_marks WHERE saved=0 AND published_ms <= ?1 AND feed_url IN
                   (SELECT f.feed_url FROM news_feeds f WHERE 1{scope})"
            ),
            rusqlite::params_from_iter(args.iter()),
        )?;
        tx.execute(
            &format!(
                "UPDATE news_marks SET read=1, updated_at_ms=?1
                 WHERE saved=1 AND read=0 AND published_ms <= ?1 AND feed_url IN
                   (SELECT f.feed_url FROM news_feeds f WHERE 1{scope})"
            ),
            rusqlite::params_from_iter(args.iter()),
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn count_saved_news(&self) -> Result<u64> {
        Ok(self
            .connect()?
            .query_row("SELECT COUNT(*) FROM news_marks WHERE saved=1", [], |r| {
                r.get::<_, i64>(0)
            })? as u64)
    }

    /// Forgets the marks of articles too old to be new again, and the articles of
    /// feeds that another device stopped following.
    pub fn prune_news(&self) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM news_marks WHERE saved=0 AND updated_at_ms < ?1",
            [now_ms() - NEWS_MARK_DAYS * DAY_MS],
        )?;
        conn.execute(
            "DELETE FROM news_items WHERE feed_url NOT IN (SELECT feed_url FROM news_feeds)
               AND item_id NOT IN (SELECT item_id FROM news_marks WHERE saved=1)",
            [],
        )?;
        conn.execute(
            "DELETE FROM news_feed_state WHERE feed_url NOT IN (SELECT feed_url FROM news_feeds)",
            [],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    const BLOG: &str = "https://blog.example/feed.xml";
    const SKY: &str = "https://sky.example/atom.xml";

    fn open(dir: &TempDir) -> SocialDb {
        SocialDb::open(dir.path().join("social.db")).unwrap()
    }

    fn article(guid: &str, age_days: i64) -> NewsItemInput {
        NewsItemInput {
            guid: guid.into(),
            link: format!("https://x.example/{guid}"),
            title: format!("Title {guid}"),
            summary: format!("Summary {guid}"),
            content_html: format!("<p>{guid}</p>"),
            published_ms: Some(now_ms() - age_days * DAY_MS - 1000),
            ..Default::default()
        }
    }

    fn titles(page: &CollectionPage<NewsItem>) -> Vec<&str> {
        page.items.iter().map(|i| i.title.as_str()).collect()
    }

    fn unread(db: &SocialDb, feed: &str) -> u64 {
        db.list_news_feeds()
            .unwrap()
            .into_iter()
            .find(|f| f.feed_url == feed)
            .unwrap()
            .unread
    }

    #[test]
    fn feeds_are_followed_once_renamed_moved_and_removed() {
        let dir = TempDir::new("news-feeds");
        let db = open(&dir);
        assert!(db
            .add_news_feed(BLOG, "Blog", "https://blog.example/", "")
            .unwrap());
        assert!(db.add_news_feed(BLOG, "Other name", "", "Tech").unwrap());
        assert!(db.add_news_feed(SKY, "Sky", "", "Free time").unwrap());
        assert!(db.update_news_feed(BLOG, None, Some("Tech")).unwrap());
        assert!(db.update_news_feed(BLOG, Some("My blog"), None).unwrap());
        assert!(!db
            .update_news_feed("https://none.example/", Some("x"), None)
            .unwrap());
        let feeds = db.list_news_feeds().unwrap();
        assert_eq!(
            feeds
                .iter()
                .map(|f| (f.title.as_str(), f.folder.as_str()))
                .collect::<Vec<_>>(),
            [("Sky", "Free time"), ("My blog", "Tech")]
        );
        db.rename_news_folder("Tech", "Work").unwrap();
        db.rename_news_folder("Free time", "").unwrap();
        let folders: Vec<_> = db
            .list_news_feeds()
            .unwrap()
            .into_iter()
            .map(|f| f.folder)
            .collect();
        assert_eq!(folders, ["", "Work"]);
        db.remove_news_feed(SKY).unwrap();
        assert!(!db.has_news_feed(SKY).unwrap());
    }

    #[test]
    fn no_more_feeds_than_the_limit() {
        let dir = TempDir::new("news-limit");
        let db = open(&dir);
        for n in 0..MAX_NEWS_FEEDS {
            assert!(db
                .add_news_feed(&format!("https://f{n}.example/"), "f", "", "")
                .unwrap());
        }
        assert!(!db.add_news_feed(BLOG, "one too many", "", "").unwrap());
        // Following again a feed of a full list is no error.
        assert!(db
            .add_news_feed("https://f0.example/", "f", "", "")
            .unwrap());

        // A list takes the room there is and says what was left out.
        db.remove_news_feed("https://f1.example/").unwrap();
        let listed = |url: &str| OpmlFeed {
            feed_url: url.into(),
            title: "listed".into(),
            site_url: String::new(),
            folder: "Tech".into(),
        };
        let list = [listed("https://f0.example/"), listed(BLOG), listed(SKY)];
        assert_eq!(db.add_news_feeds(&list).unwrap(), (1, 1));
        assert!(db.has_news_feed(BLOG).unwrap() && !db.has_news_feed(SKY).unwrap());
    }

    #[test]
    fn articles_are_listed_newest_first_and_only_the_recent_ones_are_new() {
        let dir = TempDir::new("news-items");
        let db = open(&dir);
        db.add_news_feed(BLOG, "Blog", "", "Tech").unwrap();
        db.add_news_feed(SKY, "Sky", "", "").unwrap();
        let blog = [
            article("b-new", 0),
            article("b-week", 6),
            article("b-old", 20),
        ];
        assert_eq!(db.store_news_items(BLOG, &blog).unwrap(), 3);
        // The same download again adds nothing.
        assert_eq!(db.store_news_items(BLOG, &blog).unwrap(), 0);
        db.store_news_items(SKY, &[article("s-new", 1)]).unwrap();

        let all = db
            .list_news_items(NewsFilter::All, NewsScope::default(), 50, None)
            .unwrap();
        assert_eq!(
            titles(&all),
            ["Title b-new", "Title s-new", "Title b-week", "Title b-old"]
        );
        assert_eq!(all.items[0].feed_title, "Blog");
        // What was published more than a week before the feed was added is not new.
        assert_eq!(
            all.items.iter().map(|i| i.read).collect::<Vec<_>>(),
            [false, false, false, true]
        );
        assert_eq!((unread(&db, BLOG), unread(&db, SKY)), (2, 1));

        let tech = NewsScope {
            folder: Some("Tech"),
            ..Default::default()
        };
        let unread_tech = db
            .list_news_items(NewsFilter::Unread, tech, 50, None)
            .unwrap();
        assert_eq!(titles(&unread_tech), ["Title b-new", "Title b-week"]);
        let of_sky = NewsScope {
            feed: Some(SKY),
            ..Default::default()
        };
        assert_eq!(
            titles(
                &db.list_news_items(NewsFilter::All, of_sky, 50, None)
                    .unwrap()
            ),
            ["Title s-new"]
        );

        let first = db
            .list_news_items(NewsFilter::All, NewsScope::default(), 3, None)
            .unwrap();
        let (at, id) = first.next.as_deref().unwrap().split_once(':').unwrap();
        let second = db
            .list_news_items(
                NewsFilter::All,
                NewsScope::default(),
                3,
                Some((at.parse().unwrap(), id)),
            )
            .unwrap();
        assert_eq!(titles(&second), ["Title b-old"]);
        assert!(second.next.is_none());
    }

    #[test]
    fn marks_say_what_was_read_and_saved() {
        let dir = TempDir::new("news-marks");
        let db = open(&dir);
        db.add_news_feed(BLOG, "Blog", "", "").unwrap();
        db.store_news_items(
            BLOG,
            &[article("a", 0), article("b", 1), article("old", 20)],
        )
        .unwrap();
        let (a, b, old) = (
            news_item_id(BLOG, "a"),
            news_item_id(BLOG, "b"),
            news_item_id(BLOG, "old"),
        );
        let marks = |db: &SocialDb| -> i64 {
            db.connect()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM news_marks", [], |r| r.get(0))
                .unwrap()
        };
        assert!(db.set_news_mark(&a, Some(true), None).unwrap());
        assert!(!db.set_news_mark("unknown", Some(true), None).unwrap());
        assert_eq!(unread(&db, BLOG), 1);
        assert!(db.get_news_item(&a).unwrap().unwrap().read);
        // Back to what its date says: the mark goes away.
        db.set_news_mark(&a, Some(false), None).unwrap();
        assert_eq!((unread(&db, BLOG), marks(&db)), (2, 0));
        // An old article can be made new again.
        db.set_news_mark(&old, Some(false), None).unwrap();
        assert_eq!((unread(&db, BLOG), marks(&db)), (3, 1));

        db.set_news_mark(&b, None, Some(true)).unwrap();
        let saved = db
            .list_news_items(NewsFilter::Saved, NewsScope::default(), 50, None)
            .unwrap();
        assert_eq!(titles(&saved), ["Title b"]);
        assert!(!saved.items[0].read && saved.items[0].saved);
        assert_eq!(db.count_saved_news().unwrap(), 1);

        db.mark_news_read(NewsScope::default()).unwrap();
        assert_eq!(unread(&db, BLOG), 0);
        // Only the saved one still needs a mark.
        assert_eq!(marks(&db), 1);
        assert!(db.get_news_item(&b).unwrap().unwrap().read);
        // What arrives later is new.
        std::thread::sleep(std::time::Duration::from_millis(3));
        let mut late = article("late", 0);
        late.published_ms = None;
        db.store_news_items(BLOG, &[late]).unwrap();
        assert_eq!(unread(&db, BLOG), 1);

        db.set_news_mark(&b, None, Some(false)).unwrap();
        assert_eq!((db.count_saved_news().unwrap(), marks(&db)), (0, 0));
    }

    #[test]
    fn a_saved_article_outlives_its_feed_and_shows_without_its_text() {
        let dir = TempDir::new("news-saved");
        let db = open(&dir);
        db.add_news_feed(BLOG, "Blog", "", "").unwrap();
        db.store_news_items(BLOG, &[article("keep", 2), article("drop", 3)])
            .unwrap();
        let keep = news_item_id(BLOG, "keep");
        db.set_news_mark(&keep, None, Some(true)).unwrap();
        db.set_news_mark(&news_item_id(BLOG, "drop"), Some(true), None)
            .unwrap();
        db.remove_news_feed(BLOG).unwrap();
        let saved = db
            .list_news_items(NewsFilter::Saved, NewsScope::default(), 50, None)
            .unwrap();
        assert_eq!(titles(&saved), ["Title keep"]);
        assert_eq!(saved.items[0].feed_title, "Blog");
        assert_eq!(
            db.get_news_item(&keep)
                .unwrap()
                .unwrap()
                .content_html
                .as_deref(),
            Some("<p>keep</p>")
        );
        assert!(db
            .get_news_item(&news_item_id(BLOG, "drop"))
            .unwrap()
            .is_none());
        // As on a device that received the mark and never downloaded the article.
        db.connect()
            .unwrap()
            .execute("DELETE FROM news_items", [])
            .unwrap();
        let bare = db.get_news_item(&keep).unwrap().unwrap();
        assert_eq!(
            (bare.title.as_str(), bare.content_html),
            ("Title keep", None)
        );
        assert_eq!(bare.link, "https://x.example/keep");
    }

    #[test]
    fn each_feed_keeps_a_bounded_number_of_articles() {
        let dir = TempDir::new("news-bound");
        let db = open(&dir);
        db.add_news_feed(BLOG, "Blog", "", "").unwrap();
        let first: Vec<_> = (0..150).map(|n| article(&format!("a{n}"), 40)).collect();
        db.store_news_items(BLOG, &first).unwrap();
        db.set_news_mark(&news_item_id(BLOG, "a0"), None, Some(true))
            .unwrap();
        let second: Vec<_> = (0..150).map(|n| article(&format!("b{n}"), 1)).collect();
        db.store_news_items(BLOG, &second).unwrap();
        let stored: i64 = db
            .connect()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM news_items", [], |r| r.get(0))
            .unwrap();
        // The newest ones, plus the saved one that fell out of them.
        assert!((MAX_STORED_PER_FEED..=MAX_STORED_PER_FEED + 1).contains(&stored));
        assert!(db
            .get_news_item(&news_item_id(BLOG, "a0"))
            .unwrap()
            .is_some());
        assert!(db
            .get_news_item(&news_item_id(BLOG, "b0"))
            .unwrap()
            .is_some());
    }

    #[test]
    fn downloads_remember_what_to_ask_next_time() {
        let dir = TempDir::new("news-state");
        let db = open(&dir);
        db.add_news_feed(BLOG, "Blog", "", "").unwrap();
        db.add_news_feed(SKY, "Sky", "", "").unwrap();
        assert_eq!(db.news_feeds_to_check(Some(now_ms())).unwrap().len(), 2);
        db.set_news_feed_state(
            BLOG,
            Some(("\"v1\"", "Mon")),
            Some("https://blog.example/i.png"),
            "",
        )
        .unwrap();
        db.set_news_feed_state(BLOG, None, None, "http_500")
            .unwrap();
        let due = db.news_feeds_to_check(Some(now_ms() - 60_000)).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0, SKY);
        let all = db.news_feeds_to_check(None).unwrap();
        let blog = &all.iter().find(|(url, _)| url == BLOG).unwrap().1;
        assert_eq!(
            (blog.etag.as_str(), blog.last_modified.as_str()),
            ("\"v1\"", "Mon")
        );
        let feed = &db.list_news_feeds().unwrap()[0];
        assert_eq!(
            (feed.error.as_str(), feed.icon_url.as_str()),
            ("http_500", "https://blog.example/i.png")
        );
    }

    #[test]
    fn old_marks_and_articles_of_unfollowed_feeds_are_forgotten() {
        let dir = TempDir::new("news-prune");
        let db = open(&dir);
        db.add_news_feed(BLOG, "Blog", "", "").unwrap();
        db.store_news_items(BLOG, &[article("a", 0), article("s", 0)])
            .unwrap();
        db.set_news_mark(&news_item_id(BLOG, "a"), Some(true), None)
            .unwrap();
        db.set_news_mark(&news_item_id(BLOG, "s"), None, Some(true))
            .unwrap();
        let conn = db.connect().unwrap();
        conn.execute("UPDATE news_marks SET updated_at_ms=1", [])
            .unwrap();
        // As when another device stopped following the feed.
        conn.execute("DELETE FROM news_feeds", []).unwrap();
        drop(conn);
        db.prune_news().unwrap();
        let conn = db.connect().unwrap();
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!((count("news_marks"), count("news_items")), (1, 1));
    }
}

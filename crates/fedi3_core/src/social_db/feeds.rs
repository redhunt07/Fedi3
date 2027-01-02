/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Global and federated feeds.
use super::*;

#[derive(Debug, Clone)]
pub struct GlobalFeedItem {
    pub activity_id: String,
    pub created_at_ms: i64,
    pub actor_id: Option<String>,
    pub activity_json: Vec<u8>,
}

/// A public post read from the relay that hosts its author.
#[derive(Debug, Clone)]
pub struct NetworkPost {
    pub object_id: String,
    pub activity_id: String,
    pub actor_id: String,
    pub published_ms: i64,
    pub activity_json: Vec<u8>,
}

impl SocialDb {
    /// Adds the posts that no feed has yet and drops the deleted ones from the Fedi3 feed.
    /// Returns how many were added.
    pub fn store_network_posts(&self, posts: &[NetworkPost], deleted: &[String]) -> Result<usize> {
        if posts.is_empty() && deleted.is_empty() {
            return Ok(0);
        }
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let mut added = 0;
        {
            // One pass over the feeds, instead of a search for each post.
            let created = |table: &str| -> Result<Vec<(String, String)>> {
                let rows = tx
                    .prepare(&format!(
                        "SELECT activity_id, json_extract(json, '$.object.id')
                         FROM (SELECT activity_id, CAST(activity_json AS TEXT) AS json FROM {table})
                         WHERE CASE WHEN json_valid(json)
                           THEN json_extract(json, '$.type') = 'Create'
                             AND json_type(json, '$.object.id') = 'text'
                           ELSE 0 END"
                    ))?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(rows)
            };
            let deleted: std::collections::HashSet<&str> =
                deleted.iter().map(String::as_str).collect();
            let mut known = std::collections::HashSet::new();
            for (activity_id, object_id) in created("global_feed")? {
                if deleted.contains(object_id.as_str()) {
                    tx.execute(
                        "DELETE FROM global_feed WHERE activity_id=?1",
                        [activity_id],
                    )?;
                } else {
                    known.insert(object_id);
                }
            }
            known.extend(created("federated_feed")?.into_iter().map(|(_, id)| id));

            let mut removed =
                tx.prepare("SELECT 1 FROM objects WHERE object_id=?1 AND deleted=1")?;
            let mut insert = tx.prepare(
                "INSERT OR IGNORE INTO global_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for post in posts {
                if known.contains(&post.object_id) || removed.exists([&post.object_id])? {
                    continue;
                }
                added += insert.execute(params![
                    post.activity_id,
                    post.published_ms,
                    post.actor_id,
                    post.activity_json.len() as i64,
                    now_ms(),
                    post.activity_json
                ])?;
            }
        }
        tx.commit()?;
        let mut authors: Vec<String> = posts.iter().map(|p| p.actor_id.clone()).collect();
        authors.sort();
        authors.dedup();
        self.mark_fedi3_actors(&authors)?;
        Ok(added)
    }

    /// Drops the copy read from a relay when the activity of its author arrives.
    pub fn remove_network_copy(&self, activity: &serde_json::Value) -> Result<()> {
        if activity["type"] == "Create" {
            if let Some(object_id) = activity["object"]["id"].as_str() {
                self.connect()?.execute(
                    "DELETE FROM global_feed WHERE activity_id=?1",
                    [crate::ap::note_activity_id(object_id)],
                )?;
            }
        }
        Ok(())
    }

    pub fn insert_global_feed_item(
        &self,
        activity_id: &str,
        actor_id: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        let size_bytes: i64 = activity_json.len().try_into().unwrap_or(i64::MAX);
        conn.execute(
            r#"
            INSERT OR IGNORE INTO global_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![activity_id, now, actor_id, size_bytes, now, activity_json],
        )?;
        Ok(())
    }

    pub fn insert_federated_feed_item(
        &self,
        activity_id: &str,
        actor_id: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        let size_bytes: i64 = activity_json.len().try_into().unwrap_or(i64::MAX);
        conn.execute(
            r#"
            INSERT OR IGNORE INTO federated_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![activity_id, now, actor_id, size_bytes, now, activity_json],
        )?;
        Ok(())
    }

    pub fn global_feed_actor_stats_since(
        &self,
        actor_id: &str,
        since_ms: i64,
    ) -> Result<(u64, u64)> {
        let conn = self.connect()?;
        let (count, bytes): (u64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size_bytes), 0) FROM global_feed WHERE actor_id=?1 AND created_at_ms>=?2",
            params![actor_id, since_ms],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)?)),
        )?;
        Ok((count, bytes.max(0) as u64))
    }

    /// Discover combines the public P2P and federation caches, excluding private
    /// inbox/outbox history. Of an activity in both, the newest copy is kept: written this
    /// way, both tables are read in order of time and only as far as the page goes.
    pub fn list_discover_feed(
        &self,
        limit: u32,
        cursor: Option<(i64, &str)>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 200) as i64;
        let total = conn.query_row(
            "SELECT COUNT(*) FROM (SELECT activity_id FROM global_feed UNION SELECT activity_id FROM federated_feed)",
            [],
            |row| row.get::<_, i64>(0),
        )? as u64;
        let mut stmt = conn.prepare(
            r#"
            SELECT activity_id, created_at_ms, actor_id, activity_json FROM (
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed g
              WHERE (?1 IS NULL OR created_at_ms < ?1 OR (created_at_ms=?1 AND activity_id < ?2))
                AND NOT EXISTS (
                  SELECT 1 FROM federated_feed f
                  WHERE f.activity_id=g.activity_id AND f.created_at_ms > g.created_at_ms
                )
              UNION ALL
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed f
              WHERE (?1 IS NULL OR created_at_ms < ?1 OR (created_at_ms=?1 AND activity_id < ?2))
                AND NOT EXISTS (
                  SELECT 1 FROM global_feed g
                  WHERE g.activity_id=f.activity_id AND g.created_at_ms >= f.created_at_ms
                )
            )
            ORDER BY created_at_ms DESC, activity_id DESC LIMIT ?3
            "#,
        )?;
        let (cursor_ms, cursor_id) = cursor.map_or((None, None), |(ms, id)| (Some(ms), Some(id)));
        let items = stmt
            .query_map(params![cursor_ms, cursor_id, limit], |row| {
                Ok(GlobalFeedItem {
                    activity_id: row.get(0)?,
                    created_at_ms: row.get(1)?,
                    actor_id: row.get(2)?,
                    activity_json: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = if items.len() as i64 == limit {
            items
                .last()
                .map(|item| format!("{}:{}", item.created_at_ms, item.activity_id))
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    /// Best-effort backfill so the local DHT/global timeline can show our own previously
    /// published public activities (useful after upgrades).
    pub fn backfill_global_feed_from_outbox(&self, limit: u32) -> Result<u64> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 2000) as i64;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, activity_json, created_at_ms
            FROM outbox_items
            ORDER BY created_at_ms DESC
            LIMIT ?1
            "#,
        )?;
        let mut rows = stmt.query(params![limit])?;
        let mut inserted = 0u64;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let bytes: Vec<u8> = row.get(1)?;
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                continue;
            };
            if !is_public_activity_value(&v) {
                continue;
            }
            // Dated when it was published: as of now, it would stand above the posts of others.
            let created_at_ms: i64 = row.get(2)?;
            conn.execute(
                "INSERT INTO global_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json)
                 VALUES (?1, ?2, NULL, ?3, ?4, ?5)
                 ON CONFLICT(activity_id) DO UPDATE SET created_at_ms=excluded.created_at_ms",
                params![id, created_at_ms, bytes.len() as i64, now_ms(), bytes],
            )?;
            inserted = inserted.saturating_add(1);
        }
        Ok(inserted)
    }
}

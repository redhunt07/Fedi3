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

impl SocialDb {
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
    /// inbox/outbox history. Deduplicate before applying the pagination window.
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
            WITH candidates AS (
              SELECT activity_id, created_at_ms, actor_id, activity_json, 0 AS priority FROM global_feed
              UNION ALL
              SELECT activity_id, created_at_ms, actor_id, activity_json, 1 AS priority FROM federated_feed
            ), ranked AS (
              SELECT *, ROW_NUMBER() OVER (
                PARTITION BY activity_id ORDER BY created_at_ms DESC, priority ASC
              ) AS row_num FROM candidates
            )
            SELECT activity_id, created_at_ms, actor_id, activity_json FROM ranked
            WHERE row_num=1 AND (
              ?1 IS NULL OR created_at_ms < ?1 OR (created_at_ms=?1 AND activity_id < ?2)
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
        let limit = limit.min(2000).max(1) as i64;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, activity_json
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
            if self.insert_global_feed_item(&id, None, bytes).is_ok() {
                inserted = inserted.saturating_add(1);
            }
        }
        Ok(inserted)
    }
}

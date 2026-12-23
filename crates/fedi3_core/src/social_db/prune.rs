/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Removal of old data to stay within the storage limits.
use super::*;

/// Condition on `media_items m`: the file belongs to this account.
pub(super) const OWN_MEDIA: &str =
    "EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || TRIM(m.actor_id, '/'))";

impl SocialDb {
    pub fn prune_inbox_quota_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM inbox_quota WHERE updated_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    pub fn prune_audit_events_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM audit_events WHERE created_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    pub fn prune_global_feed_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let conn = self.connect()?;
        // SQLite compatibility: some builds don't support `DELETE ... LIMIT`.
        let deleted = conn.execute(
            r#"
            DELETE FROM global_feed
            WHERE activity_id IN (
              SELECT activity_id
              FROM global_feed
              WHERE created_at_ms < ?1
              ORDER BY created_at_ms ASC
              LIMIT ?2
            )
            "#,
            params![cutoff_ms, limit as i64],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_global_feed_to_max(&self, max_items: u32) -> Result<u64> {
        let conn = self.connect()?;
        let max_items = max_items.max(1) as i64;
        let deleted = conn.execute(
            r#"
            DELETE FROM global_feed
            WHERE activity_id IN (
              SELECT activity_id FROM global_feed
              ORDER BY created_at_ms DESC
              LIMIT -1 OFFSET ?1
            )
            "#,
            params![max_items],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_federated_feed_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let conn = self.connect()?;
        // SQLite compatibility: some builds don't support `DELETE ... LIMIT`.
        let deleted = conn.execute(
            r#"
            DELETE FROM federated_feed
            WHERE activity_id IN (
              SELECT activity_id
              FROM federated_feed
              WHERE created_at_ms < ?1
              ORDER BY created_at_ms ASC
              LIMIT ?2
            )
            "#,
            params![cutoff_ms, limit as i64],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_federated_feed_to_max(&self, max_items: u32) -> Result<u64> {
        let conn = self.connect()?;
        let max_items = max_items.max(1) as i64;
        let deleted = conn.execute(
            r#"
            DELETE FROM federated_feed
            WHERE activity_id IN (
              SELECT activity_id FROM federated_feed
              ORDER BY created_at_ms DESC
              LIMIT -1 OFFSET ?1
            )
            "#,
            params![max_items],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_media_per_actor_other(
        &self,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<Vec<String>> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;

        let ids = {
            let mut stmt = conn.prepare(&format!(
                r#"
                SELECT id FROM (
                  SELECT m.id,
                         ROW_NUMBER() OVER (PARTITION BY m.actor_id ORDER BY m.created_at_ms DESC) AS rn
                  FROM media_items m
                  LEFT JOIN actor_meta am ON m.actor_id = am.actor_id
                  LEFT JOIN following f ON m.actor_id = f.actor_id
                  WHERE m.actor_id IS NOT NULL
                    AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                    AND NOT {OWN_MEDIA}
                )
                WHERE rn > ?1
                LIMIT ?2
                "#
            ))?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut local_names: Vec<String> = Vec::new();
        for id in &ids {
            if let Ok(Some(l)) = conn
                .query_row(
                    "SELECT local_name FROM media_items WHERE id=?1",
                    params![id],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
            {
                if let Some(n) = l {
                    local_names.push(n);
                }
            }
        }

        let tx = conn.transaction()?;
        for id in &ids {
            let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(local_names)
    }

    pub fn prune_media_per_actor_followed_fedi3(
        &self,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<Vec<String>> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;

        let ids = {
            let mut stmt = conn.prepare(
                r#"
                SELECT id FROM (
                  SELECT m.id,
                         ROW_NUMBER() OVER (PARTITION BY m.actor_id ORDER BY m.created_at_ms DESC) AS rn
                  FROM media_items m
                  JOIN actor_meta am ON m.actor_id = am.actor_id
                  JOIN following f ON m.actor_id = f.actor_id
                  WHERE m.actor_id IS NOT NULL
                    AND am.is_fedi3=1
                    AND f.status=1
                )
                WHERE rn > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut local_names: Vec<String> = Vec::new();
        for id in &ids {
            if let Ok(Some(l)) = conn
                .query_row(
                    "SELECT local_name FROM media_items WHERE id=?1",
                    params![id],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
            {
                if let Some(n) = l {
                    local_names.push(n);
                }
            }
        }

        let tx = conn.transaction()?;
        for id in &ids {
            let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(local_names)
    }

    pub fn prune_inbox_items(&self, max_items: u32) -> Result<u64> {
        let conn = self.connect()?;
        let max_items = max_items.max(1) as i64;
        let deleted = conn.execute(
            r#"
            DELETE FROM inbox_items
            WHERE activity_id IN (
              SELECT activity_id FROM inbox_items
              ORDER BY created_at_ms DESC
              LIMIT -1 OFFSET ?1
            )
            "#,
            params![max_items],
        )?;
        Ok(deleted as u64)
    }

    pub fn prune_inbox_seen_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM inbox_seen WHERE seen_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    pub fn prune_objects_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT object_id FROM objects
                WHERE updated_at_ms < ?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![cutoff_ms, limit], |r| r.get::<_, String>(0))?;
            let ids = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            ids
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_other_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT o.object_id
                FROM objects o
                LEFT JOIN actor_meta am ON o.actor_id = am.actor_id
                LEFT JOIN following f ON o.actor_id = f.actor_id
                WHERE o.updated_at_ms < ?1
                  AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![cutoff_ms, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_followed_fedi3_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT o.object_id
                FROM objects o
                JOIN actor_meta am ON o.actor_id = am.actor_id
                JOIN following f ON o.actor_id = f.actor_id
                WHERE o.updated_at_ms < ?1
                  AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND am.is_fedi3=1
                  AND f.status=1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![cutoff_ms, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_per_actor_other(&self, max_per_actor: u32, limit: u32) -> Result<u64> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT object_id FROM (
                  SELECT o.object_id,
                         ROW_NUMBER() OVER (PARTITION BY o.actor_id ORDER BY o.updated_at_ms DESC) AS rn
                  FROM objects o
                  LEFT JOIN actor_meta am ON o.actor_id = am.actor_id
                  LEFT JOIN following f ON o.actor_id = f.actor_id
                  WHERE o.actor_id IS NOT NULL
                    AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                    AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                )
                WHERE rn > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_objects_per_actor_followed_fedi3(
        &self,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<u64> {
        let max_per_actor = max_per_actor.max(1) as i64;
        let limit = limit.max(1) as i64;
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = {
            let mut stmt = tx.prepare(
                r#"
                SELECT object_id FROM (
                  SELECT o.object_id,
                         ROW_NUMBER() OVER (PARTITION BY o.actor_id ORDER BY o.updated_at_ms DESC) AS rn
                  FROM objects o
                  JOIN actor_meta am ON o.actor_id = am.actor_id
                  JOIN following f ON o.actor_id = f.actor_id
                  WHERE o.actor_id IS NOT NULL
                    AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                    AND am.is_fedi3=1
                    AND f.status=1
                )
                WHERE rn > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_per_actor, limit], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if ids.is_empty() {
            return Ok(0);
        }
        for id in &ids {
            let _ = tx.execute(
                "DELETE FROM object_attachments WHERE object_id=?1",
                params![id],
            )?;
            let _ = tx.execute("DELETE FROM object_meta WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM object_tags WHERE object_id=?1", params![id])?;
            let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![id])?;
        }
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    pub fn prune_object_bytes_per_actor_other(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<u64> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        // Pick actors that exceed the budget (best-effort).
        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(
                r#"
                SELECT o.actor_id
                FROM objects o
                LEFT JOIN actor_meta am ON o.actor_id = am.actor_id
                LEFT JOIN following f ON o.actor_id = f.actor_id
                WHERE o.actor_id IS NOT NULL AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                GROUP BY o.actor_id
                HAVING SUM(o.size_bytes) > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        if actor_ids.is_empty() {
            return Ok(0);
        }

        let tx = conn.transaction()?;
        let mut deleted: u64 = 0;
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size_bytes),0) FROM objects WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT object_id, size_bytes
                FROM objects
                WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))
                ORDER BY last_access_ms ASC, updated_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (obj_id, sz) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute(
                    "DELETE FROM object_attachments WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_meta WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_tags WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![obj_id])?;
                deleted += 1;
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn prune_object_bytes_per_actor_followed_fedi3(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<u64> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(
                r#"
                SELECT o.actor_id
                FROM objects o
                JOIN actor_meta am ON o.actor_id = am.actor_id
                JOIN following f ON o.actor_id = f.actor_id
                WHERE o.actor_id IS NOT NULL AND COALESCE(o.pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(o.actor_id,''),CASE WHEN json_valid(CAST(o.object_json AS TEXT)) THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))
                  AND am.is_fedi3=1 AND f.status=1
                GROUP BY o.actor_id
                HAVING SUM(o.size_bytes) > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        if actor_ids.is_empty() {
            return Ok(0);
        }

        let tx = conn.transaction()?;
        let mut deleted: u64 = 0;
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size_bytes),0) FROM objects WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT object_id, size_bytes
                FROM objects
                WHERE actor_id=?1 AND COALESCE(pinned,0)=0 AND NOT EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(NULLIF(objects.actor_id,''),CASE WHEN json_valid(CAST(objects.object_json AS TEXT)) THEN json_extract(CAST(objects.object_json AS TEXT),'$.attributedTo') END))
                ORDER BY last_access_ms ASC, updated_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (obj_id, sz) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute(
                    "DELETE FROM object_attachments WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_meta WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute(
                    "DELETE FROM object_tags WHERE object_id=?1",
                    params![obj_id],
                )?;
                let _ = tx.execute("DELETE FROM objects WHERE object_id=?1", params![obj_id])?;
                deleted += 1;
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn prune_media_bytes_per_actor_other(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<Vec<String>> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(&format!(
                r#"
                SELECT m.actor_id
                FROM media_items m
                LEFT JOIN actor_meta am ON m.actor_id = am.actor_id
                LEFT JOIN following f ON m.actor_id = f.actor_id
                WHERE m.actor_id IS NOT NULL AND m.local_name IS NOT NULL
                  AND NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)
                  AND NOT {OWN_MEDIA}
                GROUP BY m.actor_id
                HAVING SUM(m.size) > ?1
                LIMIT ?2
                "#
            ))?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if actor_ids.is_empty() {
            return Ok(Vec::new());
        }

        let tx = conn.transaction()?;
        let mut local_names: Vec<String> = Vec::new();
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size),0) FROM media_items WHERE actor_id=?1 AND local_name IS NOT NULL",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT id, size, local_name
                FROM media_items
                WHERE actor_id=?1 AND local_name IS NOT NULL
                ORDER BY last_access_ms ASC, created_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (id, sz, local) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
                local_names.push(local);
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(local_names)
    }

    pub fn prune_media_bytes_per_actor_followed_fedi3(
        &self,
        max_bytes: u64,
        max_actors: u32,
        max_deletes: u32,
    ) -> Result<Vec<String>> {
        let max_actors = max_actors.max(1) as i64;
        let max_deletes = max_deletes.max(1) as i64;
        let mut conn = self.connect()?;

        let actor_ids: Vec<String> = {
            let mut stmt = conn.prepare(
                r#"
                SELECT m.actor_id
                FROM media_items m
                JOIN actor_meta am ON m.actor_id = am.actor_id
                JOIN following f ON m.actor_id = f.actor_id
                WHERE m.actor_id IS NOT NULL AND m.local_name IS NOT NULL
                  AND am.is_fedi3=1 AND f.status=1
                GROUP BY m.actor_id
                HAVING SUM(m.size) > ?1
                LIMIT ?2
                "#,
            )?;
            let rows = stmt.query_map(params![max_bytes as i64, max_actors], |r| {
                r.get::<_, String>(0)
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        if actor_ids.is_empty() {
            return Ok(Vec::new());
        }

        let tx = conn.transaction()?;
        let mut local_names: Vec<String> = Vec::new();
        for actor_id in actor_ids {
            let mut total: i64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(size),0) FROM media_items WHERE actor_id=?1 AND local_name IS NOT NULL",
                    params![actor_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if total as u64 <= max_bytes {
                continue;
            }

            let mut stmt = tx.prepare(
                r#"
                SELECT id, size, local_name
                FROM media_items
                WHERE actor_id=?1 AND local_name IS NOT NULL
                ORDER BY last_access_ms ASC, created_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let rows = stmt
                .query_map(params![actor_id, max_deletes], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            for (id, sz, local) in rows {
                if total as u64 <= max_bytes {
                    break;
                }
                let _ = tx.execute("DELETE FROM media_items WHERE id=?1", params![id])?;
                local_names.push(local);
                total = total.saturating_sub(sz.max(0));
            }
        }
        tx.commit()?;
        Ok(local_names)
    }
}

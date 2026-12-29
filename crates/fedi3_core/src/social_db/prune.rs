/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Removal of old data to stay within the storage limits.
use super::*;

/// Condition on `media_items m`: the file belongs to this account.
pub(super) const OWN_MEDIA: &str =
    "EXISTS (SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || TRIM(m.actor_id, '/'))";

/// Condition on `objects o`: a copy that can be downloaded again, neither pinned nor
/// written by this account.
const DISPOSABLE_OBJECT: &str = "COALESCE(o.pinned,0)=0 AND NOT EXISTS (
    SELECT 1 FROM local_meta own WHERE own.key='owned_actor:' || COALESCE(
      NULLIF(o.actor_id,''),
      CASE WHEN json_valid(CAST(o.object_json AS TEXT))
        THEN json_extract(CAST(o.object_json AS TEXT),'$.attributedTo') END))";

/// Whose data a storage limit applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authors {
    /// Fedi3 accounts followed by this one, which accepted the request.
    FollowedFedi3,
    /// Everyone else.
    Others,
}

impl Authors {
    /// Condition on the tables of [`join_authors`].
    fn condition(self) -> &'static str {
        match self {
            Self::FollowedFedi3 => "(am.is_fedi3=1 AND f.status=1)",
            Self::Others => "NOT (COALESCE(am.is_fedi3,0)=1 AND COALESCE(f.status,0)=1)",
        }
    }
}

/// Joins what is known about the author of each row of the table called `alias`.
fn join_authors(alias: &str) -> String {
    format!(
        "LEFT JOIN actor_meta am ON {alias}.actor_id = am.actor_id
         LEFT JOIN following f ON {alias}.actor_id = f.actor_id"
    )
}

/// How much to delete in one go when an author takes up too many bytes.
#[derive(Clone, Copy, Debug)]
pub struct ByteLimit {
    pub max_bytes: u64,
    /// Authors handled in one call.
    pub max_actors: u32,
    /// Rows deleted for each author in one call.
    pub max_deletes: u32,
}

fn delete_objects(tx: &rusqlite::Transaction, ids: &[String]) -> Result<()> {
    for table in [
        "object_attachments",
        "object_meta",
        "object_tags",
        "search_index",
        "objects",
    ] {
        let mut stmt = tx.prepare(&format!("DELETE FROM {table} WHERE object_id=?1"))?;
        for id in ids {
            stmt.execute([id])?;
        }
    }
    Ok(())
}

fn text_column(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params, |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Takes the first rows until what is left of `total` fits in `max`.
fn take_until_fits<T>(rows: Vec<(T, i64)>, mut total: i64, max: u64) -> Vec<T> {
    let mut taken = Vec::new();
    for (row, size) in rows {
        if total.max(0) as u64 <= max {
            break;
        }
        taken.push(row);
        total -= size.max(0);
    }
    taken
}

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
        self.prune_oldest("global_feed", cutoff_ms, limit)
    }

    pub fn prune_global_feed_to_max(&self, max_items: u32) -> Result<u64> {
        self.prune_to_max("global_feed", max_items)
    }

    pub fn prune_federated_feed_before(&self, cutoff_ms: i64, limit: u32) -> Result<u64> {
        self.prune_oldest("federated_feed", cutoff_ms, limit)
    }

    pub fn prune_federated_feed_to_max(&self, max_items: u32) -> Result<u64> {
        self.prune_to_max("federated_feed", max_items)
    }

    pub fn prune_inbox_items(&self, max_items: u32) -> Result<u64> {
        self.prune_to_max("inbox_items", max_items)
    }

    pub fn prune_inbox_seen_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM inbox_seen WHERE seen_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    /// Deletes at most `limit` activities of `table` older than `cutoff_ms`.
    fn prune_oldest(&self, table: &str, cutoff_ms: i64, limit: u32) -> Result<u64> {
        // SQLite compatibility: some builds don't support `DELETE ... LIMIT`.
        let sql = format!(
            "DELETE FROM {table} WHERE activity_id IN (
               SELECT activity_id FROM {table} WHERE created_at_ms < ?1
               ORDER BY created_at_ms ASC LIMIT ?2)"
        );
        Ok(self.connect()?.execute(&sql, params![cutoff_ms, limit])? as u64)
    }

    /// Keeps the newest `max_items` activities of `table`.
    fn prune_to_max(&self, table: &str, max_items: u32) -> Result<u64> {
        let sql = format!(
            "DELETE FROM {table} WHERE activity_id IN (
               SELECT activity_id FROM {table}
               ORDER BY created_at_ms DESC LIMIT -1 OFFSET ?1)"
        );
        Ok(self.connect()?.execute(&sql, [max_items.max(1)])? as u64)
    }

    /// Deletes at most `limit` objects not updated since `cutoff_ms`, of the given
    /// authors or, with `None`, of everyone.
    pub fn prune_objects_before(
        &self,
        authors: Option<Authors>,
        cutoff_ms: i64,
        limit: u32,
    ) -> Result<u64> {
        let (join, condition) = match authors {
            Some(authors) => (join_authors("o"), authors.condition()),
            None => (String::new(), "1"),
        };
        self.prune_objects(
            &format!(
                "SELECT o.object_id FROM objects o {join}
                 WHERE o.updated_at_ms < ?1 AND {DISPOSABLE_OBJECT} AND {condition}
                 LIMIT ?2"
            ),
            params![cutoff_ms, limit],
        )
    }

    /// Keeps the `max_per_actor` most recent objects of each author, deleting at most
    /// `limit` in all.
    pub fn prune_objects_per_actor(
        &self,
        authors: Authors,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<u64> {
        let (join, condition) = (join_authors("o"), authors.condition());
        self.prune_objects(
            &format!(
                "SELECT object_id FROM (
                   SELECT o.object_id, ROW_NUMBER() OVER (
                     PARTITION BY o.actor_id ORDER BY o.updated_at_ms DESC) AS rn
                   FROM objects o {join}
                   WHERE o.actor_id IS NOT NULL AND {DISPOSABLE_OBJECT} AND {condition})
                 WHERE rn > ?1 LIMIT ?2"
            ),
            params![max_per_actor.max(1), limit.max(1)],
        )
    }

    fn prune_objects(&self, select_ids: &str, params: impl rusqlite::Params) -> Result<u64> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let ids = text_column(&tx, select_ids, params)?;
        delete_objects(&tx, &ids)?;
        tx.commit()?;
        Ok(ids.len() as u64)
    }

    /// Deletes the least used objects of the authors who take up too much space.
    pub fn prune_object_bytes_per_actor(&self, authors: Authors, limit: ByteLimit) -> Result<u64> {
        let (join, condition) = (join_authors("o"), authors.condition());
        let mut conn = self.connect()?;
        let actors = text_column(
            &conn,
            &format!(
                "SELECT o.actor_id FROM objects o {join}
                 WHERE o.actor_id IS NOT NULL AND {DISPOSABLE_OBJECT} AND {condition}
                 GROUP BY o.actor_id HAVING SUM(o.size_bytes) > ?1 LIMIT ?2"
            ),
            params![limit.max_bytes as i64, limit.max_actors.max(1)],
        )?;

        let tx = conn.transaction()?;
        let mut deleted = 0;
        for actor in actors {
            let total: i64 = tx.query_row(
                &format!(
                    "SELECT COALESCE(SUM(size_bytes),0) FROM objects o
                     WHERE o.actor_id=?1 AND {DISPOSABLE_OBJECT}"
                ),
                [&actor],
                |r| r.get(0),
            )?;
            let rows = tx
                .prepare(&format!(
                    "SELECT o.object_id, o.size_bytes FROM objects o
                     WHERE o.actor_id=?1 AND {DISPOSABLE_OBJECT}
                     ORDER BY o.last_access_ms ASC, o.updated_at_ms ASC LIMIT ?2"
                ))?
                .query_map(params![actor, limit.max_deletes.max(1)], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<Vec<(String, i64)>>>()?;
            let ids = take_until_fits(rows, total, limit.max_bytes);
            delete_objects(&tx, &ids)?;
            deleted += ids.len() as u64;
        }
        tx.commit()?;
        Ok(deleted)
    }

    /// Keeps the `max_per_actor` most recent files of each author, deleting at most
    /// `limit` in all. Returns the names of the local files to remove.
    pub fn prune_media_per_actor(
        &self,
        authors: Authors,
        max_per_actor: u32,
        limit: u32,
    ) -> Result<Vec<String>> {
        let (join, condition) = (join_authors("m"), authors.condition());
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let rows = tx
            .prepare(&format!(
                "SELECT id, local_name FROM (
                   SELECT m.id, m.local_name, ROW_NUMBER() OVER (
                     PARTITION BY m.actor_id ORDER BY m.created_at_ms DESC) AS rn
                   FROM media_items m {join}
                   WHERE m.actor_id IS NOT NULL AND {condition} AND NOT {OWN_MEDIA})
                 WHERE rn > ?1 LIMIT ?2"
            ))?
            .query_map(params![max_per_actor.max(1), limit.max(1)], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<Vec<(String, Option<String>)>>>()?;
        for (id, _) in &rows {
            tx.execute("DELETE FROM media_items WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(rows.into_iter().filter_map(|(_, name)| name).collect())
    }

    /// Deletes the least used files of the authors who take up too much space. Returns
    /// the names of the local files to remove.
    pub fn prune_media_bytes_per_actor(
        &self,
        authors: Authors,
        limit: ByteLimit,
    ) -> Result<Vec<String>> {
        let (join, condition) = (join_authors("m"), authors.condition());
        let mut conn = self.connect()?;
        let actors = text_column(
            &conn,
            &format!(
                "SELECT m.actor_id FROM media_items m {join}
                 WHERE m.actor_id IS NOT NULL AND m.local_name IS NOT NULL
                   AND {condition} AND NOT {OWN_MEDIA}
                 GROUP BY m.actor_id HAVING SUM(m.size) > ?1 LIMIT ?2"
            ),
            params![limit.max_bytes as i64, limit.max_actors.max(1)],
        )?;

        let tx = conn.transaction()?;
        let mut local_names = Vec::new();
        for actor in actors {
            let total: i64 = tx.query_row(
                "SELECT COALESCE(SUM(size),0) FROM media_items
                 WHERE actor_id=?1 AND local_name IS NOT NULL",
                [&actor],
                |r| r.get(0),
            )?;
            let rows = tx
                .prepare(
                    "SELECT id, local_name, size FROM media_items
                     WHERE actor_id=?1 AND local_name IS NOT NULL
                     ORDER BY last_access_ms ASC, created_at_ms ASC LIMIT ?2",
                )?
                .query_map(params![actor, limit.max_deletes.max(1)], |r| {
                    Ok(((r.get(0)?, r.get(1)?), r.get(2)?))
                })?
                .collect::<rusqlite::Result<Vec<((String, String), i64)>>>()?;
            for (id, name) in take_until_fits(rows, total, limit.max_bytes) {
                tx.execute("DELETE FROM media_items WHERE id=?1", [id])?;
                local_names.push(name);
            }
        }
        tx.commit()?;
        Ok(local_names)
    }
}

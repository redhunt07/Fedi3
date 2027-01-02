/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! ActivityPub objects, their replies and the queue of objects to fetch.
use super::*;

#[derive(Debug, Clone)]
pub struct ObjectRow {
    pub object_id: String,
    pub created_at_ms: i64,
    pub actor_id: Option<String>,
    pub object_json: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ObjectFetchJob {
    pub object_url: String,
    pub attempt: u32,
}

#[derive(Debug, Clone)]
pub(super) struct AttachmentRow {
    pub(super) url: String,
    pub(super) media_type: Option<String>,
    pub(super) name: Option<String>,
    pub(super) blurhash: Option<String>,
    pub(super) width: Option<i64>,
    pub(super) height: Option<i64>,
}

pub(super) fn parse_attachment(v: &serde_json::Value) -> Vec<AttachmentRow> {
    match v {
        serde_json::Value::String(url) => vec![AttachmentRow {
            url: url.clone(),
            media_type: None,
            name: None,
            blurhash: None,
            width: None,
            height: None,
        }],
        serde_json::Value::Object(map) => {
            let attachment_media_type = map
                .get("mediaType")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string());
            let name = map
                .get("name")
                .and_then(|n| n.as_str())
                .map(|s| s.to_string());
            let blurhash = map
                .get("blurhash")
                .and_then(|b| b.as_str())
                .map(|s| s.to_string());
            let width = map.get("width").and_then(|w| w.as_i64());
            let height = map.get("height").and_then(|h| h.as_i64());

            let Some(url_val) = map.get("url").or_else(|| map.get("href")) else {
                return vec![];
            };
            parse_url_field(
                url_val,
                &attachment_media_type,
                &name,
                &blurhash,
                width,
                height,
            )
        }
        _ => vec![],
    }
}

pub(super) fn parse_url_field(
    v: &serde_json::Value,
    default_media_type: &Option<String>,
    default_name: &Option<String>,
    default_blurhash: &Option<String>,
    default_width: Option<i64>,
    default_height: Option<i64>,
) -> Vec<AttachmentRow> {
    match v {
        serde_json::Value::String(url) => vec![AttachmentRow {
            url: url.clone(),
            media_type: default_media_type.clone(),
            name: default_name.clone(),
            blurhash: default_blurhash.clone(),
            width: default_width,
            height: default_height,
        }],
        serde_json::Value::Object(map) => {
            let url = map
                .get("href")
                .and_then(|u| u.as_str())
                .or_else(|| map.get("url").and_then(|u| u.as_str()))
                .map(|s| s.to_string());
            let Some(url) = url else { return vec![] };

            let media_type = map
                .get("mediaType")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
                .or_else(|| default_media_type.clone());

            vec![AttachmentRow {
                url,
                media_type,
                name: default_name.clone(),
                blurhash: default_blurhash.clone(),
                width: default_width,
                height: default_height,
            }]
        }
        serde_json::Value::Array(arr) => {
            let mut out = Vec::new();
            for item in arr {
                out.extend(parse_url_field(
                    item,
                    default_media_type,
                    default_name,
                    default_blurhash,
                    default_width,
                    default_height,
                ));
            }
            out
        }
        _ => vec![],
    }
}

pub(super) fn parse_tag(v: &serde_json::Value) -> Option<(String, Option<String>, Option<String>)> {
    match v {
        serde_json::Value::String(s) => Some(("Tag".to_string(), Some(s.clone()), None)),
        serde_json::Value::Object(map) => {
            let tag_type = map
                .get("type")
                .and_then(|t| t.as_str())
                .unwrap_or("Tag")
                .to_string();
            let name = map
                .get("name")
                .and_then(|n| n.as_str())
                .map(|s| s.to_string());
            let href = map
                .get("href")
                .and_then(|h| h.as_str())
                .map(|s| s.to_string());
            if name.is_none() && href.is_none() {
                return None;
            }
            Some((tag_type, name, href))
        }
        _ => None,
    }
}

/// Replaces the embedded object of a Create/Update activity when it matches
/// `object_id`. Handles both `object: Note` and `object: {object: Note}`.
pub(super) fn replace_object_in_activity(
    activity: &mut serde_json::Value,
    object_id: &str,
    new_object: &serde_json::Value,
) -> bool {
    let Some(obj) = activity.get_mut("object") else {
        return false;
    };
    match obj {
        serde_json::Value::Object(map) => {
            if map.get("id").and_then(|v| v.as_str()) == Some(object_id) {
                *obj = new_object.clone();
                return true;
            }
            if let Some(inner) = map.get_mut("object") {
                if let serde_json::Value::Object(im) = inner {
                    if im.get("id").and_then(|v| v.as_str()) == Some(object_id) {
                        *inner = new_object.clone();
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

/// The object that an activity of a feed creates, or NULL. SQLite uses the index on it only
/// for a query with the same expression.
const CREATED_OBJECT: &str = "CASE WHEN json_valid(CAST(activity_json AS TEXT))
      AND json_extract(CAST(activity_json AS TEXT), '$.type') = 'Create'
    THEN COALESCE(
      json_extract(CAST(activity_json AS TEXT), '$.object.id'),
      json_extract(CAST(activity_json AS TEXT), '$.object.object.id')
    ) END";

/// Every post received looks for an earlier copy in the feeds.
pub(super) fn create_indexes(conn: &Connection) -> Result<()> {
    conn.execute_batch(&format!(
        "CREATE INDEX IF NOT EXISTS idx_global_feed_created_object
           ON global_feed({CREATED_OBJECT});
         CREATE INDEX IF NOT EXISTS idx_federated_feed_created_object
           ON federated_feed({CREATED_OBJECT});"
    ))?;
    Ok(())
}

pub(crate) fn created_object_query() -> String {
    format!(
        "SELECT 1 FROM federated_feed WHERE {CREATED_OBJECT}=?1
         UNION ALL
         SELECT 1 FROM global_feed WHERE {CREATED_OBJECT}=?1
         LIMIT 1"
    )
}

pub(super) fn feed_has_create_for_object_conn(conn: &Connection, object_id: &str) -> Result<bool> {
    Ok(conn
        .prepare_cached(&created_object_query())?
        .exists(params![object_id])?)
}

impl SocialDb {
    pub fn upsert_object(&self, object_id: &str, object_json: Vec<u8>) -> Result<()> {
        self.upsert_object_with_actor(object_id, None, object_json)
    }

    pub fn upsert_object_with_actor(
        &self,
        object_id: &str,
        actor_id: Option<&str>,
        object_json: Vec<u8>,
    ) -> Result<()> {
        let now = now_ms();
        let conn = self.connect()?;
        let size_bytes: i64 = object_json.len().try_into().unwrap_or(i64::MAX);
        conn.execute(
            r#"
            INSERT INTO objects(object_id, created_at_ms, updated_at_ms, deleted, object_json, actor_id, size_bytes, last_access_ms)
            VALUES (?1, ?2, ?2, 0, ?3, ?4, ?5, ?6)
            ON CONFLICT(object_id) DO UPDATE SET
              updated_at_ms=excluded.updated_at_ms,
              object_json=excluded.object_json,
              actor_id=COALESCE(excluded.actor_id, objects.actor_id),
              size_bytes=excluded.size_bytes,
              last_access_ms=excluded.last_access_ms
            "#,
            params![object_id, now, object_json, actor_id, size_bytes, now],
        )?;
        index_object(&conn, object_id, &object_json, now)?;
        // Best-effort: store attachments metadata if parsable.
        let _ = self.store_attachments_from_object_json(object_id, &conn);
        let _ = self.store_meta_from_object_json(object_id, &conn);
        let _ = self.store_tags_from_object_json(object_id, &conn);
        Ok(())
    }

    /// Delete is terminal: once an object has been tombstoned it must not be
    /// resurrected by a replayed Create, a late Update or a cache refetch.
    pub fn is_object_deleted(&self, object_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let deleted: Option<i64> = conn
            .query_row(
                "SELECT deleted FROM objects WHERE object_id=?1",
                params![object_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(deleted.unwrap_or(0) != 0)
    }

    /// Batch variant used by timeline handlers to avoid one query per item.
    pub fn list_deleted_object_ids(
        &self,
        object_ids: &[String],
    ) -> Result<std::collections::HashSet<String>> {
        if object_ids.is_empty() {
            return Ok(std::collections::HashSet::new());
        }
        let conn = self.connect()?;
        let placeholders = std::iter::repeat_n("?", object_ids.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT object_id FROM objects WHERE deleted=1 AND object_id IN ({placeholders})"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(object_ids.iter()), |r| {
            r.get::<_, String>(0)
        })?;
        let mut out = std::collections::HashSet::new();
        for row in rows {
            out.insert(row?);
        }
        Ok(out)
    }

    /// Rewrites the embedded object of every stored Create/Update activity that
    /// references `object_id`, so an edit is reflected in timelines, profiles and
    /// the AP outbox instead of only in the `objects` table.
    pub fn rewrite_activity_objects_for_object(
        &self,
        object_id: &str,
        new_object_json: &[u8],
    ) -> Result<u64> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(0);
        }
        let new_obj: serde_json::Value = serde_json::from_slice(new_object_json)?;
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let mut updated = 0u64;
        for (table, pk) in [
            ("outbox_items", "id"),
            ("inbox_items", "activity_id"),
            ("global_feed", "activity_id"),
            ("federated_feed", "activity_id"),
        ] {
            let sql = format!(
                "SELECT {pk}, activity_json FROM {table} WHERE instr(CAST(activity_json AS TEXT), ?1) > 0"
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt.query_map(params![object_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            let mut changes: Vec<(String, Vec<u8>)> = Vec::new();
            for row in rows {
                let (pk_val, bytes) = row?;
                let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if ty != "Create" && ty != "Update" {
                    continue;
                }
                if replace_object_in_activity(&mut v, object_id, &new_obj) {
                    if let Ok(new_bytes) = serde_json::to_vec(&v) {
                        changes.push((pk_val, new_bytes));
                    }
                }
            }
            drop(stmt);
            for (pk_val, bytes) in changes {
                let size = bytes.len() as i64;
                if table == "global_feed" || table == "federated_feed" {
                    tx.execute(
                        &format!(
                            "UPDATE {table} SET activity_json=?2, size_bytes=?3 WHERE {pk}=?1"
                        ),
                        params![pk_val, bytes, size],
                    )?;
                } else {
                    tx.execute(
                        &format!("UPDATE {table} SET activity_json=?2 WHERE {pk}=?1"),
                        params![pk_val, bytes],
                    )?;
                }
                updated = updated.saturating_add(1);
            }
        }
        tx.commit()?;
        Ok(updated)
    }

    /// Removes every stored Create/Update activity that references `object_id`.
    /// Delete activities are kept: they are the record of the deletion and are
    /// needed by P2P/device outbox synchronization.
    pub fn remove_create_update_activities_for_object(&self, object_id: &str) -> Result<u64> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(0);
        }
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let mut removed = 0u64;
        for (table, pk) in [
            ("outbox_items", "id"),
            ("inbox_items", "activity_id"),
            ("global_feed", "activity_id"),
            ("federated_feed", "activity_id"),
        ] {
            let sql = format!(
                "SELECT {pk}, activity_json FROM {table} WHERE instr(CAST(activity_json AS TEXT), ?1) > 0"
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt.query_map(params![object_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            let mut doomed: Vec<String> = Vec::new();
            for row in rows {
                let (pk_val, bytes) = row?;
                let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if ty != "Create" && ty != "Update" {
                    continue;
                }
                if activity_object_ref_id(&v).as_deref() == Some(object_id) {
                    doomed.push(pk_val);
                }
            }
            drop(stmt);
            for pk_val in doomed {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE {pk}=?1"),
                    params![pk_val],
                )?;
                removed = removed.saturating_add(1);
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    /// True when a Create activity for this object is already present in the
    /// public feeds. Used to avoid duplicating a post when a peer replays its
    /// outbox or a legacy instance re-serves an edited Create.
    pub fn feed_has_create_for_object(&self, object_id: &str) -> Result<bool> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(false);
        }
        let conn = self.connect()?;
        feed_has_create_for_object_conn(&conn, object_id)
    }

    pub fn mark_object_deleted(&self, object_id: &str) -> Result<()> {
        let now = now_ms();
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO objects(object_id, created_at_ms, updated_at_ms, deleted, object_json)
            VALUES (?1, ?2, ?2, 1, X'')
            ON CONFLICT(object_id) DO UPDATE SET updated_at_ms=excluded.updated_at_ms, deleted=1
            "#,
            params![object_id, now],
        )?;
        unindex_object(&conn, object_id)?;
        Ok(())
    }

    pub fn enqueue_object_fetch(
        &self,
        object_url: &str,
        next_attempt_at_ms: i64,
        err: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        // status: 0=pending, 1=done, 2=dead
        conn.execute(
            r#"
            INSERT INTO object_fetch_jobs(object_url, created_at_ms, next_attempt_at_ms, attempt, status, last_error)
            VALUES (?1, ?2, ?3, 0, 0, ?4)
            ON CONFLICT(object_url) DO UPDATE SET
              next_attempt_at_ms=excluded.next_attempt_at_ms,
              status=0,
              last_error=excluded.last_error
            "#,
            params![object_url, now_ms(), next_attempt_at_ms, err],
        )?;
        Ok(())
    }

    pub fn try_mark_object_fetch_attempt(
        &self,
        object_url: &str,
        attempt: u32,
        next_attempt_at_ms: i64,
        err: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE object_fetch_jobs SET attempt=?2, next_attempt_at_ms=?3, last_error=?4 WHERE object_url=?1",
            params![object_url, attempt, next_attempt_at_ms, err],
        )?;
        Ok(())
    }

    pub fn mark_object_fetch_done(&self, object_url: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE object_fetch_jobs SET status=1, last_error=NULL WHERE object_url=?1",
            params![object_url],
        )?;
        Ok(())
    }

    pub fn mark_object_fetch_dead(&self, object_url: &str, err: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE object_fetch_jobs SET status=2, last_error=?2 WHERE object_url=?1",
            params![object_url, err],
        )?;
        Ok(())
    }

    pub fn fetch_due_object_jobs(&self, limit: u32) -> Result<Vec<ObjectFetchJob>> {
        let conn = self.connect()?;
        let now = now_ms();
        let mut stmt = conn.prepare(
            r#"
            SELECT object_url, attempt
            FROM object_fetch_jobs
            WHERE status=0 AND next_attempt_at_ms <= ?1
            ORDER BY next_attempt_at_ms ASC
            LIMIT ?2
            "#,
        )?;
        let mut rows = stmt.query(params![now, limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(ObjectFetchJob {
                object_url: row.get(0)?,
                attempt: row.get(1)?,
            });
        }
        Ok(out)
    }

    /// How many replies to `note_id` are listed on this device.
    pub fn note_reply_count(&self, note_id: &str) -> Result<u64> {
        let conn = self.connect()?;
        let count: i64 = conn
            .prepare_cached("SELECT COUNT(*) FROM note_replies WHERE note_id=?1")?
            .query_row([note_id], |r| r.get(0))?;
        Ok(count as u64)
    }

    pub fn upsert_note_reply(
        &self,
        note_id: &str,
        activity_id: &str,
        created_at_ms: i64,
    ) -> Result<()> {
        let note_id = note_id.trim();
        let activity_id = activity_id.trim();
        if note_id.is_empty() || activity_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO note_replies(note_id, activity_id, created_at_ms) VALUES (?1, ?2, ?3)",
            params![note_id, activity_id, created_at_ms],
        )?;
        Ok(())
    }

    pub fn list_note_replies(
        &self,
        note_id: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let note_id = note_id.trim();
        if note_id.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: vec![],
                next: None,
            });
        }
        let limit = limit.min(200);
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM note_replies WHERE note_id=?1",
            params![note_id],
            |r| r.get(0),
        )?;
        let total = total as u64;

        let before = cursor.unwrap_or(i64::MAX);
        // A reply read from its server has no activity: it is listed as the post itself,
        // under the id that `note_activity_id` gives it.
        let mut stmt = conn.prepare(
            r#"
            SELECT r.activity_id, r.created_at_ms,
                   COALESCE(o.activity_json, i.activity_json) AS activity_json, f.object_json
            FROM note_replies r
            LEFT JOIN outbox_items o ON o.id = r.activity_id
            LEFT JOIN inbox_items i ON i.activity_id = r.activity_id
            LEFT JOIN objects f ON f.deleted = 0 AND f.object_id =
              CASE WHEN r.activity_id LIKE '%#search'
                   THEN substr(r.activity_id, 1, length(r.activity_id) - 7) END
            WHERE r.note_id=?1 AND r.created_at_ms < ?2
            ORDER BY r.created_at_ms DESC
            LIMIT ?3
            "#,
        )?;
        let mut items: Vec<GlobalFeedItem> = vec![];
        let mut orphans: Vec<(String, i64)> = vec![];
        let mut rows = stmt.query(params![note_id, before, limit])?;
        while let Some(row) = rows.next()? {
            let activity_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let activity_json = match row.get::<_, Option<Vec<u8>>>(2)? {
                Some(activity) => Some(activity),
                None => row
                    .get::<_, Option<Vec<u8>>>(3)?
                    .and_then(|object| create_of(&activity_id, &object)),
            };
            match activity_json {
                Some(activity_json) => items.push(GlobalFeedItem {
                    activity_id,
                    created_at_ms,
                    actor_id: None,
                    activity_json,
                }),
                None => orphans.push((activity_id, created_at_ms)),
            }
        }
        drop(rows);
        drop(stmt);
        // A reply that came with a conversation, not addressed to this account, has
        // its post here but no activity: it is counted, so it is shown too.
        if !orphans.is_empty() {
            let shown: std::collections::HashSet<String> = items
                .iter()
                .filter_map(|item| {
                    serde_json::from_slice::<serde_json::Value>(&item.activity_json).ok()
                })
                .filter_map(|activity| activity_object_ref_id(&activity))
                .collect();
            let mut posts = conn.prepare(
                "SELECT object_json FROM objects
                 WHERE deleted=0 AND instr(CAST(object_json AS TEXT), ?1) > 0",
            )?;
            let mut candidates: Vec<(String, Vec<u8>)> = posts
                .query_map([note_id], |r| r.get::<_, Vec<u8>>(0))?
                .filter_map(|json| json.ok())
                .filter_map(|json| {
                    let post: serde_json::Value = serde_json::from_slice(&json).ok()?;
                    let id = post["id"].as_str()?;
                    (post["inReplyTo"] == note_id && !shown.contains(id)).then(|| {
                        (
                            crate::ap::object_author(&post)
                                .unwrap_or_default()
                                .to_string(),
                            json,
                        )
                    })
                })
                .collect();
            for (activity_id, created_at_ms) in orphans {
                // The activity of a post is under the address of its author.
                let Some(at) = candidates.iter().position(|(author, _)| {
                    !author.is_empty()
                        && activity_id.starts_with(&format!("{}/", author.trim_end_matches('/')))
                }) else {
                    continue;
                };
                let (_, post) = candidates.swap_remove(at);
                if let Some(activity_json) = create_of(&activity_id, &post) {
                    items.push(GlobalFeedItem {
                        activity_id,
                        created_at_ms,
                        actor_id: None,
                        activity_json,
                    });
                }
            }
            items.sort_by_key(|item| std::cmp::Reverse(item.created_at_ms));
        }

        let next = items.last().map(|it| it.created_at_ms.to_string());
        Ok(CollectionPage { total, items, next })
    }

    pub(super) fn store_attachments_from_object_json(
        &self,
        object_id: &str,
        conn: &Connection,
    ) -> Result<()> {
        let object_json: Vec<u8> = conn.query_row(
            "SELECT object_json FROM objects WHERE object_id=?1",
            params![object_id],
            |r| r.get(0),
        )?;

        let v: serde_json::Value = match serde_json::from_slice(&object_json) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };

        let attachments = v.get("attachment").or_else(|| v.get("attachments"));
        let Some(attachments) = attachments else {
            return Ok(());
        };

        let mut list = Vec::<AttachmentRow>::new();
        match attachments {
            serde_json::Value::Array(arr) => {
                for item in arr {
                    list.extend(parse_attachment(item));
                }
            }
            _ => {
                list.extend(parse_attachment(attachments));
            }
        }

        if list.is_empty() {
            return Ok(());
        }

        let tx = conn.unchecked_transaction()?;
        for row in list {
            tx.execute(
                "INSERT OR REPLACE INTO object_attachments(object_id, url, media_type, name, blurhash, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    object_id,
                    row.url,
                    row.media_type,
                    row.name,
                    row.blurhash,
                    row.width,
                    row.height
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn store_meta_from_object_json(
        &self,
        object_id: &str,
        conn: &Connection,
    ) -> Result<()> {
        let object_json: Vec<u8> = conn.query_row(
            "SELECT object_json FROM objects WHERE object_id=?1",
            params![object_id],
            |r| r.get(0),
        )?;

        let v: serde_json::Value = match serde_json::from_slice(&object_json) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };

        let sensitive = v
            .get("sensitive")
            .and_then(|s| s.as_bool())
            .map(|b| if b { 1 } else { 0 });
        let summary = v
            .get("summary")
            .and_then(|s| s.as_str())
            .map(|s| s.to_string());
        if sensitive.is_none() && summary.is_none() {
            return Ok(());
        }
        conn.execute(
            "INSERT INTO object_meta(object_id, sensitive, summary) VALUES (?1, ?2, ?3)\n             ON CONFLICT(object_id) DO UPDATE SET sensitive=excluded.sensitive, summary=excluded.summary",
            params![object_id, sensitive, summary],
        )?;
        Ok(())
    }

    pub(super) fn store_tags_from_object_json(
        &self,
        object_id: &str,
        conn: &Connection,
    ) -> Result<()> {
        let object_json: Vec<u8> = conn.query_row(
            "SELECT object_json FROM objects WHERE object_id=?1",
            params![object_id],
            |r| r.get(0),
        )?;
        let v: serde_json::Value = match serde_json::from_slice(&object_json) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };

        let tags = v.get("tag");
        let Some(tags) = tags else { return Ok(()) };

        let mut list = Vec::<(String, String, String)>::new();
        match tags {
            serde_json::Value::Array(arr) => {
                for item in arr {
                    if let Some(entry) = parse_tag(item) {
                        list.push((
                            entry.0,
                            entry.1.unwrap_or_default(),
                            entry.2.unwrap_or_default(),
                        ));
                    }
                }
            }
            _ => {
                if let Some(entry) = parse_tag(tags) {
                    list.push((
                        entry.0,
                        entry.1.unwrap_or_default(),
                        entry.2.unwrap_or_default(),
                    ));
                }
            }
        }

        if list.is_empty() {
            return Ok(());
        }

        let tx = conn.unchecked_transaction()?;
        for (tag_type, name, href) in list {
            tx.execute(
                "INSERT OR REPLACE INTO object_tags(object_id, tag_type, name, href) VALUES (?1, ?2, ?3, ?4)",
                params![object_id, tag_type, name, href],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Actor stored as the owner of an object (used to authorize Delete activities).
    pub fn get_object_actor(&self, object_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        let actor: Option<String> = conn
            .query_row(
                "SELECT actor_id FROM objects WHERE object_id=?1",
                params![object_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(actor.filter(|s| !s.trim().is_empty()))
    }

    pub fn get_object_json(&self, object_id: &str) -> Result<Option<Vec<u8>>> {
        let conn = self.connect()?;
        let json: Option<Vec<u8>> = conn
            .query_row(
                "SELECT object_json FROM objects WHERE object_id=?1",
                params![object_id],
                |r| r.get(0),
            )
            .optional()?;
        if json.is_some() {
            let _ = conn.execute(
                "UPDATE objects SET last_access_ms=?2 WHERE object_id=?1",
                params![object_id, now_ms()],
            );
        }
        Ok(json)
    }
}

/// The `Create` of a post that was stored without one.
fn create_of(activity_id: &str, object_json: &[u8]) -> Option<Vec<u8>> {
    let object: serde_json::Value = serde_json::from_slice(object_json).ok()?;
    let actor = crate::ap::object_author(&object).unwrap_or_default();
    serde_json::to_vec(&serde_json::json!({
        "id": activity_id,
        "type": "Create",
        "actor": actor,
        "object": object,
    }))
    .ok()
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Published activities.
use super::*;

pub(super) fn is_public_activity_value(activity: &serde_json::Value) -> bool {
    fn has_public(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::String(s) => s == "https://www.w3.org/ns/activitystreams#Public",
            serde_json::Value::Array(arr) => arr.iter().any(has_public),
            _ => false,
        }
    }
    activity.get("to").map(has_public).unwrap_or(false)
        || activity.get("cc").map(has_public).unwrap_or(false)
}

impl SocialDb {
    /// H-39: derive the outbox visibility from the note audience (`to`/`cc`).
    ///
    /// Only `Create` activities wrapping a Note/Article are audience-scoped. Everything else
    /// (Follow/Accept/Undo/Like/...) is a control activity and stays public so federation and
    /// legacy clients keep seeing it.
    pub(super) fn derive_outbox_visibility(activity_json: &[u8]) -> &'static str {
        let Ok(activity) = serde_json::from_slice::<serde_json::Value>(activity_json) else {
            return "public";
        };
        let activity_type = activity.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if activity_type != "Create" {
            return "public";
        }
        let object = activity.get("object");
        let object_type = object
            .and_then(|o| o.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !matches!(object_type, "Note" | "Article" | "Page") {
            return "public";
        }

        let mut to_public = false;
        let mut cc_public = false;
        let mut followers = false;
        let mut has_audience = false;
        for (field, public_flag) in [("to", &mut to_public), ("cc", &mut cc_public)] {
            let values = object
                .and_then(|o| o.get(field))
                .or_else(|| activity.get(field));
            let Some(values) = values else { continue };
            let Some(list) = values.as_array() else {
                continue;
            };
            for v in list {
                let Some(s) = v.as_str() else { continue };
                if s.contains("activitystreams#Public") {
                    *public_flag = true;
                    has_audience = true;
                } else if s.ends_with("/followers") {
                    followers = true;
                    has_audience = true;
                } else if s.starts_with("http://") || s.starts_with("https://") {
                    has_audience = true;
                }
            }
        }

        if to_public {
            "public"
        } else if cc_public {
            "unlisted"
        } else if followers {
            "followers"
        } else if has_audience {
            "direct"
        } else {
            "public"
        }
    }

    pub fn store_outbox(&self, id: &str, activity_json: Vec<u8>) -> Result<()> {
        let visibility = Self::derive_outbox_visibility(&activity_json);
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO outbox_items(id, created_at_ms, activity_json, visibility) VALUES (?1, ?2, ?3, ?4)",
            params![id, now_ms(), activity_json, visibility],
        )?;
        Ok(())
    }

    pub fn store_outbox_at(
        &self,
        id: &str,
        created_at_ms: i64,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let visibility = Self::derive_outbox_visibility(&activity_json);
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO outbox_items(id, created_at_ms, activity_json, visibility) VALUES (?1, ?2, ?3, ?4)\n             ON CONFLICT(id) DO UPDATE SET\n               activity_json=excluded.activity_json,\n               visibility=excluded.visibility,\n               created_at_ms=(CASE WHEN excluded.created_at_ms < outbox_items.created_at_ms THEN excluded.created_at_ms ELSE outbox_items.created_at_ms END)",
            params![id, created_at_ms, activity_json, visibility],
        )?;
        Ok(())
    }

    pub fn get_outbox(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT activity_json FROM outbox_items WHERE id=?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// H-39: public outbox view without a requester. Only public and unlisted items are visible;
    /// followers-only items need a follower requester (see `list_outbox_visible`).
    pub fn list_outbox(
        &self,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<Vec<u8>>> {
        self.list_outbox_visible(limit, cursor, None, false)
    }

    /// H-39: visibility-filtered outbox.
    ///
    /// - `public` and `unlisted` are always returned;
    /// - `followers` only when `requester_is_follower` is true and a requester actor is given;
    /// - `direct` is never returned (delivered through inboxes).
    /// - Rows written before the migration have NULL visibility and are treated as public.
    pub fn list_outbox_visible(
        &self,
        limit: u32,
        cursor: Option<String>,
        requester_actor: Option<&str>,
        requester_is_follower: bool,
    ) -> Result<CollectionPage<Vec<u8>>> {
        self.list_outbox_visible_filtered(
            limit,
            cursor,
            requester_actor,
            requester_is_follower,
            false,
        )
    }

    /// The public profile collection paginates posts, not relationship events.
    pub fn list_profile_outbox_visible(
        &self,
        limit: u32,
        cursor: Option<String>,
        requester_actor: Option<&str>,
        requester_is_follower: bool,
    ) -> Result<CollectionPage<Vec<u8>>> {
        self.list_outbox_visible_filtered(
            limit,
            cursor,
            requester_actor,
            requester_is_follower,
            true,
        )
    }

    pub(super) fn list_outbox_visible_filtered(
        &self,
        limit: u32,
        cursor: Option<String>,
        requester_actor: Option<&str>,
        requester_is_follower: bool,
        posts_only: bool,
    ) -> Result<CollectionPage<Vec<u8>>> {
        let followers_visible = requester_is_follower && requester_actor.is_some();
        let visible_clause = |n: usize| {
            let visibility = format!(
                "COALESCE(visibility,'public') IN ('public','unlisted') OR (COALESCE(visibility,'public')='followers' AND ?{n})"
            );
            if posts_only {
                format!("({visibility}) AND CASE WHEN json_valid(CAST(activity_json AS TEXT)) THEN json_extract(CAST(activity_json AS TEXT), '$.type') END IN ('Create','Announce')")
            } else {
                visibility
            }
        };
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM outbox_items WHERE {}",
                visible_clause(1)
            ),
            params![followers_visible],
            |r| r.get(0),
        )?;
        let total = total as u64;

        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) =
            cursor.as_deref().and_then(parse_cursor)
        {
            (
                format!(
                    "SELECT activity_json, created_at_ms, id FROM outbox_items WHERE (created_at_ms < ?1 OR (created_at_ms = ?1 AND id < ?2)) AND ({}) ORDER BY created_at_ms DESC, id DESC LIMIT ?4",
                    visible_clause(3)
                ),
                vec![
                    c.0.into(),
                    c.1.into(),
                    followers_visible.into(),
                    (limit as i64).into(),
                ],
            )
        } else {
            (
                format!(
                    "SELECT activity_json, created_at_ms, id FROM outbox_items WHERE {} ORDER BY created_at_ms DESC, id DESC LIMIT ?2",
                    visible_clause(1)
                ),
                vec![followers_visible.into(), (limit as i64).into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last: Option<(i64, String)> = None;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let id: String = row.get(2)?;
            last = Some((created_at_ms, id));
            items.push(json);
        }

        let next = if items.len() as u32 == limit {
            last.map(|(ms, id)| encode_cursor(ms, &id))
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn list_outbox_since(&self, since_ms: i64, limit: u32) -> Result<(Vec<Vec<u8>>, i64)> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(500) as i64;
        let mut stmt = conn.prepare(
            "SELECT activity_json, created_at_ms FROM outbox_items WHERE created_at_ms > ?1 AND COALESCE(visibility,'public') != 'direct' ORDER BY created_at_ms ASC LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![since_ms, limit])?;
        let mut items = Vec::new();
        let mut latest: i64 = since_ms;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            if created_at_ms > latest {
                latest = created_at_ms;
            }
            items.push(json);
        }
        Ok((items, latest))
    }

    pub fn list_outbox_since_with_ts(
        &self,
        since_ms: i64,
        limit: u32,
    ) -> Result<(Vec<(Vec<u8>, i64)>, i64)> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(500) as i64;
        let mut stmt = conn.prepare(
            "SELECT activity_json, created_at_ms FROM outbox_items WHERE created_at_ms > ?1 AND COALESCE(visibility,'public') != 'direct' ORDER BY created_at_ms ASC LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![since_ms, limit])?;
        let mut items: Vec<(Vec<u8>, i64)> = Vec::new();
        let mut latest: i64 = since_ms;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            if created_at_ms > latest {
                latest = created_at_ms;
            }
            items.push((json, created_at_ms));
        }
        Ok((items, latest))
    }

    pub fn get_p2p_sync_since(&self, actor_id: &str) -> Result<i64> {
        let conn = self.connect()?;
        let v: Option<i64> = conn
            .query_row(
                "SELECT since_ms FROM p2p_sync_state WHERE actor_id=?1",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v.unwrap_or(0))
    }

    pub fn set_p2p_sync_since(&self, actor_id: &str, since_ms: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO p2p_sync_state(actor_id, since_ms) VALUES (?1, ?2)\n             ON CONFLICT(actor_id) DO UPDATE SET since_ms=excluded.since_ms",
            params![actor_id, since_ms],
        )?;
        Ok(())
    }

    pub fn new_activity_id(&self, base_actor: &str) -> String {
        let mut b = [0u8; 16];
        rand::rand_core::UnwrapErr(SysRng).fill_bytes(&mut b);
        let suffix: String = b.iter().map(|v| format!("{v:02x}")).collect();
        format!("{base_actor}/activities/{suffix}")
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Followers, following and follow requests.
use super::*;

#[derive(Debug, Clone)]
pub struct CollectionPage<T> {
    pub total: u64,
    pub items: Vec<T>,
    pub next: Option<String>,
}

/// H-44: an inbound Follow awaiting manual approval on a locked account.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FollowRequest {
    pub actor_id: String,
    pub created_at_ms: i64,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity_json: Option<Vec<u8>>,
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowingStatus {
    Pending = 0,
    Accepted = 1,
}

impl SocialDb {
    pub fn add_follower(&self, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR IGNORE INTO followers(actor_id, created_at_ms) VALUES (?1, ?2)",
            params![actor_id, now_ms()],
        )?;
        Ok(())
    }

    /// H-44: store (or refresh) a pending Follow request for a locked account.
    pub fn upsert_follow_request(
        &self,
        actor_id: &str,
        activity_json: Option<&[u8]>,
    ) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO follow_requests(actor_id, created_at_ms, state, activity_json) VALUES (?1, ?2, 'pending', ?3)\n             ON CONFLICT(actor_id) DO UPDATE SET\n               state='pending',\n               activity_json=COALESCE(excluded.activity_json, follow_requests.activity_json)",
            params![actor_id, now_ms(), activity_json],
        )?;
        Ok(())
    }

    pub fn list_follow_requests(&self) -> Result<Vec<FollowRequest>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, created_at_ms, state, activity_json FROM follow_requests WHERE state='pending' ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(FollowRequest {
                actor_id: r.get(0)?,
                created_at_ms: r.get(1)?,
                state: r.get(2)?,
                activity_json: r.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn get_follow_request(&self, actor_id: &str) -> Result<Option<FollowRequest>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(None);
        }
        let conn = self.connect()?;
        conn.query_row(
            "SELECT actor_id, created_at_ms, state, activity_json FROM follow_requests WHERE actor_id=?1 AND state='pending'",
            params![actor_id],
            |r| {
                Ok(FollowRequest {
                    actor_id: r.get(0)?,
                    created_at_ms: r.get(1)?,
                    state: r.get(2)?,
                    activity_json: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn remove_follow_request(&self, actor_id: &str) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM follow_requests WHERE actor_id=?1",
            params![actor_id],
        )?;
        Ok(())
    }

    pub fn remember_inbox_follow(&self, activity_id: &str, actor_id: &str) -> Result<()> {
        if activity_id.trim().is_empty() || actor_id.trim().is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO inbox_follows(activity_id, actor_id, created_at_ms) VALUES (?1, ?2, ?3)",
            params![activity_id, actor_id, now_ms()],
        )?;
        Ok(())
    }

    pub fn get_inbox_follow_actor(&self, activity_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT actor_id FROM inbox_follows WHERE activity_id=?1",
            params![activity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn forget_inbox_follow(&self, activity_id: &str) -> Result<()> {
        let conn = self.connect()?;
        let _ = conn.execute(
            "DELETE FROM inbox_follows WHERE activity_id=?1",
            params![activity_id],
        )?;
        Ok(())
    }

    pub fn remove_follower(&self, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute("DELETE FROM followers WHERE actor_id=?1", params![actor_id])?;
        Ok(())
    }

    pub fn set_following(&self, actor_id: &str, status: FollowingStatus) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO following(actor_id, status, created_at_ms) VALUES (?1, ?2, ?3)\n             ON CONFLICT(actor_id) DO UPDATE SET status=excluded.status",
            params![actor_id, status as u32, now_ms()],
        )?;
        Ok(())
    }

    pub fn get_following_status(&self, actor_id: &str) -> Result<Option<FollowingStatus>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(None);
        }
        let conn = self.connect()?;
        let status_opt: Option<u32> = conn
            .query_row(
                "SELECT status FROM following WHERE actor_id=?1",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match status_opt {
            Some(0) => Some(FollowingStatus::Pending),
            Some(1) => Some(FollowingStatus::Accepted),
            Some(_) => None,
            None => None,
        })
    }

    pub fn remove_following(&self, actor_id: &str) -> Result<()> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute("DELETE FROM following WHERE actor_id=?1", params![actor_id])?;
        Ok(())
    }

    /// Id of the last follow sent to an account.
    pub fn find_sent_follow(&self, actor_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT id FROM outbox_items
             WHERE json_valid(CAST(activity_json AS TEXT))
               AND json_extract(CAST(activity_json AS TEXT), '$.type')='Follow'
               AND RTRIM(json_extract(CAST(activity_json AS TEXT), '$.object'),'/')=RTRIM(?1,'/')
             ORDER BY created_at_ms DESC LIMIT 1",
            params![actor_id.trim()],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn is_follower(&self, actor_id: &str) -> Result<bool> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        if actor_id.is_empty() {
            return Ok(false);
        }
        let conn = self.connect()?;
        let exists: Option<String> = conn
            .query_row(
                // Threads ends its addresses with a slash.
                "SELECT actor_id FROM followers WHERE actor_id IN (?1, ?1 || '/')",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    pub fn list_followers(
        &self,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<String>> {
        self.list_collection("followers", limit, cursor)
    }

    pub fn count_followers(&self) -> Result<u64> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM followers", [], |r| r.get(0))?;
        Ok(total as u64)
    }

    /// Followers from legacy instances (best-effort).
    /// We treat unknown actors (missing `actor_meta`) as legacy for safety.
    pub fn count_legacy_followers(&self) -> Result<u64> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            r#"
            SELECT COUNT(*)
            FROM followers f
            LEFT JOIN actor_meta m ON m.actor_id = f.actor_id
            WHERE m.is_fedi3 IS NULL OR m.is_fedi3 = 0
            "#,
            [],
            |r| r.get(0),
        )?;
        Ok(total as u64)
    }

    pub fn list_following(
        &self,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<String>> {
        self.list_collection("following", limit, cursor)
    }

    /// Every followed actor, including pending requests. Pending follows are
    /// still useful for the federated timeline: their public outbox items can
    /// be polled even though the home timeline waits for acceptance.
    pub fn list_following_ids(&self, limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(10_000) as i64;
        let mut stmt =
            conn.prepare("SELECT actor_id FROM following ORDER BY created_at_ms DESC LIMIT ?1")?;
        let rows = stmt
            .query_map(params![limit], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn list_following_accepted_ids(&self, limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(10_000) as i64;
        let mut stmt = conn.prepare(
            "SELECT actor_id FROM following WHERE status=?1 ORDER BY created_at_ms DESC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![FollowingStatus::Accepted as u32, limit], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub(super) fn list_collection(
        &self,
        table: &str,
        limit: u32,
        cursor: Option<String>,
    ) -> Result<CollectionPage<String>> {
        let conn = self.connect()?;
        let total: i64 =
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
        let total = total as u64;

        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) =
            cursor.as_deref().and_then(parse_cursor)
        {
            (
                format!(
                    "SELECT actor_id, created_at_ms FROM {table} WHERE (created_at_ms < ?1 OR (created_at_ms = ?1 AND actor_id < ?2)) ORDER BY created_at_ms DESC, actor_id DESC LIMIT ?3"
                ),
                vec![c.0.into(), c.1.into(), (limit as i64).into()],
            )
        } else {
            (
                format!(
                    "SELECT actor_id, created_at_ms FROM {table} ORDER BY created_at_ms DESC, actor_id DESC LIMIT ?1"
                ),
                vec![(limit as i64).into()],
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last: Option<(i64, String)> = None;
        while let Some(row) = rows.next()? {
            let actor_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            last = Some((created_at_ms, actor_id.clone()));
            items.push(actor_id);
        }

        let next = if items.len() as u32 == limit {
            last.map(|(ms, id)| encode_cursor(ms, &id))
        } else {
            None
        };

        Ok(CollectionPage { total, items, next })
    }
}

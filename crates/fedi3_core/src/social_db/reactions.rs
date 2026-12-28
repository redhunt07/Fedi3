/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reactions to posts.
use super::*;

impl SocialDb {
    pub fn upsert_reaction(
        &self,
        reaction_id: &str,
        ty: &str,
        actor_id: &str,
        object_id: &str,
    ) -> Result<()> {
        self.upsert_reaction_with_content(reaction_id, ty, actor_id, object_id, None)
    }

    pub fn upsert_reaction_with_content(
        &self,
        reaction_id: &str,
        ty: &str,
        actor_id: &str,
        object_id: &str,
        content: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO reactions(reaction_id, created_at_ms, type, actor_id, object_id, content) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![reaction_id, now_ms(), ty, actor_id, object_id, content],
        )?;
        Ok(())
    }

    pub fn list_reaction_counts(
        &self,
        object_id: &str,
        limit: u32,
    ) -> Result<Vec<(String, Option<String>, u64)>> {
        let object_id = object_id.trim();
        if object_id.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT type, content, COUNT(*) AS c
            FROM reactions
            WHERE object_id=?1 AND type<>'Vote'
            GROUP BY type, content
            ORDER BY c DESC
            LIMIT ?2
            "#,
        )?;
        let rows = stmt.query_map(params![object_id, limit.min(200)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)? as u64,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_reactions_for_actor_object(
        &self,
        actor_id: &str,
        object_id: &str,
        limit: u32,
    ) -> Result<Vec<(String, String, Option<String>)>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        let object_id = object_id.trim();
        if actor_id.is_empty() || object_id.is_empty() {
            return Ok(vec![]);
        }
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT reaction_id, type, content
            FROM reactions
            WHERE actor_id=?1 AND object_id=?2 AND type<>'Vote'
            ORDER BY created_at_ms DESC
            LIMIT ?3
            "#,
        )?;
        let rows = stmt.query_map(params![actor_id, object_id, limit.min(200)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_reaction_actors_for_object(
        &self,
        object_id: &str,
        ty: &str,
        content: Option<&str>,
        limit: u32,
    ) -> Result<Vec<String>> {
        fn map_actor_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<String> {
            r.get::<_, String>(0)
        }

        let object_id = object_id.trim();
        let ty = ty.trim();
        // Who voted in a poll stays unknown, also to its author.
        if object_id.is_empty() || ty.is_empty() || ty == crate::polls::VOTE {
            return Ok(vec![]);
        }
        let conn = self.connect()?;
        let mut stmt = if content.unwrap_or_default().trim().is_empty() {
            conn.prepare(
                r#"
                SELECT actor_id
                FROM reactions
                WHERE object_id=?1 AND type=?2 AND (content IS NULL OR content='')
                ORDER BY created_at_ms DESC
                LIMIT ?3
                "#,
            )?
        } else {
            conn.prepare(
                r#"
                SELECT actor_id
                FROM reactions
                WHERE object_id=?1 AND type=?2 AND content=?3
                ORDER BY created_at_ms DESC
                LIMIT ?4
                "#,
            )?
        };

        let rows = if content.unwrap_or_default().trim().is_empty() {
            stmt.query_map(params![object_id, ty, limit.min(200)], map_actor_row)?
        } else {
            stmt.query_map(
                params![object_id, ty, content.unwrap(), limit.min(200)],
                map_actor_row,
            )?
        };
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn find_reaction_id(
        &self,
        actor_id: &str,
        ty: &str,
        object_id: &str,
        content: Option<&str>,
    ) -> Result<Option<String>> {
        let actor_id = actor_id.trim().trim_end_matches('/');
        let object_id = object_id.trim();
        if actor_id.is_empty() || object_id.is_empty() {
            return Ok(None);
        }
        let ty = ty.trim();
        if ty.is_empty() {
            return Ok(None);
        }
        let content = content.map(str::trim).filter(|s| !s.is_empty());
        let conn = self.connect()?;
        let row: Option<String> = if let Some(c) = content {
            conn.query_row(
                "SELECT reaction_id FROM reactions WHERE actor_id=?1 AND object_id=?2 AND type=?3 AND content=?4 ORDER BY created_at_ms DESC LIMIT 1",
                params![actor_id, object_id, ty, c],
                |r| r.get(0),
            )
            .optional()?
        } else {
            conn.query_row(
                "SELECT reaction_id FROM reactions WHERE actor_id=?1 AND object_id=?2 AND type=?3 AND (content IS NULL OR content='') ORDER BY created_at_ms DESC LIMIT 1",
                params![actor_id, object_id, ty],
                |r| r.get(0),
            )
            .optional()?
        };
        Ok(row)
    }

    /// Removes a reaction only if `actor_id` made it.
    pub fn remove_reaction_of(&self, reaction_id: &str, actor_id: &str) -> Result<()> {
        self.connect()?.execute(
            "DELETE FROM reactions WHERE reaction_id=?1 AND RTRIM(actor_id,'/')=RTRIM(?2,'/')",
            params![reaction_id, actor_id],
        )?;
        Ok(())
    }

    pub fn remove_reaction(&self, reaction_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM reactions WHERE reaction_id=?1",
            params![reaction_id],
        )?;
        Ok(())
    }
}

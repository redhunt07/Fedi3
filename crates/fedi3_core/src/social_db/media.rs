/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Media files known to this device.
use super::*;

#[derive(Debug, Clone)]
pub struct MediaItem {
    pub id: String,
    pub url: String,
    pub media_type: String,
    pub size: i64,
    pub created_at_ms: i64,
    pub local_name: Option<String>,
    pub actor_id: Option<String>,
    pub last_access_ms: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub blurhash: Option<String>,
}

impl SocialDb {
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_media(
        &self,
        id: &str,
        url: &str,
        media_type: &str,
        size: i64,
        local_name: Option<&str>,
        actor_id: Option<&str>,
        width: Option<i64>,
        height: Option<i64>,
        blurhash: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT OR REPLACE INTO media_items(id, url, media_type, size, created_at_ms, local_name, actor_id, last_access_ms, width, height, blurhash)
            VALUES (?1, ?2, ?3, ?4, COALESCE((SELECT created_at_ms FROM media_items WHERE id=?1), ?5), ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
            params![
                id,
                url,
                media_type,
                size,
                now_ms(),
                local_name,
                actor_id,
                now_ms(),
                width,
                height,
                blurhash,
            ],
        )?;
        Ok(())
    }

    pub fn get_media(&self, id: &str) -> Result<Option<MediaItem>> {
        let conn = self.connect()?;
        let item = conn
            .query_row(
                "SELECT id, url, media_type, size, created_at_ms, local_name, actor_id, last_access_ms, width, height, blurhash FROM media_items WHERE id=?1",
                params![id],
                |r| {
                    Ok(MediaItem {
                        id: r.get(0)?,
                        url: r.get(1)?,
                        media_type: r.get(2)?,
                        size: r.get(3)?,
                        created_at_ms: r.get(4)?,
                        local_name: r.get(5)?,
                        actor_id: r.get(6)?,
                        last_access_ms: r.get(7)?,
                        width: r.get(8)?,
                        height: r.get(9)?,
                        blurhash: r.get(10)?,
                    })
                },
            )
            .optional()?;
        if item.is_some() {
            let _ = conn.execute(
                "UPDATE media_items SET last_access_ms=?2 WHERE id=?1",
                params![id, now_ms()],
            );
        }
        Ok(item)
    }

    /// Files on this device that belong to the account: they are not cache and can be
    /// the only copy.
    pub fn own_media_files(&self) -> Result<std::collections::HashSet<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT m.local_name FROM media_items m WHERE m.local_name IS NOT NULL AND {OWN_MEDIA}"
        ))?;
        let names = stmt.query_map([], |r| r.get(0))?;
        Ok(names.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_media(&self, id: &str) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute("DELETE FROM media_items WHERE id=?1", params![id])? as u64)
    }
}

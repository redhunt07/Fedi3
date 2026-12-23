/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Identity key and prekeys of the chat.
use super::*;

impl SocialDb {
    pub fn get_chat_identity_key(&self) -> Result<Option<(String, String)>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT public_b64, secret_b64 FROM chat_identity_keys ORDER BY created_at_ms DESC LIMIT 1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_chat_identity_key(&self, public_b64: &str, secret_b64: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_identity_keys (key_id, public_b64, secret_b64, created_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params!["identity", public_b64, secret_b64, now_ms()],
        )?;
        Ok(())
    }

    /// Stores a newly generated key unless there already is one.
    pub fn init_chat_identity_key(&self, public_b64: &str, secret_b64: &str) -> Result<()> {
        self.connect()?.execute(
            "INSERT OR IGNORE INTO chat_identity_keys (key_id, public_b64, secret_b64, created_at_ms) VALUES ('identity', ?1, ?2, ?3)",
            params![public_b64, secret_b64, now_ms()],
        )?;
        Ok(())
    }

    pub fn insert_chat_prekey(
        &self,
        key_id: &str,
        public_b64: &str,
        secret_b64: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_prekeys (key_id, public_b64, secret_b64, created_at_ms, used_at_ms) VALUES (?1, ?2, ?3, ?4, NULL)",
            params![key_id, public_b64, secret_b64, now_ms()],
        )?;
        Ok(())
    }

    pub fn count_unused_chat_prekeys(&self) -> Result<u32> {
        let conn = self.connect()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM chat_prekeys WHERE used_at_ms IS NULL",
            [],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as u32)
    }

    pub fn list_chat_prekeys(&self, limit: u32) -> Result<Vec<(String, String, String)>> {
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let mut stmt = conn.prepare(
            "SELECT key_id, public_b64, secret_b64 FROM chat_prekeys WHERE used_at_ms IS NULL ORDER BY created_at_ms ASC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn get_chat_prekey_secret(&self, key_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT secret_b64 FROM chat_prekeys WHERE key_id=?1",
            params![key_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn mark_chat_prekey_used(&self, key_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_prekeys SET used_at_ms=?2 WHERE key_id=?1 AND used_at_ms IS NULL",
            params![key_id, now_ms()],
        )?;
        Ok(())
    }
}

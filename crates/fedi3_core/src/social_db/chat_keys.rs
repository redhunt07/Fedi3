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
}

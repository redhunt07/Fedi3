/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Queue of chat messages to deliver.
use super::*;

/// A chat envelope waiting for a recipient that could not be reached yet.
#[derive(Debug, Clone)]
pub struct ChatPendingDelivery {
    pub id: i64,
    pub thread_id: String,
    pub actor_id: String,
    pub message_id: String,
    pub payload_json: Vec<u8>,
    pub attempts: u32,
    pub created_at_ms: i64,
}

impl SocialDb {
    /// Persist a chat envelope whose delivery failed so it can be retried once
    /// the recipient is reachable again (offline peers are common on phones).
    pub fn enqueue_chat_delivery(
        &self,
        thread_id: &str,
        actor_id: &str,
        message_id: &str,
        payload_json: &[u8],
        now_ms: i64,
        next_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO chat_pending_deliveries
              (thread_id, actor_id, message_id, payload_json, attempts, next_at_ms, created_at_ms)
            VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)
            ON CONFLICT(actor_id, message_id) DO UPDATE SET
              payload_json=excluded.payload_json,
              next_at_ms=MIN(next_at_ms, excluded.next_at_ms)
            "#,
            params![
                thread_id,
                actor_id,
                message_id,
                payload_json,
                next_at_ms,
                now_ms
            ],
        )?;
        self.chat_notify.notify_one();
        Ok(())
    }

    /// Recipients with something queued, each with the time of its next attempt; the
    /// most urgent first.
    pub fn pending_chat_actors(&self) -> Result<Vec<(String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, MIN(next_at_ms) FROM chat_pending_deliveries
             GROUP BY actor_id ORDER BY MIN(next_at_ms)",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// What is queued for `actor_id`, in the order it was said.
    pub fn pending_chat_deliveries(
        &self,
        actor_id: &str,
        limit: u32,
    ) -> Result<Vec<ChatPendingDelivery>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, thread_id, actor_id, message_id, payload_json, attempts, created_at_ms
            FROM chat_pending_deliveries
            WHERE actor_id = ?1
            ORDER BY id
            LIMIT ?2
            "#,
        )?;
        let rows = stmt.query_map(params![actor_id, limit.max(1)], |r| {
            Ok(ChatPendingDelivery {
                id: r.get(0)?,
                thread_id: r.get(1)?,
                actor_id: r.get(2)?,
                message_id: r.get(3)?,
                payload_json: r.get(4)?,
                attempts: r.get(5)?,
                created_at_ms: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn finish_chat_delivery(&self, id: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_pending_deliveries WHERE id=?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn reschedule_chat_delivery(&self, id: i64, attempts: u32, next_at_ms: i64) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_pending_deliveries SET attempts=?2, next_at_ms=?3 WHERE id=?1",
            params![id, attempts, next_at_ms],
        )?;
        Ok(())
    }

    pub fn count_chat_deliveries(&self) -> Result<u64> {
        let conn = self.connect()?;
        conn.query_row("SELECT COUNT(*) FROM chat_pending_deliveries", [], |r| {
            r.get::<_, i64>(0).map(|v| v as u64)
        })
        .map_err(Into::into)
    }
}

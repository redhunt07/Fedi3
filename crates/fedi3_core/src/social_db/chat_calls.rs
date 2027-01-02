/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Signals of calls.
use super::*;

/// Id, sender, recipient, call, action, data and time of a signal.
type ChatCallSignalRow = (i64, String, Option<String>, String, String, String, i64);

impl SocialDb {
    pub fn insert_chat_call_signal(
        &self,
        thread_id: &str,
        from_actor: &str,
        to_actor: Option<&str>,
        call_id: &str,
        action: &str,
        data_json: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO chat_call_signals (thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
             WHERE NOT EXISTS (SELECT 1 FROM chat_call_signals WHERE thread_id=?1 AND from_actor=?2
               AND to_actor IS ?3 AND call_id=?4 AND action=?5 AND data_json=?6)",
            rusqlite::params![thread_id, from_actor, to_actor, call_id, action, data_json, now_ms()],
        )?;
        Ok(())
    }

    /// Keeps one `missed` signal for a call whose invitation came too late to
    /// ring, unless this device already knows the call.
    pub fn insert_missed_call(
        &self,
        thread_id: &str,
        from_actor: &str,
        call_id: &str,
        data: &serde_json::Value,
        called_at_ms: i64,
    ) -> Result<()> {
        let mut data = data.clone();
        if let Some(data) = data.as_object_mut() {
            data.insert("at".into(), called_at_ms.into());
        }
        self.connect()?.execute(
            "INSERT INTO chat_call_signals (thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)
             SELECT ?1, ?2, NULL, ?3, 'missed', ?4, ?5
             WHERE NOT EXISTS (SELECT 1 FROM chat_call_signals WHERE thread_id=?1 AND call_id=?3
               AND action IN ('invite', 'conference_start', 'missed'))",
            params![thread_id, from_actor, call_id, data.to_string(), now_ms()],
        )?;
        Ok(())
    }

    /// Signals are useless once the call is over, and they hold the network
    /// addresses of the people in it.
    pub fn prune_chat_call_signals_before(&self, cutoff_ms: i64) -> Result<u64> {
        let conn = self.connect()?;
        Ok(conn.execute(
            "DELETE FROM chat_call_signals WHERE created_at_ms < ?1",
            params![cutoff_ms],
        )? as u64)
    }

    pub fn list_global_chat_call_signals(
        &self,
        self_actor: &str,
        after_id: i64,
        after_ms: i64,
        limit: u32,
    ) -> Result<Vec<serde_json::Value>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT s.id, s.thread_id, s.from_actor, s.to_actor, s.call_id,
                    s.action, s.data_json, s.created_at_ms, t.title, t.kind
             FROM chat_call_signals s JOIN chat_threads t ON t.thread_id=s.thread_id
             WHERE s.id>?1 AND s.created_at_ms>=?2
               AND (s.to_actor IS NULL OR s.to_actor=?3)
               AND EXISTS(SELECT 1 FROM chat_members m WHERE m.thread_id=s.thread_id AND m.actor_id=?3)
             ORDER BY s.id ASC LIMIT ?4")?;
        let rows = stmt.query_map(rusqlite::params![after_id, after_ms, self_actor, limit.clamp(1,200)], |r| {
            let data: String = r.get(6)?;
            Ok(serde_json::json!({"id": r.get::<_, i64>(0)?, "thread_id": r.get::<_, String>(1)?,
                "from_actor": r.get::<_, String>(2)?, "to_actor": r.get::<_, Option<String>>(3)?,
                "call_id": r.get::<_, String>(4)?, "action": r.get::<_, String>(5)?,
                "data": serde_json::from_str::<serde_json::Value>(&data).unwrap_or_default(),
                "created_at_ms": r.get::<_, i64>(7)?, "thread_title": r.get::<_, Option<String>>(8)?,
                "thread_kind": r.get::<_, String>(9)?}))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn list_chat_call_signals(
        &self,
        thread_id: &str,
        self_actor: &str,
        after_ms: i64,
        limit: u32,
    ) -> Result<Vec<ChatCallSignalRow>> {
        self.list_chat_call_signals_after(thread_id, self_actor, 0, after_ms, limit)
    }

    pub fn list_chat_call_signals_after(
        &self,
        thread_id: &str,
        self_actor: &str,
        after_id: i64,
        after_ms: i64,
        limit: u32,
    ) -> Result<Vec<ChatCallSignalRow>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 200);
        let mut stmt = conn.prepare(
            "SELECT id, from_actor, to_actor, call_id, action, data_json, created_at_ms
             FROM chat_call_signals
             WHERE thread_id=?1 AND ((?5 > 0 AND id > ?5) OR (?5 = 0 AND created_at_ms > ?2))
               AND (to_actor IS NULL OR to_actor=?3)
             ORDER BY id ASC
             LIMIT ?4",
        )?;
        let rows = stmt.query_map(
            rusqlite::params![
                thread_id,
                after_ms,
                self_actor,
                limit as i64,
                after_id.max(0)
            ],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            },
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

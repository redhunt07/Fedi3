/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Blocks, abuse limits and the audit log.
use super::*;

#[derive(Debug, Clone)]
pub struct AuditEvent {
    pub id: i64,
    pub kind: String,
    pub created_at_ms: i64,
    pub actor_id: Option<String>,
    pub key_id: Option<String>,
    pub activity_id: Option<String>,
    pub ok: bool,
    pub status: Option<String>,
    pub detail: Option<String>,
}

impl SocialDb {
    pub fn abuse_check_blocked(&self, abuse_key: &str) -> Result<Option<i64>> {
        let abuse_key = abuse_key.trim();
        if abuse_key.is_empty() {
            return Ok(None);
        }
        let now = now_ms();
        let conn = self.connect()?;
        let until: Option<i64> = conn
            .query_row(
                "SELECT block_until_ms FROM abuse_strikes WHERE abuse_key=?1",
                params![abuse_key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(until.filter(|v| *v > now))
    }

    /// Records a strike and returns the new `block_until_ms` if the key is blocked.
    pub fn abuse_record_strike(&self, abuse_key: &str, weight: u32) -> Result<Option<i64>> {
        let abuse_key = abuse_key.trim();
        if abuse_key.is_empty() || weight == 0 {
            return Ok(None);
        }
        let now = now_ms();
        let weight = weight.min(10) as i64;

        // Policy: decay after 24h; block for 1h at >=10 strikes.
        const DECAY_MS: i64 = 24 * 3600 * 1000;
        const BLOCK_THRESHOLD: i64 = 10;
        const BLOCK_MS: i64 = 3600 * 1000;

        let mut conn = self.connect()?;
        let tx = conn.transaction()?;

        let row: Option<(i64, i64, i64)> = tx
            .query_row(
                "SELECT strikes, last_strike_ms, block_until_ms FROM abuse_strikes WHERE abuse_key=?1",
                params![abuse_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let (mut strikes, last_strike_ms, mut block_until_ms) = row.unwrap_or((0, 0, 0));
        if now.saturating_sub(last_strike_ms) > DECAY_MS {
            strikes = 0;
        }

        strikes = strikes.saturating_add(weight);
        if strikes >= BLOCK_THRESHOLD {
            block_until_ms = now.saturating_add(BLOCK_MS);
        }

        tx.execute(
            r#"
            INSERT INTO abuse_strikes(abuse_key, strikes, last_strike_ms, block_until_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(abuse_key) DO UPDATE SET
              strikes=excluded.strikes,
              last_strike_ms=excluded.last_strike_ms,
              block_until_ms=(CASE WHEN excluded.block_until_ms > abuse_strikes.block_until_ms THEN excluded.block_until_ms ELSE abuse_strikes.block_until_ms END)
            "#,
            params![abuse_key, strikes, now, block_until_ms],
        )?;
        tx.commit()?;

        Ok(if block_until_ms > now {
            Some(block_until_ms)
        } else {
            None
        })
    }

    pub fn block_actor(&self, actor_id: &str) -> Result<()> {
        let actor_id = actor_id.trim();
        if actor_id.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO blocked_actors(actor_id, created_at_ms) VALUES (?1, ?2)",
            params![actor_id, now_ms()],
        )?;
        Ok(())
    }

    pub fn unblock_actor(&self, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        let _ = conn.execute(
            "DELETE FROM blocked_actors WHERE actor_id=?1",
            params![actor_id],
        )?;
        Ok(())
    }

    pub fn is_actor_blocked(&self, actor_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let v: Option<String> = conn
            .query_row(
                "SELECT actor_id FROM blocked_actors WHERE actor_id=?1",
                params![actor_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v.is_some())
    }

    pub fn list_blocked_actors(&self, limit: u32, offset: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 10_000) as i64;
        let offset = offset.min(100_000) as i64;
        let mut stmt = conn.prepare(
            "SELECT actor_id FROM blocked_actors ORDER BY created_at_ms DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt
            .query_map(params![limit, offset], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_audit_event(
        &self,
        kind: &str,
        actor_id: Option<&str>,
        key_id: Option<&str>,
        activity_id: Option<&str>,
        ok: bool,
        status: Option<&str>,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO audit_events(kind, created_at_ms, actor_id, key_id, activity_id, ok, status, detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                kind,
                now_ms(),
                actor_id,
                key_id,
                activity_id,
                if ok { 1 } else { 0 },
                status,
                detail
            ],
        )?;
        Ok(())
    }

    pub fn list_audit_events(&self, limit: u32) -> Result<Vec<AuditEvent>> {
        let limit = limit.clamp(1, 500);
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, kind, created_at_ms, actor_id, key_id, activity_id, ok, status, detail
            FROM audit_events
            ORDER BY created_at_ms DESC
            LIMIT ?1
            "#,
        )?;
        let mut rows = stmt.query(params![limit])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(AuditEvent {
                id: r.get(0)?,
                kind: r.get(1)?,
                created_at_ms: r.get(2)?,
                actor_id: r.get(3)?,
                key_id: r.get(4)?,
                activity_id: r.get(5)?,
                ok: (r.get::<_, i64>(6)? != 0),
                status: r.get(7)?,
                detail: r.get(8)?,
            });
        }
        Ok(out)
    }
}

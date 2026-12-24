/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What is known about other accounts, with their presence.
use super::*;

#[derive(Debug, Clone)]
pub struct ActorMeta {
    pub actor_id: String,
    pub is_fedi3: bool,
    pub last_seen_ms: i64,
}

/// A device repeats its presence every minute; after this it no longer counts.
pub(super) const PRESENCE_TTL_MS: i64 = 150_000;

impl SocialDb {
    /// An account stays known as Fedi3: the copy of its profile that a relay serves while
    /// it is offline does not always say it.
    pub fn upsert_actor_meta(&self, actor_id: &str, is_fedi3: bool) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO actor_meta(actor_id, is_fedi3, last_seen_ms)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(actor_id) DO UPDATE SET
              is_fedi3=MAX(is_fedi3, excluded.is_fedi3),
              last_seen_ms=excluded.last_seen_ms
            "#,
            params![actor_id, if is_fedi3 { 1 } else { 0 }, now_ms()],
        )?;
        Ok(())
    }

    /// Marks accounts seen on a Fedi3 relay, which is not a sign that they are online.
    pub fn mark_fedi3_actors(&self, actors: &[String]) -> Result<()> {
        let conn = self.connect()?;
        let mut mark = conn.prepare_cached(
            "INSERT INTO actor_meta(actor_id, is_fedi3, last_seen_ms) VALUES (?1, 1, 0)
             ON CONFLICT(actor_id) DO UPDATE SET is_fedi3=1",
        )?;
        for actor in actors {
            mark.execute([actor])?;
        }
        Ok(())
    }

    pub fn get_actor_meta(&self, actor_id: &str) -> Result<Option<ActorMeta>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT actor_id, is_fedi3, last_seen_ms FROM actor_meta WHERE actor_id=?1",
            params![actor_id],
            |r| {
                let is_fedi3: i64 = r.get(1)?;
                Ok(ActorMeta {
                    actor_id: r.get(0)?,
                    is_fedi3: is_fedi3 != 0,
                    last_seen_ms: r.get(2)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub(crate) fn cached_chat_actor(&self, actor_id: &str) -> Result<Option<(Vec<u8>, i64)>> {
        let conn = self.connect()?;
        let result = conn.query_row("SELECT actor_json, fetched_at_ms FROM chat_actor_cache WHERE actor_id=?1 AND fetched_at_ms>=?2",
            params![actor_id, now_ms() - 7 * 24 * 3600 * 1000], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
        Ok(result)
    }

    pub(crate) fn cache_chat_actor(&self, actor_id: &str, actor_json: &[u8]) -> Result<()> {
        anyhow::ensure!(
            actor_json.len() <= crate::net_policy::MAX_ACTOR_DOC_BYTES,
            "actor document too large"
        );
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute("INSERT INTO chat_actor_cache(actor_id, fetched_at_ms, actor_json) VALUES(?1, ?2, ?3) ON CONFLICT(actor_id) DO UPDATE SET fetched_at_ms=excluded.fetched_at_ms, actor_json=excluded.actor_json", params![actor_id, now_ms(), actor_json])?;
        tx.execute("DELETE FROM chat_actor_cache WHERE actor_id IN (SELECT actor_id FROM chat_actor_cache ORDER BY fetched_at_ms DESC, actor_id LIMIT -1 OFFSET 256)", [])?;
        tx.commit()?;
        Ok(())
    }

    /// Stores what one device of an account says about itself.
    pub fn upsert_actor_presence(&self, actor_id: &str, device: &str, status: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let now = now_ms();
        // Devices that stopped reporting are gone.
        tx.execute(
            "DELETE FROM actor_device_presence WHERE actor_id=?1 AND updated_at_ms<?2",
            params![actor_id, now - PRESENCE_TTL_MS],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO actor_device_presence (actor_id, device, status, updated_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params![actor_id, device, status, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The relay of the account says that no device is connected and that the app is
    /// open in the background: whatever the devices said before is over.
    pub fn set_actor_background(&self, actor_id: &str, status: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM actor_device_presence WHERE actor_id=?1",
            params![actor_id],
        )?;
        tx.execute(
            "INSERT INTO actor_device_presence (actor_id, device, status, updated_at_ms) VALUES (?1, '', ?2, ?3)",
            params![actor_id, status, now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// One status per account: busy on any device wins, then online, away, offline.
    pub fn list_actor_presence(&self) -> Result<Vec<(String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, status, updated_at_ms FROM actor_device_presence ORDER BY updated_at_ms DESC LIMIT 2000",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let rank = |status: &str| match status {
            "busy" => 3,
            "online" => 2,
            "afk" => 1,
            _ => 0,
        };
        let fresh_after = now_ms() - PRESENCE_TTL_MS;
        let mut accounts: Vec<(String, String, i64)> = Vec::new();
        let mut index = std::collections::HashMap::new();
        for row in rows {
            let (actor, status, updated) = row?;
            match index.get(&actor) {
                None => {
                    index.insert(actor.clone(), accounts.len());
                    accounts.push((actor, status, updated));
                }
                // The newest row comes first; an expired device never outranks it.
                Some(&at) if updated >= fresh_after && rank(&status) > rank(&accounts[at].1) => {
                    accounts[at] = (actor, status, updated);
                }
                Some(_) => {}
            }
        }
        Ok(accounts)
    }

    pub fn list_actor_meta_fedi3(&self, limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(1000) as i64;
        let mut stmt = conn.prepare(
            "SELECT actor_id FROM actor_meta WHERE is_fedi3=1 ORDER BY last_seen_ms DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

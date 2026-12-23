/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Known relays.
use super::*;

#[derive(Debug, Clone, serde::Serialize)]
pub struct RelayEntry {
    pub relay_base_url: String,
    pub relay_ws_url: Option<String>,
    pub last_seen_ms: i64,
    pub source: String,
}

impl SocialDb {
    pub fn upsert_relay_entry(
        &self,
        base_url: &str,
        ws_url: Option<&str>,
        source: &str,
    ) -> Result<()> {
        let base = base_url.trim().trim_end_matches('/').to_string();
        if base.is_empty() {
            return Ok(());
        }
        let ws = ws_url.map(|s| s.trim().trim_end_matches('/').to_string());
        let src = source.trim();
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO relay_registry (relay_base_url, relay_ws_url, last_seen_ms, source)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(relay_base_url) DO UPDATE SET
              relay_ws_url=excluded.relay_ws_url,
              last_seen_ms=excluded.last_seen_ms,
              source=excluded.source
            "#,
            params![base, ws, now_ms(), src],
        )?;
        Ok(())
    }

    pub fn list_relay_entries(&self, limit: u32) -> Result<Vec<RelayEntry>> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(1000) as i64;
        let mut stmt = conn.prepare(
            "SELECT relay_base_url, relay_ws_url, last_seen_ms, source FROM relay_registry ORDER BY last_seen_ms DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(RelayEntry {
                relay_base_url: r.get::<_, String>(0)?,
                relay_ws_url: r.get::<_, Option<String>>(1)?,
                last_seen_ms: r.get::<_, i64>(2)?,
                source: r.get::<_, String>(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Drops `self` entries left behind when the configured relay changes.
    pub fn remove_stale_self_relays(&self, current_base: &str) -> Result<()> {
        let base = current_base.trim().trim_end_matches('/');
        if base.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM relay_registry WHERE source='self' AND relay_base_url<>?1",
            params![base],
        )?;
        Ok(())
    }

    pub fn remove_relay_entry(&self, base_url: &str) -> Result<()> {
        let base = base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Ok(());
        }
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM relay_registry WHERE relay_base_url=?1",
            params![base],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod relay_registry_tests {
    use super::*;

    #[test]
    fn switching_relay_prunes_stale_self_entries() {
        let path = std::env::temp_dir().join(format!(
            "fedi3_relay_registry_test_{}_{}.db",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).expect("open db");
        db.upsert_relay_entry("https://old.example", Some("wss://old.example"), "self")
            .expect("old self");
        db.upsert_relay_entry("https://peer.example", None, "peer")
            .expect("peer");
        db.upsert_relay_entry("https://new.example", None, "self")
            .expect("new self");
        db.remove_stale_self_relays("https://new.example")
            .expect("prune");
        let entries = db.list_relay_entries(10).expect("entries");
        assert!(entries
            .iter()
            .any(|e| e.relay_base_url == "https://new.example"));
        assert!(entries
            .iter()
            .any(|e| e.relay_base_url == "https://peer.example"));
        assert!(!entries
            .iter()
            .any(|e| e.relay_base_url == "https://old.example"));
        let _ = std::fs::remove_file(&path);
    }
}

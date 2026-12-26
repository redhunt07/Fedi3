/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::{Context, Result};
use fedi3_protocol::RelayHttpRequest;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

/// Total size of the messages in one poll response. They are base64-encoded once
/// more, and the result has to fit in a 4 MiB frame: a larger page would fail on
/// every poll and leave the mailbox stuck. The rest follows after the acknowledgement.
pub const MAX_POLL_BYTES: usize = 2_900_000;

#[derive(Clone)]
pub struct MailboxStore {
    db_path: PathBuf,
    max_per_peer: u32,
    max_bytes_per_peer: u64,
    max_ttl_secs: u64,
}

impl MailboxStore {
    pub fn open(
        db_path: impl AsRef<Path>,
        max_per_peer: u32,
        max_bytes_per_peer: u64,
        max_ttl_secs: u64,
    ) -> Result<Self> {
        let db_path = db_path.as_ref().to_path_buf();
        init_db(&db_path)?;
        Ok(Self {
            db_path,
            max_per_peer: max_per_peer.max(1),
            max_bytes_per_peer: max_bytes_per_peer.max(1024),
            max_ttl_secs: max_ttl_secs.clamp(60, 30 * 24 * 3600),
        })
    }

    pub async fn put(
        &self,
        from_peer_id: &str,
        to_peer_id: &str,
        msg_id: &str,
        req: &RelayHttpRequest,
        ttl_secs: u64,
    ) -> Result<()> {
        let db_path = self.db_path.clone();
        let from_peer_id = from_peer_id.to_string();
        let to_peer_id = to_peer_id.to_string();
        let msg_id = msg_id.to_string();
        let req_json = serde_json::to_vec(req).context("serialize req")?;
        let size_bytes: u64 = req_json.len().try_into().unwrap_or(u64::MAX);
        let ttl_secs = ttl_secs.max(60).min(self.max_ttl_secs).min(30 * 24 * 3600);
        let max_per_peer = self.max_per_peer;
        let max_bytes_per_peer = self.max_bytes_per_peer;
        tokio::task::spawn_blocking(move || -> Result<()> {
            let conn = Connection::open(db_path)?;
            let now = now_ms();
            let expires_at_ms = now.saturating_add((ttl_secs as i64).saturating_mul(1000));
            // `id` is chosen by the sender: use IGNORE so a peer cannot silently
            // overwrite a message another sender already stored under the same id.
            conn.execute(
                r#"
                INSERT OR IGNORE INTO mailbox_messages (id, to_peer_id, from_peer_id, created_at_ms, expires_at_ms, size_bytes, req_json)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                "#,
                params![msg_id, to_peer_id, from_peer_id, now, expires_at_ms, size_bytes as i64, req_json],
            )?;

            // Cleanup expired.
            let _ = conn.execute("DELETE FROM mailbox_messages WHERE expires_at_ms <= ?1", params![now]);

            make_room(&conn, &to_peer_id, max_per_peer, max_bytes_per_peer)?;
            Ok(())
        })
        .await??;
        Ok(())
    }

    pub async fn poll(&self, for_peer_id: &str, limit: u32) -> Result<Vec<MailboxMessage>> {
        let db_path = self.db_path.clone();
        let for_peer_id = for_peer_id.to_string();
        let limit = limit.clamp(1, 200);
        let out = tokio::task::spawn_blocking(move || -> Result<Vec<MailboxMessage>> {
            let conn = Connection::open(db_path)?;
            let now = now_ms();
            let _ = conn.execute(
                "DELETE FROM mailbox_messages WHERE expires_at_ms <= ?1",
                params![now],
            );

            let mut stmt = conn.prepare(
                r#"
                SELECT id, req_json
                FROM mailbox_messages
                WHERE to_peer_id = ?1
                ORDER BY created_at_ms ASC
                LIMIT ?2
                "#,
            )?;
            let mut rows = stmt.query(params![for_peer_id, limit])?;
            let mut out = Vec::new();
            let mut total_bytes = 0;
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                let req_json: Vec<u8> = row.get(1)?;
                // Neither a row that cannot be read nor one that cannot be sent
                // may hold back the messages after it.
                let req = match serde_json::from_slice::<RelayHttpRequest>(&req_json) {
                    Ok(req) if req_json.len() <= MAX_POLL_BYTES => req,
                    _ => {
                        tracing::warn!(%id, bytes = req_json.len(), "dropping an undeliverable mailbox message");
                        conn.execute("DELETE FROM mailbox_messages WHERE id = ?1", params![id])?;
                        continue;
                    }
                };
                total_bytes += req_json.len();
                if total_bytes > MAX_POLL_BYTES {
                    break;
                }
                out.push(MailboxMessage { id, req });
            }
            Ok(out)
        })
        .await??;
        Ok(out)
    }

    pub async fn ack(&self, for_peer_id: &str, ids: &[String]) -> Result<u64> {
        if ids.is_empty() {
            return Ok(0);
        }
        let db_path = self.db_path.clone();
        let for_peer_id = for_peer_id.to_string();
        let ids = ids.to_vec();
        let deleted = tokio::task::spawn_blocking(move || -> Result<u64> {
            let mut conn = Connection::open(db_path)?;
            let tx = conn.transaction()?;
            let mut deleted: u64 = 0;
            for id in ids {
                deleted += tx.execute(
                    "DELETE FROM mailbox_messages WHERE id = ?1 AND to_peer_id = ?2",
                    params![id, for_peer_id],
                )? as u64;
            }
            tx.commit()?;
            Ok(deleted)
        })
        .await??;
        Ok(deleted)
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MailboxMessage {
    pub id: String,
    pub req: RelayHttpRequest,
}

/// Brings a mailbox back within its limits. The oldest message of the sender
/// that takes the most space goes first, so that nobody can push out what the
/// others left there.
fn make_room(conn: &Connection, to_peer_id: &str, max_count: u32, max_bytes: u64) -> Result<()> {
    let max_bytes = i64::try_from(max_bytes).unwrap_or(i64::MAX);
    loop {
        let (count, bytes): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size_bytes), 0) FROM mailbox_messages WHERE to_peer_id = ?1",
            params![to_peer_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let heaviest = if bytes > max_bytes {
            "SUM(size_bytes)"
        } else if count > i64::from(max_count) {
            "COUNT(*)"
        } else {
            return Ok(());
        };
        let removed = conn.execute(
            &format!(
                r#"
                DELETE FROM mailbox_messages WHERE id = (
                    SELECT id FROM mailbox_messages
                    WHERE to_peer_id = ?1 AND from_peer_id = (
                        SELECT from_peer_id FROM mailbox_messages
                        WHERE to_peer_id = ?1
                        GROUP BY from_peer_id
                        ORDER BY {heaviest} DESC, MAX(created_at_ms) DESC
                        LIMIT 1
                    )
                    ORDER BY created_at_ms ASC, rowid ASC
                    LIMIT 1
                )
                "#
            ),
            params![to_peer_id],
        )?;
        if removed == 0 {
            return Ok(());
        }
    }
}

fn init_db(path: &Path) -> Result<()> {
    let conn = Connection::open(path).with_context(|| format!("open db: {}", path.display()))?;
    conn.execute_batch(
        r#"
        PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS mailbox_messages (
          id TEXT PRIMARY KEY,
          to_peer_id TEXT NOT NULL,
          from_peer_id TEXT NOT NULL DEFAULT '',
          created_at_ms INTEGER NOT NULL,
          expires_at_ms INTEGER NOT NULL,
          size_bytes INTEGER NOT NULL DEFAULT 0,
          req_json BLOB NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_mailbox_peer ON mailbox_messages(to_peer_id, created_at_ms);
        CREATE INDEX IF NOT EXISTS idx_mailbox_exp ON mailbox_messages(expires_at_ms);
        "#,
    )?;
    ensure_column(
        &conn,
        "mailbox_messages",
        "from_peer_id",
        "TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        &conn,
        "mailbox_messages",
        "size_bytes",
        "INTEGER NOT NULL DEFAULT 0",
    )?;
    Ok(())
}

fn ensure_column(conn: &Connection, table: &str, column: &str, decl: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(());
        }
    }
    conn.execute(
        &format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"),
        [],
    )?;
    Ok(())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str, body_bytes: usize) -> RelayHttpRequest {
        RelayHttpRequest {
            id: id.into(),
            method: "POST".into(),
            path: "/inbox".into(),
            query: String::new(),
            headers: Vec::new(),
            body_b64: "A".repeat(body_bytes),
        }
    }

    #[tokio::test]
    async fn a_large_mailbox_is_read_in_pages_that_fit_in_a_frame() {
        let db = std::env::temp_dir().join(format!("fedi3-mailbox-{}.db", crate::random_id()));
        let store = MailboxStore::open(&db, 100, 64 * 1024 * 1024, 3600).unwrap();
        for i in 0..6 {
            let id = format!("m{i}");
            let req = request(&id, 1024 * 1024);
            store.put("from", "to", &id, &req, 3600).await.unwrap();
        }
        Connection::open(&db)
            .unwrap()
            .execute(
                "INSERT INTO mailbox_messages VALUES ('broken', 'to', 'from', 0, ?1, 3, X'7B')",
                params![i64::MAX],
            )
            .unwrap();
        let mut read = 0;
        while read < 6 {
            let page = store.poll("to", 50).await.unwrap();
            assert!(
                !page.is_empty(),
                "the mailbox is stuck after {read} messages"
            );
            let json = serde_json::to_vec(&page).unwrap();
            assert!(json.len().div_ceil(3) * 4 + 1024 < crate::MAX_FRAME_BYTES);
            read += page.len();
            let ids: Vec<_> = page.into_iter().map(|m| m.id).collect();
            store.ack("to", &ids).await.unwrap();
        }
        assert!(store.poll("to", 50).await.unwrap().is_empty());
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
        }
    }

    #[tokio::test]
    async fn a_full_mailbox_drops_the_messages_of_whoever_fills_it() {
        let by_count = (4, 64 * 1024 * 1024);
        let by_size = (100, 40 * 1024);
        for (max_count, max_bytes) in [by_count, by_size] {
            let db = std::env::temp_dir().join(format!("fedi3-mailbox-{}.db", crate::random_id()));
            let store = MailboxStore::open(&db, max_count, max_bytes, 3600).unwrap();
            let friend = request("friend", 100);
            store
                .put("friend", "to", "friend", &friend, 3600)
                .await
                .unwrap();
            for i in 0..10 {
                let id = format!("m{i}");
                let req = request(&id, 10 * 1024);
                store.put("noisy", "to", &id, &req, 3600).await.unwrap();
            }
            let left: Vec<_> = store.poll("to", 50).await.unwrap();
            let left: Vec<_> = left.iter().map(|m| m.id.as_str()).collect();
            assert_eq!(left, ["friend", "m7", "m8", "m9"]);
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
            }
        }
    }
}

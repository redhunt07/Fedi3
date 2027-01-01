/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Chat messages, their status, reactions and search.
use super::*;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ChatMessage {
    pub message_id: String,
    pub thread_id: String,
    pub sender_actor: String,
    pub sender_device: String,
    pub created_at_ms: i64,
    pub edited_at_ms: Option<i64>,
    pub deleted: bool,
    pub body_json: String,
}

impl SocialDb {
    /// Commit a locally accepted message and all delivery intents together.
    /// Retrying the same request never changes its content or creates another message.
    pub fn accept_outgoing_chat(&self, msg: &ChatMessage, recipients: &[String]) -> Result<bool> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old: Option<(String, String, String)> = tx
            .query_row(
                "SELECT thread_id,sender_actor,body_json FROM chat_messages WHERE message_id=?1",
                [&msg.message_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((thread, sender, body)) = old {
            anyhow::ensure!(
                thread == msg.thread_id && sender == msg.sender_actor && body == msg.body_json,
                "chat request id already used for different content"
            );
            return Ok(false);
        }
        tx.execute("INSERT INTO chat_messages(message_id,thread_id,sender_actor,sender_device,created_at_ms,edited_at_ms,deleted,body_json) VALUES(?1,?2,?3,?4,?5,NULL,0,?6)",params![msg.message_id,msg.thread_id,msg.sender_actor,msg.sender_device,msg.created_at_ms,msg.body_json])?;
        tx.execute(
            "UPDATE chat_threads SET updated_at_ms=?2 WHERE thread_id=?1",
            params![msg.thread_id, msg.created_at_ms],
        )?;
        for actor in recipients {
            tx.execute("INSERT INTO chat_pending_deliveries(thread_id,actor_id,message_id,payload_json,attempts,next_at_ms,created_at_ms) VALUES(?1,?2,?3,?4,0,?5,?5)",params![msg.thread_id,actor,msg.message_id,msg.body_json.as_bytes(),msg.created_at_ms])?;
            if actor != &msg.sender_actor {
                tx.execute("INSERT INTO chat_message_status(message_id,actor_id,status,updated_at_ms) VALUES(?1,?2,'queued',?3) ON CONFLICT(message_id,actor_id) DO NOTHING",params![msg.message_id,actor,msg.created_at_ms])?;
            }
        }
        tx.commit()?;
        self.chat_notify.notify_one();
        Ok(true)
    }

    pub fn insert_chat_message(&self, msg: &ChatMessage) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT OR IGNORE INTO chat_messages
              (message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
            params![
                msg.message_id,
                msg.thread_id,
                msg.sender_actor,
                msg.sender_device,
                msg.created_at_ms,
                msg.edited_at_ms,
                if msg.deleted { 1 } else { 0 },
                msg.body_json
            ],
        )?;
        Ok(())
    }

    pub fn list_chat_messages(
        &self,
        thread_id: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ChatMessage>> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM chat_messages WHERE thread_id=?1 AND hidden=0",
            params![thread_id],
            |r| r.get(0),
        )?;
        let total = total as u64;
        let limit = limit.min(200).max(1);
        let (sql, params_vec): (String, Vec<rusqlite::types::Value>) = if let Some(c) = cursor {
            (
                "SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json FROM chat_messages WHERE thread_id=?1 AND hidden=0 AND created_at_ms < ?2 ORDER BY created_at_ms DESC LIMIT ?3".to_string(),
                vec![thread_id.to_string().into(), c.into(), (limit as i64).into()],
            )
        } else {
            (
                "SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json FROM chat_messages WHERE thread_id=?1 AND hidden=0 ORDER BY created_at_ms DESC LIMIT ?2".to_string(),
                vec![thread_id.to_string().into(), (limit as i64).into()],
            )
        };
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params_vec))?;
        let mut items = Vec::new();
        let mut last_created: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let message_id: String = row.get(0)?;
            let thread_id: String = row.get(1)?;
            let sender_actor: String = row.get(2)?;
            let sender_device: String = row.get(3)?;
            let created_at_ms: i64 = row.get(4)?;
            let edited_at_ms: Option<i64> = row.get(5)?;
            let deleted: i64 = row.get(6)?;
            let body_json: String = row.get(7)?;
            last_created = Some(created_at_ms);
            items.push(ChatMessage {
                message_id,
                thread_id,
                sender_actor,
                sender_device,
                created_at_ms,
                edited_at_ms,
                deleted: deleted != 0,
                body_json,
            });
        }
        Ok(CollectionPage {
            total,
            items,
            next: last_created.map(|v| v.to_string()),
        })
    }

    /// Stores an edited message. An edit carries only the new text: the files of the
    /// message and the message it answers stay as they were.
    pub fn update_chat_message_edit(&self, message_id: &str, body_json: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old: Option<String> = tx
            .query_row(
                "SELECT body_json FROM chat_messages WHERE message_id=?1",
                params![message_id],
                |r| r.get(0),
            )
            .optional()?;
        let mut body: serde_json::Value = serde_json::from_str(body_json)?;
        let old = old.and_then(|old| serde_json::from_str::<serde_json::Value>(&old).ok());
        if let (Some(body), Some(old)) = (body.as_object_mut(), old) {
            for key in ["attachments", "reply_to"] {
                let missing = body.get(key).is_none_or(serde_json::Value::is_null);
                if let Some(kept) = old.get(key).filter(|_| missing) {
                    body.insert(key.to_string(), kept.clone());
                }
            }
        }
        tx.execute(
            "UPDATE chat_messages SET body_json=?2, edited_at_ms=?3 WHERE message_id=?1",
            params![message_id, body.to_string(), now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn mark_chat_message_deleted(&self, message_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_messages SET deleted=1 WHERE message_id=?1",
            params![message_id],
        )?;
        Ok(())
    }

    /// Takes a message off this account's devices. The others keep it.
    pub fn hide_chat_message(&self, thread_id: &str, message_id: &str) -> Result<()> {
        self.connect()?.execute(
            "UPDATE chat_messages SET hidden=1 WHERE message_id=?1 AND thread_id=?2",
            params![message_id, thread_id],
        )?;
        Ok(())
    }

    pub fn hide_chat_history(&self, thread_id: &str, until_ms: i64) -> Result<()> {
        self.connect()?.execute(
            "UPDATE chat_messages SET hidden=1 WHERE thread_id=?1 AND created_at_ms<=?2",
            params![thread_id, until_ms],
        )?;
        Ok(())
    }

    pub fn hidden_chat_messages(&self) -> Result<std::collections::HashSet<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare("SELECT message_id FROM chat_messages WHERE hidden=1")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// Messages of the others that `reader` has not read, at most `max`. What comes before
    /// the last one read, or before the last answer, was read.
    pub fn count_unread_chat_messages(
        &self,
        thread_id: &str,
        reader: &str,
        max: u32,
    ) -> Result<u32> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT m.sender_actor=?2, m.deleted<>0,
                    json_extract(m.body_json, '$.op')='system',
                    EXISTS(SELECT 1 FROM chat_message_status s WHERE s.message_id=m.message_id
                           AND s.actor_id=?2 AND s.status IN ('seen', 'read'))
             FROM chat_messages m WHERE m.thread_id=?1 AND m.hidden=0
             ORDER BY m.created_at_ms DESC LIMIT ?3",
        )?;
        let mut rows = stmt.query(params![thread_id, reader, max])?;
        let mut count = 0;
        while let Some(row) = rows.next()? {
            let (own, deleted, notice, seen): (bool, bool, Option<bool>, bool) =
                (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            let notice = notice.unwrap_or(false);
            if seen || own && !notice {
                break;
            }
            if !own && !deleted && !notice {
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn upsert_chat_message_status(
        &self,
        message_id: &str,
        actor_id: &str,
        status: &str,
    ) -> Result<()> {
        self.set_chat_message_status_at(message_id, actor_id, status, now_ms())
    }

    /// Raises the status of a message for one member. The first time counts: a chat
    /// opened again repeats its receipt.
    pub fn set_chat_message_status_at(
        &self,
        message_id: &str,
        actor_id: &str,
        status: &str,
        at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO chat_message_status (message_id, actor_id, status, updated_at_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(message_id, actor_id)
            DO UPDATE SET status=excluded.status, updated_at_ms=excluded.updated_at_ms
            WHERE (CASE excluded.status
                WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
                > (CASE chat_message_status.status
                WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
            "#,
            params![message_id, actor_id, status, at_ms],
        )?;
        Ok(())
    }

    /// Receipts are cumulative: `actor_id` having seen `message_id` means it
    /// has seen every earlier message of the thread that it did not write.
    /// Raises those to `seen` too, so every linked device and every later
    /// screen open shows the read state without one receipt per message.
    pub fn mark_chat_seen_through(
        &self,
        thread_id: &str,
        message_id: &str,
        actor_id: &str,
        at_ms: i64,
    ) -> Result<usize> {
        let conn = self.connect()?;
        let changed = conn.execute(
            r#"
            INSERT INTO chat_message_status (message_id, actor_id, status, updated_at_ms)
            SELECT m.message_id, ?3, 'seen', ?4
              FROM chat_messages m
              JOIN chat_messages target ON target.message_id = ?2
             WHERE m.thread_id = ?1
               AND target.thread_id = ?1
               AND m.created_at_ms <= target.created_at_ms
               AND m.sender_actor <> ?3
               AND m.deleted = 0
            ON CONFLICT(message_id, actor_id)
            DO UPDATE SET status='seen', updated_at_ms=excluded.updated_at_ms
            WHERE chat_message_status.status NOT IN ('seen', 'read')
            "#,
            params![thread_id, message_id, actor_id, at_ms],
        )?;
        Ok(changed)
    }

    pub fn list_chat_message_statuses(
        &self,
        message_ids: &[String],
    ) -> Result<Vec<(String, String, String, i64)>> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.connect()?;
        let placeholders = message_ids
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT message_id, actor_id, status, updated_at_ms FROM chat_message_status WHERE message_id IN ({})",
            placeholders
        );
        let params_vec = message_ids
            .iter()
            .cloned()
            .map(|v| rusqlite::types::Value::from(v))
            .collect::<Vec<_>>();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params_vec), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn get_chat_message_body(&self, message_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare("SELECT body_json FROM chat_messages WHERE message_id=?1")?;
        let mut rows = stmt.query(rusqlite::params![message_id])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(row.get(0)?));
        }
        Ok(None)
    }

    pub fn get_chat_message_thread_id(&self, message_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare("SELECT thread_id FROM chat_messages WHERE message_id=?1")?;
        let mut rows = stmt.query(params![message_id])?;
        if let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            Ok(Some(id))
        } else {
            Ok(None)
        }
    }

    pub fn get_chat_message_meta(&self, message_id: &str) -> Result<Option<(String, bool)>> {
        let conn = self.connect()?;
        let mut stmt =
            conn.prepare("SELECT sender_actor, deleted FROM chat_messages WHERE message_id=?1")?;
        let mut rows = stmt.query(params![message_id])?;
        if let Some(row) = rows.next()? {
            let sender: String = row.get(0)?;
            let deleted: bool = row.get::<_, i64>(1)? != 0;
            Ok(Some((sender, deleted)))
        } else {
            Ok(None)
        }
    }

    pub fn chat_message_seen_by_others(&self, message_id: &str, self_actor: &str) -> Result<bool> {
        let conn = self.connect()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM chat_message_status WHERE message_id=?1 AND status='seen' AND actor_id != ?2",
            params![message_id, self_actor],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    pub fn search_all_chat_messages(
        &self,
        self_actor: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<(ChatMessage, String, Option<String>)>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 100);
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let mut stmt = conn.prepare(
            r#"SELECT m.message_id, m.thread_id, m.sender_actor, m.sender_device,
                      m.created_at_ms, m.edited_at_ms, m.deleted, m.body_json,
                      t.kind, t.title
               FROM chat_messages m
               JOIN chat_threads t ON t.thread_id = m.thread_id
               JOIN chat_members cm ON cm.thread_id = m.thread_id AND cm.actor_id = ?1
               WHERE m.deleted = 0 AND m.hidden = 0 AND json_extract(m.body_json, '$.text') LIKE ?2 ESCAPE '\'
                 AND json_extract(m.body_json, '$.op') <> 'post'
               ORDER BY m.created_at_ms DESC
               LIMIT ?3"#,
        )?;
        let rows = stmt.query_map(
            rusqlite::params![self_actor, pattern, limit as i64],
            |row| {
                Ok((
                    ChatMessage {
                        message_id: row.get(0)?,
                        thread_id: row.get(1)?,
                        sender_actor: row.get(2)?,
                        sender_device: row.get(3)?,
                        created_at_ms: row.get(4)?,
                        edited_at_ms: row.get(5)?,
                        deleted: row.get::<_, i64>(6)? != 0,
                        body_json: row.get(7)?,
                    },
                    row.get::<_, String>(8)?,
                    row.get::<_, Option<String>>(9)?,
                ))
            },
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn search_chat_messages(
        &self,
        thread_id: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<ChatMessage>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 100);
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let mut stmt = conn.prepare(
            r#"SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms,
                      edited_at_ms, deleted, body_json
               FROM chat_messages
               WHERE thread_id=?1 AND deleted=0 AND hidden=0 AND json_extract(body_json, '$.text') LIKE ?2 ESCAPE '\'
               ORDER BY created_at_ms DESC
               LIMIT ?3"#,
        )?;
        let rows = stmt.query_map(rusqlite::params![thread_id, pattern, limit as i64], |row| {
            Ok(ChatMessage {
                message_id: row.get(0)?,
                thread_id: row.get(1)?,
                sender_actor: row.get(2)?,
                sender_device: row.get(3)?,
                created_at_ms: row.get(4)?,
                edited_at_ms: row.get(5)?,
                deleted: row.get::<_, i64>(6)? != 0,
                body_json: row.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_chat_reaction(
        &self,
        message_id: &str,
        actor_id: &str,
        reaction: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_message_reactions (message_id, actor_id, reaction, created_at_ms) VALUES (?1, ?2, ?3, ?4)",
            params![message_id, actor_id, reaction, now_ms()],
        )?;
        Ok(())
    }

    pub fn remove_chat_reaction(
        &self,
        message_id: &str,
        actor_id: &str,
        reaction: &str,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_message_reactions WHERE message_id=?1 AND actor_id=?2 AND reaction=?3",
            params![message_id, actor_id, reaction],
        )?;
        Ok(())
    }

    pub fn list_chat_reactions(
        &self,
        message_ids: &[String],
        self_actor: &str,
    ) -> Result<Vec<(String, String, i64, bool)>> {
        if message_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.connect()?;
        let placeholders = (0..message_ids.len())
            .map(|idx| format!("?{}", idx + 1))
            .collect::<Vec<_>>()
            .join(",");
        let mut params_vec = Vec::with_capacity(message_ids.len() + 1);
        for id in message_ids {
            params_vec.push(rusqlite::types::Value::from(id.clone()));
        }
        params_vec.push(rusqlite::types::Value::from(self_actor.to_string()));
        let sql = format!(
            "SELECT message_id, reaction, COUNT(*) as cnt, SUM(CASE WHEN actor_id=?{} THEN 1 ELSE 0 END) as me
             FROM chat_message_reactions
             WHERE message_id IN ({})
             GROUP BY message_id, reaction",
            message_ids.len() + 1,
            placeholders
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(params_vec), |r| {
            let me_count: i64 = r.get(3)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                me_count > 0,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }
}

#[cfg(test)]
mod chat_seen_tests {
    use super::*;

    fn msg(id: &str, sender: &str, at: i64) -> ChatMessage {
        ChatMessage {
            message_id: id.into(),
            thread_id: "t1".into(),
            sender_actor: sender.into(),
            sender_device: "d".into(),
            created_at_ms: at,
            edited_at_ms: None,
            deleted: false,
            body_json: "{}".into(),
        }
    }

    #[test]
    fn a_seen_receipt_covers_earlier_messages() {
        let dir = crate::test_support::TempDir::new("chat-seen-through");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        const ME: &str = "https://a.example/users/me";
        const BOB: &str = "https://b.example/users/bob";
        db.insert_chat_message(&msg("m1", ME, 1)).unwrap();
        db.insert_chat_message(&msg("m2", ME, 2)).unwrap();
        db.insert_chat_message(&msg("b1", BOB, 3)).unwrap();
        db.insert_chat_message(&msg("m3", ME, 4)).unwrap();
        db.insert_chat_message(&msg("m4", ME, 5)).unwrap();
        for id in ["m1", "m2", "m3", "m4"] {
            db.upsert_chat_message_status(id, BOB, "delivered").unwrap();
        }

        db.mark_chat_seen_through("t1", "m3", BOB, 100).unwrap();
        // Opening the chat again sends the receipt again: the time stays.
        db.set_chat_message_status_at("m3", BOB, "seen", 200)
            .unwrap();
        db.mark_chat_seen_through("t1", "m3", BOB, 200).unwrap();

        let ids: Vec<String> = ["m1", "m2", "b1", "m3", "m4"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let status = |id: &str| {
            db.list_chat_message_statuses(&ids)
                .unwrap()
                .into_iter()
                .find(|(m, a, _, _)| m == id && a == BOB)
                .map(|(_, _, s, _)| s)
        };
        assert_eq!(status("m1").as_deref(), Some("seen"));
        assert_eq!(status("m2").as_deref(), Some("seen"));
        assert_eq!(status("m3").as_deref(), Some("seen"));
        assert!(db
            .list_chat_message_statuses(&ids)
            .unwrap()
            .iter()
            .filter(|(_, _, s, _)| s == "seen")
            .all(|(_, _, _, at)| *at == 100));
        // Later messages and Bob's own are untouched.
        assert_eq!(status("m4").as_deref(), Some("delivered"));
        assert_eq!(status("b1"), None);
    }
}

#[cfg(test)]
mod chat_pin_search_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DB: AtomicUsize = AtomicUsize::new(0);

    fn setup() -> (SocialDb, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "fedi3_chat_test_{}_{}_{}.db",
            std::process::id(),
            now_ms(),
            NEXT_DB.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).expect("open db");
        db.create_chat_thread("t1", "group", Some("Team"))
            .expect("thread");
        db.upsert_chat_member("t1", "https://a.test/users/alice", "owner")
            .expect("member");
        for (id, text) in [
            ("m1", "ciao 100% mondo"),
            ("m2", "seconda notizia"),
            ("m3", "prima notizia"),
        ] {
            db.insert_chat_message(&ChatMessage {
                message_id: id.to_string(),
                thread_id: "t1".to_string(),
                sender_actor: "https://a.test/users/alice".to_string(),
                sender_device: "dev".to_string(),
                created_at_ms: now_ms(),
                edited_at_ms: None,
                deleted: false,
                body_json: serde_json::json!({"op": "message", "text": text}).to_string(),
            })
            .expect("message");
        }
        (db, path)
    }

    #[test]
    fn chat_search_matches_text_and_escapes_wildcards() {
        let (db, path) = setup();
        let hits = db
            .search_chat_messages("t1", "notizia", 10)
            .expect("search");
        assert_eq!(hits.len(), 2);
        let percent = db.search_chat_messages("t1", "100%", 10).expect("search");
        assert_eq!(percent.len(), 1);
        assert!(db
            .search_chat_messages("t1", "assente", 10)
            .expect("search")
            .is_empty());
        assert!(db
            .search_chat_messages("t1", "op", 10)
            .expect("search")
            .is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn global_signals_use_id_cursor_and_filter_membership_and_recipient() {
        let (db, path) = setup();
        let alice = "https://a.test/users/alice";
        db.create_chat_thread("private", "group", Some("Private"))
            .unwrap();
        for (thread, target, call) in [
            ("t1", None, "a"),
            ("private", None, "b"),
            ("t1", Some("https://a.test/users/carol"), "c"),
            ("t1", Some(alice), "d"),
        ] {
            db.insert_chat_call_signal(
                thread,
                "https://a.test/users/bob",
                target,
                call,
                "invite",
                "{}",
            )
            .unwrap();
        }
        let rows = db.list_global_chat_call_signals(alice, 0, 0, 100).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["call_id"], "a");
        assert_eq!(rows[1]["call_id"], "d");
        let next = db
            .list_global_chat_call_signals(alice, rows[0]["id"].as_i64().unwrap(), 0, 100)
            .unwrap();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0]["call_id"], "d");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn call_signals_deduplicate_routes_and_keep_same_millisecond_candidates() {
        let (db, path) = setup();
        for candidate in ["one", "one", "two"] {
            db.insert_chat_call_signal("t1", "bob", None, "call", "ice", candidate)
                .unwrap();
        }
        let rows = db.list_chat_call_signals("t1", "alice", 0, 100).unwrap();
        assert_eq!(rows.len(), 2);
        let first_id = rows[0].0;
        let conn = db.connect().unwrap();
        conn.execute("UPDATE chat_call_signals SET created_at_ms=1000", [])
            .unwrap();
        let next = db
            .list_chat_call_signals_after("t1", "alice", first_id, 1000, 100)
            .unwrap();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].5, "two");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn chat_call_signals_are_scoped_by_thread_and_target() {
        let (db, path) = setup();
        db.insert_chat_call_signal(
            "t1",
            "https://a.test/users/bob",
            None,
            "call-1",
            "invite",
            r#"{"media":"video"}"#,
        )
        .expect("invite");
        db.insert_chat_call_signal(
            "t1",
            "https://a.test/users/bob",
            Some("https://a.test/users/alice"),
            "call-1",
            "offer",
            r#"{"sdp":"v=0"}"#,
        )
        .expect("offer");
        db.insert_chat_call_signal(
            "t1",
            "https://a.test/users/bob",
            Some("https://a.test/users/carol"),
            "call-1",
            "offer",
            r#"{"sdp":"other"}"#,
        )
        .expect("other");
        let rows = db
            .list_chat_call_signals("t1", "https://a.test/users/alice", 0, 10)
            .expect("list");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|(_, _, _, _, _, _, _)| true));
        assert!(rows
            .iter()
            .any(|(_, _, _, _, action, _, _)| action == "offer"));
        let after = db
            .list_chat_call_signals(
                "t1",
                "https://a.test/users/alice",
                rows.last().unwrap().6,
                10,
            )
            .expect("after");
        assert!(after.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn global_chat_search_is_membership_scoped() {
        let (db, path) = setup();
        db.create_chat_thread("t2", "group", Some("Altro"))
            .expect("thread 2");
        db.upsert_chat_member("t2", "https://a.test/users/bob", "owner")
            .expect("member 2");
        db.insert_chat_message(&ChatMessage {
            message_id: "m4".to_string(),
            thread_id: "t2".to_string(),
            sender_actor: "https://a.test/users/bob".to_string(),
            sender_device: "dev".to_string(),
            created_at_ms: now_ms(),
            edited_at_ms: None,
            deleted: false,
            body_json: serde_json::json!({"op": "message", "text": "notizia altrui"}).to_string(),
        })
        .expect("message 2");

        let hits = db
            .search_all_chat_messages("https://a.test/users/alice", "notizia", 10)
            .expect("search");
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|(m, _, _)| m.thread_id == "t1"));

        let escaped = db
            .search_all_chat_messages("https://a.test/users/alice", "100%", 10)
            .expect("search");
        assert_eq!(escaped.len(), 1);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn chat_pin_is_single_and_clearable() {
        let (db, path) = setup();
        db.set_chat_pin("t1", "m2", "https://a.test/users/alice")
            .expect("pin");
        let pin = db.get_chat_pin("t1").expect("get pin").expect("pin");
        assert_eq!(pin.0, "m2");
        db.set_chat_pin("t1", "m1", "https://a.test/users/alice")
            .expect("repin");
        assert_eq!(db.get_chat_pin("t1").expect("get").unwrap().0, "m1");
        db.clear_chat_pin("t1").expect("clear");
        assert!(db.get_chat_pin("t1").expect("get").is_none());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn chat_actor_identity_migration_keeps_thread_membership() {
        let (db, path) = setup();
        let old = "https://a.test/users/alice";
        let new = "https://b.test/users/alice";
        db.migrate_chat_actor_identity(old, new).expect("migrate");
        assert_eq!(
            db.get_chat_member_role("t1", new).expect("role").as_deref(),
            Some("owner")
        );
        assert!(db
            .get_chat_member_role("t1", old)
            .expect("old role")
            .is_none());
        let messages = db.list_chat_messages("t1", 10, None).expect("messages");
        assert!(messages.items.iter().all(|m| m.sender_actor == new));
        let _ = std::fs::remove_file(path);
    }
}

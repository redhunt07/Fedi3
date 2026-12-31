/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Chat threads, members and pins.
use super::*;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ChatThread {
    pub thread_id: String,
    pub kind: String,
    pub title: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub last_message_ms: Option<i64>,
    pub last_message_preview: Option<String>,
    /// Change to the group that the last message tells about, for the app to translate.
    pub last_message_action: Option<String>,
    /// Files of the last message, with only what a preview says about them: the
    /// addresses, which hold the keys, stay in the message.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub last_message_attachments: Vec<serde_json::Value>,
    /// Custom emoji named in the preview, as in the message.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub last_message_emojis: Vec<serde_json::Value>,
    /// The last message was deleted: nothing of what it said is in the preview.
    pub last_message_deleted: bool,
    /// Who wrote it: one's own message, sent from another device, is not unread.
    pub last_message_sender: Option<String>,
}

/// What a preview needs to know of an attachment.
fn attachment_summary(attachment: &serde_json::Value) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    for key in ["mediaType", "name", "note"] {
        if let Some(value) = attachment.get(key).filter(|v| !v.is_null()) {
            out.insert(key.to_string(), value.clone());
        }
    }
    out.into()
}

impl SocialDb {
    pub fn chat_thread_exists(&self, thread_id: &str) -> Result<bool> {
        let thread_id = thread_id.trim();
        if thread_id.is_empty() {
            return Ok(false);
        }
        let conn = self.connect()?;
        let exists: Option<String> = conn
            .query_row(
                "SELECT thread_id FROM chat_threads WHERE thread_id=?1",
                params![thread_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    pub fn create_chat_thread(
        &self,
        thread_id: &str,
        kind: &str,
        title: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        conn.execute(
            "INSERT OR IGNORE INTO chat_threads (thread_id, kind, title, created_at_ms, updated_at_ms) VALUES (?1, ?2, ?3, ?4, ?4)",
            params![thread_id, kind, title, now],
        )?;
        if let Some(t) = title {
            conn.execute(
                "UPDATE chat_threads SET title=?2, updated_at_ms=?3 WHERE thread_id=?1",
                params![thread_id, t, now],
            )?;
        } else {
            conn.execute(
                "UPDATE chat_threads SET updated_at_ms=?2 WHERE thread_id=?1",
                params![thread_id, now],
            )?;
        }
        Ok(())
    }

    pub fn touch_chat_thread(&self, thread_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_threads SET updated_at_ms=?2 WHERE thread_id=?1",
            params![thread_id, now_ms()],
        )?;
        Ok(())
    }

    pub fn upsert_chat_member(&self, thread_id: &str, actor_id: &str, role: &str) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        conn.execute(
            r#"
            INSERT INTO chat_members (thread_id, actor_id, role, added_at_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(thread_id, actor_id)
            DO UPDATE SET role=excluded.role
            "#,
            params![thread_id, actor_id, role, now],
        )?;
        Ok(())
    }

    pub fn remove_chat_member(&self, thread_id: &str, actor_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_members WHERE thread_id=?1 AND actor_id=?2",
            params![thread_id, actor_id],
        )?;
        Ok(())
    }

    pub fn set_chat_members(&self, thread_id: &str, members: &[String]) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM chat_members WHERE thread_id=?1",
            params![thread_id],
        )?;
        let now = now_ms();
        for actor in members {
            if actor.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO chat_members (thread_id, actor_id, role, added_at_ms) VALUES (?1, ?2, ?3, ?4)",
                params![thread_id, actor, "member", now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Makes a thread the direct chat of `local` and `peer`, and of nobody else.
    pub fn set_direct_chat(&self, thread_id: &str, local: &str, peer: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let now = now_ms();
        tx.execute(
            "INSERT INTO chat_threads (thread_id, kind, created_at_ms, updated_at_ms) VALUES (?1, 'dm', ?2, ?2)
             ON CONFLICT(thread_id) DO UPDATE SET kind='dm', updated_at_ms=excluded.updated_at_ms",
            params![thread_id, now],
        )?;
        tx.execute(
            "DELETE FROM chat_members WHERE thread_id=?1 AND actor_id NOT IN (?2, ?3)",
            params![thread_id, local, peer],
        )?;
        for (actor, role) in [(peer, "member"), (local, "owner")] {
            tx.execute(
                "INSERT INTO chat_members (thread_id, actor_id, role, added_at_ms) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(thread_id, actor_id) DO UPDATE SET role=excluded.role",
                params![thread_id, actor, role, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Who created a group: the sender of the first announcement stored here, while still
    /// a member. `None` for a group joined later or whose creator left.
    pub fn chat_group_creator(&self, thread_id: &str) -> Result<Option<String>> {
        self.connect()?
            .query_row(
                r#"
                SELECT actor_id FROM chat_members
                WHERE thread_id=?1 AND actor_id=(
                  SELECT sender_actor FROM chat_messages
                  WHERE thread_id=?1 AND json_extract(body_json, '$.op')='system'
                    AND json_extract(body_json, '$.action')='create_group'
                  ORDER BY rowid LIMIT 1
                )
                "#,
                params![thread_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(Into::into)
    }

    /// Whether this account wrote in its direct chat with `peer`.
    pub fn wrote_directly_to(&self, local: &str, peer: &str) -> Result<bool> {
        let (local, peer) = (local.trim_end_matches('/'), peer.trim_end_matches('/'));
        let mut pair = vec![local.to_string(), peer.to_string()];
        pair.sort();
        Ok(self.connect()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM chat_messages
             WHERE thread_id=?1 AND RTRIM(sender_actor, '/')=?2)",
            params![crate::ap::chat_dm_thread_id(&pair), local],
            |r| r.get(0),
        )?)
    }

    /// Groups in which this account never wrote and that somebody else opened: how many
    /// by `sender`, and how many in all. Who sent the oldest message here opened it.
    pub fn count_unanswered_groups(&self, local: &str, sender: &str) -> Result<(u32, u32)> {
        Ok(self.connect()?.query_row(
            r#"
            SELECT COUNT(CASE WHEN opener=?2 THEN 1 END), COUNT(opener) FROM (
              SELECT (SELECT RTRIM(sender_actor, '/') FROM chat_messages
                      WHERE thread_id=t.thread_id ORDER BY rowid LIMIT 1) AS opener
              FROM chat_threads t
              WHERE t.kind='group' AND NOT EXISTS(
                SELECT 1 FROM chat_messages
                WHERE thread_id=t.thread_id AND RTRIM(sender_actor, '/')=?1)
            )
            "#,
            params![local.trim_end_matches('/'), sender.trim_end_matches('/')],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    pub fn list_chat_members(&self, thread_id: &str) -> Result<Vec<(String, String)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT actor_id, role FROM chat_members WHERE thread_id=?1 ORDER BY added_at_ms ASC",
        )?;
        let rows = stmt.query_map(params![thread_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn update_chat_thread_title(&self, thread_id: &str, title: Option<&str>) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "UPDATE chat_threads SET title=?2, updated_at_ms=?3 WHERE thread_id=?1",
            params![thread_id, title, now_ms()],
        )?;
        Ok(())
    }

    /// The chats, without the threads that hold private posts.
    pub fn list_chat_threads(
        &self,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ChatThread>> {
        self.list_threads_where(
            "t.kind <> 'friends' AND t.thread_id NOT LIKE 'urn:fedi3:community:%'",
            limit,
            cursor,
        )
    }

    /// The private communities of this account.
    pub fn list_community_threads(
        &self,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ChatThread>> {
        self.list_threads_where("t.thread_id LIKE 'urn:fedi3:community:%'", limit, cursor)
    }

    fn list_threads_where(
        &self,
        filter: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ChatThread>> {
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM chat_threads t WHERE {filter}"),
            [],
            |r| r.get(0),
        )?;
        let total = total as u64;
        let limit = limit.min(200).max(1);
        // The date of the last message, not of the last change made here: it is the same on
        // every device of the account. A date in the future does not hold the first place.
        let mut stmt = conn.prepare(&r#"
            SELECT * FROM (
              SELECT t.thread_id, t.kind, t.title, t.created_at_ms, t.updated_at_ms,
                     m.created_at_ms, m.body_json,
                     MIN(COALESCE(m.created_at_ms, t.created_at_ms), ?1) AS position,
                     COALESCE(m.deleted, 0), m.sender_actor
              FROM chat_threads t
              LEFT JOIN chat_messages m ON m.message_id = (
                  SELECT message_id FROM chat_messages WHERE thread_id=t.thread_id ORDER BY created_at_ms DESC LIMIT 1
              )
              WHERE {{filter}}
            )
            WHERE ?2 IS NULL OR position < ?2
            ORDER BY position DESC, thread_id
            LIMIT ?3
            "#
            .replace("{{filter}}", filter),
        )?;
        let mut rows = stmt.query(params![now_ms(), cursor, limit])?;
        let mut items = Vec::new();
        let mut last_position: Option<i64> = None;
        while let Some(row) = rows.next()? {
            let thread_id: String = row.get(0)?;
            let kind: String = row.get(1)?;
            let title: Option<String> = row.get(2)?;
            let created_at_ms: i64 = row.get(3)?;
            let updated_at_ms: i64 = row.get(4)?;
            let last_message_ms: Option<i64> = row.get(5)?;
            let last_body: Option<String> = row.get(6)?;
            last_position = Some(row.get(7)?);
            let last_message_deleted = row.get::<_, i64>(8)? != 0;
            let last = last_body
                .filter(|_| !last_message_deleted)
                .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok());
            let list = |key: &str| {
                last.as_ref()
                    .and_then(|body| body.get(key)?.as_array().cloned())
                    .unwrap_or_default()
            };
            let text = |key: &str| Some(last.as_ref()?.get(key)?.as_str()?.to_string());
            let preview = text("text");
            let action = text("action").filter(|_| text("op").as_deref() == Some("system"));
            items.push(ChatThread {
                thread_id,
                kind,
                title,
                created_at_ms,
                updated_at_ms,
                last_message_ms,
                last_message_preview: preview,
                last_message_action: action,
                last_message_attachments: list("attachments")
                    .iter()
                    .map(attachment_summary)
                    .collect(),
                last_message_emojis: list("emojis"),
                last_message_deleted,
                last_message_sender: row.get(9)?,
            });
        }
        Ok(CollectionPage {
            total,
            items,
            next: last_position.map(|v| v.to_string()),
        })
    }

    pub fn get_chat_member_role(&self, thread_id: &str, actor_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT role FROM chat_members WHERE thread_id=?1 AND actor_id=?2",
            params![thread_id, actor_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn get_chat_thread_title(&self, thread_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT title FROM chat_threads WHERE thread_id=?1",
            params![thread_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()
        .map(|row| row.flatten())
        .map_err(Into::into)
    }

    pub fn get_chat_thread_kind(&self, thread_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT kind FROM chat_threads WHERE thread_id=?1",
            params![thread_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .map_err(Into::into)
    }

    /// Rewrite local chat actor references after an identity/relay move.
    /// Existing threads keep working instead of losing membership because the
    /// current actor URL no longer matches the rows created under the old one.
    pub fn migrate_chat_actor_identity(&self, old_actor: &str, new_actor: &str) -> Result<()> {
        if old_actor == new_actor {
            return Ok(());
        }
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE OR IGNORE chat_members SET actor_id=?2 WHERE actor_id=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "DELETE FROM chat_members WHERE actor_id=?1",
            params![old_actor],
        )?;
        tx.execute(
            "UPDATE chat_messages SET sender_actor=?2 WHERE sender_actor=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE OR IGNORE chat_message_status SET actor_id=?2 WHERE actor_id=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE OR IGNORE chat_message_reactions SET actor_id=?2 WHERE actor_id=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE chat_pins SET pinned_by=?2 WHERE pinned_by=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE chat_call_signals SET from_actor=?2 WHERE from_actor=?1",
            params![old_actor, new_actor],
        )?;
        tx.execute(
            "UPDATE chat_call_signals SET to_actor=?2 WHERE to_actor=?1",
            params![old_actor, new_actor],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_chat_pin(&self, thread_id: &str, message_id: &str, pinned_by: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_pins (thread_id, message_id, pinned_by, pinned_at_ms) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![thread_id, message_id, pinned_by, now_ms()],
        )?;
        Ok(())
    }

    pub fn clear_chat_pin(&self, thread_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_pins WHERE thread_id=?1",
            rusqlite::params![thread_id],
        )?;
        Ok(())
    }

    pub fn get_chat_pin(&self, thread_id: &str) -> Result<Option<(String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, pinned_by, pinned_at_ms FROM chat_pins WHERE thread_id=?1",
        )?;
        let mut rows = stmt.query(rusqlite::params![thread_id])?;
        if let Some(row) = rows.next()? {
            return Ok(Some((row.get(0)?, row.get(1)?, row.get(2)?)));
        }
        Ok(None)
    }

    pub fn delete_chat_thread(&self, thread_id: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM chat_message_status WHERE message_id IN (SELECT message_id FROM chat_messages WHERE thread_id=?1)",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_message_reactions WHERE message_id IN (SELECT message_id FROM chat_messages WHERE thread_id=?1)",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_messages WHERE thread_id=?1",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_members WHERE thread_id=?1",
            params![thread_id],
        )?;
        tx.execute(
            "DELETE FROM chat_threads WHERE thread_id=?1",
            params![thread_id],
        )?;
        // Another device may still hold the conversation: do not take it back from there.
        tx.execute(
            "INSERT OR REPLACE INTO chat_deleted_threads(thread_id, deleted_at_ms) VALUES (?1, ?2)",
            params![thread_id, now_ms()],
        )?;
        tx.commit()?;
        Ok(())
    }
}

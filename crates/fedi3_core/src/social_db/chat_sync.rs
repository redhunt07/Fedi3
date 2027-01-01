/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Chat history shared by the devices of an account.
use super::*;

pub(super) const DEFERRED_ENVELOPE_BASE_MS: i64 = 10_000;

pub(super) const DEFERRED_ENVELOPE_LIFETIME_MS: i64 = 7 * 24 * 3600 * 1000;

impl SocialDb {
    pub fn list_chat_threads_snapshot(&self) -> Result<Vec<ChatThread>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, kind, title, created_at_ms, updated_at_ms
             FROM chat_threads ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ChatThread {
                thread_id: r.get(0)?,
                kind: r.get(1)?,
                title: r.get(2)?,
                created_at_ms: r.get(3)?,
                updated_at_ms: r.get(4)?,
                last_message_ms: None,
                last_message_preview: None,
                last_message_action: None,
                last_message_attachments: Vec::new(),
                last_message_emojis: Vec::new(),
                last_message_deleted: false,
                last_message_sender: None,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Insert a thread from a snapshot only when it is absent locally.
    pub fn insert_chat_thread_snapshot(
        &self,
        thread_id: &str,
        kind: &str,
        title: Option<&str>,
        created_at_ms: i64,
        updated_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR IGNORE INTO chat_threads
               (thread_id, kind, title, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![thread_id, kind, title, created_at_ms, updated_at_ms],
        )?;
        Ok(())
    }

    pub fn list_all_chat_members(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, actor_id, role, added_at_ms
             FROM chat_members ORDER BY thread_id ASC, added_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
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

    pub fn upsert_chat_member_snapshot(
        &self,
        thread_id: &str,
        actor_id: &str,
        role: &str,
        added_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            r#"
            INSERT INTO chat_members (thread_id, actor_id, role, added_at_ms)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(thread_id, actor_id)
            DO UPDATE SET role=excluded.role
            "#,
            params![thread_id, actor_id, role, added_at_ms],
        )?;
        Ok(())
    }

    /// Newest messages across all threads, used for the bounded snapshot export.
    pub fn list_chat_messages_snapshot(&self, limit: u32) -> Result<Vec<ChatMessage>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, thread_id, sender_actor, sender_device, created_at_ms,
                    edited_at_ms, deleted, body_json
             FROM chat_messages ORDER BY created_at_ms DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.max(1) as i64], |r| {
            let deleted: i64 = r.get(6)?;
            Ok(ChatMessage {
                message_id: r.get(0)?,
                thread_id: r.get(1)?,
                sender_actor: r.get(2)?,
                sender_device: r.get(3)?,
                created_at_ms: r.get(4)?,
                edited_at_ms: r.get(5)?,
                deleted: deleted != 0,
                body_json: r.get(7)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    pub fn list_all_chat_statuses(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, actor_id, status, updated_at_ms
             FROM chat_message_status ORDER BY updated_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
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

    pub fn list_all_chat_reactions(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, actor_id, reaction, created_at_ms
             FROM chat_message_reactions ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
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

    pub fn upsert_chat_reaction_snapshot(
        &self,
        message_id: &str,
        actor_id: &str,
        reaction: &str,
        created_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_message_reactions
               (message_id, actor_id, reaction, created_at_ms)
             VALUES (?1, ?2, ?3, ?4)",
            params![message_id, actor_id, reaction, created_at_ms],
        )?;
        Ok(())
    }

    pub fn list_all_chat_pins(&self) -> Result<Vec<(String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, message_id, pinned_by, pinned_at_ms
             FROM chat_pins ORDER BY pinned_at_ms ASC",
        )?;
        let rows = stmt.query_map([], |r| {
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

    pub fn upsert_chat_pin_snapshot(
        &self,
        thread_id: &str,
        message_id: &str,
        pinned_by: &str,
        pinned_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO chat_pins
               (thread_id, message_id, pinned_by, pinned_at_ms)
             VALUES (?1, ?2, ?3, ?4)",
            params![thread_id, message_id, pinned_by, pinned_at_ms],
        )?;
        Ok(())
    }

    pub fn list_all_chat_call_signals(
        &self,
    ) -> Result<Vec<(String, String, Option<String>, String, String, String, i64)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms
             FROM chat_call_signals ORDER BY created_at_ms ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(Into::into)
    }

    /// Insert a call signal from a snapshot, skipping an exact duplicate.
    pub fn insert_chat_call_signal_snapshot(
        &self,
        thread_id: &str,
        from_actor: &str,
        to_actor: Option<&str>,
        call_id: &str,
        action: &str,
        data_json: &str,
        created_at_ms: i64,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO chat_call_signals
               (thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
             WHERE NOT EXISTS (SELECT 1 FROM chat_call_signals WHERE thread_id=?1 AND from_actor=?2
               AND to_actor IS ?3 AND call_id=?4 AND action=?5 AND data_json=?6)",
            params![
                thread_id,
                from_actor,
                to_actor,
                call_id,
                action,
                data_json,
                created_at_ms
            ],
        )?;
        Ok(())
    }

    /// Import a whole chat snapshot inside one SQLite transaction.
    ///
    /// The per-row helpers open a connection (and an implicit transaction) for
    /// every insert, which made a large history import take minutes and time
    /// out the pairing HTTP call. One transaction keeps the import fast and
    /// atomic: a failed import leaves the local history untouched.
    /// Messages this device stored or changed after `after`, with everything needed to
    /// show them. Returns the position to continue from.
    pub fn chat_history_page(
        &self,
        after: i64,
        limit: u32,
        max_bytes: usize,
    ) -> Result<(crate::chat::ChatSnapshot, i64)> {
        use crate::chat::*;
        let conn = self.connect()?;
        let mut snapshot = ChatSnapshot::default();
        let mut next = after;
        let mut bytes = 0;
        {
            let mut stmt = conn.prepare(
                "SELECT l.seq, m.message_id, m.thread_id, m.sender_actor, m.sender_device,
                        m.created_at_ms, m.edited_at_ms, m.deleted, m.body_json, m.hidden
                 FROM chat_message_log l JOIN chat_messages m ON m.message_id=l.message_id
                 WHERE l.seq>?1 ORDER BY l.seq LIMIT ?2",
            )?;
            let mut rows = stmt.query(params![after, limit])?;
            while let Some(r) = rows.next()? {
                let message = SnapshotMessage {
                    message_id: r.get(1)?,
                    thread_id: r.get(2)?,
                    sender_actor: r.get(3)?,
                    sender_device: r.get(4)?,
                    created_at_ms: r.get(5)?,
                    edited_at_ms: r.get(6)?,
                    deleted: r.get::<_, i64>(7)? != 0,
                    body_json: r.get(8)?,
                    hidden: r.get(9)?,
                };
                bytes += message.body_json.len() + 512;
                if bytes > max_bytes && !snapshot.messages.is_empty() {
                    break;
                }
                next = r.get(0)?;
                snapshot.messages.push(message);
            }
        }
        let threads: std::collections::BTreeSet<&str> = snapshot
            .messages
            .iter()
            .map(|m| m.thread_id.as_str())
            .collect();
        for thread in threads {
            snapshot.groups.extend(self.chat_group(thread)?);
            snapshot.threads.extend(
                conn.prepare(
                    "SELECT thread_id, kind, title, created_at_ms, updated_at_ms
                     FROM chat_threads WHERE thread_id=?1",
                )?
                .query_map([thread], |r| {
                    Ok(SnapshotThread {
                        thread_id: r.get(0)?,
                        kind: r.get(1)?,
                        title: r.get(2)?,
                        created_at_ms: r.get(3)?,
                        updated_at_ms: r.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
            snapshot.members.extend(
                conn.prepare(
                    "SELECT thread_id, actor_id, role, added_at_ms
                     FROM chat_members WHERE thread_id=?1",
                )?
                .query_map([thread], |r| {
                    Ok(SnapshotMember {
                        thread_id: r.get(0)?,
                        actor_id: r.get(1)?,
                        role: r.get(2)?,
                        added_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
            snapshot.pins.extend(
                conn.prepare(
                    "SELECT thread_id, message_id, pinned_by, pinned_at_ms
                     FROM chat_pins WHERE thread_id=?1",
                )?
                .query_map([thread], |r| {
                    Ok(SnapshotPin {
                        thread_id: r.get(0)?,
                        message_id: r.get(1)?,
                        pinned_by: r.get(2)?,
                        pinned_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
        }
        for message in &snapshot.messages {
            snapshot.statuses.extend(
                conn.prepare(
                    "SELECT message_id, actor_id, status, updated_at_ms
                     FROM chat_message_status WHERE message_id=?1",
                )?
                .query_map([&message.message_id], |r| {
                    Ok(SnapshotStatus {
                        message_id: r.get(0)?,
                        actor_id: r.get(1)?,
                        status: r.get(2)?,
                        updated_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
            snapshot.reactions.extend(
                conn.prepare(
                    "SELECT message_id, actor_id, reaction, created_at_ms
                     FROM chat_message_reactions WHERE message_id=?1",
                )?
                .query_map([&message.message_id], |r| {
                    Ok(SnapshotReaction {
                        message_id: r.get(0)?,
                        actor_id: r.get(1)?,
                        reaction: r.get(2)?,
                        created_at_ms: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            );
        }
        Ok((snapshot, next))
    }

    /// Position of the newest entry that [`Self::chat_history_page`] can return.
    pub fn chat_history_last(&self) -> Result<i64> {
        Ok(self.connect()?.query_row(
            "SELECT COALESCE(MAX(seq),0) FROM chat_message_log",
            [],
            |r| r.get(0),
        )?)
    }

    /// Fills the gaps of this device from a linked one. What both already have keeps its
    /// local members, pins and reactions: those changes replicate on their own, and the
    /// other device may be behind. Returns the threads that changed.
    pub fn import_chat_history(
        &self,
        mut snapshot: crate::chat::ChatSnapshot,
    ) -> Result<Vec<String>> {
        use std::collections::{BTreeSet, HashSet};
        let mut changed = BTreeSet::new();
        let mut added = HashSet::new();
        let mut known_threads = HashSet::new();
        {
            let conn = self.connect()?;
            for thread in &snapshot.threads {
                if conn
                    .prepare_cached("SELECT 1 FROM chat_threads WHERE thread_id=?1")?
                    .exists([&thread.thread_id])?
                {
                    known_threads.insert(thread.thread_id.clone());
                }
            }
            let mut kept = Vec::with_capacity(snapshot.messages.len());
            for message in snapshot.messages {
                let deleted_at: Option<i64> = conn
                    .prepare_cached(
                        "SELECT deleted_at_ms FROM chat_deleted_threads WHERE thread_id=?1",
                    )?
                    .query_row([&message.thread_id], |r| r.get(0))
                    .optional()?;
                if deleted_at.is_some_and(|at| message.created_at_ms <= at) {
                    continue;
                }
                let local: Option<(Option<i64>, bool)> = conn
                    .prepare_cached(
                        "SELECT edited_at_ms, deleted<>0 FROM chat_messages WHERE message_id=?1",
                    )?
                    .query_row([&message.message_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()?;
                let news = match local {
                    None => {
                        added.insert(message.message_id.clone());
                        true
                    }
                    Some((edited, deleted)) => {
                        !deleted
                            && (message.deleted
                                || message.edited_at_ms.unwrap_or(0) > edited.unwrap_or(0))
                    }
                };
                if news {
                    changed.insert(message.thread_id.clone());
                    kept.push(message);
                }
            }
            snapshot.messages = kept;
        }
        let new_thread = |thread: &str| changed.contains(thread) && !known_threads.contains(thread);
        snapshot.threads.retain(|t| new_thread(&t.thread_id));
        snapshot.members.retain(|m| new_thread(&m.thread_id));
        snapshot.groups.retain(|g| new_thread(&g.thread_id));
        snapshot.pins.retain(|p| new_thread(&p.thread_id));
        snapshot.reactions.retain(|r| added.contains(&r.message_id));
        snapshot.statuses.retain(|s| added.contains(&s.message_id));
        self.import_chat_snapshot(&snapshot)?;
        Ok(changed.into_iter().collect())
    }

    pub fn defer_chat_envelope(
        &self,
        envelope: &crate::chat::ChatEnvelope,
        now: i64,
    ) -> Result<()> {
        self.connect()?.execute(
            "INSERT INTO chat_deferred_envelopes(envelope_json, attempts, next_at_ms, created_at_ms)
             VALUES (?1, 0, ?2, ?3)",
            params![
                serde_json::to_string(envelope)?,
                now + DEFERRED_ENVELOPE_BASE_MS,
                now
            ],
        )?;
        Ok(())
    }

    /// Deferred envelopes to try again, oldest first. Gives up on them after a week.
    pub fn due_chat_envelopes(
        &self,
        now: i64,
        limit: u32,
    ) -> Result<Vec<(i64, crate::chat::ChatEnvelope)>> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM chat_deferred_envelopes WHERE created_at_ms<?1",
            [now - DEFERRED_ENVELOPE_LIFETIME_MS],
        )?;
        let mut stmt = conn.prepare(
            "SELECT id, envelope_json FROM chat_deferred_envelopes
             WHERE next_at_ms<=?1 ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![now, limit], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(id, raw)| Ok((id, serde_json::from_str(&raw)?)))
            .collect()
    }

    pub fn postpone_chat_envelope(&self, id: i64, now: i64) -> Result<()> {
        self.connect()?.execute(
            "UPDATE chat_deferred_envelopes SET attempts=attempts+1,
               next_at_ms=?2 + MIN(?3 << MIN(attempts+1, 10), 3600000) WHERE id=?1",
            params![id, now, DEFERRED_ENVELOPE_BASE_MS],
        )?;
        Ok(())
    }

    pub fn remove_deferred_chat_envelope(&self, id: i64) -> Result<()> {
        self.connect()?
            .execute("DELETE FROM chat_deferred_envelopes WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn import_chat_snapshot(&self, snapshot: &crate::chat::ChatSnapshot) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        for thread in &snapshot.threads {
            let thread_id = thread.thread_id.trim();
            if thread_id.is_empty() {
                continue;
            }
            let kind = if thread.kind.trim().is_empty() {
                "group"
            } else {
                thread.kind.trim()
            };
            tx.execute(
                "INSERT OR IGNORE INTO chat_threads
                   (thread_id, kind, title, created_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    thread_id,
                    kind,
                    thread.title.as_deref(),
                    thread.created_at_ms,
                    thread.updated_at_ms
                ],
            )?;
        }
        for member in &snapshot.members {
            let thread_id = member.thread_id.trim();
            let actor_id = member.actor_id.trim();
            if thread_id.is_empty() || actor_id.is_empty() {
                continue;
            }
            let role = if member.role.trim().is_empty() {
                "member"
            } else {
                member.role.trim()
            };
            tx.execute(
                "INSERT INTO chat_members (thread_id, actor_id, role, added_at_ms)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(thread_id, actor_id)
                 DO UPDATE SET role=excluded.role",
                params![thread_id, actor_id, role, member.added_at_ms],
            )?;
        }
        for message in &snapshot.messages {
            if message.message_id.trim().is_empty() || message.thread_id.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO chat_messages
                   (message_id, thread_id, sender_actor, sender_device, created_at_ms, edited_at_ms, deleted, body_json, hidden)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(message_id) DO UPDATE SET
                   body_json=excluded.body_json, edited_at_ms=excluded.edited_at_ms, deleted=excluded.deleted
                 WHERE chat_messages.sender_actor=excluded.sender_actor
                   AND chat_messages.thread_id=excluded.thread_id
                   AND chat_messages.deleted=0
                   AND (excluded.deleted=1
                     OR COALESCE(excluded.edited_at_ms,0)>COALESCE(chat_messages.edited_at_ms,0))",
                params![
                    message.message_id,
                    message.thread_id,
                    message.sender_actor,
                    message.sender_device,
                    message.created_at_ms,
                    message.edited_at_ms,
                    if message.deleted { 1 } else { 0 },
                    message.body_json,
                    message.hidden
                ],
            )?;
        }
        for status in &snapshot.statuses {
            if status.message_id.trim().is_empty()
                || status.actor_id.trim().is_empty()
                || status.status.trim().is_empty()
            {
                continue;
            }
            let updated_at_ms = if status.updated_at_ms > 0 {
                status.updated_at_ms
            } else {
                now_ms()
            };
            tx.execute(
                r#"
                INSERT INTO chat_message_status (message_id, actor_id, status, updated_at_ms)
                VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT(message_id, actor_id)
                DO UPDATE SET status=excluded.status, updated_at_ms=excluded.updated_at_ms
                WHERE (CASE excluded.status
                    WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
                    >= (CASE chat_message_status.status
                    WHEN 'queued' THEN 0 WHEN 'sent' THEN 1 WHEN 'delivered' THEN 2 WHEN 'read' THEN 3 WHEN 'seen' THEN 3 ELSE -1 END)
                "#,
                params![status.message_id, status.actor_id, status.status, updated_at_ms],
            )?;
        }
        for reaction in &snapshot.reactions {
            if reaction.message_id.trim().is_empty()
                || reaction.actor_id.trim().is_empty()
                || reaction.reaction.trim().is_empty()
            {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO chat_message_reactions
                   (message_id, actor_id, reaction, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    reaction.message_id,
                    reaction.actor_id,
                    reaction.reaction,
                    reaction.created_at_ms
                ],
            )?;
        }
        for pin in &snapshot.pins {
            if pin.thread_id.trim().is_empty() || pin.message_id.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO chat_pins
                   (thread_id, message_id, pinned_by, pinned_at_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    pin.thread_id,
                    pin.message_id,
                    pin.pinned_by,
                    pin.pinned_at_ms
                ],
            )?;
        }
        for signal in &snapshot.call_signals {
            if signal.thread_id.trim().is_empty() || signal.call_id.trim().is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO chat_call_signals
                   (thread_id, from_actor, to_actor, call_id, action, data_json, created_at_ms)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
                 WHERE NOT EXISTS (SELECT 1 FROM chat_call_signals WHERE thread_id=?1 AND from_actor=?2
                   AND to_actor IS ?3 AND call_id=?4 AND action=?5 AND data_json=?6)",
                params![
                    signal.thread_id,
                    signal.from_actor,
                    signal.to_actor.as_deref(),
                    signal.call_id,
                    signal.action,
                    signal.data_json,
                    signal.created_at_ms
                ],
            )?;
        }
        tx.commit()?;
        drop(conn);
        for group in &snapshot.groups {
            self.merge_chat_group(&group.thread_id, group, "", true)?;
        }
        Ok(())
    }

    /// What waits for the members of `thread_id` can be tried again now.
    pub fn hasten_chat_envelopes(&self, thread_id: &str) -> Result<usize> {
        Ok(self.connect()?.execute(
            "UPDATE chat_deferred_envelopes SET next_at_ms=0
             WHERE json_extract(envelope_json, '$.thread_id')=?1",
            [thread_id],
        )?)
    }

    pub fn count_deferred_chat_envelopes(&self) -> Result<u32> {
        Ok(self
            .connect()?
            .query_row("SELECT COUNT(*) FROM chat_deferred_envelopes", [], |r| {
                r.get(0)
            })?)
    }
}

#[cfg(test)]
mod device_history_tests {
    use super::*;

    fn device(name: &str) -> (SocialDb, crate::test_support::TempDir) {
        let dir = crate::test_support::TempDir::new(name);
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        (db, dir)
    }

    fn message(id: &str) -> ChatMessage {
        ChatMessage {
            message_id: id.to_string(),
            thread_id: "t1".to_string(),
            sender_actor: "https://a.test/users/alice".to_string(),
            sender_device: "dev".to_string(),
            created_at_ms: 1,
            edited_at_ms: None,
            deleted: false,
            body_json: r#"{"op":"message","text":"ciao"}"#.to_string(),
        }
    }

    /// Reads everything `from` logged after `cursor`, two messages at a time.
    fn sync(from: &SocialDb, to: &SocialDb, mut cursor: i64) -> i64 {
        loop {
            let (page, next) = from.chat_history_page(cursor, 2, 1 << 20).unwrap();
            to.import_chat_history(page).unwrap();
            if next == cursor {
                return cursor;
            }
            cursor = next;
        }
    }

    #[test]
    fn a_linked_device_catches_up_with_messages_edits_and_deletions() {
        let (phone, _phone_dir) = device("history-phone");
        let (tablet, _tablet_dir) = device("history-tablet");
        phone.create_chat_thread("t1", "dm", None).unwrap();
        for n in 0..5 {
            phone
                .insert_chat_message(&message(&format!("m{n}")))
                .unwrap();
        }
        let cursor = sync(&phone, &tablet, 0);
        assert_eq!(
            tablet
                .list_chat_messages("t1", 50, None)
                .unwrap()
                .items
                .len(),
            5
        );

        phone
            .update_chat_message_edit("m1", r#"{"op":"message","text":"modificato"}"#)
            .unwrap();
        phone.mark_chat_message_deleted("m2").unwrap();
        let cursor = sync(&phone, &tablet, cursor);
        assert_eq!(sync(&phone, &tablet, cursor), cursor);
        let copies = tablet.list_chat_messages("t1", 50, None).unwrap().items;
        let copy = |id: &str| copies.iter().find(|m| m.message_id == id).unwrap();
        assert!(copy("m1").body_json.contains("modificato"));
        assert!(copy("m2").deleted && !copy("m3").deleted);

        // Another device that still holds the thread must not bring it back.
        tablet.delete_chat_thread("t1").unwrap();
        sync(&phone, &tablet, 0);
        assert!(tablet
            .list_chat_messages("t1", 50, None)
            .unwrap()
            .items
            .is_empty());
    }

    #[test]
    fn a_generated_chat_key_never_replaces_the_one_in_use() {
        let (db, _dir) = device("chat-key");
        db.init_chat_identity_key("first", "secret").unwrap();
        db.init_chat_identity_key("second", "other").unwrap();
        assert_eq!(db.get_chat_identity_key().unwrap().unwrap().0, "first");
        // Linking the device to an account does replace it.
        db.set_chat_identity_key("linked", "account").unwrap();
        assert_eq!(db.get_chat_identity_key().unwrap().unwrap().0, "linked");
    }

    #[test]
    fn an_envelope_that_cannot_be_read_yet_is_retried_less_and_less_often() {
        let (db, _dir) = device("deferred");
        let envelope: crate::chat::ChatEnvelope = serde_json::from_value(serde_json::json!({
            "v": 1, "thread_id": "t1", "message_id": "m1", "sender_actor": "a",
            "sender_device": "d", "sender_peer_id": "p", "created_at_ms": 1,
            "kem_alg": "kyber768", "kem_ciphertext_b64": "", "kem_key_id": "identity",
            "nonce_b64": "", "ciphertext_b64": "", "signature_b64": null,
        }))
        .unwrap();
        db.defer_chat_envelope(&envelope, 0).unwrap();
        assert!(db.due_chat_envelopes(1, 10).unwrap().is_empty());
        let due = db
            .due_chat_envelopes(DEFERRED_ENVELOPE_BASE_MS, 10)
            .unwrap();
        assert_eq!(due[0].1.message_id, "m1");
        db.postpone_chat_envelope(due[0].0, 0).unwrap();
        assert!(db
            .due_chat_envelopes(DEFERRED_ENVELOPE_BASE_MS, 10)
            .unwrap()
            .is_empty());
        assert_eq!(db.due_chat_envelopes(3_600_000, 10).unwrap().len(), 1);
        db.remove_deferred_chat_envelope(due[0].0).unwrap();
        assert!(db.due_chat_envelopes(3_600_000, 10).unwrap().is_empty());
    }
}

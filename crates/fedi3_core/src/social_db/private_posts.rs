/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Friends lists and the feed of private posts. The posts are rows of `chat_messages`
//! whose payload has the operation `post` (see `private_posts.rs`).
use super::*;
use crate::private_posts::{COMMUNITY_PREFIX, FRIENDS_KIND};

/// Which private posts a page of the feed holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivateScope<'a> {
    /// Posts for friends, of this account and of the people who count it as a friend.
    Friends,
    /// Posts of all the communities.
    Communities,
    /// Posts of one thread.
    Thread(&'a str),
}

/// A private post, or an answer to one.
#[derive(Debug, Clone)]
pub struct PrivatePost {
    pub message: ChatMessage,
    pub thread_kind: String,
    pub thread_title: Option<String>,
    /// Answers that were not deleted.
    pub replies: u32,
}

const POST_COLUMNS: &str = "m.message_id, m.thread_id, m.sender_actor, m.sender_device,
    m.created_at_ms, m.edited_at_ms, m.deleted, m.body_json, t.kind, t.title,
    (SELECT COUNT(*) FROM chat_messages r
      WHERE r.thread_id=m.thread_id AND r.deleted=0
        AND json_extract(r.body_json, '$.op')='post'
        AND json_extract(r.body_json, '$.reply_to')=m.message_id)";

fn post_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PrivatePost> {
    Ok(PrivatePost {
        message: ChatMessage {
            message_id: row.get(0)?,
            thread_id: row.get(1)?,
            sender_actor: row.get(2)?,
            sender_device: row.get(3)?,
            created_at_ms: row.get(4)?,
            edited_at_ms: row.get(5)?,
            deleted: row.get::<_, i64>(6)? != 0,
            body_json: row.get(7)?,
        },
        thread_kind: row.get(8)?,
        thread_title: row.get(9)?,
        replies: row.get(10)?,
    })
}

impl SocialDb {
    /// Creates the friends thread of `owner` when it is missing. `reader` is the local
    /// account when the thread belongs to somebody else.
    pub fn ensure_friends_thread(
        &self,
        thread_id: &str,
        owner: &str,
        reader: Option<&str>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        conn.execute(
            "INSERT OR IGNORE INTO chat_threads (thread_id, kind, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?3)",
            params![thread_id, FRIENDS_KIND, now],
        )?;
        for (actor, role) in [(Some(owner), "owner"), (reader, "member")] {
            if let Some(actor) = actor {
                conn.execute(
                    "INSERT OR IGNORE INTO chat_members (thread_id, actor_id, role, added_at_ms)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![thread_id, actor.trim_end_matches('/'), role, now],
                )?;
            }
        }
        Ok(())
    }

    /// Replaces the friends of `owner`, who stays in the thread as its owner.
    pub fn set_friends(&self, thread_id: &str, owner: &str, friends: &[String]) -> Result<()> {
        self.ensure_friends_thread(thread_id, owner, None)?;
        let owner = owner.trim_end_matches('/');
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let now = now_ms();
        let kept: Vec<&str> = friends
            .iter()
            .map(|actor| actor.trim().trim_end_matches('/'))
            .filter(|actor| !actor.is_empty() && *actor != owner)
            .collect();
        let current: Vec<String> = {
            let mut stmt = tx
                .prepare("SELECT actor_id FROM chat_members WHERE thread_id=?1 AND actor_id<>?2")?;
            let rows = stmt.query_map(params![thread_id, owner], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        // Who stays keeps the date they were added on.
        for actor in current
            .iter()
            .filter(|actor| !kept.contains(&actor.as_str()))
        {
            tx.execute(
                "DELETE FROM chat_members WHERE thread_id=?1 AND actor_id=?2",
                params![thread_id, actor],
            )?;
        }
        for actor in kept {
            tx.execute(
                "INSERT OR IGNORE INTO chat_members (thread_id, actor_id, role, added_at_ms)
                 VALUES (?1, ?2, 'member', ?3)",
                params![thread_id, actor, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The friends of `owner`, oldest first, without the owner.
    pub fn list_friends(&self, thread_id: &str, owner: &str) -> Result<Vec<String>> {
        let owner = owner.trim_end_matches('/');
        Ok(self
            .list_chat_members(thread_id)?
            .into_iter()
            .map(|(actor, _)| actor)
            .filter(|actor| actor.trim_end_matches('/') != owner)
            .collect())
    }

    /// Accounts that count the local one among their friends: the owners of the friends
    /// threads this device holds, with the thread of each.
    pub fn list_friend_of(&self, local_thread: &str) -> Result<Vec<(String, String)>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT m.actor_id, t.thread_id FROM chat_threads t
             JOIN chat_members m ON m.thread_id=t.thread_id AND m.role='owner'
             WHERE t.kind=?1 AND t.thread_id<>?2
             ORDER BY t.updated_at_ms DESC",
        )?;
        let rows = stmt.query_map(params![FRIENDS_KIND, local_thread], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// A page of private posts, newest first, without the answers.
    pub fn list_private_posts(
        &self,
        scope: PrivateScope<'_>,
        limit: u32,
        before_ms: Option<i64>,
    ) -> Result<Vec<PrivatePost>> {
        let (filter, thread): (&str, String) = match scope {
            PrivateScope::Friends => ("t.kind = ?1", FRIENDS_KIND.to_string()),
            PrivateScope::Communities => {
                ("t.thread_id LIKE ?1 || '%'", COMMUNITY_PREFIX.to_string())
            }
            PrivateScope::Thread(id) => ("t.thread_id = ?1", id.to_string()),
        };
        let conn = self.connect()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {POST_COLUMNS}
             FROM chat_threads t
             JOIN chat_messages m ON m.thread_id = t.thread_id
             WHERE {filter} AND m.deleted=0
               AND json_extract(m.body_json, '$.op')='post'
               AND json_extract(m.body_json, '$.reply_to') IS NULL
               AND (?2 IS NULL OR m.created_at_ms < ?2)
             ORDER BY m.created_at_ms DESC, m.message_id
             LIMIT ?3"
        ))?;
        let rows = stmt.query_map(
            params![thread, before_ms, limit.clamp(1, 100)],
            post_from_row,
        )?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// A private post by its id.
    pub fn get_private_post(&self, message_id: &str) -> Result<Option<PrivatePost>> {
        let conn = self.connect()?;
        conn.query_row(
            &format!(
                "SELECT {POST_COLUMNS}
                 FROM chat_messages m JOIN chat_threads t ON t.thread_id = m.thread_id
                 WHERE m.message_id=?1 AND json_extract(m.body_json, '$.op')='post'"
            ),
            params![message_id],
            post_from_row,
        )
        .optional()
        .map_err(Into::into)
    }

    /// The answers to a private post, oldest first.
    pub fn list_private_replies(&self, message_id: &str, limit: u32) -> Result<Vec<PrivatePost>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {POST_COLUMNS}
             FROM chat_messages p
             JOIN chat_messages m ON m.thread_id = p.thread_id
             JOIN chat_threads t ON t.thread_id = m.thread_id
             WHERE p.message_id=?1 AND m.deleted=0
               AND json_extract(m.body_json, '$.op')='post'
               AND json_extract(m.body_json, '$.reply_to')=?1
             ORDER BY m.created_at_ms, m.message_id
             LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![message_id, limit.clamp(1, 500)], post_from_row)?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }

    /// Private posts and answers of other people that arrived after `since_ms`.
    pub fn count_private_posts_since(&self, local: &str, since_ms: i64) -> Result<u32> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT COUNT(*) FROM chat_threads t
             JOIN chat_messages m ON m.thread_id = t.thread_id
             WHERE (t.kind = ?1 OR t.thread_id LIKE ?2 || '%')
               AND m.deleted=0 AND m.created_at_ms > ?3
               AND RTRIM(m.sender_actor, '/') <> ?4
               AND json_extract(m.body_json, '$.op')='post'",
            params![
                FRIENDS_KIND,
                COMMUNITY_PREFIX,
                since_ms,
                local.trim_end_matches('/')
            ],
            |r| r.get(0),
        )
        .map_err(Into::into)
    }
}

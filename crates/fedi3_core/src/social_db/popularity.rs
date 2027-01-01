/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! How many people reacted to a post.
//!
//! `reactions` and `note_replies` hold what reached this device, `object_counts` the totals
//! that the server of a post declares. Those are only numbers: they never say who reacted.
use super::*;
use std::collections::HashMap;

/// Totals of a post, without names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactionTotals {
    pub likes: u64,
    pub shares: u64,
    pub replies: u64,
    /// People who watched it, when it is a reel. They give it no points.
    pub views: u64,
}

impl ReactionTotals {
    /// A reply takes more effort than a boost, and a boost more than a like.
    pub fn points(&self) -> u64 {
        self.likes
            .saturating_add(self.shares.saturating_mul(BOOST_POINTS))
            .saturating_add(self.replies.saturating_mul(REPLY_POINTS))
    }
}

const LIKE_POINTS: u64 = 1;
const BOOST_POINTS: u64 = 2;
const REPLY_POINTS: u64 = 3;
const COUNTS_RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1000;

impl SocialDb {
    /// Points of the reactions received here, for each of `object_ids`. A person counts once
    /// per post, with their strongest reaction, and only if `counts` accepts them for it.
    pub fn verified_points(
        &self,
        object_ids: &[String],
        counts: impl Fn(&str, &str) -> bool,
    ) -> Result<HashMap<String, u64>> {
        let ids = serde_json::to_string(object_ids)?;
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT object_id, actor_id, CASE type WHEN 'Announce' THEN ?2 ELSE ?3 END
               FROM reactions WHERE object_id IN (SELECT value FROM json_each(?1))
                AND type IN ('Like','EmojiReact','Announce')
             UNION ALL
             SELECT r.note_id, i.actor_id, ?4 FROM note_replies r
               JOIN inbox_items i ON i.activity_id=r.activity_id
               WHERE r.note_id IN (SELECT value FROM json_each(?1)) AND i.actor_id IS NOT NULL",
        )?;
        let mut people: HashMap<(String, String), u64> = HashMap::new();
        let mut rows = stmt.query(params![
            ids,
            BOOST_POINTS as i64,
            LIKE_POINTS as i64,
            REPLY_POINTS as i64
        ])?;
        while let Some(row) = rows.next()? {
            let (object, actor): (String, String) = (row.get(0)?, row.get(1)?);
            let points = row.get::<_, i64>(2)? as u64;
            if counts(&object, &actor) {
                let best = people.entry((object, actor)).or_default();
                *best = points.max(*best);
            }
        }
        let mut out = HashMap::new();
        for ((object, _), points) in people {
            *out.entry(object).or_default() += points;
        }
        Ok(out)
    }

    /// People who reacted to a post of this account, to publish the totals.
    pub fn reaction_totals(&self, object_id: &str) -> Result<ReactionTotals> {
        let conn = self.connect()?;
        let (likes, shares, replies): (i64, i64, i64) = conn.query_row(
            "SELECT
               (SELECT COUNT(DISTINCT actor_id) FROM reactions
                 WHERE object_id=?1 AND type IN ('Like','EmojiReact')),
               (SELECT COUNT(DISTINCT actor_id) FROM reactions
                 WHERE object_id=?1 AND type='Announce'),
               (SELECT COUNT(*) FROM note_replies WHERE note_id=?1)",
            [object_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok(ReactionTotals {
            likes: likes as u64,
            shares: shares as u64,
            replies: replies as u64,
            views: self.view_count(object_id)?,
        })
    }

    /// Declared totals of `object_ids`, with the time they were asked for.
    pub fn declared_totals(
        &self,
        object_ids: &[String],
    ) -> Result<HashMap<String, (ReactionTotals, i64)>> {
        let ids = serde_json::to_string(object_ids)?;
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT object_id, likes, shares, replies, checked_at_ms, views FROM object_counts
             WHERE object_id IN (SELECT value FROM json_each(?1))",
        )?;
        let rows = stmt.query_map([ids], |r| {
            Ok((
                r.get(0)?,
                (
                    ReactionTotals {
                        likes: r.get::<_, i64>(1)? as u64,
                        shares: r.get::<_, i64>(2)? as u64,
                        replies: r.get::<_, i64>(3)? as u64,
                        views: r.get::<_, i64>(5)? as u64,
                    },
                    r.get(4)?,
                ),
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records an answer of the server of a post. `None`, no answer, keeps the totals known
    /// and only puts off the next request.
    pub fn store_declared_totals(
        &self,
        object_id: &str,
        totals: Option<ReactionTotals>,
    ) -> Result<()> {
        let conn = self.connect()?;
        let now = now_ms();
        let number = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
        let known = totals.unwrap_or_default();
        conn.execute(
            "INSERT INTO object_counts(object_id,likes,shares,replies,checked_at_ms,views)
             VALUES(?1,?2,?3,?4,?5,?7)
             ON CONFLICT(object_id) DO UPDATE SET checked_at_ms=excluded.checked_at_ms,
               likes=CASE WHEN ?6 THEN excluded.likes ELSE likes END,
               shares=CASE WHEN ?6 THEN excluded.shares ELSE shares END,
               replies=CASE WHEN ?6 THEN excluded.replies ELSE replies END,
               views=CASE WHEN ?6 THEN excluded.views ELSE views END",
            params![
                object_id,
                number(known.likes),
                number(known.shares),
                number(known.replies),
                now,
                totals.is_some(),
                number(known.views)
            ],
        )?;
        conn.execute(
            "DELETE FROM object_counts WHERE checked_at_ms<?1",
            [now - COUNTS_RETENTION_MS],
        )?;
        Ok(())
    }

    /// Keeps the emoji reactions that the server of a post shows, next to its totals.
    pub fn store_declared_emoji(&self, object_id: &str, emoji_json: &str) -> Result<()> {
        self.connect()?.execute(
            "UPDATE object_counts SET emoji=?2 WHERE object_id=?1",
            params![object_id, emoji_json],
        )?;
        Ok(())
    }

    pub fn declared_emoji(&self, object_id: &str) -> Result<Option<String>> {
        Ok(self
            .connect()?
            .prepare_cached("SELECT emoji FROM object_counts WHERE object_id=?1")?
            .query_row([object_id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    /// Takes a reaction of this account out of the declared numbers, when it is undone: the
    /// server of the post counted it only if it was asked after the reaction was made.
    pub fn undeclare_reaction(&self, reaction_id: &str) -> Result<()> {
        let conn = self.connect()?;
        let found: Option<(String, String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT r.object_id, r.type, r.content, c.emoji FROM reactions r
                 JOIN object_counts c ON c.object_id=r.object_id
                 WHERE r.reaction_id=?1 AND c.checked_at_ms>=r.created_at_ms",
                [reaction_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((object_id, ty, content, emoji)) = found else {
            return Ok(());
        };
        let column = if ty == "Announce" { "shares" } else { "likes" };
        conn.execute(
            &format!("UPDATE object_counts SET {column}=MAX(0,{column}-1) WHERE object_id=?1"),
            [&object_id],
        )?;
        let list = emoji.and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok());
        if let (Some(mut list), Some(content)) = (list, content) {
            for item in list.as_array_mut().into_iter().flatten() {
                if item["content"] == content.as_str() {
                    item["count"] = item["count"].as_u64().unwrap_or(0).saturating_sub(1).into();
                }
            }
            self.store_declared_emoji(&object_id, &list.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn a_reply_counted_without_its_activity_is_listed_from_its_post() {
        let dir = TempDir::new("orphan-reply");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let post = "https://a.test/users/ann/objects/1";
        let reply = |author: &str, n: u8| {
            serde_json::json!({
                "id": format!("https://b.test/users/{author}/objects/{n}"),
                "type": "Note",
                "attributedTo": format!("https://b.test/users/{author}"),
                "inReplyTo": post,
                "content": format!("reply {n}"),
            })
        };
        // One came to the inbox, one only with the conversation, one is of a post
        // deleted since: the last is still counted but has nothing to show.
        let stored = serde_json::json!({
            "id": "https://b.test/users/bob/activities/1",
            "type": "Create",
            "actor": "https://b.test/users/bob",
            "object": reply("bob", 1),
        });
        db.store_inbox_activity(
            "https://b.test/users/bob/activities/1",
            Some("https://b.test/users/bob"),
            Some("Create"),
            serde_json::to_vec(&stored).unwrap(),
        )
        .unwrap();
        for (author, n) in [("bob", 1), ("eve", 2)] {
            db.upsert_object_with_actor(
                &format!("https://b.test/users/{author}/objects/{n}"),
                Some(&format!("https://b.test/users/{author}")),
                serde_json::to_vec(&reply(author, n)).unwrap(),
            )
            .unwrap();
        }
        db.upsert_note_reply(post, "https://b.test/users/bob/activities/1", 3)
            .unwrap();
        db.upsert_note_reply(post, "https://b.test/users/eve/activities/2", 2)
            .unwrap();
        db.upsert_note_reply(post, "https://b.test/users/dan/activities/3", 1)
            .unwrap();
        let page = db.list_note_replies(post, 20, None).unwrap();
        let texts: Vec<String> = page
            .items
            .iter()
            .map(|item| {
                let activity: serde_json::Value =
                    serde_json::from_slice(&item.activity_json).unwrap();
                activity["object"]["content"].as_str().unwrap().to_string()
            })
            .collect();
        assert_eq!(texts, ["reply 1", "reply 2"]);
    }

    #[test]
    fn a_person_counts_once_and_the_reader_never() {
        let dir = TempDir::new("popularity");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        for (id, ty, actor) in [
            ("1", "Like", "ann"),
            ("2", "Announce", "ann"),
            ("3", "EmojiReact", "bob"),
            ("4", "Like", "me"),
        ] {
            db.upsert_reaction(id, ty, actor, "post").unwrap();
        }
        db.store_inbox_activity("reply", Some("eve"), Some("Create"), b"{}".to_vec())
            .unwrap();
        db.upsert_note_reply("post", "reply", 1).unwrap();
        let ids = ["post".to_string(), "other".to_string()];
        let points = db.verified_points(&ids, |_, actor| actor != "me").unwrap();
        assert_eq!(points, HashMap::from([("post".to_string(), 2 + 1 + 3)]));
        let totals = ReactionTotals {
            views: 0,
            likes: 3,
            shares: 1,
            replies: 1,
        };
        assert_eq!(db.reaction_totals("post").unwrap(), totals);
    }

    #[test]
    fn a_server_that_does_not_answer_keeps_the_known_totals() {
        let dir = TempDir::new("popularity-declared");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let ids = ["post".to_string()];
        let totals = ReactionTotals {
            views: 0,
            likes: u64::MAX,
            shares: 2,
            replies: 0,
        };
        db.store_declared_totals("post", Some(totals)).unwrap();
        db.store_declared_totals("post", None).unwrap();
        let (kept, _) = db.declared_totals(&ids).unwrap()["post"];
        assert_eq!((kept.likes, kept.shares), (i64::MAX as u64, 2));
    }
}

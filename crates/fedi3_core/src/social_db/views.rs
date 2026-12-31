/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Who watched the stories and reels of this account, and the views still to be told
//! to the authors of others.
use super::*;

/// Someone who watched a story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Viewer {
    pub actor_id: String,
    pub viewed_at_ms: i64,
    pub liked: bool,
}

impl SocialDb {
    /// Counts a view. False when that person had already watched the post.
    pub fn record_view(&self, object_id: &str, viewer: &str, viewed_at_ms: i64) -> Result<bool> {
        let added = self.connect()?.execute(
            "INSERT OR IGNORE INTO object_views(object_id,actor_id,viewed_at_ms) VALUES(?1,?2,?3)",
            params![object_id, viewer, viewed_at_ms],
        )?;
        Ok(added > 0)
    }

    pub fn view_count(&self, object_id: &str) -> Result<u64> {
        let count: i64 = self.connect()?.query_row(
            "SELECT COUNT(*) FROM object_views WHERE object_id=?1",
            [object_id],
            |r| r.get(0),
        )?;
        Ok(count as u64)
    }

    /// Who watched a story, the ones who liked it first, then the latest. A like counts as
    /// a view, because older versions send only that.
    pub fn story_viewers(&self, object_id: &str) -> Result<Vec<Viewer>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT actor, MAX(at), MAX(liked) FROM (
               SELECT RTRIM(actor_id,'/') AS actor, viewed_at_ms AS at, 0 AS liked
                 FROM object_views WHERE object_id=?1
               UNION ALL
               SELECT RTRIM(actor_id,'/'), created_at_ms, 1
                 FROM reactions WHERE object_id=?1 AND type IN ('Like','EmojiReact'))
             GROUP BY actor ORDER BY 3 DESC, 2 DESC, 1",
        )?;
        let rows = stmt.query_map([object_id], |r| {
            Ok(Viewer {
                actor_id: r.get(0)?,
                viewed_at_ms: r.get(1)?,
                liked: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets the views of posts that were deleted and of stories that expired before
    /// `expired_before_ms`.
    pub fn prune_views(&self, expired_before_ms: i64) -> Result<u64> {
        Ok(self.connect()?.execute(
            "DELETE FROM object_views WHERE object_id IN (
               SELECT o.object_id FROM objects o
                WHERE o.object_id IN (SELECT DISTINCT object_id FROM object_views)
                  AND (o.deleted=1 OR (json_valid(CAST(o.object_json AS TEXT))
                    AND json_extract(CAST(o.object_json AS TEXT),'$.fedi3MediaKind')='story'
                    AND julianday(json_extract(CAST(o.object_json AS TEXT),'$.expiresAt'))
                        < julianday(?1/1000.0,'unixepoch'))))",
            [expired_before_ms],
        )? as u64)
    }

    /// Posts watched on this device whose authors were not told yet, the oldest first.
    pub fn views_due(&self, limit: usize) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare("SELECT note_id FROM views_due ORDER BY rowid LIMIT ?1")?;
        let ids = stmt.query_map([limit as i64], |r| r.get(0))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    pub fn views_sent(&self, ids: &[String]) -> Result<()> {
        self.connect()?.execute(
            "DELETE FROM views_due WHERE note_id IN (SELECT value FROM json_each(?1))",
            [serde_json::to_string(ids)?],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn a_person_counts_once_and_likes_come_first() {
        let dir = TempDir::new("views");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        assert!(db.record_view("s", "https://a.test/ann", 10).unwrap());
        assert!(!db.record_view("s", "https://a.test/ann", 20).unwrap());
        assert!(db.record_view("s", "https://a.test/bob", 30).unwrap());
        for who in ["ann", "eve"] {
            db.upsert_reaction(who, "Like", &format!("https://a.test/{who}"), "s")
                .unwrap();
        }
        assert_eq!(db.view_count("s").unwrap(), 2);
        let viewers = db.story_viewers("s").unwrap();
        let mut liked: Vec<_> = viewers[..2].iter().map(|v| v.actor_id.as_str()).collect();
        liked.sort_unstable();
        assert_eq!(liked, ["https://a.test/ann", "https://a.test/eve"]);
        assert!(viewers[0].liked && viewers[1].liked && !viewers[2].liked);
        assert_eq!(viewers.len(), 3);
    }

    #[test]
    fn names_are_forgotten_after_a_story_but_the_views_of_a_reel_stay() {
        let dir = TempDir::new("views-prune");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        for (id, kind, expires) in [
            ("old", "story", "2020-01-01T00:00:00Z"),
            ("new", "story", "2999-01-01T00:00:00Z"),
            ("reel", "reel", ""),
            ("gone", "reel", ""),
        ] {
            let object =
                serde_json::json!({"id": id, "fedi3MediaKind": kind, "expiresAt": expires});
            db.upsert_object_with_actor(id, None, serde_json::to_vec(&object).unwrap())
                .unwrap();
            db.record_view(id, "ann", 1).unwrap();
        }
        db.mark_object_deleted("gone").unwrap();
        assert_eq!(db.prune_views(now_ms()).unwrap(), 2);
        for (id, count) in [("old", 0), ("new", 1), ("reel", 1), ("gone", 0)] {
            assert_eq!(db.view_count(id).unwrap(), count, "{id}");
        }
    }
}

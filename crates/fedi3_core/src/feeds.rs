/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reading of the timelines, which merge the received, followed and own activities.
use crate::social_db::{now_ms, CollectionPage, FollowingStatus, GlobalFeedItem, SocialDb};
use anyhow::Result;
use rusqlite::{params, Connection};

const FEDI3_ACTORS: &str = "SELECT actor_id FROM actor_meta WHERE is_fedi3=1";

/// Where a timeline takes its activities from.
#[derive(Clone, Copy)]
enum Source {
    Global,
    Federated,
    /// The part of `Federated` written by Fedi3 accounts and not already in `Global`.
    FederatedFedi3,
    /// The part of `Federated` that comes from other servers.
    Fediverse,
    /// Received from the accounts this one follows.
    Followed,
    Own,
}

impl Source {
    fn table(self) -> &'static str {
        match self {
            Self::Global => "global_feed",
            Self::Federated | Self::FederatedFedi3 | Self::Fediverse => "federated_feed",
            Self::Followed => "inbox_items",
            Self::Own => "outbox_items",
        }
    }

    fn columns(self) -> &'static str {
        match self {
            Self::Own => "id AS activity_id, created_at_ms, NULL AS actor_id, activity_json",
            _ => "activity_id, created_at_ms, actor_id, activity_json",
        }
    }

    fn filter(self) -> String {
        match self {
            Self::Followed => format!(
                "actor_id IN (SELECT actor_id FROM following WHERE status={})",
                FollowingStatus::Accepted as u32
            ),
            Self::FederatedFedi3 => format!(
                "actor_id IN ({FEDI3_ACTORS}) AND NOT EXISTS
                 (SELECT 1 FROM global_feed g WHERE g.activity_id=federated_feed.activity_id)"
            ),
            Self::Fediverse => format!("(actor_id IS NULL OR actor_id NOT IN ({FEDI3_ACTORS}))"),
            _ => "1".to_string(),
        }
    }

    /// The `+` keeps SQLite on the index on time: through the one on the author it would
    /// read everything the followed accounts ever sent, to sort it and keep one page.
    fn page_filter(self) -> String {
        match self {
            Self::Followed => format!("+{}", self.filter()),
            _ => self.filter(),
        }
    }
}

/// `list_visual_feed` finds the few visual posts among everything else through the
/// partial indexes: the constant is the text `fedi3MediaKind`, and SQLite uses the index
/// only for a query with the same condition.
pub(crate) fn create_indexes(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_inbox_actor ON inbox_items(actor_id);
         CREATE INDEX IF NOT EXISTS idx_global_feed_actor ON global_feed(actor_id);
         CREATE INDEX IF NOT EXISTS idx_federated_feed_actor ON federated_feed(actor_id);
         CREATE INDEX IF NOT EXISTS idx_global_feed_visual ON global_feed(created_at_ms)
           WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0;
         CREATE INDEX IF NOT EXISTS idx_federated_feed_visual ON federated_feed(created_at_ms)
           WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0;
         CREATE INDEX IF NOT EXISTS idx_inbox_visual ON inbox_items(created_at_ms)
           WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0;
         CREATE INDEX IF NOT EXISTS idx_outbox_visual ON outbox_items(created_at_ms)
           WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0;",
    )?;
    Ok(())
}

impl SocialDb {
    /// Public posts of the Fedi3 accounts, however they arrived.
    pub fn list_global_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        self.list_feed(&[Source::Global, Source::FederatedFedi3], limit, cursor_ms)
    }

    /// Public posts of the other servers of the fediverse.
    pub fn list_federated_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        self.list_feed(&[Source::Fediverse], limit, cursor_ms)
    }

    pub fn list_home_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        self.list_feed(&[Source::Followed, Source::Own], limit, cursor_ms)
    }

    pub fn list_unified_feed(
        &self,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        self.list_feed(
            &[
                Source::Global,
                Source::Federated,
                Source::Followed,
                Source::Own,
            ],
            limit,
            cursor_ms,
        )
    }

    /// Newest activities of `sources`. Each one gives at most a page through its own
    /// index on time, so the cost does not grow with what is stored.
    fn list_feed(
        &self,
        sources: &[Source],
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let limit = i64::from(limit.clamp(1, 200));
        let counts: Vec<String> = sources
            .iter()
            .map(|s| format!("(SELECT COUNT(*) FROM {} WHERE {})", s.table(), s.filter()))
            .collect();
        let total: i64 = conn
            .prepare_cached(&format!("SELECT {}", counts.join("+")))?
            .query_row([], |r| r.get(0))?;
        let pages: Vec<String> = sources
            .iter()
            .map(|s| {
                format!(
                    "SELECT * FROM (SELECT {} FROM {} WHERE created_at_ms < ?1 AND {}
                     ORDER BY created_at_ms DESC LIMIT ?2)",
                    s.columns(),
                    s.table(),
                    s.page_filter()
                )
            })
            .collect();
        let items = conn
            .prepare_cached(&format!(
                "SELECT activity_id, created_at_ms, actor_id, activity_json FROM ({})
                 ORDER BY created_at_ms DESC LIMIT ?2",
                pages.join(" UNION ALL ")
            ))?
            .query_map(params![cursor_ms.unwrap_or(i64::MAX), limit], |row| {
                Ok(GlobalFeedItem {
                    activity_id: row.get(0)?,
                    created_at_ms: row.get(1)?,
                    actor_id: row.get(2)?,
                    activity_json: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = items
            .last()
            .filter(|_| items.len() as i64 == limit)
            .map(|item| item.created_at_ms.to_string());
        Ok(CollectionPage {
            total: total as u64,
            items,
            next,
        })
    }

    /// Dedicated visual feed, using the same audience-filtered sources as Home.
    /// Filter before pagination so text-heavy timelines cannot bury visual posts.
    pub fn list_visual_feed(
        &self,
        kind: &str,
        limit: u32,
        cursor: Option<(i64, &str)>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        let conn = self.connect()?;
        let limit = limit.clamp(1, 200) as usize;
        let (cursor_ms, cursor_id) = cursor.unwrap_or((i64::MAX, ""));
        let mut stmt = conn.prepare_cached(
            r#"
            WITH candidates AS (
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed
                WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0
              UNION ALL
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed
                WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0
              UNION ALL
              SELECT activity_id, created_at_ms, actor_id, activity_json FROM inbox_items
                WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0
                  AND +actor_id IN (SELECT actor_id FROM following WHERE status=?1)
              UNION ALL
              SELECT id, created_at_ms, NULL, activity_json FROM outbox_items
                WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0
            ), visual AS (
              SELECT activity_id, MAX(created_at_ms) AS ts, actor_id, activity_json
              FROM candidates
              WHERE CASE WHEN json_valid(CAST(activity_json AS TEXT))
                THEN json_extract(CAST(activity_json AS TEXT), '$.type') = 'Create'
                 AND json_extract(CAST(activity_json AS TEXT), '$.object.fedi3MediaKind') = ?2
                 AND (?2 != 'story' OR julianday(json_extract(CAST(activity_json AS TEXT), '$.object.expiresAt')) > julianday('now'))
                 -- A reel leaves the feed a day after it was published, or received
                 -- when its date is in the future.
                 AND (?2 != 'reel' OR (created_at_ms > ?6
                   AND julianday(json_extract(CAST(activity_json AS TEXT), '$.object.published')) > julianday('now', '-1 day')))
                ELSE 0 END
              GROUP BY activity_id
            )
            SELECT activity_id, ts, actor_id, activity_json FROM visual
            WHERE ts < ?3 OR (ts = ?3 AND activity_id < ?4)
            ORDER BY ts DESC, activity_id DESC LIMIT ?5
        "#,
        )?;
        let mut rows = stmt.query(params![
            FollowingStatus::Accepted as u32,
            kind,
            cursor_ms,
            cursor_id,
            limit as i64 + 1,
            now_ms() - 86_400_000
        ])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            items.push(GlobalFeedItem {
                activity_id: row.get(0)?,
                created_at_ms: row.get(1)?,
                actor_id: row.get(2)?,
                activity_json: row.get(3)?,
            });
        }
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next = if has_more {
            items
                .last()
                .map(|item| format!("{}:{}", item.created_at_ms, item.activity_id))
        } else {
            None
        };
        Ok(CollectionPage {
            total: items.len() as u64,
            items,
            next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    const FRIEND: &str = "https://friend.example/users/bob";
    const STRANGER: &str = "https://other.example/users/eve";

    fn ids(page: &CollectionPage<GlobalFeedItem>) -> Vec<&str> {
        page.items.iter().map(|i| i.activity_id.as_str()).collect()
    }

    fn filled(dir: &TempDir) -> SocialDb {
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let conn = db.connect().unwrap();
        conn.execute("INSERT INTO following VALUES(?1,1,1)", [FRIEND])
            .unwrap();
        for (table, id, at) in [
            ("global_feed", "g1", 10),
            ("federated_feed", "f1", 40),
            ("global_feed", "g2", 60),
        ] {
            conn.execute(
                &format!(
                    "INSERT INTO {table}(activity_id,created_at_ms,actor_id,size_bytes,last_access_ms,activity_json)
                     VALUES(?1,?2,?3,2,1,X'7B7D')"
                ),
                params![id, at, STRANGER],
            )
            .unwrap();
        }
        for (id, at, actor) in [("i1", 20, FRIEND), ("i2", 50, FRIEND), ("no", 55, STRANGER)] {
            db.store_inbox_activity_at(id, at, Some(actor), Some("Create"), b"{}".to_vec())
                .unwrap();
        }
        db.store_outbox_at("o1", 30, b"{}".to_vec()).unwrap();
        db
    }

    #[test]
    fn timelines_merge_their_sources_newest_first_and_page_through_them() {
        let dir = TempDir::new("feeds");
        let db = filled(&dir);
        let first = db.list_unified_feed(4, None).unwrap();
        assert_eq!(ids(&first), ["g2", "i2", "f1", "o1"]);
        assert_eq!((first.total, first.next.as_deref()), (6, Some("30")));
        let second = db.list_unified_feed(4, Some(30)).unwrap();
        assert_eq!(ids(&second), ["i1", "g1"]);
        assert!(second.next.is_none());

        let home = db.list_home_feed(50, None).unwrap();
        assert_eq!(ids(&home), ["i2", "o1", "i1"]);
        assert_eq!(home.total, 3);
        assert_eq!(ids(&db.list_global_feed(1, None).unwrap()), ["g2"]);
        assert_eq!(ids(&db.list_federated_feed(9, None).unwrap()), ["f1"]);
    }

    #[test]
    fn fedi3_accounts_are_told_apart_from_the_other_servers() {
        let dir = TempDir::new("feeds-fedi3");
        let db = filled(&dir);
        db.insert_federated_feed_item("f2", Some(FRIEND), b"{}".to_vec())
            .unwrap();
        db.insert_federated_feed_item("g1", Some(FRIEND), b"{}".to_vec())
            .unwrap();
        db.insert_federated_feed_item("f3", None, b"{}".to_vec())
            .unwrap();
        db.mark_fedi3_actors(&[FRIEND.to_string()]).unwrap();
        assert_eq!(
            ids(&db.list_global_feed(9, None).unwrap()),
            ["f2", "g2", "g1"]
        );
        assert_eq!(ids(&db.list_federated_feed(9, None).unwrap()), ["f3", "f1"]);
        // A profile without the mark does not turn it into another server's account.
        db.upsert_actor_meta(FRIEND, false).unwrap();
        assert_eq!(db.list_global_feed(9, None).unwrap().total, 3);
    }

    #[test]
    fn posts_read_from_relays_enter_once_and_leave_when_deleted() {
        let dir = TempDir::new("feeds-network");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let create = |id: &str, object: &str| serde_json::json!({"id": id, "type": "Create", "actor": FRIEND, "object": {"id": object}});
        let post = |object: &str, at: i64| crate::social_db::NetworkPost {
            object_id: object.to_string(),
            activity_id: crate::ap::note_activity_id(object),
            actor_id: FRIEND.to_string(),
            published_ms: at,
            activity_json: create(&crate::ap::note_activity_id(object), object)
                .to_string()
                .into_bytes(),
        };
        db.insert_federated_feed_item(
            "real",
            Some(FRIEND),
            create("real", "o1").to_string().into(),
        )
        .unwrap();
        db.mark_object_deleted("o2").unwrap();
        let posts = [post("o1", 1), post("o2", 2), post("o3", 3), post("o4", 4)];
        assert_eq!(db.store_network_posts(&posts, &[]).unwrap(), 2);
        assert_eq!(db.store_network_posts(&posts, &[]).unwrap(), 0);
        assert_eq!(
            ids(&db.list_global_feed(9, None).unwrap()),
            ["real", "o4#search", "o3#search"]
        );
        db.remove_network_copy(&create("a3", "o3")).unwrap();
        db.store_network_posts(&[], &["o4".to_string()]).unwrap();
        assert_eq!(ids(&db.list_global_feed(9, None).unwrap()), ["real"]);
    }

    /// The conditions of the indexes and of the queries are written separately: this
    /// notices when they stop matching and the timelines read whole tables again.
    #[test]
    fn timelines_do_not_read_whole_tables() {
        let dir = TempDir::new("feeds-plan");
        let db = filled(&dir);
        let conn = db.connect().unwrap();
        for (table, index) in [
            ("global_feed", "idx_global_feed_visual"),
            ("federated_feed", "idx_federated_feed_visual"),
            ("inbox_items", "idx_inbox_visual"),
            ("outbox_items", "idx_outbox_visual"),
        ] {
            let plan: String = conn
                .query_row(
                    &format!(
                        "EXPLAIN QUERY PLAN SELECT activity_json FROM {table}
                         WHERE instr(activity_json, X'66656469334D656469614B696E64') > 0"
                    ),
                    [],
                    |r| r.get(3),
                )
                .unwrap();
            assert!(plan.contains(index), "{plan}");
        }
        assert_eq!(
            b"fedi3MediaKind",
            b"\x66\x65\x64\x69\x33\x4D\x65\x64\x69\x61\x4B\x69\x6E\x64"
        );
    }

    /// Same guard for the lookup made for every received post and for a profile.
    #[test]
    fn single_posts_and_profiles_are_found_through_indexes() {
        let dir = TempDir::new("feeds-lookup");
        let db = filled(&dir);
        let conn = db.connect().unwrap();
        let plan = |sql: &str| -> String {
            conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                .unwrap()
                .query_map(["https://a.test/o1"], |r| r.get::<_, String>(3))
                .unwrap()
                .map(Result::unwrap)
                .collect::<Vec<_>>()
                .join("; ")
        };
        let created = plan(&crate::social_db::created_object_query());
        assert!(
            created.contains("idx_global_feed_created_object"),
            "{created}"
        );
        assert!(
            created.contains("idx_federated_feed_created_object"),
            "{created}"
        );
        for table in ["global_feed", "federated_feed", "inbox_items"] {
            let posts = plan(&format!(
                "SELECT activity_json FROM {table} WHERE actor_id IN (?1, ?1 || '/')"
            ));
            assert!(posts.contains("SEARCH"), "{posts}");
        }
    }

    #[test]
    fn a_post_in_both_public_feeds_is_discovered_once_with_its_newest_copy() {
        let dir = TempDir::new("feeds-discover");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let conn = db.connect().unwrap();
        for (table, id, at, body) in [
            ("global_feed", "a", 10, "old"),
            ("federated_feed", "a", 30, "new"),
            ("global_feed", "b", 20, "global"),
            ("federated_feed", "b", 20, "federated"),
            ("federated_feed", "c", 20, "only"),
            ("global_feed", "d", 5, "last"),
        ] {
            conn.execute(
                &format!(
                    "INSERT INTO {table}(activity_id,created_at_ms,size_bytes,last_access_ms,activity_json)
                     VALUES (?1,?2,1,1,?3)"
                ),
                rusqlite::params![id, at, body.as_bytes()],
            )
            .unwrap();
        }
        let bodies = |page: &CollectionPage<GlobalFeedItem>| -> Vec<String> {
            page.items
                .iter()
                .map(|item| String::from_utf8(item.activity_json.clone()).unwrap())
                .collect()
        };
        let first = db.list_discover_feed(2, None).unwrap();
        assert_eq!(first.total, 4);
        assert_eq!(bodies(&first), ["new", "only"]);
        let second = db.list_discover_feed(2, Some((20, "c"))).unwrap();
        assert_eq!(bodies(&second), ["global", "last"]);
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Followed hashtags and lists of accounts: what the user chose to read in a tab
//! of its own, beside the Home.
//!
//! Both are choices of the user and nothing else: no row is written from what
//! the user reads, likes or searches.
use super::*;

pub const MAX_FOLLOWED_TAGS: usize = 50;
pub const MAX_LISTS: usize = 50;
pub const MAX_LIST_MEMBERS: usize = 500;
pub const MAX_LIST_TITLE_CHARS: usize = 60;
const MAX_TAG_CHARS: usize = 100;

/// A list of accounts, with how many it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorList {
    pub id: String,
    pub title: String,
    pub members: u64,
}

/// The hashtag as it is stored and compared: no `#`, lowercase. `None` for what
/// no post can carry (see `hashtag_length` in `ap/compat.rs`).
pub fn normalize_tag(input: &str) -> Option<String> {
    let tag = input.trim().trim_start_matches('#').to_lowercase();
    let valid = !tag.is_empty()
        && tag.chars().count() <= MAX_TAG_CHARS
        && tag.chars().all(|c| c.is_alphanumeric() || c == '_')
        && tag.chars().any(|c| !c.is_numeric() && c != '_');
    valid.then_some(tag)
}

fn normalize_actor(actor: &str) -> &str {
    actor.trim().trim_end_matches('/')
}

pub(crate) fn create_followed_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS followed_tags (
           tag TEXT PRIMARY KEY,
           created_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS actor_lists (
           list_id TEXT PRIMARY KEY,
           title TEXT NOT NULL,
           created_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS actor_list_members (
           list_id TEXT NOT NULL,
           actor_id TEXT NOT NULL,
           created_at_ms INTEGER NOT NULL,
           PRIMARY KEY(list_id, actor_id)
         );
         -- The timelines of a hashtag and of a list read only the rows they show.
         CREATE INDEX IF NOT EXISTS idx_tags_name ON object_tags(lower(name));
         CREATE INDEX IF NOT EXISTS idx_global_feed_actor ON global_feed(actor_id);
         CREATE INDEX IF NOT EXISTS idx_federated_feed_actor ON federated_feed(actor_id);",
    )?;
    Ok(())
}

impl SocialDb {
    /// Followed hashtags, the latest first.
    pub fn list_followed_tags(&self) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let mut stmt =
            conn.prepare_cached("SELECT tag FROM followed_tags ORDER BY created_at_ms DESC, tag")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `tag` must come from [`normalize_tag`]. Returns `false` when there is no room
    /// for another one.
    pub fn set_tag_followed(&self, tag: &str, followed: bool) -> Result<bool> {
        let conn = self.connect()?;
        if !followed {
            conn.execute("DELETE FROM followed_tags WHERE tag=?1", [tag])?;
            return Ok(true);
        }
        let added = conn.execute(
            "INSERT OR IGNORE INTO followed_tags(tag, created_at_ms)
             SELECT ?1, ?2 WHERE (SELECT COUNT(*) FROM followed_tags) < ?3
                OR EXISTS(SELECT 1 FROM followed_tags WHERE tag=?1)",
            params![tag, now_ms(), MAX_FOLLOWED_TAGS as i64],
        )?;
        Ok(added > 0 || self.is_tag_followed(tag)?)
    }

    pub fn is_tag_followed(&self, tag: &str) -> Result<bool> {
        Ok(self.connect()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM followed_tags WHERE tag=?1)",
            [tag],
            |r| r.get(0),
        )?)
    }

    /// The lists, by name: the same order on every device.
    pub fn list_actor_lists(&self) -> Result<Vec<ActorList>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT l.list_id, l.title,
               (SELECT COUNT(*) FROM actor_list_members m WHERE m.list_id=l.list_id)
             FROM actor_lists l ORDER BY l.title COLLATE NOCASE, l.list_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ActorList {
                id: r.get(0)?,
                title: r.get(1)?,
                members: r.get::<_, i64>(2)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Creates a list and returns its id, or `None` when there are already
    /// [`MAX_LISTS`].
    pub fn create_actor_list(&self, title: &str) -> Result<Option<String>> {
        let id = crate::chat::random_id();
        let added = self.connect()?.execute(
            "INSERT INTO actor_lists(list_id, title, created_at_ms)
             SELECT ?1, ?2, ?3 WHERE (SELECT COUNT(*) FROM actor_lists) < ?4",
            params![id, title, now_ms(), MAX_LISTS as i64],
        )?;
        Ok((added > 0).then_some(id))
    }

    /// Returns whether the list exists.
    pub fn rename_actor_list(&self, list_id: &str, title: &str) -> Result<bool> {
        let changed = self.connect()?.execute(
            "UPDATE actor_lists SET title=?2 WHERE list_id=?1",
            params![list_id, title],
        )?;
        Ok(changed > 0)
    }

    pub fn delete_actor_list(&self, list_id: &str) -> Result<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM actor_list_members WHERE list_id=?1", [list_id])?;
        tx.execute("DELETE FROM actor_lists WHERE list_id=?1", [list_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Accounts of a list, the latest first.
    pub fn list_members(&self, list_id: &str) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT actor_id FROM actor_list_members WHERE list_id=?1
             ORDER BY created_at_ms DESC, actor_id",
        )?;
        let rows = stmt.query_map([list_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Lists that hold `actor`.
    pub fn lists_of_actor(&self, actor: &str) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let mut stmt =
            conn.prepare_cached("SELECT list_id FROM actor_list_members WHERE actor_id=?1")?;
        let rows = stmt.query_map([normalize_actor(actor)], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Returns `false` when the list does not exist or is full.
    pub fn set_list_member(&self, list_id: &str, actor: &str, member: bool) -> Result<bool> {
        let actor = normalize_actor(actor);
        let conn = self.connect()?;
        if !member {
            conn.execute(
                "DELETE FROM actor_list_members WHERE list_id=?1 AND actor_id=?2",
                params![list_id, actor],
            )?;
            return Ok(true);
        }
        let added = conn.execute(
            "INSERT OR IGNORE INTO actor_list_members(list_id, actor_id, created_at_ms)
             SELECT ?1, ?2, ?3 WHERE EXISTS(SELECT 1 FROM actor_lists WHERE list_id=?1)
               AND (SELECT COUNT(*) FROM actor_list_members WHERE list_id=?1) < ?4",
            params![list_id, actor, now_ms(), MAX_LIST_MEMBERS as i64],
        )?;
        if added > 0 {
            return Ok(true);
        }
        Ok(conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM actor_list_members WHERE list_id=?1 AND actor_id=?2)",
            params![list_id, actor],
            |r| r.get(0),
        )?)
    }

    /// Accounts in a list that are not followed: nobody delivers their posts here,
    /// so they are read from their servers (see `legacy_sync`).
    pub fn list_unfollowed_list_members(&self) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached(
            "SELECT DISTINCT m.actor_id FROM actor_list_members m
             JOIN actor_lists l ON l.list_id=m.list_id
             WHERE NOT EXISTS(SELECT 1 FROM following f WHERE f.actor_id=m.actor_id)",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Posts and boosts of the accounts of a list, the latest received first.
    pub fn list_feed_of_list(
        &self,
        list_id: &str,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<GlobalFeedItem>> {
        const MEMBERS: &str = "SELECT actor_id FROM actor_list_members WHERE list_id=?1";
        let conn = self.connect()?;
        let limit = i64::from(limit.clamp(1, 200));
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT activity_id, MAX(created_at_ms) AS at, actor_id, activity_json FROM (
               SELECT activity_id, created_at_ms, actor_id, activity_json FROM inbox_items
                 WHERE actor_id IN ({MEMBERS}) AND type IN ('Create','Announce')
               UNION ALL
               SELECT activity_id, created_at_ms, actor_id, activity_json FROM federated_feed
                 WHERE actor_id IN ({MEMBERS})
               UNION ALL
               SELECT activity_id, created_at_ms, actor_id, activity_json FROM global_feed
                 WHERE actor_id IN ({MEMBERS})
             ) GROUP BY activity_id HAVING at < ?2 ORDER BY at DESC, activity_id DESC LIMIT ?3"
        ))?;
        let items = stmt
            .query_map(
                params![list_id, cursor_ms.unwrap_or(i64::MAX), limit],
                |row| {
                    Ok(GlobalFeedItem {
                        activity_id: row.get(0)?,
                        created_at_ms: row.get(1)?,
                        actor_id: row.get(2)?,
                        activity_json: row.get(3)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = items
            .last()
            .filter(|_| items.len() as i64 == limit)
            .map(|item| item.created_at_ms.to_string());
        Ok(CollectionPage {
            total: items.len() as u64,
            items,
            next,
        })
    }

    /// Stored posts that carry the hashtag, the latest received first. `tag` must
    /// come from [`normalize_tag`].
    pub fn list_feed_of_tag(
        &self,
        tag: &str,
        limit: u32,
        cursor_ms: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let conn = self.connect()?;
        let limit = i64::from(limit.clamp(1, 200));
        // A post can name the hashtag twice, with and without `#`.
        let mut stmt = conn.prepare_cached(
            "SELECT o.object_id, o.created_at_ms, o.actor_id, o.object_json FROM objects o
             WHERE o.deleted=0 AND o.created_at_ms < ?3 AND o.object_id IN (
               SELECT t.object_id FROM object_tags t
               WHERE lower(t.name) IN (?1, ?2) AND (t.tag_type='Hashtag' OR t.name LIKE '#%'))
             ORDER BY o.created_at_ms DESC, o.object_id DESC LIMIT ?4",
        )?;
        let items = stmt
            .query_map(
                params![tag, format!("#{tag}"), cursor_ms.unwrap_or(i64::MAX), limit],
                |row| {
                    Ok(ObjectRow {
                        object_id: row.get(0)?,
                        created_at_ms: row.get(1)?,
                        actor_id: row.get(2)?,
                        object_json: row.get(3)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = items
            .last()
            .filter(|_| items.len() as i64 == limit)
            .map(|item| item.created_at_ms.to_string());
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

    const ANNA: &str = "https://a.example/users/anna";
    const BRUNO: &str = "https://b.example/users/bruno";

    fn open(dir: &TempDir) -> SocialDb {
        SocialDb::open(dir.path().join("social.db")).unwrap()
    }

    #[test]
    fn hashtags_are_compared_without_sign_and_case() {
        assert_eq!(normalize_tag(" #Fedi3 ").as_deref(), Some("fedi3"));
        assert_eq!(normalize_tag("città_2026").as_deref(), Some("città_2026"));
        for invalid in ["", "#", "#39", "_", "two words", "a-b", "<b>"] {
            assert_eq!(normalize_tag(invalid), None, "{invalid}");
        }
        assert_eq!(normalize_tag(&"a".repeat(MAX_TAG_CHARS + 1)), None);
    }

    #[test]
    fn followed_hashtags_are_kept_once_and_up_to_the_limit() {
        let dir = TempDir::new("followed-tags");
        let db = open(&dir);
        assert!(db.set_tag_followed("fedi3", true).unwrap());
        assert!(db.set_tag_followed("fedi3", true).unwrap());
        assert_eq!(db.list_followed_tags().unwrap(), ["fedi3"]);
        for n in 1..MAX_FOLLOWED_TAGS {
            assert!(db.set_tag_followed(&format!("tag{n}"), true).unwrap());
        }
        assert!(!db.set_tag_followed("one_too_many", true).unwrap());
        // Following again a hashtag of a full list is no error.
        assert!(db.set_tag_followed("fedi3", true).unwrap());
        assert!(db.set_tag_followed("fedi3", false).unwrap());
        assert!(!db.is_tag_followed("fedi3").unwrap());
        assert!(db.set_tag_followed("one_too_many", true).unwrap());
    }

    #[test]
    fn lists_keep_their_accounts_until_they_are_deleted() {
        let dir = TempDir::new("actor-lists");
        let db = open(&dir);
        let friends = db.create_actor_list("Friends").unwrap().unwrap();
        let work = db.create_actor_list("Work").unwrap().unwrap();
        assert!(db
            .set_list_member(&friends, &format!("{ANNA}/"), true)
            .unwrap());
        assert!(db.set_list_member(&friends, ANNA, true).unwrap());
        assert!(db.set_list_member(&friends, BRUNO, true).unwrap());
        assert!(db.set_list_member(&work, ANNA, true).unwrap());
        assert!(!db.set_list_member("missing", ANNA, true).unwrap());
        let lists = db.list_actor_lists().unwrap();
        assert_eq!(
            lists
                .iter()
                .map(|l| (l.title.as_str(), l.members))
                .collect::<Vec<_>>(),
            [("Friends", 2), ("Work", 1)]
        );
        let mut of_anna = db.lists_of_actor(ANNA).unwrap();
        of_anna.sort();
        let mut both = vec![friends.clone(), work.clone()];
        both.sort();
        assert_eq!(of_anna, both);

        assert!(db.rename_actor_list(&work, "Office").unwrap());
        assert!(!db.rename_actor_list("missing", "x").unwrap());
        db.set_list_member(&friends, BRUNO, false).unwrap();
        assert_eq!(db.list_members(&friends).unwrap(), [ANNA]);
        db.delete_actor_list(&friends).unwrap();
        assert!(db.list_members(&friends).unwrap().is_empty());
        assert_eq!(db.lists_of_actor(ANNA).unwrap(), [work]);
    }

    #[test]
    fn only_unfollowed_accounts_of_a_list_are_read_from_their_servers() {
        let dir = TempDir::new("actor-lists-unfollowed");
        let db = open(&dir);
        let list = db.create_actor_list("Mixed").unwrap().unwrap();
        db.set_list_member(&list, ANNA, true).unwrap();
        db.set_list_member(&list, BRUNO, true).unwrap();
        db.connect()
            .unwrap()
            .execute("INSERT INTO following VALUES(?1,1,1)", [ANNA])
            .unwrap();
        assert_eq!(db.list_unfollowed_list_members().unwrap(), [BRUNO]);
    }

    #[test]
    fn the_timeline_of_a_list_holds_only_its_accounts_once() {
        let dir = TempDir::new("actor-lists-feed");
        let db = open(&dir);
        let list = db.create_actor_list("Friends").unwrap().unwrap();
        db.set_list_member(&list, ANNA, true).unwrap();
        for (id, at, actor, kind) in [
            ("a1", 10, ANNA, "Create"),
            ("a-like", 20, ANNA, "Like"),
            ("b1", 30, BRUNO, "Create"),
            ("a2", 40, ANNA, "Announce"),
        ] {
            db.store_inbox_activity_at(id, at, Some(actor), Some(kind), b"{}".to_vec())
                .unwrap();
        }
        // The same post through the federated feed, and one only there.
        db.insert_federated_feed_item("a1", Some(ANNA), b"{}".to_vec())
            .unwrap();
        db.insert_global_feed_item("a3", Some(ANNA), b"{}".to_vec())
            .unwrap();
        let ids = |page: &CollectionPage<GlobalFeedItem>| {
            page.items
                .iter()
                .map(|i| i.activity_id.clone())
                .collect::<Vec<_>>()
        };
        let all = db.list_feed_of_list(&list, 50, None).unwrap();
        let mut found = ids(&all);
        found.sort();
        assert_eq!(found, ["a1", "a2", "a3"]);
        assert!(all.next.is_none());

        let first = db.list_feed_of_list(&list, 2, None).unwrap();
        let cursor = first.next.as_deref().unwrap().parse().unwrap();
        let second = db.list_feed_of_list(&list, 2, Some(cursor)).unwrap();
        let mut paged = [ids(&first), ids(&second)].concat();
        paged.sort();
        assert_eq!(paged, ["a1", "a2", "a3"]);
        assert!(db
            .list_feed_of_list("missing", 50, None)
            .unwrap()
            .items
            .is_empty());
    }

    #[test]
    fn the_timeline_of_a_hashtag_reads_through_the_index_on_its_name() {
        let dir = TempDir::new("tag-feed");
        let db = open(&dir);
        let note = |id: &str, tags: &[&str]| {
            serde_json::json!({
                "id": id, "type": "Note",
                "tag": tags.iter().map(|t| serde_json::json!({"type": "Hashtag", "name": t})).collect::<Vec<_>>(),
            })
            .to_string()
            .into_bytes()
        };
        db.upsert_object("n1", note("n1", &["#Fedi3", "fedi3"]))
            .unwrap();
        db.upsert_object("n2", note("n2", &["#other"])).unwrap();
        db.upsert_object("n3", note("n3", &["#FEDI3"])).unwrap();
        db.upsert_object("gone", note("gone", &["#fedi3"])).unwrap();
        db.mark_object_deleted("gone").unwrap();
        let page = db.list_feed_of_tag("fedi3", 50, None).unwrap();
        let mut ids: Vec<_> = page.items.iter().map(|o| o.object_id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["n1", "n3"]);

        let plan: Vec<String> = db
            .connect()
            .unwrap()
            .prepare(
                "EXPLAIN QUERY PLAN SELECT t.object_id FROM object_tags t
                 WHERE lower(t.name) IN ('fedi3', '#fedi3')",
            )
            .unwrap()
            .query_map([], |r| r.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(plan.iter().any(|p| p.contains("idx_tags_name")), "{plan:?}");
    }
}

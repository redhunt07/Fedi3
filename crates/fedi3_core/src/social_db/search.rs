/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Search of posts, people and hashtags.
use super::*;

pub(super) fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

impl SocialDb {
    pub fn search_notes_by_text(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let q_like = format!("%{}%", escape_like(&q));
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\'",
                params![q_like],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total = total as u64;
        let mut stmt = if cursor.is_some() {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' AND created_at_ms < ?2 ORDER BY created_at_ms DESC LIMIT ?3",
            )?
        } else {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' ORDER BY created_at_ms DESC LIMIT ?2",
            )?
        };
        let mut rows = if let Some(cur) = cursor {
            stmt.query(params![q_like, cur, limit])?
        } else {
            stmt.query(params![q_like, limit])?
        };
        let mut items = Vec::<ObjectRow>::new();
        let mut last_created = None;
        while let Some(row) = rows.next()? {
            let object_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let object_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(ObjectRow {
                object_id,
                created_at_ms,
                actor_id,
                object_json,
            });
        }
        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn search_notes_by_tag(
        &self,
        tag: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let tag = tag.trim().trim_start_matches('#').to_lowercase();
        if tag.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let tag_hash = format!("#{tag}");
        let total: i64 = conn
            .query_row(
                r#"
                SELECT COUNT(*)
                FROM object_tags t
                JOIN objects o ON o.object_id = t.object_id
                WHERE o.deleted=0
                  AND (lower(t.name)=?1 OR lower(t.name)=?2)
                  AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
                "#,
                params![tag, tag_hash],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total = total as u64;
        let mut stmt = if cursor.is_some() {
            conn.prepare(
                r#"
                SELECT o.object_id, o.created_at_ms, o.actor_id, o.object_json
                FROM object_tags t
                JOIN objects o ON o.object_id = t.object_id
                WHERE o.deleted=0
                  AND (lower(t.name)=?1 OR lower(t.name)=?2)
                  AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
                  AND o.created_at_ms < ?3
                ORDER BY o.created_at_ms DESC
                LIMIT ?4
                "#,
            )?
        } else {
            conn.prepare(
                r#"
                SELECT o.object_id, o.created_at_ms, o.actor_id, o.object_json
                FROM object_tags t
                JOIN objects o ON o.object_id = t.object_id
                WHERE o.deleted=0
                  AND (lower(t.name)=?1 OR lower(t.name)=?2)
                  AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
                ORDER BY o.created_at_ms DESC
                LIMIT ?3
                "#,
            )?
        };
        let mut rows = if let Some(cur) = cursor {
            stmt.query(params![tag, tag_hash, cur, limit])?
        } else {
            stmt.query(params![tag, tag_hash, limit])?
        };
        let mut items = Vec::<ObjectRow>::new();
        let mut last_created = None;
        while let Some(row) = rows.next()? {
            let object_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let object_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(ObjectRow {
                object_id,
                created_at_ms,
                actor_id,
                object_json,
            });
        }
        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    pub fn search_actors_by_text(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let q_like = format!("%{}%", escape_like(&q));
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\'",
                params![q_like],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let total = total as u64;
        let mut stmt = if cursor.is_some() {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' AND created_at_ms < ?2 ORDER BY created_at_ms DESC LIMIT ?3",
            )?
        } else {
            conn.prepare(
                "SELECT object_id, created_at_ms, actor_id, object_json FROM objects WHERE deleted=0 AND lower(CAST(object_json AS TEXT)) LIKE ?1 ESCAPE '\\' ORDER BY created_at_ms DESC LIMIT ?2",
            )?
        };
        let mut rows = if let Some(cur) = cursor {
            stmt.query(params![q_like, cur, limit])?
        } else {
            stmt.query(params![q_like, limit])?
        };
        let mut items = Vec::<ObjectRow>::new();
        let mut last_created = None;
        while let Some(row) = rows.next()? {
            let object_id: String = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            let actor_id: Option<String> = row.get(2)?;
            let object_json: Vec<u8> = row.get(3)?;
            last_created = Some(created_at_ms);
            items.push(ObjectRow {
                object_id,
                created_at_ms,
                actor_id,
                object_json,
            });
        }
        let next = if items.len() as i64 == limit {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage { total, items, next })
    }

    /// Profile history must not depend on the first page of a busy timeline.
    /// This is used only by the authenticated local UI.
    pub fn list_actor_activities(
        &self,
        actor: &str,
        own: bool,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<Vec<u8>>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT activity_json FROM (
                SELECT activity_id, created_at_ms, activity_json FROM inbox_items
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT activity_id, created_at_ms, activity_json FROM federated_feed
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT activity_id, created_at_ms, activity_json FROM global_feed
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT id AS activity_id, created_at_ms, activity_json FROM outbox_items
                WHERE ?2
            ) ORDER BY created_at_ms DESC, activity_id DESC LIMIT ?3 OFFSET ?4",
        )?;
        let rows = stmt.query_map(params![actor, own, limit.clamp(1, 200), offset], |r| {
            r.get(0)
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_suggested_actor_ids(&self, exclude: &[String], limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.min(20).max(1) as i64;
        let mut sql = String::from(
            "SELECT actor_id, COUNT(*) AS c FROM federated_feed \
             WHERE actor_id IS NOT NULL AND actor_id != '' \
             AND NOT EXISTS (SELECT 1 FROM following f \
                 WHERE rtrim(f.actor_id, '/') = rtrim(federated_feed.actor_id, '/'))",
        );
        if !exclude.is_empty() {
            sql.push_str(" AND actor_id NOT IN (");
            for i in 0..exclude.len() {
                if i > 0 {
                    sql.push(',');
                }
                sql.push_str(&format!("?{}", i + 1));
            }
            sql.push(')');
        }
        sql.push_str(&format!(
            " GROUP BY actor_id ORDER BY c DESC, actor_id ASC LIMIT ?{}",
            exclude.len() + 1
        ));
        let mut stmt = conn.prepare(&sql)?;
        let mut params_vec: Vec<&dyn rusqlite::ToSql> = Vec::new();
        for id in exclude {
            params_vec.push(id);
        }
        let limit_ref = &limit;
        params_vec.push(limit_ref);
        let rows = stmt.query_map(params_vec.as_slice(), |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_trending_hashtags(&self, limit: u32) -> Result<Vec<(String, u64)>> {
        let conn = self.connect()?;
        let limit = limit.min(50).max(1) as i64;
        let mut stmt = conn.prepare(
            r#"
            SELECT t.name, COUNT(*)
            FROM object_tags t
            JOIN objects o ON o.object_id = t.object_id
            WHERE o.deleted=0
              AND t.name != ''
              AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
            GROUP BY t.name
            ORDER BY COUNT(*) DESC
            LIMIT ?1
            "#,
        )?;
        let mut rows = stmt.query(params![limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let count = count as u64;
            out.push((name, count));
        }
        Ok(out)
    }

    pub fn search_hashtags(&self, q: &str, limit: u32) -> Result<Vec<(String, u64)>> {
        let q = q.trim().trim_start_matches('#').to_lowercase();
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let q_like = if q.is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", escape_like(&q))
        };
        let mut stmt = conn.prepare(
            r#"
            SELECT t.name, COUNT(*)
            FROM object_tags t
            JOIN objects o ON o.object_id = t.object_id
            WHERE o.deleted=0
              AND t.name != ''
              AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
              AND lower(t.name) LIKE ?1 ESCAPE '\'
            GROUP BY t.name
            ORDER BY COUNT(*) DESC
            LIMIT ?2
            "#,
        )?;
        let mut rows = stmt.query(params![q_like, limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let count = count as u64;
            out.push((name, count));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod hashtag_tests {
    use super::*;

    #[test]
    fn search_and_trending_hashtags_read_object_tags() {
        let path = std::env::temp_dir().join(format!(
            "fedi3_hashtag_test_{}_{}.db",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).expect("open db");
        {
            let conn = db.connect().expect("connect");
            let note_json: Vec<u8> =
                r##"{"type":"Note","id":"https://fedi3.test/notes/1","content":"#fedi3"}"##
                    .as_bytes()
                    .to_vec();
            for id in ["obj-1", "obj-2"] {
                conn.execute(
                    "INSERT INTO objects(object_id,created_at_ms,updated_at_ms,deleted,object_json) VALUES (?1,?2,?2,0,?3)",
                    params![id, 1i64, note_json.clone()],
                )
                .expect("insert object");
            }
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["obj-1", "fedi3", "https://fedi3.test/tags/fedi3"],
            )
            .expect("insert tag 1");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["obj-2", "fedi3", "https://fedi3.test/tags/fedi3"],
            )
            .expect("insert tag 2");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params![
                    "obj-1",
                    "activitypub",
                    "https://fedi3.test/tags/activitypub"
                ],
            )
            .expect("insert tag 3");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["missing-object", "orphan", "https://fedi3.test/tags/orphan"],
            )
            .expect("insert orphan tag");
        }
        let search = db.search_hashtags("fedi3", 10).expect("search");
        assert_eq!(search, vec![("fedi3".to_string(), 2)]);
        let trending = db.list_trending_hashtags(10).expect("trending");
        assert_eq!(trending.first(), Some(&("fedi3".to_string(), 2)));
        assert!(!trending.iter().any(|(name, _)| name == "orphan"));
        let notes = db.search_notes_by_tag("fedi3", 10, None).expect("notes");
        assert_eq!(notes.total, 2);
        assert_eq!(notes.items.len(), 2);
        {
            let conn = db.connect().expect("connect");
            for (id, actor) in [
                ("fed-1", "https://a.test/users/a"),
                ("fed-2", "https://a.test/users/b"),
                ("fed-3", "https://a.test/users/b"),
            ] {
                conn.execute(
                    "INSERT INTO federated_feed(activity_id,created_at_ms,actor_id,size_bytes,last_access_ms,activity_json) VALUES (?1,1,?2,2,1,?3)",
                    params![id, actor, b"{}".to_vec()],
                )
                .expect("insert federated feed");
            }
        }
        let suggested = db
            .list_suggested_actor_ids(&["https://a.test/users/a".to_string()], 10)
            .expect("suggested");
        assert_eq!(suggested, vec!["https://a.test/users/b".to_string()]);
        // Pending follows must disappear from suggestions too, including URL
        // variants with a trailing slash, without relying on a capped caller list.
        db.connect()
            .unwrap()
            .execute(
                "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,0,1)",
                params!["https://a.test/users/b/"],
            )
            .unwrap();
        assert!(db
            .list_suggested_actor_ids(&["https://a.test/users/a".to_string()], 10)
            .unwrap()
            .is_empty());
        let history = db
            .list_actor_activities("https://a.test/users/b/", false, 0, 200)
            .unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(
            db.list_actor_activities("https://a.test/users/b", false, 1, 200)
                .unwrap()
                .len(),
            1
        );
        assert!(db
            .list_actor_activities("https://unknown.test/u", false, 0, 200)
            .unwrap()
            .is_empty());

        let _ = std::fs::remove_file(&path);
    }
}

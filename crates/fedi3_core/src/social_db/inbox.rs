/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Received activities, duplicates and quotas.
use super::*;

impl SocialDb {
    pub fn mark_inbox_seen(&self, activity_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO inbox_seen(activity_id, seen_at_ms) VALUES (?1, ?2)",
            params![activity_id, now_ms()],
        )?;
        Ok(inserted == 1)
    }

    /// Claim and store one synchronized activity atomically. A failed feed write
    /// must not leave a dedup marker that causes a permanent skip on retry.
    pub(crate) fn store_synced_activity(
        &self,
        id: &str,
        actor: &str,
        ty: Option<&str>,
        bytes: &[u8],
    ) -> Result<bool> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let now = now_ms();
        let claimed = tx.execute(
            "INSERT OR IGNORE INTO inbox_seen(activity_id, seen_at_ms) VALUES(?1, ?2)",
            params![id, now],
        )?;
        if claimed == 0 {
            return Ok(false);
        }
        tx.execute("INSERT OR REPLACE INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json) VALUES(?1, ?2, ?3, ?4, ?5)", params![id, now, actor, ty, bytes])?;
        let parsed = serde_json::from_slice::<serde_json::Value>(bytes).ok();
        let object_id = parsed.as_ref().and_then(activity_object_ref_id);
        let insert_feed = match ty {
            Some("Create") => match object_id.as_deref() {
                Some(obj_id) => !feed_has_create_for_object_conn(&tx, obj_id).unwrap_or(false),
                None => true,
            },
            Some("Announce") => true,
            _ => false,
        };
        if insert_feed {
            tx.execute("INSERT OR IGNORE INTO federated_feed(activity_id, created_at_ms, actor_id, size_bytes, last_access_ms, activity_json) VALUES(?1, ?2, ?3, ?4, ?2, ?5)", params![id, now, actor, bytes.len() as i64, bytes])?;
        }
        tx.commit()?;
        Ok(true)
    }

    /// Check whether an activity was already processed, without inserting the marker.
    pub fn has_inbox_seen(&self, activity_id: &str) -> Result<bool> {
        let conn = self.connect()?;
        let exists: Option<String> = conn
            .query_row(
                "SELECT activity_id FROM inbox_seen WHERE activity_id=?1",
                params![activity_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    /// Remove a dedup marker (used when processing failed so the sender can retry).
    pub fn forget_inbox_seen(&self, activity_id: &str) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "DELETE FROM inbox_seen WHERE activity_id=?1",
            params![activity_id],
        )?;
        Ok(())
    }

    pub fn store_inbox_activity(
        &self,
        activity_id: &str,
        actor_id: Option<&str>,
        ty: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT OR REPLACE INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![activity_id, now_ms(), actor_id, ty, activity_json],
        )?;
        Ok(())
    }

    /// Activities that can be notifications, the newest first. Of the posts, only the
    /// ones that answer somebody or name `username`: in a busy feed the others would
    /// fill every page.
    pub fn list_inbox_notifications(
        &self,
        username: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<(Vec<u8>, i64)>> {
        let limit = limit.min(200);
        let conn = self.connect()?;
        let before = cursor.unwrap_or(i64::MAX);
        let mut stmt = conn.prepare(
            r#"
            SELECT activity_json, created_at_ms
            FROM inbox_items
            WHERE created_at_ms < ?1
              AND type IN ('Follow','Accept','Reject','Announce','Like','EmojiReact','Create')
              AND CASE
                WHEN type<>'Create' THEN 1
                WHEN NOT json_valid(CAST(activity_json AS TEXT)) THEN 0
                ELSE json_type(CAST(activity_json AS TEXT), '$.object') IS NOT 'object'
                  OR json_extract(CAST(activity_json AS TEXT), '$.object.inReplyTo') IS NOT NULL
                  OR instr(CAST(activity_json AS TEXT), ?3)>0
              END
            ORDER BY created_at_ms DESC
            LIMIT ?2
            "#,
        )?;
        let rows = stmt.query_map(params![before, limit, username], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?))
        })?;
        let items = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let next = items.last().map(|(_, ts)| ts.to_string());
        Ok(CollectionPage {
            total: 0,
            items,
            next,
        })
    }

    pub fn store_inbox_activity_at(
        &self,
        activity_id: &str,
        created_at_ms: i64,
        actor_id: Option<&str>,
        ty: Option<&str>,
        activity_json: Vec<u8>,
    ) -> Result<()> {
        let conn = self.connect()?;
        conn.execute(
            "INSERT INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json) VALUES (?1, ?2, ?3, ?4, ?5)\n             ON CONFLICT(activity_id) DO UPDATE SET\n               activity_json=excluded.activity_json,\n               actor_id=COALESCE(excluded.actor_id, inbox_items.actor_id),\n               type=COALESCE(excluded.type, inbox_items.type),\n               created_at_ms=(CASE WHEN excluded.created_at_ms < inbox_items.created_at_ms THEN excluded.created_at_ms ELSE inbox_items.created_at_ms END)",
            params![activity_id, created_at_ms, actor_id, ty, activity_json],
        )?;
        Ok(())
    }

    pub fn list_inbox_since_with_ts(
        &self,
        since_ms: i64,
        limit: u32,
    ) -> Result<(Vec<(Vec<u8>, i64)>, i64)> {
        let conn = self.connect()?;
        let limit = limit.max(1).min(500) as i64;
        let mut stmt = conn.prepare(
            "SELECT activity_json, created_at_ms FROM inbox_items WHERE created_at_ms > ?1 ORDER BY created_at_ms ASC LIMIT ?2",
        )?;
        let mut rows = stmt.query(params![since_ms, limit])?;
        let mut items: Vec<(Vec<u8>, i64)> = Vec::new();
        let mut latest: i64 = since_ms;
        while let Some(row) = rows.next()? {
            let json: Vec<u8> = row.get(0)?;
            let created_at_ms: i64 = row.get(1)?;
            if created_at_ms > latest {
                latest = created_at_ms;
            }
            items.push((json, created_at_ms));
        }
        Ok((items, latest))
    }

    /// Persistent quota window (best-effort anti-abuse).
    /// Returns `Ok(true)` if allowed and the counter was incremented.
    pub fn bump_inbox_quota(
        &self,
        quota_key: &str,
        window_ms: i64,
        max_reqs: u32,
        max_bytes: u64,
        add_bytes: u64,
    ) -> Result<bool> {
        let quota_key = quota_key.trim();
        if quota_key.is_empty() || window_ms <= 0 {
            return Ok(true);
        }
        let max_reqs = max_reqs.max(1);
        let max_bytes = max_bytes.max(1024);
        let now = now_ms();

        let mut conn = self.connect()?;
        let tx = conn.transaction()?;

        let row: Option<(i64, u32, u64)> = tx
            .query_row(
                "SELECT window_start_ms, reqs, bytes FROM inbox_quota WHERE quota_key=?1",
                params![quota_key],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, i64>(1)? as u32,
                        r.get::<_, i64>(2)? as u64,
                    ))
                },
            )
            .optional()?;

        let (mut start_ms, mut reqs, mut bytes) = match row {
            Some((s, r, b)) => (s, r, b),
            None => (now, 0, 0),
        };

        if now.saturating_sub(start_ms) >= window_ms {
            start_ms = now;
            reqs = 0;
            bytes = 0;
        }

        if reqs.saturating_add(1) > max_reqs || bytes.saturating_add(add_bytes) > max_bytes {
            return Ok(false);
        }

        reqs = reqs.saturating_add(1);
        bytes = bytes.saturating_add(add_bytes);

        tx.execute(
            r#"
            INSERT INTO inbox_quota(quota_key, window_start_ms, reqs, bytes, updated_at_ms)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(quota_key) DO UPDATE SET
              window_start_ms=excluded.window_start_ms,
              reqs=excluded.reqs,
              bytes=excluded.bytes,
              updated_at_ms=excluded.updated_at_ms
            "#,
            params![quota_key, start_ms, reqs as i64, bytes as i64, now],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn get_inbox_actor(&self, activity_id: &str) -> Result<Option<String>> {
        let conn = self.connect()?;
        let actor = conn
            .query_row(
                "SELECT actor_id FROM inbox_items WHERE activity_id=?1",
                params![activity_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?;
        Ok(actor.flatten())
    }

    pub fn get_inbox(&self, activity_id: &str) -> Result<Option<Vec<u8>>> {
        let conn = self.connect()?;
        conn.query_row(
            "SELECT activity_json FROM inbox_items WHERE activity_id=?1",
            params![activity_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }
}

#[cfg(test)]
mod inbox_claim_tests {
    use super::*;
    #[test]
    fn public_profile_outbox_filters_before_pagination() {
        let dir = crate::test_support::TempDir::new("profile-outbox-page");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        db.store_outbox_at(
            "hello",
            1,
            br#"{"id":"hello","type":"Create","object":{"type":"Note","content":"Ciao mondo!"}}"#
                .to_vec(),
        )
        .unwrap();
        for i in 2..40 {
            db.store_outbox_at(&format!("follow-{i}"), i, br#"{"type":"Follow"}"#.to_vec())
                .unwrap();
        }
        let page = db
            .list_profile_outbox_visible(20, None, None, false)
            .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items.len(), 1);
        assert!(page.next.is_none());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&page.items[0]).unwrap()["id"],
            "hello"
        );
        // Device and other activity consumers retain the full outbox view.
        assert_eq!(
            db.list_outbox_visible(20, None, None, false).unwrap().total,
            39
        );
    }

    #[test]
    fn visual_feed_filters_before_pagination_and_keeps_equal_timestamps() {
        let dir = crate::test_support::TempDir::new("visual-feed");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let now = now_ms();
        let day = 86_400_000;
        let recent = "2999-01-01T00:00:00Z";
        for (id, ts, kind, published) in [
            ("reel-a", now - 10, "reel", recent),
            ("reel-b", now - 10, "reel", recent),
            // Published more than a day ago, but received only now.
            ("late-reel", now - 5, "reel", "2000-01-01T00:00:00Z"),
            ("old-reel", now - day - 1, "reel", recent),
            ("story", now - 7, "story", recent),
            ("expired-story", now - 6, "story", recent),
            ("plain", now, "", recent),
        ] {
            let activity = serde_json::json!({
                "id": id, "type": "Create",
                "object": {"id": format!("object-{id}"), "type":"Note", "fedi3MediaKind":kind,
                    "published": published,
                    "expiresAt": if id == "expired-story" {"2000-01-01T00:00:00Z"} else {"2999-01-01T00:00:00Z"}}
            });
            db.store_outbox_at(id, ts, serde_json::to_vec(&activity).unwrap())
                .unwrap();
        }
        let first = db.list_visual_feed("reel", 1, None).unwrap();
        assert_eq!(first.items[0].activity_id, "reel-b");
        let (ts, id) = first.next.as_deref().unwrap().split_once(':').unwrap();
        let second = db
            .list_visual_feed("reel", 1, Some((ts.parse().unwrap(), id)))
            .unwrap();
        assert_eq!(second.items[0].activity_id, "reel-a");
        assert!(second.next.is_none());
        assert_eq!(
            db.list_visual_feed("story", 10, None).unwrap().items.len(),
            1
        );
    }

    #[test]
    fn boosts_of_activities_are_forgotten_once() {
        let dir = crate::test_support::TempDir::new("boosts-of-activities");
        let path = dir.path().join("social.db");
        let db = SocialDb::open(&path).unwrap();
        let group = "https://lemmy.test/c/news";
        for (id, object) in [
            ("broken", "https://lemmy.test/activities/create/1"),
            ("post", "https://lemmy.test/post/1"),
        ] {
            let boost = serde_json::json!({"type": "Announce", "actor": group, "object": object});
            let bytes = serde_json::to_vec(&boost).unwrap();
            db.store_inbox_activity(id, Some(group), Some("Announce"), bytes.clone())
                .unwrap();
            db.insert_federated_feed_item(id, Some(group), bytes)
                .unwrap();
            db.upsert_reaction_with_content(id, "Announce", group, object, None)
                .unwrap();
        }
        db.connect()
            .unwrap()
            .execute(
                "DELETE FROM local_meta WHERE key='boosts_of_activities_v1'",
                [],
            )
            .unwrap();
        drop(db);
        let db = SocialDb::open(&path).unwrap();
        let conn = db.connect().unwrap();
        for (table, column) in [
            ("inbox_items", "activity_id"),
            ("federated_feed", "activity_id"),
            ("reactions", "reaction_id"),
        ] {
            let left: String = conn
                .query_row(
                    &format!("SELECT group_concat({column}) FROM {table}"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(left, "post", "{table}");
        }
    }

    #[test]
    fn profile_history_survives_reopen_and_does_not_depend_on_feed_head() {
        let dir = crate::test_support::TempDir::new("profile-history");
        let path = dir.path().join("social.db");
        let db = SocialDb::open(&path).unwrap();
        let conn = db.connect().unwrap();
        for i in 0..230 {
            conn.execute(
                "INSERT INTO federated_feed(activity_id,created_at_ms,actor_id,size_bytes,last_access_ms,activity_json) VALUES (?1,?2,?3,2,1,?4)",
                params![format!("post-{i}"), i, "https://remote.test/alice", format!("{{\"id\":{i}}}").into_bytes()],
            ).unwrap();
        }
        conn.execute(
            "INSERT INTO outbox_items(id,created_at_ms,activity_json) VALUES ('own',999,?1)",
            params![b"{}".to_vec()],
        )
        .unwrap();
        drop(conn);
        drop(db);
        let db = SocialDb::open(&path).unwrap();
        let first = db
            .list_actor_activities("https://remote.test/alice", false, 0, 200)
            .unwrap();
        let older = db
            .list_actor_activities("https://remote.test/alice", false, 200, 200)
            .unwrap();
        assert_eq!(first.len(), 200);
        assert_eq!(older.len(), 30);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&older[29]).unwrap()["id"],
            0
        );
        assert!(db
            .list_actor_activities("https://remote.test/bob", false, 0, 200)
            .unwrap()
            .is_empty());
        assert_eq!(
            db.list_actor_activities("https://local.test/me", true, 0, 200)
                .unwrap(),
            vec![b"{}".to_vec()]
        );
    }

    #[test]
    fn sync_storage_failure_rolls_back_claim_and_allows_retry() {
        let dir = crate::test_support::TempDir::new("sync-rollback");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let conn = db.connect().unwrap();
        conn.execute_batch("CREATE TRIGGER fail_feed BEFORE INSERT ON federated_feed BEGIN SELECT RAISE(ABORT, 'simulated storage failure'); END;").unwrap();
        assert!(db
            .store_synced_activity("one", "https://remote.test/alice", Some("Create"), b"{}")
            .is_err());
        assert!(!db.has_inbox_seen("one").unwrap());
        assert!(db.get_inbox("one").unwrap().is_none());
        conn.execute_batch("DROP TRIGGER fail_feed;").unwrap();
        assert!(db
            .store_synced_activity("one", "https://remote.test/alice", Some("Create"), b"{}")
            .unwrap());
        assert!(!db
            .store_synced_activity("one", "https://remote.test/alice", Some("Create"), b"{}")
            .unwrap());
        assert!(db.get_inbox("one").unwrap().is_some());
    }
    #[test]
    fn concurrent_duplicate_claim_has_exactly_one_winner() {
        let dir = crate::test_support::TempDir::new("inbox-claim");
        let db = std::sync::Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap());
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
        let tasks: Vec<_> = (0..16)
            .map(|_| {
                let db = db.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    db.mark_inbox_seen("https://remote.test/activities/one")
                        .unwrap()
                })
            })
            .collect();
        let winners = tasks
            .into_iter()
            .map(|task| task.join().unwrap())
            .filter(|claimed| *claimed)
            .count();
        assert_eq!(winners, 1);
    }
}

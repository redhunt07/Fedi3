/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Tells [`crate::account_sync::capture`] whether the account has anything new.
//!
//! Capture compares every row of the account with its last recorded revision,
//! and the sync loop asks for it every few seconds. SQLite triggers leave a mark
//! when one of those rows changes, whichever part of the app wrote it, so an idle
//! account costs one lookup. The mark is cleared in the transaction that records
//! the changes, so an interrupted capture is repeated.

use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use rusqlite::Connection;

use crate::account_sync::{columns, replicated_tables, row_filter, ACCESS_TIME};

const MARK: &str = "INSERT INTO account_capture_pending(id) \
    SELECT 1 WHERE NOT EXISTS(SELECT 1 FROM account_capture_pending)";

/// Settings that decide which rows belong to the account and how they are recorded.
fn is_capture_setting(row: &str) -> String {
    format!(
        "({row}.key IN ('account_replica_key_salt','account_profile_config','account_initial_pull') \
         OR substr({row}.key,1,12)='owned_actor:')"
    )
}

/// `AFTER INSERT/UPDATE/DELETE` triggers of one table. `filter` receives the row alias.
fn table_triggers(
    table: &str,
    watched_columns: &[String],
    filter: impl Fn(&str) -> Option<String>,
) -> String {
    let columns = watched_columns
        .iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(",");
    let trigger = |event: &str, action: &str, rows: &[&str]| {
        let when = rows
            .iter()
            .map(|row| filter(row))
            .collect::<Option<Vec<_>>>()
            .map(|conditions| format!("WHEN {}", conditions.join(" OR ")))
            .unwrap_or_default();
        format!(
            "DROP TRIGGER IF EXISTS account_capture_{table}_{event};\n\
             CREATE TRIGGER account_capture_{table}_{event} AFTER {action} ON {table} {when}\n\
             BEGIN {MARK}; END;\n"
        )
    };
    [
        trigger("insert", "INSERT", &["NEW"]),
        trigger("update", &format!("UPDATE OF {columns}"), &["OLD", "NEW"]),
        trigger("delete", "DELETE", &["OLD"]),
    ]
    .concat()
}

/// Creates the triggers again on every start, so that they match the current columns.
fn install(conn: &Connection) -> Result<()> {
    let mut sql = String::from(
        "CREATE TABLE IF NOT EXISTS account_capture_pending(id INTEGER PRIMARY KEY);\n",
    );
    for table in replicated_tables() {
        // Reading a post is not a change: see `ACCESS_TIME`.
        let watched = columns(conn, table)?
            .0
            .into_iter()
            .filter(|c| c != ACCESS_TIME)
            .collect::<Vec<_>>();
        sql += &table_triggers(table, &watched, |row| row_filter(table, row));
    }
    sql += &table_triggers("account_profile", &["data".into()], |_| None);
    // Another device's changes. An upload touches only `dirty` and does not count.
    sql += &table_triggers(
        "account_replica",
        &["deleted".into(), "data".into()],
        |_| None,
    );
    // Before the insert, because the sync loop rewrites the same values and
    // `INSERT OR REPLACE` does not expose the old row.
    sql += &format!(
        "DROP TRIGGER IF EXISTS account_capture_settings;\n\
         CREATE TRIGGER account_capture_settings BEFORE INSERT ON local_meta\n\
         WHEN {} AND NOT EXISTS(SELECT 1 FROM local_meta WHERE key=NEW.key AND value=NEW.value)\n\
         BEGIN {MARK}; END;\n\
         DROP TRIGGER IF EXISTS account_capture_settings_delete;\n\
         CREATE TRIGGER account_capture_settings_delete AFTER DELETE ON local_meta WHEN {}\n\
         BEGIN {MARK}; END;\n",
        is_capture_setting("NEW"),
        is_capture_setting("OLD"),
    );
    conn.execute_batch(&sql)?;
    Ok(())
}

/// Whether this process already installed the triggers and compared every row once.
#[derive(Default)]
pub(crate) struct CaptureState {
    ready: AtomicBool,
}

impl CaptureState {
    /// Must be called inside the capture transaction.
    pub(crate) fn is_needed(&self, tx: &Connection) -> Result<bool> {
        if !self.ready.load(Ordering::Acquire) {
            install(tx)?;
            return Ok(true);
        }
        Ok(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM account_capture_pending)",
            [],
            |r| r.get(0),
        )?)
    }

    pub(crate) fn clear(&self, tx: &Connection) -> Result<()> {
        tx.execute("DELETE FROM account_capture_pending", [])?;
        Ok(())
    }

    /// Must be called once the capture transaction is committed.
    pub(crate) fn completed(&self) {
        self.ready.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use crate::account_sync::{capture, records};
    use crate::social_db::SocialDb;

    const ME: &str = "https://me.example/users/alice";

    fn db(name: &str) -> (crate::test_support::TempDir, SocialDb) {
        let dir = crate::test_support::TempDir::new(name);
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        db.set_local_meta(&format!("owned_actor:{ME}"), "1")
            .unwrap();
        db.set_local_meta("account_initial_pull", "1").unwrap();
        capture(&db).unwrap();
        (dir, db)
    }

    fn run(db: &SocialDb, sql: &str) {
        db.connect().unwrap().execute(sql, []).unwrap();
    }

    fn pending(db: &SocialDb) -> bool {
        db.connect()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM account_capture_pending)",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn insert_object(db: &SocialDb, id: &str, actor: &str) {
        run(
            db,
            &format!("INSERT INTO objects(object_id,created_at_ms,updated_at_ms,deleted,object_json,actor_id,size_bytes,last_access_ms) VALUES('{id}',1,1,0,CAST('{{}}' AS BLOB),'{actor}',2,1)"),
        );
    }

    #[test]
    fn every_account_change_is_noticed_and_recorded_once() {
        let (_dir, db) = db("capture-changes");
        assert!(!pending(&db));
        insert_object(&db, "mine", ME);
        for (sql, kind) in [
            ("UPDATE objects SET deleted=1 WHERE object_id='mine'", "objects"),
            ("INSERT INTO outbox_items(id,created_at_ms,activity_json) VALUES('a',1,CAST('{}' AS BLOB))", "outbox_items"),
            ("UPDATE outbox_items SET visibility='direct'", "outbox_items"),
            ("DELETE FROM outbox_items", "outbox_items"),
            ("INSERT INTO following VALUES('https://one.example/actor',1,1)", "following"),
            ("INSERT INTO object_tags(object_id,tag_type,name) VALUES('mine','Hashtag','cats')", "object_tags"),
            ("INSERT INTO object_views VALUES('mine','https://one.example/actor',1)", "object_views"),
            ("INSERT INTO account_profile VALUES(1,'{\"display_name\":\"Alice\"}')", "profile"),
            ("DELETE FROM objects WHERE object_id='mine'", "objects"),
        ] {
            capture(&db).unwrap();
            assert!(!pending(&db), "mark not cleared before {sql}");
            let before = records(&db, false, 0).unwrap();
            run(&db, sql);
            assert!(pending(&db), "missed: {sql}");
            capture(&db).unwrap();
            let changed = records(&db, false, 0)
                .unwrap()
                .into_iter()
                .filter(|r| {
                    !before.iter().any(|b| {
                        (&b.kind, &b.key, b.clock) == (&r.kind, &r.key, r.clock)
                    })
                })
                .map(|r| r.kind)
                .collect::<Vec<_>>();
            assert!(changed.iter().any(|k| k == kind), "{sql}: {changed:?}");
        }
    }

    #[test]
    fn unrelated_writes_do_not_cause_a_comparison() {
        let (_dir, db) = db("capture-idle");
        insert_object(&db, "mine", ME);
        capture(&db).unwrap();
        insert_object(&db, "theirs", "https://other.example/users/bob");
        run(
            &db,
            "INSERT INTO object_tags(object_id,tag_type,name) VALUES('theirs','Hashtag','dogs')",
        );
        run(&db, "UPDATE objects SET last_access_ms=99");
        run(&db, "DELETE FROM objects WHERE object_id='theirs'");
        run(&db, "UPDATE account_replica SET dirty=0");
        db.set_local_meta("account_initial_pull", "1").unwrap();
        db.set_local_meta("account_sync_last_ok", "123").unwrap();
        assert!(!pending(&db));
        // A new identity of the account can own rows that are already stored.
        db.set_local_meta("owned_actor:https://other.example/users/bob", "1")
            .unwrap();
        assert!(pending(&db));
    }

    #[test]
    fn changes_made_while_the_app_was_closed_are_recorded_at_start() {
        let (dir, db) = db("capture-restart");
        run(&db, "DROP TRIGGER account_capture_following_insert");
        run(
            &db,
            "INSERT INTO following VALUES('https://one.example/actor',1,1)",
        );
        assert!(!pending(&db));
        drop(db);
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        capture(&db).unwrap();
        assert!(records(&db, false, 0)
            .unwrap()
            .iter()
            .any(|r| r.kind == "following"));
        run(&db, "DELETE FROM following");
        assert!(pending(&db));
    }
}

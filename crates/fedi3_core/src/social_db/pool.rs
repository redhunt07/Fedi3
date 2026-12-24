/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reused database connections.
use super::*;

/// Idle connections kept for reuse; enough for the HTTP handlers and sync workers that run at
/// the same time without holding descriptors for a burst that has passed.
pub(super) const POOL_MAX_IDLE: usize = 4;

#[derive(Default)]
pub(super) struct ConnPool {
    pub(super) idle: std::sync::Mutex<Vec<Connection>>,
}

impl ConnPool {
    pub(super) fn take(&self) -> Option<Connection> {
        self.idle.lock().ok().and_then(|mut idle| idle.pop())
    }

    pub(super) fn put(&self, conn: Connection) {
        // A connection left inside a transaction (an early return or a panic) must not leak that
        // state to the next borrower; drop it instead and let SQLite roll back.
        if !conn.is_autocommit() {
            return;
        }
        if let Ok(mut idle) = self.idle.lock() {
            if idle.len() < POOL_MAX_IDLE {
                idle.push(conn);
            }
        }
    }
}

/// A pooled SQLite connection that returns to its pool when dropped.
pub(crate) struct PooledConnection {
    pub(super) conn: Option<Connection>,
    pub(super) pool: std::sync::Arc<ConnPool>,
}

impl std::ops::Deref for PooledConnection {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn
            .as_ref()
            .expect("pooled connection present until drop")
    }
}

impl std::ops::DerefMut for PooledConnection {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn
            .as_mut()
            .expect("pooled connection present until drop")
    }
}

impl Drop for PooledConnection {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            self.pool.put(conn);
        }
    }
}

pub(super) fn open_pooled(path: &Path) -> Result<Connection> {
    let mut conn =
        Connection::open(path).with_context(|| format!("open db: {}", path.display()))?;
    // SQLITE_BUSY is expected under concurrent writers; wait instead of failing immediately.
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    // A transaction that reads before it writes fails at once, without waiting, when another
    // connection wrote in between. Taking the write lock at the start makes it wait.
    conn.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
    Ok(conn)
}

pub(super) fn open_with_pragmas(path: &Path) -> Result<Connection> {
    let conn = open_pooled(path)?;
    // H-19: SQLite creates the database with the process umask (usually 0644). Restrict it to
    // the owner as soon as the file exists; WAL/SHM siblings are handled by
    // `secure_db_permissions` after the journal mode is enabled.
    secure_db_permissions(path);
    Ok(conn)
}

/// H-19: restrict the database and its SQLite journal siblings to owner read/write (0600).
#[cfg(unix)]
pub(super) fn secure_db_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let base = path.to_string_lossy();
    for candidate in [
        base.to_string(),
        format!("{base}-wal"),
        format!("{base}-shm"),
        format!("{base}-journal"),
    ] {
        let p = Path::new(&candidate);
        if p.exists() {
            let perms = std::fs::Permissions::from_mode(0o600);
            if let Err(e) = std::fs::set_permissions(p, perms) {
                tracing::warn!(path=%candidate, "cannot set db permissions: {e}");
            }
        }
    }
}

#[cfg(not(unix))]
pub(super) fn secure_db_permissions(_path: &Path) {}

#[cfg(test)]
mod pool_tests {
    use super::*;

    #[test]
    fn connections_are_reused_and_bounded() {
        let dir = crate::test_support::TempDir::new("pool-reuse");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        {
            let held: Vec<_> = (0..POOL_MAX_IDLE + 2)
                .map(|_| db.connect().unwrap())
                .collect();
            assert_eq!(held.len(), POOL_MAX_IDLE + 2);
        }
        assert_eq!(db.pool.idle.lock().unwrap().len(), POOL_MAX_IDLE);
        let conn = db.connect().unwrap();
        conn.query_row("SELECT 1", [], |_| Ok(())).unwrap();
        assert_eq!(db.pool.idle.lock().unwrap().len(), POOL_MAX_IDLE - 1);
    }

    #[test]
    fn presence_of_an_account_is_the_strongest_of_its_devices() {
        let dir = crate::test_support::TempDir::new("presence");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let status = |db: &SocialDb| db.list_actor_presence().unwrap()[0].1.clone();
        let bob = "https://peer.example/users/bob";
        db.upsert_actor_presence(bob, "pc", "online").unwrap();
        db.upsert_actor_presence(bob, "phone", "afk").unwrap();
        assert_eq!(status(&db), "online");
        db.upsert_actor_presence(bob, "phone", "busy").unwrap();
        db.upsert_actor_presence(bob, "pc", "online").unwrap();
        assert_eq!(status(&db), "busy");
        db.upsert_actor_presence(bob, "phone", "afk").unwrap();
        db.upsert_actor_presence(bob, "pc", "offline").unwrap();
        assert_eq!(status(&db), "afk");
        // A device that vanished without a word stops counting.
        db.upsert_actor_presence(bob, "phone", "busy").unwrap();
        db.connect()
            .unwrap()
            .execute(
                "UPDATE actor_device_presence SET updated_at_ms=updated_at_ms-?1 WHERE device='phone'",
                [PRESENCE_TTL_MS + 1000],
            )
            .unwrap();
        assert_eq!(status(&db), "offline");
        db.upsert_actor_presence(bob, "pc", "online").unwrap();
        db.set_actor_background(bob, "afk").unwrap();
        assert_eq!(status(&db), "afk");
        assert_eq!(db.list_actor_presence().unwrap().len(), 1);
    }

    #[test]
    fn connection_left_in_a_transaction_is_not_reused() {
        let dir = crate::test_support::TempDir::new("pool-tx");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        let idle_before = db.pool.idle.lock().unwrap().len();
        {
            let conn = db.connect().unwrap();
            conn.execute_batch("BEGIN IMMEDIATE;").unwrap();
        }
        assert_eq!(db.pool.idle.lock().unwrap().len(), idle_before - 1);
        // The dropped connection rolled back, so the write lock is free again.
        let mut conn = db.connect().unwrap();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .unwrap();
        tx.commit().unwrap();
    }

    /// An edit or a deletion of a post looks for its copies before it changes them.
    #[test]
    fn a_transaction_that_reads_first_survives_another_writer() {
        let dir = crate::test_support::TempDir::new("pool-read-first");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        db.set_local_meta("a", "1").unwrap();
        let mut conn = db.connect().unwrap();
        let tx = conn.transaction().unwrap();
        tx.query_row("SELECT count(*) FROM local_meta", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap();
        let writer = {
            let db = db.clone();
            std::thread::spawn(move || db.set_local_meta("b", "2").unwrap())
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        tx.execute("DELETE FROM local_meta WHERE key='a'", [])
            .unwrap();
        tx.commit().unwrap();
        writer.join().unwrap();
    }
}

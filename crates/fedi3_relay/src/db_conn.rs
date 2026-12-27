/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Blocking access to the PostgreSQL pool and to the open SQLite connections.
use super::*;

pub(super) struct PgConn {
    pub(super) client: deadpool_postgres::Object,
}

pub(super) struct PgTx<'a> {
    pub(super) tx: deadpool_postgres::Transaction<'a>,
}

/// Parses a statement once per connection. A statement without parameters is sent as it
/// is: some of those carry their values in the text and would fill the cache.
macro_rules! run_statement {
    ($client:expr, $method:ident, $sql:expr, $params:expr) => {
        block_on_result(async {
            if $params.is_empty() {
                return $client.$method($sql, $params).await;
            }
            let statement = $client.prepare_cached($sql).await?;
            $client.$method(&statement, $params).await
        })
    };
}

impl PgConn {
    pub(super) fn execute(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        run_statement!(self.client, execute, stmt, params)
    }

    pub(super) fn transaction(&mut self) -> Result<PgTx<'_>> {
        let tx = block_on_result(self.client.transaction())?;
        Ok(PgTx { tx })
    }

    pub(super) fn batch_execute(&mut self, stmt: &str) -> Result<()> {
        block_on_result(self.client.batch_execute(stmt))
    }

    pub(super) fn query(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        run_statement!(self.client, query, stmt, params)
    }

    #[cfg(test)]
    pub(super) fn query_one(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        run_statement!(self.client, query_one, stmt, params)
    }

    pub(super) fn query_opt(
        &mut self,
        stmt: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        run_statement!(self.client, query_opt, stmt, params)
    }
}

impl<'a> PgTx<'a> {
    pub(super) fn query(&mut self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        run_statement!(self.tx, query, sql, params)
    }

    pub(super) fn execute(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        run_statement!(self.tx, execute, stmt, params)
    }

    pub(super) fn query_one(&mut self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        run_statement!(self.tx, query_one, sql, params)
    }
    pub(super) fn query_opt(
        &mut self,
        sql: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        run_statement!(self.tx, query_opt, sql, params)
    }
    pub(super) fn commit(self) -> Result<()> {
        block_on_result(self.tx.commit())
    }
}

pub(super) fn block_on_result<F, T, E>(fut: F) -> Result<T>
where
    F: Future<Output = std::result::Result<T, E>>,
    E: std::error::Error + Send + Sync + 'static,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.block_on(fut).map_err(Into::into)
    } else {
        let rt = tokio::runtime::Runtime::new()?;
        rt.block_on(fut).map_err(Into::into)
    }
}

/// Connections kept open between statements. More of them can be open at the same time;
/// the others close after use.
const SQLITE_IDLE_CONNECTIONS: usize = 4;

/// Opening a SQLite file and reading its schema costs more than most statements.
#[derive(Clone, Default)]
pub(super) struct SqlitePool {
    idle: Arc<std::sync::Mutex<Vec<(PathBuf, Connection)>>>,
}

impl SqlitePool {
    fn idle(&self) -> std::sync::MutexGuard<'_, Vec<(PathBuf, Connection)>> {
        self.idle.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A connection that goes back to the pool when dropped.
pub(super) struct SqliteConn {
    conn: Option<Connection>,
    path: PathBuf,
    pool: SqlitePool,
}

impl std::ops::Deref for SqliteConn {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn
            .as_ref()
            .expect("connection is present until drop")
    }
}

impl std::ops::DerefMut for SqliteConn {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn
            .as_mut()
            .expect("connection is present until drop")
    }
}

impl Drop for SqliteConn {
    fn drop(&mut self) {
        // One left inside a transaction would lock the database for everybody.
        let Some(conn) = self.conn.take().filter(Connection::is_autocommit) else {
            return;
        };
        let mut idle = self.pool.idle();
        if idle.len() < SQLITE_IDLE_CONNECTIONS {
            idle.push((std::mem::take(&mut self.path), conn));
        }
    }
}

impl Db {
    pub(super) fn open_sqlite_conn(&self) -> Result<SqliteConn> {
        let reused = {
            let mut idle = self.sqlite_pool.idle();
            idle.retain(|(path, _)| *path == self.path);
            idle.pop().map(|(_, conn)| conn)
        };
        let conn = match reused {
            Some(conn) => conn,
            None => {
                let conn = Connection::open(&self.path)?;
                self.apply_pragmas(&conn)?;
                conn
            }
        };
        Ok(SqliteConn {
            conn: Some(conn),
            path: self.path.clone(),
            pool: self.sqlite_pool.clone(),
        })
    }

    fn apply_pragmas(&self, conn: &Connection) -> rusqlite::Result<()> {
        // First, so that the others wait for a busy database instead of failing.
        conn.busy_timeout(Duration::from_millis(self.db_busy_timeout_ms))?;
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.pragma_update(None, "synchronous", self.db_synchronous.as_str());
        let _ = conn.pragma_update(None, "temp_store", "MEMORY");
        // The configured size is for the whole relay, and open connections add up.
        let cache = self.db_cache_kb / SQLITE_IDLE_CONNECTIONS as i64;
        let _ = conn.pragma_update(None, "cache_size", cache);
        conn.set_prepared_statement_cache_capacity(128);
        Ok(())
    }
}

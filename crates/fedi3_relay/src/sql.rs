/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Runs one SQL statement on the configured database, SQLite or PostgreSQL.
//!
//! Statements are written once, with SQLite placeholders (`?1`), `TRUE`/`FALSE`
//! and SQL that both databases accept. SQLite stores booleans as 0 and 1, which
//! `bool` reads and writes on both. Statements that need a transaction, or that
//! really differ, use `open_sqlite_conn` and `open_pg_conn` directly.
use super::*;

/// A parameter that both databases accept.
pub(super) trait SqlValue: rusqlite::ToSql + ToSql + Sync {}
impl<T: rusqlite::ToSql + ToSql + Sync> SqlValue for T {}

/// A column that both databases can return.
pub(super) trait SqlColumn:
    rusqlite::types::FromSql + for<'a> tokio_postgres::types::FromSql<'a>
{
}
impl<T: rusqlite::types::FromSql + for<'a> tokio_postgres::types::FromSql<'a>> SqlColumn for T {}

pub(super) enum SqlRow<'a> {
    Sqlite(&'a rusqlite::Row<'a>),
    Postgres(&'a Row),
}

impl SqlRow<'_> {
    pub(super) fn get<T: SqlColumn>(&self, index: usize) -> Result<T> {
        Ok(match self {
            SqlRow::Sqlite(row) => row.get(index)?,
            SqlRow::Postgres(row) => row.try_get(index)?,
        })
    }
}

/// Rewrites the placeholders of a statement for PostgreSQL.
pub(super) fn pg(sql: &str) -> String {
    sql.replace('?', "$")
}

fn pg_args<'a>(args: &[&'a dyn SqlValue]) -> Vec<&'a (dyn ToSql + Sync)> {
    args.iter().map(|arg| *arg as &(dyn ToSql + Sync)).collect()
}

fn sqlite_args<'a>(
    args: &'a [&'a dyn SqlValue],
) -> rusqlite::ParamsFromIter<impl Iterator<Item = &'a dyn rusqlite::ToSql>> {
    rusqlite::params_from_iter(args.iter().map(|arg| *arg as &dyn rusqlite::ToSql))
}

impl Db {
    /// Returns the number of rows changed.
    pub(super) fn execute(&self, sql: &str, args: &[&dyn SqlValue]) -> Result<u64> {
        match self.driver {
            DbDriver::Sqlite => Ok(self
                .open_sqlite_conn()?
                .prepare_cached(sql)?
                .execute(sqlite_args(args))? as u64),
            DbDriver::Postgres => self.open_pg_conn()?.execute(&pg(sql), &pg_args(args)),
        }
    }

    pub(super) fn query<T>(
        &self,
        sql: &str,
        args: &[&dyn SqlValue],
        read: impl Fn(SqlRow<'_>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut out = Vec::new();
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                let mut stmt = conn.prepare_cached(sql)?;
                let mut rows = stmt.query(sqlite_args(args))?;
                while let Some(row) = rows.next()? {
                    out.push(read(SqlRow::Sqlite(row))?);
                }
            }
            DbDriver::Postgres => {
                for row in &self.open_pg_conn()?.query(&pg(sql), &pg_args(args))? {
                    out.push(read(SqlRow::Postgres(row))?);
                }
            }
        }
        Ok(out)
    }

    /// The first row, if there is one. The statement should not match more than one.
    pub(super) fn query_opt<T>(
        &self,
        sql: &str,
        args: &[&dyn SqlValue],
        read: impl Fn(SqlRow<'_>) -> Result<T>,
    ) -> Result<Option<T>> {
        Ok(self.query(sql, args, read)?.into_iter().next())
    }

    pub(super) fn query_one<T>(
        &self,
        sql: &str,
        args: &[&dyn SqlValue],
        read: impl Fn(SqlRow<'_>) -> Result<T>,
    ) -> Result<T> {
        self.query_opt(sql, args, read)?
            .ok_or_else(|| anyhow::anyhow!("query returned no rows"))
    }

    /// A `COUNT(*)` or another number that cannot be negative.
    pub(super) fn count(&self, sql: &str, args: &[&dyn SqlValue]) -> Result<u64> {
        self.query_one(sql, args, |row| Ok(row.get::<i64>(0)?.max(0) as u64))
    }

    pub(super) fn exists(&self, sql: &str, args: &[&dyn SqlValue]) -> Result<bool> {
        Ok(self.query_opt(sql, args, |_| Ok(()))?.is_some())
    }
}

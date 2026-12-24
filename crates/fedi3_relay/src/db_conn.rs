/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Blocking access to the PostgreSQL pool.
use super::*;

pub(super) struct PgConn {
    pub(super) client: deadpool_postgres::Object,
}

pub(super) struct PgTx<'a> {
    pub(super) tx: deadpool_postgres::Transaction<'a>,
}

impl PgConn {
    pub(super) fn execute(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        block_on_result(self.client.execute(stmt, params))
    }

    pub(super) fn transaction(&mut self) -> Result<PgTx<'_>> {
        let tx = block_on_result(self.client.transaction())?;
        Ok(PgTx { tx })
    }

    pub(super) fn batch_execute(&mut self, stmt: &str) -> Result<()> {
        block_on_result(self.client.batch_execute(stmt))
    }

    pub(super) fn query(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        block_on_result(self.client.query(stmt, params))
    }

    #[cfg(test)]
    pub(super) fn query_one(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        block_on_result(self.client.query_one(stmt, params))
    }

    pub(super) fn query_opt(
        &mut self,
        stmt: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        block_on_result(self.client.query_opt(stmt, params))
    }
}

impl<'a> PgTx<'a> {
    pub(super) fn query(&mut self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
        block_on_result(self.tx.query(sql, params))
    }

    pub(super) fn execute(&mut self, stmt: &str, params: &[&(dyn ToSql + Sync)]) -> Result<u64> {
        block_on_result(self.tx.execute(stmt, params))
    }

    pub(super) fn query_one(&mut self, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Row> {
        block_on_result(self.tx.query_one(sql, params))
    }
    pub(super) fn query_opt(
        &mut self,
        sql: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Option<Row>> {
        block_on_result(self.tx.query_opt(sql, params))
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

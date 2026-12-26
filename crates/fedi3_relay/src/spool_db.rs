//! Durable opaque queue storage. Delivery bookkeeping never deletes message bytes;
//! only the optional expiry of delivered requests does.
use super::*;

#[derive(Serialize)]
pub(super) struct SpoolDeliveryStats {
    pub retained: i64,
    pub pending: i64,
    pub delivered: i64,
    pub due: i64,
}

impl Db {
    pub(super) fn init_spool_delivery(&self) -> Result<()> {
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                for column in ["username TEXT NULL", "body_len INTEGER NULL"] {
                    let sql = format!("ALTER TABLE inbox_spool_delivery ADD COLUMN {column}");
                    match conn.execute(&sql, []) {
                        Err(e)
                            if !e.to_string().contains("duplicate column name")
                                && !e.to_string().contains("no such table") =>
                        {
                            return Err(e.into())
                        }
                        _ => {}
                    }
                }
                conn.execute_batch(include_str!("../sql/spool_sqlite.sql"))?
            }
            DbDriver::Postgres => self
                .open_pg_conn()?
                .batch_execute(include_str!("../sql/spool_postgres.sql"))?,
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn enqueue_spool(
        &self,
        cfg: &RelayConfig,
        username: &str,
        method: &str,
        path: &str,
        query: &str,
        headers: &[(String, String)],
        body_b64: &str,
        body_len: i64,
    ) -> Result<()> {
        anyhow::ensure!(body_len >= 0, "invalid spool body length");
        let headers_json = serde_json::to_string(headers)?;
        let now = now_ms();
        let cap = i64::try_from(cfg.spool_max_rows_per_user).unwrap_or(i64::MAX);
        let byte_cap = i64::try_from(cfg.spool_max_bytes_per_user).unwrap_or(i64::MAX);
        match self.driver {
            DbDriver::Sqlite => {
                let mut db = self.open_sqlite_conn()?;
                let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let enabled: bool = tx.query_row(
                    "SELECT disabled=0 FROM users WHERE username=?1",
                    [username],
                    |r| r.get(0),
                )?;
                anyhow::ensure!(enabled, "account disabled");
                let (count,used):(i64,i64)=tx.query_row("SELECT COUNT(*),COALESCE(SUM(body_len),0) FROM inbox_spool_delivery WHERE username=?1 AND delivered_at_ms IS NULL",[username],|r|Ok((r.get(0)?,r.get(1)?)))?;
                anyhow::ensure!(
                    cap == 0 || count < cap,
                    "pending spool row limit; originals retained"
                );
                anyhow::ensure!(
                    byte_cap == 0 || used.saturating_add(body_len) <= byte_cap,
                    "pending spool byte limit; originals retained"
                );
                tx.execute("INSERT INTO inbox_spool(username,created_at_ms,method,path,query,headers_json,body_b64,body_len) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![username,now,method,path,query,headers_json,body_b64,body_len])?;
                tx.commit()?;
            }
            DbDriver::Postgres => {
                let mut db = self.open_pg_conn()?;
                let mut tx = db.transaction()?;
                let disabled: bool = tx
                    .query_one(
                        "SELECT disabled FROM users WHERE username=$1 FOR UPDATE",
                        &[&username],
                    )?
                    .get(0);
                anyhow::ensure!(!disabled, "account disabled");
                let row=tx.query_one("SELECT COUNT(*),COALESCE(SUM(body_len),0)::bigint FROM inbox_spool_delivery WHERE username=$1 AND delivered_at_ms IS NULL",&[&username])?;
                let count: i64 = row.get(0);
                let used: i64 = row.get(1);
                anyhow::ensure!(
                    cap == 0 || count < cap,
                    "pending spool row limit; originals retained"
                );
                anyhow::ensure!(
                    byte_cap == 0 || used.saturating_add(body_len) <= byte_cap,
                    "pending spool byte limit; originals retained"
                );
                tx.execute("INSERT INTO inbox_spool(username,created_at_ms,method,path,query,headers_json,body_b64,body_len) VALUES($1,$2,$3,$4,$5,$6,$7,$8)",&[&username,&now,&method,&path,&query,&headers_json,&body_b64,&body_len])?;
                tx.commit()?;
            }
        }
        Ok(())
    }

    pub(super) fn list_spool(&self, username: &str, limit: usize) -> Result<Vec<SpoolItem>> {
        let limit = limit.clamp(1, 1000) as i64;
        self.query(
            "SELECT s.id,s.method,s.path,s.query,s.headers_json,s.body_b64,s.created_at_ms,d.attempts
             FROM inbox_spool_delivery d JOIN inbox_spool s ON s.id=d.id
             WHERE d.username=?1 AND d.delivered_at_ms IS NULL AND d.next_attempt_ms<=?2
             ORDER BY d.next_attempt_ms,d.id LIMIT ?3",
            &[&username, &now_ms(), &limit],
            |r| {
                Ok(SpoolItem {
                    id: r.get(0)?,
                    method: r.get(1)?,
                    path: r.get(2)?,
                    query: r.get(3)?,
                    headers_json: r.get(4)?,
                    body_b64: r.get(5)?,
                    created_at_ms: r.get(6)?,
                    attempts: r.get(7)?,
                })
            },
        )
    }

    pub(super) fn record_spool_attempt(
        &self,
        id: i64,
        status: Option<i64>,
        error: Option<&str>,
        next: i64,
        delivered: bool,
    ) -> Result<()> {
        let now = now_ms();
        let delivered_at = delivered.then_some(now);
        self.execute(
            "INSERT INTO inbox_spool_delivery(id,attempts,next_attempt_ms,last_attempt_ms,last_status,last_error,delivered_at_ms)
             VALUES(?1,1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET attempts=inbox_spool_delivery.attempts+1,
               next_attempt_ms=excluded.next_attempt_ms,last_attempt_ms=excluded.last_attempt_ms,
               last_status=excluded.last_status,last_error=excluded.last_error,
               delivered_at_ms=excluded.delivered_at_ms
             WHERE inbox_spool_delivery.delivered_at_ms IS NULL",
            &[&id, &next, &now, &status, &error, &delivered_at],
        )?;
        Ok(())
    }

    /// Deletes the requests delivered more than `keep_days` ago, with their preserved
    /// copy. Zero keeps everything. A request that is still waiting is never deleted,
    /// whatever its age.
    pub(super) fn cleanup_spool(&self, keep_days: u64) -> Result<u64> {
        if keep_days == 0 {
            return Ok(0);
        }
        let keep_ms = i64::try_from(keep_days)
            .unwrap_or(i64::MAX)
            .saturating_mul(86_400_000);
        let cutoff = now_ms().saturating_sub(keep_ms);
        let mut deleted = 0;
        loop {
            let ids: Vec<i64> = self.query(
                "SELECT id FROM inbox_spool_delivery
                 WHERE delivered_at_ms IS NOT NULL AND delivered_at_ms<?1
                 ORDER BY delivered_at_ms LIMIT ?2",
                &[&cutoff, &(DB_BATCH_DELETE_MAX as i64)],
                |r| r.get(0),
            )?;
            if ids.is_empty() {
                return Ok(deleted);
            }
            self.delete_spool_requests(&ids)?;
            deleted += ids.len() as u64;
        }
    }

    /// Both copies and the bookkeeping go together: the start-up restores a request that
    /// is in the ledger only, and would queue it again without its delivery row. The
    /// queue goes first, because its trigger writes the ledger.
    fn delete_spool_requests(&self, ids: &[i64]) -> Result<()> {
        let ids: Vec<String> = ids.iter().map(i64::to_string).collect();
        let statements = ["inbox_spool", "inbox_spool_ledger", "inbox_spool_delivery"]
            .map(|table| format!("DELETE FROM {table} WHERE id IN ({})", ids.join(",")));
        match self.driver {
            DbDriver::Sqlite => {
                let mut db = self.open_sqlite_conn()?;
                let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                for statement in &statements {
                    tx.execute(statement, [])?;
                }
                tx.commit()?;
            }
            DbDriver::Postgres => {
                let mut db = self.open_pg_conn()?;
                let mut tx = db.transaction()?;
                for statement in &statements {
                    tx.execute(statement, &[])?;
                }
                tx.commit()?;
            }
        }
        Ok(())
    }

    pub(super) fn spool_stats(&self, username: &str) -> Result<(u64, u64)> {
        self.query_one(
            "SELECT COUNT(*),CAST(COALESCE(SUM(body_len),0) AS BIGINT)
             FROM inbox_spool_delivery WHERE username=?1 AND delivered_at_ms IS NULL",
            &[&username],
            |r| {
                let (rows, bytes): (i64, i64) = (r.get(0)?, r.get(1)?);
                Ok((rows.max(0) as u64, bytes.max(0) as u64))
            },
        )
    }

    pub(super) fn spool_delivery_stats(&self, username: &str) -> Result<SpoolDeliveryStats> {
        self.query_one(
            "SELECT COUNT(*),
               COALESCE(SUM(CASE WHEN d.delivered_at_ms IS NULL THEN 1 ELSE 0 END),0),
               COALESCE(SUM(CASE WHEN d.delivered_at_ms IS NOT NULL THEN 1 ELSE 0 END),0),
               COALESCE(SUM(CASE WHEN d.delivered_at_ms IS NULL AND COALESCE(d.next_attempt_ms,0)<=?2 THEN 1 ELSE 0 END),0)
             FROM inbox_spool s LEFT JOIN inbox_spool_delivery d ON d.id=s.id WHERE s.username=?1",
            &[&username, &now_ms()],
            |r| {
                Ok(SpoolDeliveryStats {
                    retained: r.get(0)?,
                    pending: r.get(1)?,
                    delivered: r.get(2)?,
                    due: r.get(3)?,
                })
            },
        )
    }
}

impl Db {
    pub(super) fn defer_spool_dispatch(&self, id: i64) -> Result<()> {
        let next = now_ms().saturating_add(3_600_000);
        self.execute(
            "UPDATE inbox_spool_delivery SET next_attempt_ms=?2,last_error='recipient_requires_spool_dispatch_v2'
             WHERE id=?1 AND delivered_at_ms IS NULL",
            &[&id, &next],
        )?;
        Ok(())
    }
    pub(super) fn rearm_spool_dispatch(&self, user: &str) -> Result<()> {
        self.execute(
            "UPDATE inbox_spool_delivery SET next_attempt_ms=0
             WHERE id IN (SELECT id FROM inbox_spool WHERE username=?1 AND path IN ('/_fedi3/chat/inbox','/_fedi3/spool/envelope'))
               AND delivered_at_ms IS NULL AND (last_error='recipient_requires_spool_dispatch_v2' OR last_status=401)",
            &[&user],
        )?;
        Ok(())
    }
}

//! Durable opaque queue storage. Delivery bookkeeping never deletes message bytes.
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
            DbDriver::Sqlite => self
                .open_sqlite_conn()?
                .execute_batch(include_str!("../sql/spool_sqlite.sql"))?,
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
                let (count,used):(i64,i64)=tx.query_row("SELECT COUNT(*),COALESCE(SUM(s.body_len),0) FROM inbox_spool s LEFT JOIN inbox_spool_delivery d ON d.id=s.id WHERE s.username=?1 AND d.delivered_at_ms IS NULL",[username],|r|Ok((r.get(0)?,r.get(1)?)))?;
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
                let row=tx.query_one("SELECT COUNT(*),COALESCE(SUM(s.body_len),0)::bigint FROM inbox_spool s LEFT JOIN inbox_spool_delivery d ON d.id=s.id WHERE s.username=$1 AND d.delivered_at_ms IS NULL",&[&username])?;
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
        let now = now_ms();
        let sql="SELECT s.id,s.method,s.path,s.query,s.headers_json,s.body_b64,s.created_at_ms,COALESCE(d.attempts,0) FROM inbox_spool s LEFT JOIN inbox_spool_delivery d ON d.id=s.id WHERE s.username=?1 AND d.delivered_at_ms IS NULL AND COALESCE(d.next_attempt_ms,0)<=?2 ORDER BY COALESCE(d.next_attempt_ms,0),s.id LIMIT ?3";
        match self.driver {
            DbDriver::Sqlite => {
                let db = self.open_sqlite_conn()?;
                let mut stmt = db.prepare(sql)?;
                let rows = stmt.query_map(params![username, now, limit], |r| {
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
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(Into::into)
            }
            DbDriver::Postgres => {
                let sql = sql.replace('?', "$");
                Ok(self
                    .open_pg_conn()?
                    .query(&sql, &[&username, &now, &limit])?
                    .into_iter()
                    .map(|r| SpoolItem {
                        id: r.get(0),
                        method: r.get(1),
                        path: r.get(2),
                        query: r.get(3),
                        headers_json: r.get(4),
                        body_b64: r.get(5),
                        created_at_ms: r.get(6),
                        attempts: r.get(7),
                    })
                    .collect())
            }
        }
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
        let sql="INSERT INTO inbox_spool_delivery(id,attempts,next_attempt_ms,last_attempt_ms,last_status,last_error,delivered_at_ms) VALUES(?1,1,?2,?3,?4,?5,?6) ON CONFLICT(id) DO UPDATE SET attempts=inbox_spool_delivery.attempts+1,next_attempt_ms=excluded.next_attempt_ms,last_attempt_ms=excluded.last_attempt_ms,last_status=excluded.last_status,last_error=excluded.last_error,delivered_at_ms=excluded.delivered_at_ms WHERE inbox_spool_delivery.delivered_at_ms IS NULL";
        match self.driver {
            DbDriver::Sqlite => {
                self.open_sqlite_conn()?
                    .execute(sql, params![id, next, now, status, error, delivered_at])?;
            }
            DbDriver::Postgres => {
                self.open_pg_conn()?.execute(
                    &sql.replace('?', "$"),
                    &[&id, &next, &now, &status, &error, &delivered_at],
                )?;
            }
        }
        Ok(())
    }

    /// Legacy TTL is intentionally non-destructive for accepted queue entries.
    pub(super) fn cleanup_spool(&self, _ttl_secs: u64) -> Result<u64> {
        Ok(0)
    }

    pub(super) fn spool_stats(&self, username: &str) -> Result<(u64, u64)> {
        let sql="SELECT COUNT(*),COALESCE(SUM(s.body_len),0) FROM inbox_spool s LEFT JOIN inbox_spool_delivery d ON d.id=s.id WHERE s.username=?1 AND d.delivered_at_ms IS NULL";
        let (rows, bytes): (i64, i64) = match self.driver {
            DbDriver::Sqlite => self
                .open_sqlite_conn()?
                .query_row(sql, [username], |r| Ok((r.get(0)?, r.get(1)?)))?,
            DbDriver::Postgres => {
                let row = self.open_pg_conn()?.query_one(
                    &sql.replace('?', "$")
                        .replace("SUM(s.body_len),0)", "SUM(s.body_len),0)::bigint"),
                    &[&username],
                )?;
                (row.get(0), row.get(1))
            }
        };
        Ok((rows.max(0) as u64, bytes.max(0) as u64))
    }

    pub(super) fn spool_delivery_stats(&self, username: &str) -> Result<SpoolDeliveryStats> {
        let sql="SELECT COUNT(*),COALESCE(SUM(CASE WHEN d.delivered_at_ms IS NULL THEN 1 ELSE 0 END),0),COALESCE(SUM(CASE WHEN d.delivered_at_ms IS NOT NULL THEN 1 ELSE 0 END),0),COALESCE(SUM(CASE WHEN d.delivered_at_ms IS NULL AND COALESCE(d.next_attempt_ms,0)<=?2 THEN 1 ELSE 0 END),0) FROM inbox_spool s LEFT JOIN inbox_spool_delivery d ON d.id=s.id WHERE s.username=?1";
        match self.driver {
            DbDriver::Sqlite => {
                Ok(self
                    .open_sqlite_conn()?
                    .query_row(sql, params![username, now_ms()], |r| {
                        Ok(SpoolDeliveryStats {
                            retained: r.get(0)?,
                            pending: r.get(1)?,
                            delivered: r.get(2)?,
                            due: r.get(3)?,
                        })
                    })?)
            }
            DbDriver::Postgres => {
                let row = self
                    .open_pg_conn()?
                    .query_one(&sql.replace('?', "$"), &[&username, &now_ms()])?;
                Ok(SpoolDeliveryStats {
                    retained: row.get(0),
                    pending: row.get(1),
                    delivered: row.get(2),
                    due: row.get(3),
                })
            }
        }
    }
}

impl Db {
    pub(super) fn defer_spool_dispatch(&self, id: i64) -> Result<()> {
        let next = now_ms().saturating_add(3_600_000);
        let sql="UPDATE inbox_spool_delivery SET next_attempt_ms=?2,last_error='recipient_requires_spool_dispatch_v2' WHERE id=?1 AND delivered_at_ms IS NULL";
        match self.driver {
            DbDriver::Sqlite => {
                self.open_sqlite_conn()?.execute(sql, params![id, next])?;
            }
            DbDriver::Postgres => {
                self.open_pg_conn()?
                    .execute(&sql.replace('?', "$"), &[&id, &next])?;
            }
        }
        Ok(())
    }
    pub(super) fn rearm_spool_dispatch(&self, user: &str) -> Result<()> {
        let sql="UPDATE inbox_spool_delivery SET next_attempt_ms=0 WHERE id IN (SELECT id FROM inbox_spool WHERE username=?1 AND path IN ('/_fedi3/chat/inbox','/_fedi3/spool/envelope')) AND delivered_at_ms IS NULL AND (last_error='recipient_requires_spool_dispatch_v2' OR last_status=401)";
        match self.driver {
            DbDriver::Sqlite => {
                self.open_sqlite_conn()?.execute(sql, [user])?;
            }
            DbDriver::Postgres => {
                self.open_pg_conn()?
                    .execute(&sql.replace('?', "$"), &[&user])?;
            }
        }
        Ok(())
    }
}

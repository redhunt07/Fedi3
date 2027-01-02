/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Newer fields of the account's own profile, one row each (see `account_sync::EXTRAS`).
use super::*;
use std::collections::BTreeMap;

pub(crate) fn create_profile_extras_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS profile_extras (
           field TEXT PRIMARY KEY,
           value TEXT NOT NULL
         );",
    )?;
    Ok(())
}

impl SocialDb {
    pub(crate) fn profile_extras(&self) -> Result<BTreeMap<String, String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare_cached("SELECT field, value FROM profile_extras")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn set_profile_extra(&self, field: &str, value: &str) -> Result<()> {
        self.connect()?.execute(
            "INSERT INTO profile_extras(field, value) VALUES(?1, ?2)
             ON CONFLICT(field) DO UPDATE SET value=excluded.value",
            params![field, value],
        )?;
        Ok(())
    }
}

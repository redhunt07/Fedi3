/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Changes to databases created by earlier versions.
use super::*;

/// Numbered, fail-fast schema migration for SQLite. Only the expected
/// "duplicate column name" error is tolerated; any other error aborts startup
/// instead of being swallowed like the old `let _ =` statements (H-24 / RD-02).
pub(super) fn migrate_sqlite_schema(conn: &Connection) -> Result<()> {
    let current: Option<i64> = conn
        .query_row("SELECT version FROM schema_version WHERE id = 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(v) = current {
        if v > SCHEMA_VERSION {
            anyhow::bail!(
                "relay database schema version {v} is newer than this binary supports ({SCHEMA_VERSION})"
            );
        }
    }

    // Migration 2: columns added after the first release.
    const MIGRATIONS: &[(&str, &str)] = &[
        (
            "users.disabled",
            "ALTER TABLE users ADD COLUMN disabled INTEGER NOT NULL DEFAULT 0",
        ),
        (
            "user_cache.actor_id",
            "ALTER TABLE user_cache ADD COLUMN actor_id TEXT NULL",
        ),
        (
            "user_cache.actor_url",
            "ALTER TABLE user_cache ADD COLUMN actor_url TEXT NULL",
        ),
        (
            "relay_registry.sign_pubkey_b64",
            "ALTER TABLE relay_registry ADD COLUMN sign_pubkey_b64 TEXT NULL",
        ),
        (
            "relay_registry.pq_sign_pubkey_b64",
            "ALTER TABLE relay_registry ADD COLUMN pq_sign_pubkey_b64 TEXT NULL",
        ),
        (
            "admin_audit.request_id",
            "ALTER TABLE admin_audit ADD COLUMN request_id TEXT NULL",
        ),
        (
            "admin_audit.correlation_id",
            "ALTER TABLE admin_audit ADD COLUMN correlation_id TEXT NULL",
        ),
        (
            "admin_audit.user_agent",
            "ALTER TABLE admin_audit ADD COLUMN user_agent TEXT NULL",
        ),
        (
            "webrtc_signals.to_actor",
            "ALTER TABLE webrtc_signals ADD COLUMN to_actor TEXT NULL",
        ),
    ];
    for (label, sql) in MIGRATIONS {
        match conn.execute(sql, []) {
            Ok(_) => {}
            Err(rusqlite::Error::SqliteFailure(_, Some(msg)))
                if msg.contains("duplicate column name") => {}
            Err(e) => return Err(anyhow::anyhow!("schema migration failed for {label}: {e}")),
        }
    }

    match current {
        Some(v) if v < SCHEMA_VERSION => {
            conn.execute(
                "UPDATE schema_version SET version = ?1 WHERE id = 1",
                params![SCHEMA_VERSION],
            )?;
        }
        None => {
            conn.execute(
                "INSERT INTO schema_version(id, version) VALUES (1, ?1)",
                params![SCHEMA_VERSION],
            )?;
        }
        _ => {}
    }
    Ok(())
}

/// PostgreSQL `search_tsv`/`tag_tsv` migration for databases created by an
/// older schema. Fresh databases get generated columns from
/// `sql/postgres_schema.sql`; upgraded databases may have a plain `tsvector`
/// column (or none), which makes search silently return nothing.
///
/// The statements below are idempotent and safe to run on every startup. Docker
/// is not available in this test environment, so the live Postgres path is
/// covered only by unit tests asserting the shape of these statements; run the
/// upgrade once against a staging database before production rollout.
pub(super) const PG_SEARCH_TSV_ADD_COLUMN_SQL: &str = r#"ALTER TABLE relay_notes
  ADD COLUMN IF NOT EXISTS search_tsv tsvector GENERATED ALWAYS AS (
    to_tsvector('simple', coalesce(content_text, ''))
  ) STORED"#;

pub(super) const PG_SEARCH_TSV_BACKFILL_SQL: &str = r#"UPDATE relay_notes
SET search_tsv = to_tsvector('simple', coalesce(content_text, ''))
WHERE search_tsv IS DISTINCT FROM to_tsvector('simple', coalesce(content_text, ''))"#;

pub(super) const PG_SEARCH_TSV_INDEX_SQL: &str =
    "CREATE INDEX IF NOT EXISTS idx_relay_notes_search_tsv ON relay_notes USING GIN (search_tsv)";

pub(super) const PG_SEARCH_TSV_TRIGGER_SQL: &str = r#"CREATE OR REPLACE FUNCTION relay_notes_search_tsv_sync() RETURNS trigger AS $$
BEGIN
  NEW.search_tsv := to_tsvector('simple', coalesce(NEW.content_text, ''));
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS relay_notes_search_tsv_tr ON relay_notes;
CREATE TRIGGER relay_notes_search_tsv_tr
  BEFORE INSERT OR UPDATE OF content_text ON relay_notes
  FOR EACH ROW EXECUTE FUNCTION relay_notes_search_tsv_sync()"#;

pub(super) const PG_TAG_TSV_ADD_COLUMN_SQL: &str = r#"ALTER TABLE relay_note_tags
  ADD COLUMN IF NOT EXISTS tag_tsv tsvector GENERATED ALWAYS AS (
    to_tsvector('simple', coalesce(tag, ''))
  ) STORED"#;

pub(super) const PG_TAG_TSV_BACKFILL_SQL: &str = r#"UPDATE relay_note_tags
SET tag_tsv = to_tsvector('simple', coalesce(tag, ''))
WHERE tag_tsv IS DISTINCT FROM to_tsvector('simple', coalesce(tag, ''))"#;

pub(super) const PG_TAG_TSV_INDEX_SQL: &str =
    "CREATE INDEX IF NOT EXISTS idx_relay_note_tags_tsv ON relay_note_tags USING GIN (tag_tsv)";

pub(super) const PG_TAG_TSV_TRIGGER_SQL: &str = r#"CREATE OR REPLACE FUNCTION relay_note_tags_tag_tsv_sync() RETURNS trigger AS $$
BEGIN
  NEW.tag_tsv := to_tsvector('simple', coalesce(NEW.tag, ''));
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;
DROP TRIGGER IF EXISTS relay_note_tags_tag_tsv_tr ON relay_note_tags;
CREATE TRIGGER relay_note_tags_tag_tsv_tr
  BEFORE INSERT OR UPDATE OF tag ON relay_note_tags
  FOR EACH ROW EXECUTE FUNCTION relay_note_tags_tag_tsv_sync()"#;

/// Returns `Some(true)` for a generated column, `Some(false)` for a plain
/// column, and `None` when the column does not exist.
pub(super) fn pg_column_is_generated(
    conn: &mut PgConn,
    table: &str,
    column: &str,
) -> Result<Option<bool>> {
    // Avoid a `$1::regclass` cast: tokio-postgres would infer the parameter as
    // `regclass` while we send text. `to_regclass` resolves the unqualified name
    // through the same search_path as the DDL in the schema file.
    let row = conn.query_opt(
        "SELECT a.attgenerated <> '' AS generated
         FROM pg_attribute a
         WHERE a.attrelid = to_regclass($1)
           AND a.attname::text = $2
           AND NOT a.attisdropped",
        &[&table, &column],
    )?;
    Ok(row.map(|r| r.get(0)))
}

pub(super) fn migrate_postgres_search_tsv(conn: &mut PgConn) -> Result<()> {
    match pg_column_is_generated(conn, "relay_notes", "search_tsv")? {
        None => {
            conn.batch_execute(PG_SEARCH_TSV_ADD_COLUMN_SQL)?;
            info!("postgres migration: added generated relay_notes.search_tsv column");
        }
        Some(true) => {
            debug!("postgres migration: relay_notes.search_tsv is already generated");
        }
        Some(false) => {
            conn.batch_execute(PG_SEARCH_TSV_BACKFILL_SQL)?;
            conn.batch_execute(PG_SEARCH_TSV_TRIGGER_SQL)?;
            info!(
                "postgres migration: backfilled relay_notes.search_tsv and installed sync trigger"
            );
        }
    }
    conn.batch_execute(PG_SEARCH_TSV_INDEX_SQL)?;

    match pg_column_is_generated(conn, "relay_note_tags", "tag_tsv")? {
        None => {
            conn.batch_execute(PG_TAG_TSV_ADD_COLUMN_SQL)?;
            info!("postgres migration: added generated relay_note_tags.tag_tsv column");
        }
        Some(true) => {
            debug!("postgres migration: relay_note_tags.tag_tsv is already generated");
        }
        Some(false) => {
            conn.batch_execute(PG_TAG_TSV_BACKFILL_SQL)?;
            conn.batch_execute(PG_TAG_TSV_TRIGGER_SQL)?;
            info!(
                "postgres migration: backfilled relay_note_tags.tag_tsv and installed sync trigger"
            );
        }
    }
    conn.batch_execute(PG_TAG_TSV_INDEX_SQL)?;
    Ok(())
}

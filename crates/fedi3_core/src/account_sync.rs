//! Account state replication: LWW records, durable tombstones and independent encryption.
use crate::{
    ap::{ApConfig, ApState},
    pq::AccountKeys,
    social_db::SocialDb,
};
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use fedi3_protocol::{
    account_sync::{AccountEnvelope, AccountPage},
    crypto,
    receipts::sha256,
};
use rusqlite::{
    params,
    types::{Value as SqlValue, ValueRef},
    OptionalExtension,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
pub(crate) const TABLES: &[&str] = &[
    "followers",
    "following",
    "inbox_follows",
    "follow_requests",
    "reactions",
    "note_replies",
    "objects",
    "outbox_items",
    "object_meta",
    "object_tags",
    "object_attachments",
    "personal_notifications",
];
/// Families added after the hybrid format. Relays and clients that predate it reject a
/// whole batch containing an unknown family, so these travel only once it is in use.
pub(crate) const NEGOTIATED_TABLES: &[&str] =
    &["blocked_actors", "muted_actors", "blocked_domains"];
/// Families added later still. A relay keeps them without knowing them and a device
/// skips the ones it does not know, but only from the release that introduced these:
/// before it, one unknown record stopped the whole exchange. So they are requested with
/// `ext=1`, and sent apart from the rest to a relay that may still refuse them.
/// A family goes here, and its table must exist before the first capture.
pub(crate) const EXTENDED_TABLES: &[&str] = &[
    "followed_tags",
    "actor_lists",
    "actor_list_members",
    "news_feeds",
    "news_marks",
    "object_views",
    "profile_extras",
];

/// Profile fields added after the first release of the synchronisation. An older device
/// stops its whole exchange at a `profile` field it does not know, so these are rows of
/// `profile_extras`, which it skips. Each choice about the look of the profile is a row
/// that begins with this; a core passes on also the ones that only a newer app knows.
const STYLE: &str = "style:";

/// Every table whose rows are replicated, in capture order.
pub(crate) fn replicated_tables() -> impl Iterator<Item = &'static str> {
    TABLES
        .iter()
        .chain(NEGOTIATED_TABLES)
        .chain(EXTENDED_TABLES)
        .copied()
}

/// Families that travel only in the hybrid format and to those that know it.
fn needs_hybrid(kind: &str) -> bool {
    NEGOTIATED_TABLES.contains(&kind) || EXTENDED_TABLES.contains(&kind)
}

/// How long to leave a relay alone after it refused the extended families.
const EXTENDED_RETRY_MS: i64 = 6 * 3_600_000;

const HYBRID_STATE_META: &str = "account_state_hybrid";

/// The account state was sealed with chat keys this device does not hold.
#[derive(Debug)]
struct ForeignChatKeys;

impl std::fmt::Display for ForeignChatKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("account state belongs to other chat keys; pair this device again")
    }
}

const FOREIGN_KEYS_META: &str = "account_state_foreign_keys";

/// Whether the last synchronisation stopped because this device holds other chat keys
/// than the rest of the account.
pub(crate) fn chat_keys_rejected(db: &SocialDb) -> bool {
    matches!(db.get_local_meta(FOREIGN_KEYS_META), Ok(Some(v)) if v == "1")
}

fn known_table(kind: &str) -> bool {
    replicated_tables().any(|table| table == kind)
}

/// Whether this build can apply a record of that family.
fn readable_kind(kind: &str) -> bool {
    kind == "profile" || known_table(kind)
}

fn hybrid_state_enabled(db: &SocialDb) -> Result<bool> {
    Ok(db.get_local_meta(HYBRID_STATE_META)?.is_some())
}

/// Encrypts the account state with a key that cannot be derived from the RSA key, and
/// replaces what the relay stores. There is no way back: a relay must not be able to
/// ask for the weaker format. A device that was not updated resumes when it is.
pub(crate) fn enable_hybrid_state(state: &ApState) -> Result<()> {
    if hybrid_state_enabled(&state.social)? {
        return Ok(());
    }
    schema(&state.social)?;
    // Together: an upload in the older format may be running (see `acknowledge`).
    let mut conn = state.social.connect()?;
    let tx = conn.transaction()?;
    tx.execute("UPDATE account_replica SET dirty=1", [])?;
    tx.execute(
        "INSERT OR REPLACE INTO local_meta(key,value) VALUES(?1,'1')",
        [HYBRID_STATE_META],
    )?;
    tx.commit()?;
    state.social.account_notify.notify_one();
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub kind: String,
    pub key: String,
    pub clock: i64,
    pub device: String,
    pub deleted: bool,
    pub data: BTreeMap<String, Value>,
}
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn schema(db: &SocialDb) -> Result<()> {
    crate::notifications::schema(db)?;
    db.connect()?.execute_batch("CREATE TABLE IF NOT EXISTS account_replica(kind TEXT NOT NULL,key TEXT NOT NULL,clock INTEGER NOT NULL,device TEXT NOT NULL,deleted INTEGER NOT NULL,data TEXT NOT NULL,dirty INTEGER NOT NULL,PRIMARY KEY(kind,key)); CREATE INDEX IF NOT EXISTS account_replica_dirty ON account_replica(clock) WHERE dirty=1; CREATE TABLE IF NOT EXISTS account_profile(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL);")?;
    Ok(())
}
fn sql_json(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => n.into(),
        ValueRef::Real(n) => serde_json::json!(n),
        ValueRef::Text(s) => String::from_utf8_lossy(s).to_string().into(),
        ValueRef::Blob(b) => serde_json::json!({"$blob":B64.encode(b)}),
    }
}
fn json_sql(v: &Value) -> Result<SqlValue> {
    Ok(match v {
        Value::Null => SqlValue::Null,
        Value::Number(n) => {
            if let Some(n) = n.as_i64() {
                SqlValue::Integer(n)
            } else {
                SqlValue::Real(n.as_f64().context("number")?)
            }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        Value::Object(o) if o.len() == 1 && o.contains_key("$blob") => {
            SqlValue::Blob(B64.decode(o["$blob"].as_str().context("blob")?)?)
        }
        _ => anyhow::bail!("invalid row value"),
    })
}
pub(crate) fn columns(c: &rusqlite::Connection, table: &str) -> Result<(Vec<String>, Vec<String>)> {
    let mut stmt = c.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, i64>(5)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((
        rows.iter().map(|r| r.0.clone()).collect(),
        rows.into_iter().filter(|r| r.1 > 0).map(|r| r.0).collect(),
    ))
}
fn record_key(data: &BTreeMap<String, Value>, pk: &[String], salt: &str) -> Result<String> {
    Ok(sha256(
        &[
            salt.as_bytes(),
            serde_json::to_vec(
                &pk.iter()
                    .map(|p| data.get(p).context("missing row key"))
                    .collect::<Result<Vec<_>>>()?,
            )?
            .as_slice(),
        ]
        .concat(),
    ))
}
/// When a device last read an object. It belongs to that device: taken for an edit, it
/// made two devices send each other the same posts for ever, because every arrival
/// refreshed the screen and every refresh read the posts again.
pub(crate) const ACCESS_TIME: &str = "last_access_ms";

/// Gives a row the access time of the stored revision, so that only real edits differ.
/// The field stays in the record because older versions write and compare it.
fn ignore_access_time(data: &mut BTreeMap<String, Value>, stored: &str) -> Result<()> {
    if data.contains_key(ACCESS_TIME) {
        let mut stored: BTreeMap<String, Value> = serde_json::from_str(stored)?;
        if let Some(value) = stored.remove(ACCESS_TIME) {
            data.insert(ACCESS_TIME.into(), value);
        }
    }
    Ok(())
}
fn own_sql(alias: &str) -> String {
    format!("EXISTS(SELECT 1 FROM local_meta m WHERE m.key='owned_actor:' || COALESCE(NULLIF({alias}.actor_id,''),CASE WHEN json_valid(CAST({alias}.object_json AS TEXT)) THEN json_extract(CAST({alias}.object_json AS TEXT),'$.attributedTo') END))")
}
/// Condition that keeps only the account's own rows of a table, if it holds others too.
pub(crate) fn row_filter(table: &str, row: &str) -> Option<String> {
    let of_own_object = |column: &str| {
        format!(
            "EXISTS(SELECT 1 FROM objects o WHERE o.object_id={row}.{column} AND {})",
            own_sql("o")
        )
    };
    match table {
        "objects" => Some(own_sql(row)),
        "reactions" => Some(format!(
            "{} OR EXISTS(SELECT 1 FROM local_meta m WHERE m.key='owned_actor:' || {row}.actor_id)",
            of_own_object("object_id")
        )),
        "note_replies" => Some(of_own_object("note_id")),
        _ if table.starts_with("object_") => Some(of_own_object("object_id")),
        _ => None,
    }
}
pub fn profile_value(cfg: &ApConfig) -> Value {
    serde_json::json!({"display_name":cfg.display_name,"summary":cfg.summary,"icon_url":cfg.icon_url,"icon_media_type":cfg.icon_media_type,"image_url":cfg.image_url,"image_media_type":cfg.image_media_type,"profile_fields":cfg.profile_fields,"manually_approves_followers":cfg.manually_approves_followers,"blocked_domains":cfg.blocked_domains,"blocked_actors":cfg.blocked_actors})
}
pub fn initialize(state: &ApState) -> Result<()> {
    schema(&state.social)?;
    if state
        .social
        .get_local_meta("notification_replication_v1")?
        .is_none()
    {
        state.social.connect()?.execute(
            "DELETE FROM local_meta WHERE key LIKE 'account_relay_cursor:%'",
            [],
        )?;
        state
            .social
            .set_local_meta("notification_replication_v1", "1")?;
    }
    crate::notifications::backfill(state)?;
    state.social.set_local_meta(
        "account_replica_key_salt",
        &sha256(&encryption_key(&state.private_key_pem)),
    )?;
    update_local_profile(&state.social, profile_value(&state.cfg))?;
    update_local_extras(&state.social, &extras_of(&state.cfg))?;
    if state
        .social
        .get_local_meta("account_replica_device")?
        .is_none()
    {
        state
            .social
            .set_local_meta("account_replica_device", &crate::chat::random_id())?;
    }
    Ok(())
}
fn update_local_profile(db: &SocialDb, candidate: Value) -> Result<()> {
    let encoded = serde_json::to_string(&candidate)?;
    let previous = db
        .get_local_meta("account_profile_config")?
        .and_then(|v| serde_json::from_str::<Value>(&v).ok());
    let c = db.connect()?;
    let existing: Option<String> = c
        .query_row("SELECT data FROM account_profile WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let mut profile: Value = existing
        .as_ref()
        .map(|s| serde_json::from_str(s))
        .transpose()?
        .unwrap_or_else(|| candidate.clone());
    if let Some(previous) = previous {
        for (field, value) in candidate.as_object().context("profile object")? {
            if previous.get(field) != Some(value) {
                profile[field] = value.clone();
            }
        }
    }
    c.execute(
        "INSERT INTO account_profile VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
        [serde_json::to_string(&profile)?],
    )?;
    db.set_local_meta("account_profile_config", &encoded)?;
    Ok(())
}
fn extras_of(cfg: &ApConfig) -> BTreeMap<String, String> {
    let mut extras: BTreeMap<String, String> = [
        ("background_url", &cfg.background_url),
        ("background_media_type", &cfg.background_media_type),
    ]
    .into_iter()
    .map(|(field, value)| (field.to_string(), value.clone().unwrap_or_default()))
    .collect();
    for (name, value) in &cfg.profile_style {
        // Everybody reads these in the profile: nothing but short names goes there.
        let plain = |text: &str| {
            text.len() <= 32
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '#' | '-' | '_'))
        };
        if plain(name) && plain(value) {
            extras.insert(format!("{STYLE}{name}"), value.clone());
        }
    }
    extras
}

/// As [`update_local_profile`]: only what was changed on this device is written, and an
/// empty value is kept so that removing a picture reaches the other devices.
fn update_local_extras(db: &SocialDb, candidate: &BTreeMap<String, String>) -> Result<()> {
    let previous: BTreeMap<String, String> = db
        .get_local_meta("account_extras_config")?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    for field in candidate.keys().chain(previous.keys()) {
        let value = candidate.get(field).map_or("", String::as_str);
        if previous.get(field).map_or("", String::as_str) != value {
            db.set_profile_extra(field, value)?;
        }
    }
    db.set_local_meta("account_extras_config", &serde_json::to_string(candidate)?)
}

fn style_of(extras: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    extras
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .filter_map(|(field, value)| Some((field.strip_prefix(STYLE)?.to_string(), value.clone())))
        .collect()
}

/// The profile for the app, with the fields of every age together.
pub fn shown_profile(state: &ApState) -> Option<Value> {
    let mut profile = current_profile(&state.social).ok().flatten()?;
    let extras = state.social.profile_extras().unwrap_or_default();
    for field in ["background_url", "background_media_type"] {
        profile[field] = extras.get(field).cloned().unwrap_or_default().into();
    }
    profile["profile_style"] = serde_json::json!(style_of(&extras));
    Some(profile)
}
pub fn current_profile(db: &SocialDb) -> Result<Option<Value>> {
    schema(db)?;
    let raw: Option<String> = db
        .connect()?
        .query_row("SELECT data FROM account_profile WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()?;
    raw.map(|s| serde_json::from_str(&s).map_err(Into::into))
        .transpose()
}
pub fn effective_config(state: &ApState) -> ApConfig {
    let mut cfg = state.cfg.clone();
    if let Ok(Some(v)) = current_profile(&state.social) {
        macro_rules! text{($($f:ident),*)=>{$(cfg.$f=v[stringify!($f)].as_str().map(str::to_owned);)*};}
        text!(
            display_name,
            summary,
            icon_url,
            icon_media_type,
            image_url,
            image_media_type
        );
        cfg.profile_fields =
            serde_json::from_value(v["profile_fields"].clone()).unwrap_or_default();
        cfg.manually_approves_followers =
            v["manually_approves_followers"].as_bool().unwrap_or(false);
        cfg.blocked_domains =
            serde_json::from_value(v["blocked_domains"].clone()).unwrap_or_default();
        cfg.blocked_actors =
            serde_json::from_value(v["blocked_actors"].clone()).unwrap_or_default();
    }
    if let Ok(mut extras) = state.social.profile_extras() {
        cfg.profile_style = style_of(&extras);
        let mut take = |field| extras.remove(field).filter(|v| !v.is_empty());
        cfg.background_url = take("background_url");
        cfg.background_media_type = take("background_media_type");
    }
    cfg
}
/// Records what changed in the account since the last call.
pub fn capture(db: &SocialDb) -> Result<()> {
    schema(db)?;
    let device = db
        .get_local_meta("account_replica_device")?
        .unwrap_or_else(|| "initial".into());
    let mut c = db.connect()?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if !db.account_capture.is_needed(&tx)? {
        return Ok(());
    }
    let seeded: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM local_meta WHERE key='account_replica_seeded')",
        [],
        |r| r.get(0),
    )?;
    let mut clock: i64 = tx.query_row(
        "SELECT COALESCE(MAX(clock),0) FROM account_replica",
        [],
        |r| r.get(0),
    )?;
    let salt = db
        .get_local_meta("account_replica_key_salt")?
        .unwrap_or_default();
    let mut found = HashSet::new();
    for table in replicated_tables().chain(std::iter::once("profile")) {
        let (cols, pk, query) = if table == "profile" {
            (
                vec!["data".into()],
                vec![],
                "SELECT data FROM account_profile WHERE id=1".to_string(),
            )
        } else {
            let (cols, pk) = columns(&tx, table)?;
            let filter = row_filter(table, table)
                .map(|condition| format!(" WHERE {condition}"))
                .unwrap_or_default();
            (cols, pk, format!("SELECT * FROM {table}{filter}"))
        };
        let mut stmt = tx.prepare(&query)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let data = if table == "profile" {
                serde_json::from_str::<BTreeMap<String, Value>>(&row.get::<_, String>(0)?)?
            } else {
                cols.iter()
                    .enumerate()
                    .map(|(i, k)| Ok((k.clone(), sql_json(row.get_ref(i)?))))
                    .collect::<Result<BTreeMap<_, _>>>()?
            };
            let rows = if table == "profile" {
                data.into_iter()
                    .map(|(k, v)| BTreeMap::from([(k, v)]))
                    .collect::<Vec<_>>()
            } else {
                vec![data]
            };
            for mut data in rows {
                let key = if table == "profile" {
                    sha256(format!("profile:{}", data.keys().next().unwrap()).as_bytes())
                } else {
                    record_key(&data, &pk, &salt)?
                };
                found.insert((table.to_string(), key.clone()));
                let old: Option<(String, bool)> = tx
                    .query_row(
                        "SELECT data,deleted FROM account_replica WHERE kind=?1 AND key=?2",
                        params![table, key],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                if let Some((stored, _)) = &old {
                    ignore_access_time(&mut data, stored)?;
                }
                let raw = serde_json::to_string(&data)?;
                if old
                    .as_ref()
                    .is_some_and(|(s, deleted)| s == &raw && !*deleted)
                {
                    continue;
                }
                let initial_config = tx
                    .query_row(
                        "SELECT value FROM local_meta WHERE key='account_profile_config'",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok());
                let seed_profile = table == "profile"
                    && old.is_none()
                    && data
                        .iter()
                        .all(|(k, v)| initial_config.as_ref().and_then(|c| c.get(k)) == Some(v));
                if seed_profile
                    && !tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM local_meta WHERE key='account_initial_pull')",
                        [],
                        |r| r.get::<_, bool>(0),
                    )?
                {
                    continue;
                }
                clock = if seed_profile {
                    0
                } else if seeded || table == "profile" {
                    clock.max(now()).saturating_add(1)
                } else {
                    data.get("updated_at_ms")
                        .or(data.get("created_at_ms"))
                        .and_then(Value::as_i64)
                        .unwrap_or(0)
                        .min(now())
                        .max(0)
                };
                let record_device = if seed_profile {
                    let value = data.values().next().unwrap();
                    let nonempty = match value {
                        Value::Null => false,
                        Value::String(s) => !s.is_empty(),
                        Value::Array(v) => !v.is_empty(),
                        Value::Bool(v) => *v,
                        _ => true,
                    };
                    format!(
                        "seed:{}:{:010}:{}",
                        u8::from(nonempty),
                        serde_json::to_vec(value)?.len(),
                        device
                    )
                } else {
                    device.clone()
                };
                tx.execute("INSERT INTO account_replica VALUES(?1,?2,?3,?4,0,?5,1) ON CONFLICT(kind,key) DO UPDATE SET clock=excluded.clock,device=excluded.device,deleted=0,data=excluded.data,dirty=1",params![table,key,clock,record_device,raw])?;
            }
        }
    }
    let missing = {
        let mut q = tx.prepare("SELECT kind,key FROM account_replica WHERE deleted=0")?;
        let rows = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    for (kind, key) in missing {
        if kind == "profile" {
            continue;
        }
        if !found.contains(&(kind.clone(), key.clone())) {
            clock = clock.max(now()) + 1;
            tx.execute("UPDATE account_replica SET deleted=1,clock=?3,device=?4,dirty=1 WHERE kind=?1 AND key=?2",params![kind,key,clock,device])?;
        }
    }
    tx.execute(
        "INSERT OR REPLACE INTO local_meta VALUES('account_replica_seeded','1')",
        [],
    )?;
    db.account_capture.clear(&tx)?;
    tx.commit()?;
    db.account_capture.completed();
    Ok(())
}
pub fn records(db: &SocialDb, dirty: bool, after: i64) -> Result<Vec<Record>> {
    schema(db)?;
    let c = db.connect()?;
    let only_dirty = if dirty { "dirty=1 AND " } else { "" };
    let mut q=c.prepare(&format!("SELECT kind,key,clock,device,deleted,data FROM account_replica WHERE {only_dirty}clock>=?1 ORDER BY clock,device,kind,key"))?;
    let rows = q
        .query_map([after], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get::<_, String>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<(String, String, i64, String, bool, String)>>>()?;
    rows.into_iter()
        .map(|(kind, key, clock, device, deleted, data)| {
            Ok(Record {
                kind,
                key,
                clock,
                device,
                deleted,
                data: serde_json::from_str(&data)?,
            })
        })
        .collect()
}
fn terminal(record: &Record) -> bool {
    record.kind == "objects"
        && (record.deleted
            || record
                .data
                .get("deleted")
                .is_some_and(|v| v.as_i64() == Some(1) || v.as_bool() == Some(true)))
}
fn actual_row(
    c: &rusqlite::Connection,
    record: &Record,
) -> Result<Option<BTreeMap<String, Value>>> {
    if record.kind == "profile" {
        ensure!(record.data.len() == 1, "invalid profile row");
        let field = record.data.keys().next().context("profile field")?;
        let raw: Option<String> = c
            .query_row("SELECT data FROM account_profile WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        return raw
            .map(|raw| -> Result<_> {
                let value: Value = serde_json::from_str(&raw)?;
                Ok(BTreeMap::from([(
                    field.clone(),
                    value.get(field).cloned().unwrap_or(Value::Null),
                )]))
            })
            .transpose();
    }
    ensure!(known_table(&record.kind), "unknown account table");
    let (cols, pk) = columns(c, &record.kind)?;
    let args = pk
        .iter()
        .map(|key| json_sql(record.data.get(key).context("missing key")?))
        .collect::<Result<Vec<_>>>()?;
    let query = format!(
        "SELECT * FROM {} WHERE {}",
        record.kind,
        pk.iter()
            .map(|k| format!("\"{k}\"=?"))
            .collect::<Vec<_>>()
            .join(" AND ")
    );
    let mut statement = c.prepare(&query)?;
    let mut rows = statement.query(rusqlite::params_from_iter(args))?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    Ok(Some(
        cols.into_iter()
            .enumerate()
            .map(|(i, k)| Ok((k, sql_json(row.get_ref(i)?))))
            .collect::<Result<BTreeMap<_, _>>>()?,
    ))
}
pub fn apply(db: &SocialDb, record: &Record) -> Result<bool> {
    schema(db)?;
    let mut c = db.connect()?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut old: Option<(i64, String, String, bool)> = tx
        .query_row(
            "SELECT clock,device,data,deleted FROM account_replica WHERE kind=?1 AND key=?2",
            params![record.kind, record.key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    // Capture a local write racing this download in the same transaction.
    // Without this check a row committed after capture() could be overwritten
    // before its local revision was recorded.
    let mut actual = actual_row(&tx, record)?;
    if let (Some(actual), Some((_, _, stored, _))) = (&mut actual, &old) {
        ignore_access_time(actual, stored)?;
    }
    let raw_actual = actual.as_ref().map(serde_json::to_string).transpose()?;
    let local_changed = match &old {
        Some((_, _, raw, deleted)) => {
            if *deleted {
                actual.is_some()
            } else {
                raw_actual.as_deref() != Some(raw.as_str())
            }
        }
        None => {
            actual.is_some()
                && matches!(
                    record.kind.as_str(),
                    "followers"
                        | "following"
                        | "inbox_follows"
                        | "follow_requests"
                        | "outbox_items"
                )
        }
    };
    if local_changed {
        let device = db
            .get_local_meta("account_replica_device")?
            .context("replica device")?;
        let clock = now()
            .max(record.clock)
            .max(old.as_ref().map(|r| r.0).unwrap_or(0))
            .saturating_add(1);
        let raw = raw_actual.unwrap_or_else(|| old.as_ref().unwrap().2.clone());
        let deleted = actual.is_none();
        tx.execute("INSERT INTO account_replica VALUES(?1,?2,?3,?4,?5,?6,1) ON CONFLICT(kind,key) DO UPDATE SET clock=excluded.clock,device=excluded.device,deleted=excluded.deleted,data=excluded.data,dirty=1",params![record.kind,record.key,clock,device,deleted,raw])?;
        old = Some((clock, device, raw, deleted));
    }
    if old.as_ref().is_some_and(|(c, d, raw, deleted)| {
        let old_terminal = record.kind == "objects"
            && (*deleted
                || serde_json::from_str::<BTreeMap<String, Value>>(raw)
                    .ok()
                    .is_some_and(|v| v.get("deleted").and_then(Value::as_i64) == Some(1)));
        (old_terminal, *c, d.as_str()) >= (terminal(record), record.clock, record.device.as_str())
    }) {
        tx.commit()?;
        return Ok(false);
    }
    // A device that was not updated still sends its reads: nothing to show for them.
    let changed = match &old {
        Some((_, _, stored, deleted)) if record.kind == "objects" => {
            let mut data = record.data.clone();
            ignore_access_time(&mut data, stored)?;
            *deleted != record.deleted || serde_json::to_string(&data)? != *stored
        }
        _ => true,
    };
    if record.kind == "profile" {
        ensure!(!record.deleted && record.data.len() == 1, "invalid profile");
        let field = record.data.keys().next().unwrap();
        ensure!(
            [
                "display_name",
                "summary",
                "icon_url",
                "icon_media_type",
                "image_url",
                "image_media_type",
                "profile_fields",
                "manually_approves_followers",
                "blocked_domains",
                "blocked_actors"
            ]
            .contains(&field.as_str())
                && record.key == sha256(format!("profile:{field}").as_bytes()),
            "unknown profile field"
        );
        let raw: Option<String> = tx
            .query_row("SELECT data FROM account_profile WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?;
        let mut profile: BTreeMap<String, Value> = raw
            .map(|r| serde_json::from_str(&r))
            .transpose()?
            .unwrap_or_default();
        profile.extend(record.data.clone());
        tx.execute("INSERT INTO account_profile VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data",[serde_json::to_string(&profile)?])?;
    } else {
        ensure!(known_table(&record.kind), "unknown account table");
        let (cols, pk) = columns(&tx, &record.kind)?;
        ensure!(
            record_key(
                &record.data,
                &pk,
                &db.get_local_meta("account_replica_key_salt")?
                    .unwrap_or_default()
            )? == record.key,
            "row key mismatch"
        );
        ensure!(
            record.data.keys().all(|k| cols.contains(k)),
            "unknown column"
        );
        if record.deleted {
            let args = pk
                .iter()
                .map(|k| json_sql(&record.data[k]))
                .collect::<Result<Vec<_>>>()?;
            tx.execute(
                &format!(
                    "DELETE FROM {} WHERE {}",
                    record.kind,
                    pk.iter()
                        .map(|k| format!("\"{k}\"=?"))
                        .collect::<Vec<_>>()
                        .join(" AND ")
                ),
                rusqlite::params_from_iter(args),
            )?;
        } else {
            let keys = record.data.keys().cloned().collect::<Vec<_>>();
            let args = keys
                .iter()
                .map(|k| json_sql(&record.data[k]))
                .collect::<Result<Vec<_>>>()?;
            let updates = keys
                .iter()
                .filter(|k| !pk.contains(k) && *k != ACCESS_TIME)
                .map(|k| format!("\"{k}\"=excluded.\"{k}\""))
                .collect::<Vec<_>>();
            tx.execute(
                &format!(
                    "INSERT INTO {}({}) VALUES({}) ON CONFLICT({}) DO {}",
                    record.kind,
                    keys.iter()
                        .map(|k| format!("\"{k}\""))
                        .collect::<Vec<_>>()
                        .join(","),
                    vec!["?"; keys.len()].join(","),
                    pk.join(","),
                    if updates.is_empty() {
                        "NOTHING".into()
                    } else {
                        format!("UPDATE SET {}", updates.join(","))
                    }
                ),
                rusqlite::params_from_iter(args),
            )?;
        }
    }
    if record.kind == "objects" {
        if let Some(object_id) = record.data.get("object_id").and_then(Value::as_str) {
            crate::social_db::reindex_object(&tx, object_id)?;
        }
    }
    if record.kind == "personal_notifications" && !record.deleted {
        crate::notifications::mirror(
            &tx,
            record.data["activity_id"]
                .as_str()
                .context("notification id")?,
        )?;
    }
    tx.execute("INSERT INTO account_replica VALUES(?1,?2,?3,?4,?5,?6,0) ON CONFLICT(kind,key) DO UPDATE SET clock=excluded.clock,device=excluded.device,deleted=excluded.deleted,data=excluded.data,dirty=0",params![record.kind,record.key,record.clock,record.device,record.deleted,serde_json::to_string(&record.data)?])?;
    tx.commit()?;
    Ok(changed)
}
fn encryption_key(pem: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(
        format!(
            "fedi3-account-state/v1:{}",
            pem.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        )
        .as_bytes(),
    )
    .into()
}
/// Sealed envelopes keyed by a digest of the signer and the record. A linked device pulls the
/// whole account page on every sync round, and sealing signs each record with RSA-2048: without
/// the cache a phone spent about a third of a CPU core re-signing unchanged records.
const SEAL_CACHE_MAX: usize = 8192;

fn seal_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, AccountEnvelope>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, AccountEnvelope>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn seal_cache_key(
    actor: &str,
    pem: &str,
    keys: Option<&AccountKeys>,
    record: &Record,
) -> Result<String> {
    let mut material = keys.map(|k| k.id().into_bytes()).unwrap_or_default();
    material.push(0);
    material.extend_from_slice(sha256(pem.as_bytes()).as_bytes());
    material.extend_from_slice(actor.as_bytes());
    material.push(0);
    material.extend_from_slice(&serde_json::to_vec(record)?);
    Ok(sha256(&material))
}

/// Seals with the key that only the chat identity of the account gives. Without
/// `keys` nothing is sealed: the older format, whose key derives from the RSA private
/// key, is only read.
pub fn seal(
    actor: &str,
    pem: &str,
    keys: Option<&AccountKeys>,
    record: &Record,
) -> Result<AccountEnvelope> {
    let key = seal_cache_key(actor, pem, keys, record)?;
    if let Some(env) = seal_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(&key).cloned())
    {
        return Ok(env);
    }
    let env = seal_uncached(actor, pem, keys, record, false)?;
    if let Ok(mut cache) = seal_cache().lock() {
        if cache.len() >= SEAL_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, env.clone());
    }
    Ok(env)
}

fn seal_uncached(
    actor: &str,
    pem: &str,
    keys: Option<&AccountKeys>,
    record: &Record,
    legacy: bool,
) -> Result<AccountEnvelope> {
    use rand::Rng;
    let mut nonce = [0; 12];
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut nonce);
    let plaintext = serde_json::to_vec(record)?;
    let (v, ciphertext) = match keys {
        Some(keys) => (
            AccountEnvelope::HYBRID,
            crate::pq::aead_seal(
                keys.state_key(),
                &nonce,
                actor.as_bytes(),
                &crate::pq::pack(&plaintext)?,
            )?,
        ),
        // What versions before 1.0 uploaded; kept to test that it is still read.
        None if legacy => (
            AccountEnvelope::LEGACY,
            Aes256Gcm::new_from_slice(&encryption_key(pem))?
                .encrypt(&Nonce::from(nonce), plaintext.as_slice())
                .map_err(|_| anyhow::anyhow!("encrypt state"))?,
        ),
        None => anyhow::bail!("account state needs the chat keys of the account"),
    };
    let mut env = AccountEnvelope {
        v,
        actor: actor.into(),
        kind: record.kind.clone(),
        key: record.key.clone(),
        clock: record.clock,
        terminal: terminal(record),
        device: record.device.clone(),
        nonce_b64: B64.encode(nonce),
        ciphertext_b64: B64.encode(ciphertext),
        signature_b64: None,
    };
    env.signature_b64 = Some(B64.encode(crypto::rsa_sign_sha256(pem, &env.signing_bytes()?)?));
    Ok(env)
}
/// The public half of the account key, derived once: parsing the RSA private key for every
/// record of every page was a measurable share of each device sync round.
fn public_pem_for(pem: &str) -> Result<String> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(String, String)>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let digest = sha256(pem.as_bytes());
    if let Ok(guard) = cache.lock() {
        if let Some((key, public)) = guard.as_ref() {
            if *key == digest {
                return Ok(public.clone());
            }
        }
    }
    let public = crypto::rsa_public_pem(pem)?;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((digest, public.clone()));
    }
    Ok(public)
}

pub fn open(
    actor: &str,
    pem: &str,
    keys: Option<&AccountKeys>,
    env: &AccountEnvelope,
) -> Result<Record> {
    ensure!(
        env.actor == actor && env.valid_kind(),
        "account binding mismatch"
    );
    crypto::rsa_verify_sha256(
        &public_pem_for(pem)?,
        &env.signing_bytes()?,
        &B64.decode(env.signature_b64.as_ref().context("signature")?)?,
    )?;
    let nonce = B64.decode(&env.nonce_b64)?;
    ensure!(nonce.len() == 12, "nonce");
    let ciphertext = B64.decode(&env.ciphertext_b64)?;
    let bytes = match env.v {
        AccountEnvelope::LEGACY => Aes256Gcm::new_from_slice(&encryption_key(pem))?
            .decrypt(&Nonce::try_from(nonce.as_slice())?, ciphertext.as_slice())
            .map_err(|_| anyhow::anyhow!("account decrypt"))?,
        AccountEnvelope::HYBRID => crate::pq::unpack(
            &crate::pq::aead_open(
                keys.context("missing chat identity key")?.state_key(),
                &nonce,
                actor.as_bytes(),
                &ciphertext,
            )
            .context(ForeignChatKeys)?,
            crate::pq::MAX_UNPACKED,
        )?,
        _ => anyhow::bail!("unsupported account record; update this device"),
    };
    let record: Record = serde_json::from_slice(&bytes)?;
    ensure!(
        record.kind == env.kind
            && record.key == env.key
            && record.clock == env.clock
            && record.device == env.device
            && terminal(&record) == env.terminal,
        "record binding mismatch"
    );
    Ok(record)
}

pub async fn sync_once(state: &ApState, base: &str, token: &str) -> Result<()> {
    // Nothing is uploaded without the keys that seal it.
    crate::chat::ensure_chat_keys(state)?;
    enable_hybrid_state(state)?;
    let social = state.social.clone();
    tokio::task::spawn_blocking(move || capture(&social)).await??;
    let actor = crate::ap::canonical_actor_url(&state.cfg);
    let keys = crate::chat::account_keys(&state.social).ok();
    let endpoint = format!(
        "{}/_fedi3/account/{}/state",
        base.trim_end_matches('/'),
        urlencoding::encode(&state.cfg.username)
    );
    let cursor_key = format!(
        "account_relay_cursor:{}",
        sha256(base.trim_end_matches('/').as_bytes())
    );
    if state.social.get_local_meta(&cursor_key)?.is_none() {
        // A new relay has an independent sequence and needs the complete state,
        // including revisions already acknowledged by the previous relay.
        state
            .social
            .connect()?
            .execute("UPDATE account_replica SET dirty=1", [])?;
    }
    let mut after = state
        .social
        .get_local_meta(&cursor_key)?
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    // Records of families this build did not know were left on the relay. Once an
    // update knows more families, read again from the first one that was skipped.
    let skipped_key = format!(
        "account_skipped:{}",
        &cursor_key["account_relay_cursor:".len()..]
    );
    let families = EXTENDED_TABLES.join(",");
    let mut skipped_from = None;
    if let Some(value) = state
        .social
        .get_local_meta(&skipped_key)?
        .filter(|value| !value.is_empty())
    {
        match value.split_once('|') {
            Some((seq, known)) if known == families => skipped_from = seq.parse::<i64>().ok(),
            Some((seq, _)) => after = after.min(seq.parse::<i64>().unwrap_or(0)),
            None => after = 0,
        }
    }
    loop {
        let response = state
            .http
            .get(match &keys {
                Some(keys) => format!(
                    "{endpoint}?after={after}&notifications=1&ext=1&pq={}",
                    keys.id()
                ),
                None => format!("{endpoint}?after={after}&notifications=1&ext=1"),
            })
            .bearer_auth(token)
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await?
            .error_for_status()?;
        let mut response = response;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= 64 * 1024 * 1024,
                "account page too large"
            );
            bytes.extend_from_slice(&chunk);
        }
        let page: AccountPage = serde_json::from_slice(&bytes)?;
        if page.items.is_empty() {
            break;
        }
        ensure!(page.cursor > after, "account cursor did not advance");
        let mut page_changed = false;
        let (first, items) = (page.items[0].0, page.items.len());
        for (seq, env) in page.items {
            ensure!(
                seq > after && seq <= page.cursor,
                "invalid account page order"
            );
            if !readable_kind(&env.kind) {
                ensure!(env.extended_kind(), "account binding mismatch");
                skipped_from.get_or_insert(after);
                after = seq;
                continue;
            }
            let record = open(&actor, &state.private_key_pem, keys.as_ref(), &env)?;
            let db = state.social.clone();
            let changed = tokio::task::spawn_blocking(move || apply(&db, &record)).await??;
            page_changed |= changed;
            after = seq;
        }
        state.sync.account_page(first, after, items);
        if page_changed {
            for kind in ["account", "outbox", "notifications_sync"] {
                let _ = state
                    .ui_events
                    .send(crate::ui_events::UiEvent::new(kind, None, None));
            }
        }
        if page_changed {
            let _ =
                state
                    .ui_events
                    .send(crate::ui_events::UiEvent::new("notification", None, None));
        }
        state
            .social
            .set_local_meta(&cursor_key, &after.to_string())?;
    }
    state
        .social
        .set_local_meta(&cursor_key, &after.to_string())?;
    match skipped_from {
        Some(seq) => state
            .social
            .set_local_meta(&skipped_key, &format!("{seq}|{families}"))?,
        None => state.social.set_local_meta(&skipped_key, "")?,
    }
    state.social.set_local_meta("account_initial_pull", "1")?;
    let social = state.social.clone();
    tokio::task::spawn_blocking(move || capture(&social)).await??;
    let hybrid = hybrid_state_enabled(&state.social)?;
    let seal_keys = keys.as_ref().filter(|_| hybrid);
    let mut dirty = records(&state.social, true, 0)?;
    if !hybrid {
        // Relays without the hybrid format do not know these record families either.
        dirty.retain(|record| !needs_hybrid(&record.kind));
    }
    // An older relay refuses a whole batch that holds an extended family, so those
    // go last and on their own, and wait when the relay turns them down.
    let (extended, dirty): (Vec<_>, Vec<_>) = dirty
        .into_iter()
        .partition(|record| EXTENDED_TABLES.contains(&record.kind.as_str()));
    upload(state, &actor, seal_keys, &endpoint, token, dirty).await?;
    if extended.is_empty() {
        return Ok(());
    }
    let refused_key = format!(
        "account_extended_refused:{}",
        &cursor_key["account_relay_cursor:".len()..]
    );
    let refused_at = state
        .social
        .get_local_meta(&refused_key)?
        .and_then(|at| at.parse::<i64>().ok())
        .unwrap_or(0);
    if now() - refused_at < EXTENDED_RETRY_MS {
        return Ok(());
    }
    match upload(state, &actor, seal_keys, &endpoint, token, extended).await {
        Err(error) if refused_by_older_relay(&error) => {
            state
                .social
                .set_local_meta(&refused_key, &now().to_string())?;
            tracing::info!("relay does not store the newer account families yet");
            Ok(())
        }
        result => result,
    }
}

/// The answer of a relay that does not know a record family in the batch.
fn refused_by_older_relay(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<reqwest::Error>()
        .and_then(reqwest::Error::status)
        == Some(reqwest::StatusCode::BAD_REQUEST)
}

/// Seals the records and sends them in batches the relay accepts.
async fn upload(
    state: &ApState,
    actor: &str,
    seal_keys: Option<&AccountKeys>,
    endpoint: &str,
    token: &str,
    records: Vec<Record>,
) -> Result<()> {
    let mut batch = Vec::new();
    let mut bytes = 0;
    for record in records {
        let env = seal(actor, &state.private_key_pem, seal_keys, &record)?;
        let size = serde_json::to_vec(&env)?.len();
        ensure!(
            size <= 48 * 1024 * 1024,
            "account record exceeds relay capacity"
        );
        if !batch.is_empty() && (bytes + size > 8 * 1024 * 1024 || batch.len() == 64) {
            upload_batch(state, endpoint, token, &batch).await?;
            batch.clear();
            bytes = 0;
        }
        bytes += size;
        batch.push(env);
    }
    if !batch.is_empty() {
        upload_batch(state, endpoint, token, &batch).await?;
    }
    Ok(())
}
async fn upload_batch(
    state: &ApState,
    url: &str,
    token: &str,
    batch: &[AccountEnvelope],
) -> Result<()> {
    state
        .http
        .put(url)
        .bearer_auth(token)
        .timeout(std::time::Duration::from_secs(30))
        .json(&serde_json::json!({"public_key_pem":state.cfg.public_key_pem,"records":batch}))
        .send()
        .await?
        .error_for_status()?;
    acknowledge(&state.social, batch)
}

/// Marks uploaded records as stored on the relay. Records sent in the older format while
/// the hybrid one was being enabled still have to be sent again.
fn acknowledge(db: &SocialDb, batch: &[AccountEnvelope]) -> Result<()> {
    let mut conn = db.connect()?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let hybrid: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM local_meta WHERE key=?1)",
        [HYBRID_STATE_META],
        |r| r.get(0),
    )?;
    for env in batch
        .iter()
        .filter(|env| !hybrid || env.v == AccountEnvelope::HYBRID)
    {
        tx.execute("UPDATE account_replica SET dirty=0 WHERE kind=?1 AND key=?2 AND clock=?3 AND device=?4",params![env.kind,env.key,env.clock,env.device])?;
    }
    tx.commit()?;
    Ok(())
}
pub fn start(
    state: ApState,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> Result<tokio::task::JoinHandle<()>> {
    initialize(&state)?;
    Ok(tokio::spawn(async move {
        loop {
            if let (Some(base), Some(token)) = (&state.cfg.relay_base_url, &state.cfg.relay_token) {
                if let Err(error) = sync_once(&state, base, token).await {
                    let _ = state
                        .social
                        .set_local_meta("account_sync_error", &error.to_string());
                    if error.is::<ForeignChatKeys>() {
                        let _ = state.social.set_local_meta(FOREIGN_KEYS_META, "1");
                    }
                    tracing::warn!(%error,"account sync deferred; local data retained");
                } else {
                    let _ = state.social.set_local_meta("account_sync_error", "");
                    state.sync.account_done();
                    let _ = state.social.set_local_meta(FOREIGN_KEYS_META, "");
                    let _ = state
                        .social
                        .set_local_meta("account_sync_last_ok", &now().to_string());
                }
            } else {
                let db = state.social.clone();
                let _ = tokio::task::spawn_blocking(move || capture(&db)).await;
                state.sync.account_done();
            }
            tokio::select! {_=state.social.account_notify.notified()=>{},_=crate::power::sleep(5,60,300)=>{},_=shutdown.changed()=>{if *shutdown.borrow(){break;}}}
        }
    }))
}

pub fn peer_page(
    state: &ApState,
    offset: usize,
    notifications: bool,
    key_id: Option<&str>,
    extended: bool,
) -> Result<Vec<AccountEnvelope>> {
    // An older device, or one holding different chat keys, still gets the format that
    // depends on the account key alone.
    let keys = crate::chat::account_keys(&state.social)
        .ok()
        .filter(|keys| key_id == Some(keys.id().as_str()));
    let mut page = Vec::new();
    let mut size = 0;
    for record in records(&state.social, false, 0)?
        .into_iter()
        .filter(|r| notifications || r.kind != "personal_notifications")
        .filter(|r| key_id.is_some() || !needs_hybrid(&r.kind))
        // Only a device that skips the families it does not know may receive these.
        .filter(|r| extended || !EXTENDED_TABLES.contains(&r.kind.as_str()))
        .skip(offset)
        .take(64)
    {
        let env = seal(
            &crate::ap::canonical_actor_url(&state.cfg),
            &state.private_key_pem,
            keys.as_ref(),
            &record,
        )?;
        let bytes = serde_json::to_vec(&env)?.len();
        ensure!(
            bytes < crate::relay_bridge::MAX_RELAY_BODY_BYTES - 4096,
            "record exceeds peer transport capacity; local data retained"
        );
        if !page.is_empty() && size + bytes > 8 * 1024 * 1024 {
            break;
        }
        size += bytes;
        page.push(env);
    }
    Ok(page)
}
pub async fn pull_peer(state: &ApState, peer: &str, did: &str) -> Result<()> {
    let keys = crate::chat::account_keys(&state.social).ok();
    let mut offset = 0;
    loop {
        let query = match &keys {
            Some(keys) => format!("?offset={offset}&notifications=1&ext=1&pq={}", keys.id()),
            None => format!("?offset={offset}&notifications=1&ext=1"),
        };
        let request = crate::device_sync::signed_get(state, did, "/.fedi3/device/account", query)?;
        let response = state.delivery.p2p_request(peer, request).await?;
        ensure!(response.status == 200, "peer account state unavailable");
        let items: Vec<AccountEnvelope> = serde_json::from_slice(&B64.decode(response.body_b64)?)?;
        if items.is_empty() {
            state.social.set_local_meta("account_initial_pull", "1")?;
            break;
        }
        for env in items.iter().filter(|env| readable_kind(&env.kind)) {
            let row = open(
                &crate::ap::canonical_actor_url(&state.cfg),
                &state.private_key_pem,
                keys.as_ref(),
                env,
            )?;
            apply(&state.social, &row)?;
        }
        offset += items.len();
    }
    let _ = state.ui_events.send(crate::ui_events::UiEvent::new(
        "notifications_sync",
        None,
        None,
    ));
    let _ = state
        .ui_events
        .send(crate::ui_events::UiEvent::new("notification", None, None));
    let db = state.social.clone();
    tokio::task::spawn_blocking(move || capture(&db)).await??;
    let _ = state
        .ui_events
        .send(crate::ui_events::UiEvent::new("account", None, None));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn db(name: &str) -> (crate::test_support::TempDir, SocialDb) {
        let dir = crate::test_support::TempDir::new(name);
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        schema(&db).unwrap();
        db.set_local_meta("account_replica_device", name).unwrap();
        db.set_local_meta("account_initial_pull", "1").unwrap();
        (dir, db)
    }
    #[test]
    fn personal_notifications_replicate_without_timeline_and_claim_once_after_restart() {
        let (_a_dir, a) = db("notification-origin");
        let (b_dir, b) = db("notification-recipient");
        let activity = serde_json::json!({"id":"https://sender.example/follow/1","type":"Follow","actor":"https://sender.example/users/bob","object":"https://me.example/users/alice"});
        let ts = now() + 10;
        a.connect()
            .unwrap()
            .execute(
                "INSERT INTO personal_notifications VALUES(?1,?2,?3,'Follow',?4)",
                params![
                    activity["id"].as_str().unwrap(),
                    ts,
                    activity["actor"].as_str().unwrap(),
                    serde_json::to_vec(&activity).unwrap()
                ],
            )
            .unwrap();
        a.store_inbox_activity(
            "unrelated-timeline",
            Some("other"),
            Some("Like"),
            b"{}".to_vec(),
        )
        .unwrap();
        capture(&a).unwrap();
        let notification = records(&a, false, 0)
            .unwrap()
            .into_iter()
            .find(|r| r.kind == "personal_notifications")
            .unwrap();
        assert!(!records(&a, false, 0)
            .unwrap()
            .iter()
            .any(|r| r.kind == "inbox_items"));
        assert!(apply(&b, &notification).unwrap());
        assert_eq!(
            b.list_inbox_notifications("alice", 20, None)
                .unwrap()
                .items
                .len(),
            1
        );
        // Two independent consumers (UI and background engine) race for the same alert.
        let one = b.clone();
        let two = b.clone();
        let t = std::thread::spawn(move || crate::notifications::claim(&one).unwrap().len());
        let claimed = crate::notifications::claim(&two).unwrap().len() + t.join().unwrap();
        assert_eq!(claimed, 1);
        let mut replay = notification.clone();
        replay.clock += 100;
        assert!(apply(&b, &replay).unwrap());
        assert_eq!(
            b.list_inbox_notifications("alice", 20, None)
                .unwrap()
                .items
                .len(),
            1
        );
        assert!(crate::notifications::claim(&b).unwrap().is_empty());
        drop(b);
        let reopened = SocialDb::open(b_dir.path().join("fedi3.db")).unwrap();
        assert!(crate::notifications::claim(&reopened).unwrap().is_empty());
    }

    /// What one device follows, reads and saves in the news reader reaches the others,
    /// and so does stopping; the articles themselves never travel.
    #[test]
    fn news_feeds_and_marks_replicate_without_the_articles() {
        use crate::social_db::{news_item_id, NewsFilter, NewsItemInput, NewsScope};
        const FEED: &str = "https://blog.example/feed.xml";
        let (_a_dir, a) = db("news-origin");
        let (_b_dir, b) = db("news-recipient");
        let article = |guid: &str| NewsItemInput {
            guid: guid.into(),
            link: format!("https://blog.example/{guid}"),
            title: guid.into(),
            summary: "lead".into(),
            content_html: "<p>long text</p>".into(),
            published_ms: Some(now() - 60_000),
            ..Default::default()
        };
        a.add_news_feed(FEED, "Blog", "https://blog.example/", "Tech")
            .unwrap();
        a.store_news_items(FEED, &[article("one"), article("two")])
            .unwrap();
        a.set_news_mark(&news_item_id(FEED, "one"), Some(true), None)
            .unwrap();
        a.set_news_mark(&news_item_id(FEED, "two"), None, Some(true))
            .unwrap();
        let send = |from: &SocialDb, to: &SocialDb| {
            capture(from).unwrap();
            let sent = records(from, true, 0).unwrap();
            assert!(sent.iter().all(|r| r.kind != "news_items"));
            for record in &sent {
                apply(to, record).unwrap();
            }
            sent.len()
        };
        assert_eq!(send(&a, &b), 3);
        let feeds = b.list_news_feeds().unwrap();
        assert_eq!(
            (feeds[0].title.as_str(), feeds[0].folder.as_str()),
            ("Blog", "Tech")
        );
        // The other device shows the saved article before it downloads anything.
        let saved = b
            .list_news_items(NewsFilter::Saved, NewsScope::default(), 10, None)
            .unwrap();
        assert_eq!(saved.items[0].link, "https://blog.example/two");
        // Once it has downloaded the feed, what was read elsewhere is read here.
        b.store_news_items(FEED, &[article("one"), article("two")])
            .unwrap();
        assert_eq!(b.list_news_feeds().unwrap()[0].unread, 1);
        // Its own download gave it nothing to send back.
        capture(&b).unwrap();
        assert!(records(&b, true, 0).unwrap().is_empty());

        b.mark_news_read(NewsScope::default()).unwrap();
        b.update_news_feed(FEED, Some("My blog"), None).unwrap();
        send(&b, &a);
        let feed = &a.list_news_feeds().unwrap()[0];
        assert_eq!((feed.title.as_str(), feed.unread), ("My blog", 0));

        a.remove_news_feed(FEED).unwrap();
        send(&a, &b);
        assert!(b.list_news_feeds().unwrap().is_empty());
        assert_eq!(b.count_saved_news().unwrap(), 1);
    }

    #[test]
    fn historical_notification_import_restores_feed_without_alerting() {
        let (_a_dir, a) = db("notification-history-a");
        let (_b_dir, b) = db("notification-history-b");
        a.connect().unwrap().execute("INSERT INTO personal_notifications VALUES('old-follow',1,'https://old.example/users/bob','Follow',?1)",[serde_json::to_vec(&serde_json::json!({"id":"old-follow","type":"Follow","actor":"https://old.example/users/bob","object":"me"})).unwrap()]).unwrap();
        capture(&a).unwrap();
        for r in records(&a, false, 0).unwrap() {
            apply(&b, &r).unwrap();
        }
        assert_eq!(
            b.list_inbox_notifications("alice", 20, None)
                .unwrap()
                .items
                .len(),
            1
        );
        assert!(crate::notifications::claim(&b).unwrap().is_empty());
    }

    #[test]
    fn local_write_during_download_is_retained_and_queued() {
        let (_dir, db) = db("racing-local-write");
        db.connect()
            .unwrap()
            .execute(
                "INSERT INTO following VALUES('https://one.example/actor',1,1)",
                [],
            )
            .unwrap();
        capture(&db).unwrap();
        let mut remote = records(&db, false, 0).unwrap().remove(0);
        remote.clock += 100;
        remote.device = "other-device".into();
        remote.data.insert("status".into(), serde_json::json!(0));
        db.connect()
            .unwrap()
            .execute("UPDATE following SET status=2", [])
            .unwrap();
        assert!(!apply(&db, &remote).unwrap());
        let pending = records(&db, true, 0).unwrap().remove(0);
        assert_eq!(pending.data["status"], 2);
        assert!(pending.clock > remote.clock);
        db.connect()
            .unwrap()
            .execute("DELETE FROM following", [])
            .unwrap();
        remote.clock = pending.clock + 100;
        assert!(!apply(&db, &remote).unwrap());
        assert!(records(&db, true, 0).unwrap()[0].deleted);
    }
    #[test]
    fn reading_a_post_is_not_an_edit() {
        let (_a, a) = db("reader-a");
        let (_b, b) = db("reader-b");
        let run = |db: &SocialDb, sql: &str| {
            db.connect().unwrap().execute(sql, []).unwrap();
        };
        for db in [&a, &b] {
            db.set_local_meta("owned_actor:https://me.example/users/alice", "1")
                .unwrap();
        }
        run(&a, "INSERT INTO objects(object_id,created_at_ms,updated_at_ms,deleted,object_json,actor_id,size_bytes,last_access_ms) VALUES('https://me.example/1',1,1,0,'{}','https://me.example/users/alice',2,1)");
        capture(&a).unwrap();
        let first = records(&a, true, 0).unwrap().remove(0);
        assert_eq!(first.kind, "objects");
        assert!(apply(&b, &first).unwrap());
        run(&a, "UPDATE account_replica SET dirty=0");

        // Both devices read the post: nobody has anything to send.
        run(&a, "UPDATE objects SET last_access_ms=50");
        run(&b, "UPDATE objects SET last_access_ms=60");
        for db in [&a, &b] {
            capture(db).unwrap();
            assert!(records(db, true, 0).unwrap().is_empty());
        }

        // A device that was not updated sends its read: stored, but nothing to show.
        let mut read = first.clone();
        read.clock = now() + 100;
        read.device = "old-version".into();
        read.data.insert(ACCESS_TIME.into(), 70.into());
        assert!(!apply(&b, &read).unwrap());
        capture(&b).unwrap();
        assert!(records(&b, true, 0).unwrap().is_empty());

        // An edit still travels, and leaves the reader's own access time alone.
        run(
            &a,
            "UPDATE objects SET object_json='{\"content\":\"new\"}',updated_at_ms=2",
        );
        apply(&a, &read).unwrap();
        capture(&a).unwrap();
        let edit = records(&a, true, 0).unwrap().remove(0);
        assert!(apply(&b, &edit).unwrap());
        let (json, access): (String, i64) = b
            .connect()
            .unwrap()
            .query_row(
                "SELECT CAST(object_json AS TEXT),last_access_ms FROM objects",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(json.contains("new"));
        assert_eq!(access, 60);
    }
    #[test]
    fn disjoint_edits_deletions_and_replays_converge_without_echo() {
        let (_a, a) = db("replica-a");
        let (_b, b) = db("replica-b");
        a.connect()
            .unwrap()
            .execute(
                "INSERT INTO following VALUES('https://one.example/actor',1,1)",
                [],
            )
            .unwrap();
        capture(&a).unwrap();
        let initial = records(&a, false, 0).unwrap();
        for row in &initial {
            apply(&b, row).unwrap();
        }
        capture(&b).unwrap();
        assert!(records(&b, true, 0).unwrap().is_empty());
        a.connect()
            .unwrap()
            .execute("DELETE FROM following", [])
            .unwrap();
        capture(&a).unwrap();
        for row in records(&a, false, 0).unwrap() {
            apply(&b, &row).unwrap();
        }
        assert!(!apply(&b, &initial[0]).unwrap());
        assert_eq!(
            b.connect()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM following", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        a.connect()
            .unwrap()
            .execute(
                "INSERT INTO following VALUES('https://a.example/actor',1,1)",
                [],
            )
            .unwrap();
        b.connect()
            .unwrap()
            .execute(
                "INSERT INTO followers VALUES('https://b.example/actor',1)",
                [],
            )
            .unwrap();
        capture(&a).unwrap();
        capture(&b).unwrap();
        for r in records(&a, false, 0).unwrap() {
            apply(&b, &r).unwrap();
        }
        for r in records(&b, false, 0).unwrap() {
            apply(&a, &r).unwrap();
        }
        for table in ["following", "followers"] {
            let count = |db: &SocialDb| {
                db.connect()
                    .unwrap()
                    .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| {
                        r.get::<_, i64>(0)
                    })
                    .unwrap()
            };
            assert_eq!(count(&a), 1);
            assert_eq!(count(&a), count(&b));
        }
    }
    #[test]
    fn post_deletion_wins_over_later_offline_edit_and_ciphertext_is_account_bound() {
        let (_a, a) = db("replica-delete");
        let (_b, b) = db("replica-import");
        let actor = "https://self.example/users/alice";
        a.set_local_meta(&format!("owned_actor:{actor}"), "1")
            .unwrap();
        b.set_local_meta(&format!("owned_actor:{actor}"), "1")
            .unwrap();
        a.upsert_object_with_actor(
            "https://self.example/post",
            Some(actor),
            serde_json::to_vec(
                &serde_json::json!({"type":"Note","attributedTo":actor,"content":"private post"}),
            )
            .unwrap(),
        )
        .unwrap();
        capture(&a).unwrap();
        let original = records(&a, false, 0)
            .unwrap()
            .into_iter()
            .find(|r| r.kind == "objects")
            .unwrap();
        apply(&b, &original).unwrap();
        a.connect()
            .unwrap()
            .execute("UPDATE objects SET deleted=1", [])
            .unwrap();
        capture(&a).unwrap();
        let deleted = records(&a, false, 0)
            .unwrap()
            .into_iter()
            .find(|r| r.kind == "objects")
            .unwrap();
        apply(&b, &deleted).unwrap();
        let mut edited = original.clone();
        edited.clock = deleted.clock + 1000;
        assert!(!apply(&b, &edited).unwrap());
        assert!(b.is_object_deleted("https://self.example/post").unwrap());
        let pem = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
        let keys = AccountKeys::derive(&[1; 2400]).unwrap();
        let keys = Some(&keys);
        let envelope = seal(actor, pem, keys, &deleted).unwrap();
        assert!(!serde_json::to_string(&envelope)
            .unwrap()
            .contains("private post"));
        assert!(open("https://other.example/users/alice", pem, keys, &envelope).is_err());
        let mut modified = envelope.clone();
        modified.clock += 1;
        assert!(open(actor, pem, keys, &modified).is_err());
        assert_eq!(open(actor, pem, keys, &envelope).unwrap().key, deleted.key);
    }
    #[test]
    fn seal_reuses_the_signed_envelope_for_an_unchanged_record() {
        let pem = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
        let actor = "https://self.example/users/alice";
        let mut record = Record {
            kind: "following".into(),
            key: "https://peer.example/users/bob".into(),
            clock: 42,
            device: "device-a".into(),
            deleted: false,
            data: BTreeMap::new(),
        };
        let keys = AccountKeys::derive(&[1; 2400]).unwrap();
        let keys = Some(&keys);
        let first = seal(actor, pem, keys, &record).unwrap();
        let again = seal(actor, pem, keys, &record).unwrap();
        assert_eq!(first.nonce_b64, again.nonce_b64);
        assert_eq!(first.signature_b64, again.signature_b64);
        assert_eq!(open(actor, pem, keys, &again).unwrap().clock, 42);
        record.clock = 43;
        let changed = seal(actor, pem, keys, &record).unwrap();
        assert_ne!(first.signature_b64, changed.signature_b64);
        assert_eq!(open(actor, pem, keys, &changed).unwrap().clock, 43);
        assert!(
            seal("https://other.example/users/alice", pem, keys, &record)
                .unwrap()
                .actor
                == "https://other.example/users/alice"
        );
    }
    #[test]
    fn hybrid_records_need_the_chat_keys_and_replace_older_uploads() {
        let pem = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
        let actor = "https://self.example/users/alice";
        let keys = AccountKeys::derive(&[1; 2400]).unwrap();
        let (_dir, db) = db("hybrid-upload");
        db.block_actor("https://spam.example/users/x").unwrap();
        capture(&db).unwrap();
        let record = records(&db, true, 0)
            .unwrap()
            .into_iter()
            .find(|r| r.kind == "blocked_actors")
            .unwrap();
        let hybrid = seal(actor, pem, Some(&keys), &record).unwrap();
        assert_eq!(hybrid.v, AccountEnvelope::HYBRID);
        assert!(serde_json::to_string(&hybrid)
            .unwrap()
            .starts_with(r#"{"v":2,"#));
        assert_eq!(
            open(actor, pem, Some(&keys), &hybrid).unwrap().key,
            record.key
        );
        // The account key alone, or somebody else's chat keys, do not open it.
        assert!(open(actor, pem, None, &hybrid).is_err());
        let other = AccountKeys::derive(&[2; 2400]).unwrap();
        let error = open(actor, pem, Some(&other), &hybrid).unwrap_err();
        assert!(error.is::<ForeignChatKeys>());

        // An upload in the older format finishes after the switch: it must be repeated.
        let pending = || {
            records(&db, true, 0)
                .unwrap()
                .iter()
                .any(|r| r.key == record.key)
        };
        // The older format is no longer written, and what it left is still read.
        assert!(seal(actor, pem, None, &record).is_err());
        let older = seal_uncached(actor, pem, None, &record, true).unwrap();
        assert_eq!(older.v, AccountEnvelope::LEGACY);
        assert_eq!(open(actor, pem, None, &older).unwrap().key, record.key);
        db.set_local_meta(HYBRID_STATE_META, "1").unwrap();
        acknowledge(&db, &[older]).unwrap();
        assert!(pending());
        acknowledge(&db, &[hybrid]).unwrap();
        assert!(!pending());
    }
    #[test]
    fn changing_one_local_config_field_preserves_newer_remote_fields_on_restart() {
        let (_dir, db) = db("profile-config-merge");
        update_local_profile(
            &db,
            serde_json::json!({"display_name":"Old name","summary":"Old biography"}),
        )
        .unwrap();
        db.connect()
            .unwrap()
            .execute(
                "UPDATE account_profile SET data=json_set(data,'$.summary','Remote new biography')",
                [],
            )
            .unwrap();
        update_local_profile(
            &db,
            serde_json::json!({"display_name":"New name","summary":"Old biography"}),
        )
        .unwrap();
        let profile = current_profile(&db).unwrap().unwrap();
        assert_eq!(profile["display_name"], "New name");
        assert_eq!(profile["summary"], "Remote new biography");
    }
    #[test]
    fn a_profile_background_reaches_the_other_devices_and_so_does_its_removal() {
        let (_a, a) = db("extras-a");
        let (_b, b) = db("extras-b");
        let config = |url: &str| BTreeMap::from([("background_url".to_string(), url.to_string())]);
        let send = || {
            capture(&a).unwrap();
            for r in records(&a, false, 0).unwrap() {
                // An older device skips the family instead of refusing the profile.
                assert!(r.kind != "profile" || !r.data.contains_key("background_url"));
                apply(&b, &r).unwrap();
            }
            b.profile_extras().unwrap()["background_url"].clone()
        };
        // The device that has none does not erase what the other one chose.
        update_local_extras(&b, &config("")).unwrap();
        update_local_extras(&a, &config("https://a.test/sky.gif")).unwrap();
        assert_eq!(send(), "https://a.test/sky.gif");
        update_local_extras(&b, &config("")).unwrap();
        assert_eq!(
            b.profile_extras().unwrap()["background_url"],
            "https://a.test/sky.gif"
        );
        update_local_extras(&a, &config("")).unwrap();
        assert_eq!(send(), "");
        // A choice that is taken away leaves the configuration, and the other devices too.
        let style = BTreeMap::from([("style:frame".to_string(), "neon".to_string())]);
        update_local_extras(&a, &style).unwrap();
        send();
        assert_eq!(style_of(&b.profile_extras().unwrap())["frame"], "neon");
        update_local_extras(&a, &BTreeMap::new()).unwrap();
        send();
        assert!(style_of(&b.profile_extras().unwrap()).is_empty());
    }
    #[test]
    fn concurrent_profile_fields_merge_and_blank_bootstrap_cannot_erase_profile() {
        let (_a, a) = db("profile-a");
        let (_b, b) = db("profile-b");
        for (db, name) in [(&a, "Alice"), (&b, "")] {
            let data = serde_json::json!({"display_name":name,"summary":""}).to_string();
            db.connect()
                .unwrap()
                .execute("INSERT INTO account_profile VALUES(1,?1)", [&data])
                .unwrap();
            db.set_local_meta("account_profile_config", &data).unwrap();
            capture(db).unwrap();
        }
        for r in records(&a, false, 0).unwrap() {
            apply(&b, &r).unwrap();
        }
        for r in records(&b, false, 0).unwrap() {
            apply(&a, &r).unwrap();
        }
        assert_eq!(
            current_profile(&b).unwrap().unwrap()["display_name"],
            "Alice"
        );
        a.connect()
            .unwrap()
            .execute(
                "UPDATE account_profile SET data=json_set(data,'$.display_name','New name')",
                [],
            )
            .unwrap();
        b.connect()
            .unwrap()
            .execute(
                "UPDATE account_profile SET data=json_set(data,'$.summary','New biography')",
                [],
            )
            .unwrap();
        capture(&a).unwrap();
        capture(&b).unwrap();
        for r in records(&a, false, 0).unwrap() {
            apply(&b, &r).unwrap();
        }
        for r in records(&b, false, 0).unwrap() {
            apply(&a, &r).unwrap();
        }
        assert_eq!(current_profile(&a).unwrap(), current_profile(&b).unwrap());
        assert_eq!(
            current_profile(&b).unwrap().unwrap()["summary"],
            "New biography"
        );
    }
}

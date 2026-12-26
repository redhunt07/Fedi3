//! Independent additive journal namespace: existing relay schemas remain readable.
use super::*;
use crate::receipts::{LogHead, ReceiptEvent, ReceiptSigner};
use fedi3_protocol::receipts::{chain_hash, sha256};

/// One link of the public chain, and the signed receipt of the account it belongs to.
struct Link {
    sequence: i64,
    username: String,
    created_at_ms: i64,
    previous_hash: String,
    hash: String,
    commitment: String,
    /// Empty once the account is deleted: only the public commitment remains.
    stored_envelope: String,
}

/// Continues the chain from `head`. Returns the rows to store and every signed receipt.
fn extend_chain(
    head: &mut LogHead,
    events: &[(String, ReceiptEvent)],
    accounts: &std::collections::HashSet<String>,
    signer: &ReceiptSigner,
) -> Result<(Vec<Link>, Vec<String>)> {
    let key = ed25519_dalek::SigningKey::from_bytes(&signer.secret);
    let mut links = Vec::with_capacity(events.len());
    let mut receipts = Vec::with_capacity(events.len());
    for (user, event) in events {
        let previous_hash = head.hash.clone();
        let payload = serde_json::to_vec(&serde_json::json!({
            "schema":"fedi3-forward-receipt/v1", "sequence":head.sequence+1,
            "previous_hash":previous_hash, "relay":signer.relay, "event":event
        }))?;
        let commitment = sha256(&payload);
        head.sequence += 1;
        head.hash = chain_hash(head.sequence, &previous_hash, &commitment);
        let signature = key.sign(&payload);
        let receipt = serde_json::json!({"algorithm":"ed25519","payload_b64":B64.encode(payload),
            "signature_b64":B64.encode(signature.to_bytes()),"public_key_b64":signer.public,"commitment":commitment})
        .to_string();
        let exists = accounts.contains(user);
        links.push(Link {
            sequence: head.sequence as i64,
            username: if exists { user.clone() } else { String::new() },
            created_at_ms: event.timestamp_ms,
            previous_hash,
            hash: head.hash.clone(),
            commitment,
            stored_envelope: if exists {
                receipt.clone()
            } else {
                String::new()
            },
        });
        receipts.push(receipt);
    }
    Ok((links, receipts))
}

impl Db {
    /// Appends the events in order, in one transaction. Every append locks the head of the
    /// chain and waits for the disk, so one transaction each would cap the whole relay at
    /// the speed of its disk.
    pub(super) fn append_forward_receipts(
        &self,
        events: &[(String, ReceiptEvent)],
        signer: &ReceiptSigner,
        ttl_secs: u64,
        max_rows: u64,
    ) -> Result<Vec<String>> {
        let cutoff = now_ms().saturating_sub(ttl_secs.min(365 * 86400) as i64 * 1000);
        let mut names: Vec<&str> = events.iter().map(|(user, _)| user.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        let trim_to = |head: &LogHead, boundary: i64| {
            (head.sequence.saturating_sub(max_rows)).max(boundary.saturating_sub(1).max(0) as u64)
        };
        match self.driver {
            DbDriver::Sqlite => {
                let mut connection = self.open_sqlite_conn()?;
                let tx = connection
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let mut accounts = std::collections::HashSet::new();
                for name in names {
                    if tx
                        .prepare_cached("SELECT 1 FROM users WHERE username=?1")?
                        .exists([name])?
                    {
                        accounts.insert(name.to_owned());
                    }
                }
                let raw: Option<String> = tx
                    .query_row(
                        "SELECT value FROM relay_meta WHERE key='forward_log_head'",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?;
                let mut head: LogHead = raw
                    .map(|s| serde_json::from_str(&s))
                    .transpose()?
                    .unwrap_or_default();
                let (links, receipts) = extend_chain(&mut head, events, &accounts, signer)?;
                for link in &links {
                    tx.prepare_cached("INSERT INTO forward_receipts(seq,username,created_at_ms,previous_hash,entry_hash,payload_hash,envelope_json) VALUES (?1,?2,?3,?4,?5,?6,?7)")?
                        .execute(params![link.sequence,link.username,link.created_at_ms,link.previous_hash,link.hash,link.commitment,link.stored_envelope])?;
                }
                let boundary: i64 = tx.query_row(
                    "SELECT COALESCE(MIN(seq),?1) FROM forward_receipts WHERE created_at_ms>=?2",
                    params![head.sequence as i64 + 1, cutoff],
                    |r| r.get(0),
                )?;
                let trim = trim_to(&head, boundary);
                if trim > head.anchor_sequence {
                    if let Some(hash) = tx
                        .query_row(
                            "SELECT entry_hash FROM forward_receipts WHERE seq=?1",
                            [trim as i64],
                            |r| r.get::<_, String>(0),
                        )
                        .optional()?
                    {
                        head.anchor_sequence = trim;
                        head.anchor_hash = hash;
                        tx.execute("DELETE FROM forward_receipts WHERE seq<=?1", [trim as i64])?;
                    }
                }
                tx.execute("INSERT INTO relay_meta(key,value) VALUES ('forward_log_head',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(&head)?])?;
                tx.commit()?;
                Ok(receipts)
            }
            DbDriver::Postgres => {
                let mut connection = self.open_pg_conn()?;
                let mut tx = connection.transaction()?;
                // Match account deletion's user-first lock order. Late events retain
                // only their public commitment once the account has been deleted.
                let accounts = tx
                    .query(
                        "SELECT username FROM users WHERE username=ANY($1) ORDER BY username FOR KEY SHARE",
                        &[&names],
                    )?
                    .iter()
                    .map(|row| row.get(0))
                    .collect();
                tx.execute("INSERT INTO relay_meta(key,value) VALUES ('forward_log_head',$1) ON CONFLICT(key) DO NOTHING", &[&serde_json::to_string(&LogHead::default())?])?;
                let raw: String = tx
                    .query_one(
                        "SELECT value FROM relay_meta WHERE key='forward_log_head' FOR UPDATE",
                        &[],
                    )?
                    .get(0);
                let mut head: LogHead = serde_json::from_str(&raw)?;
                let (links, receipts) = extend_chain(&mut head, events, &accounts, signer)?;
                let text = |field: fn(&Link) -> &str| links.iter().map(field).collect::<Vec<_>>();
                let sequences: Vec<i64> = links.iter().map(|l| l.sequence).collect();
                let times: Vec<i64> = links.iter().map(|l| l.created_at_ms).collect();
                tx.execute(
                    "INSERT INTO forward_receipts(seq,username,created_at_ms,previous_hash,entry_hash,payload_hash,envelope_json)
                     SELECT * FROM UNNEST($1::bigint[],$2::text[],$3::bigint[],$4::text[],$5::text[],$6::text[],$7::text[])",
                    &[
                        &sequences,
                        &text(|l| &l.username),
                        &times,
                        &text(|l| &l.previous_hash),
                        &text(|l| &l.hash),
                        &text(|l| &l.commitment),
                        &text(|l| &l.stored_envelope),
                    ],
                )?;
                let boundary:i64=tx.query_one("SELECT COALESCE(MIN(seq),$1) FROM forward_receipts WHERE created_at_ms>=$2",&[&(head.sequence as i64+1),&cutoff])?.get(0);
                let trim = trim_to(&head, boundary);
                if trim > head.anchor_sequence {
                    let row = tx.query(
                        "SELECT entry_hash FROM forward_receipts WHERE seq=$1",
                        &[&(trim as i64)],
                    )?;
                    if let Some(row) = row.first() {
                        head.anchor_sequence = trim;
                        head.anchor_hash = row.get(0);
                        tx.execute(
                            "DELETE FROM forward_receipts WHERE seq<=$1",
                            &[&(trim as i64)],
                        )?;
                    }
                }
                tx.execute(
                    "UPDATE relay_meta SET value=$1 WHERE key='forward_log_head'",
                    &[&serde_json::to_string(&head)?],
                )?;
                tx.commit()?;
                Ok(receipts)
            }
        }
    }

    pub(super) fn forward_receipt_rows(
        &self,
        user: Option<&str>,
        after: i64,
        limit: i64,
    ) -> Result<Vec<serde_json::Value>> {
        let limit = limit.clamp(1, 200);
        let username = user.unwrap_or("");
        self.query(
            "SELECT seq,previous_hash,entry_hash,payload_hash,envelope_json FROM forward_receipts
             WHERE seq>?1 AND (?2='' OR username=?2) ORDER BY seq LIMIT ?3",
            &[&after, &username, &limit],
            |r| {
                if user.is_some() {
                    return Ok(serde_json::from_str(&r.get::<String>(4)?)?);
                }
                Ok(serde_json::json!({
                    "sequence": r.get::<i64>(0)?,
                    "previous_hash": r.get::<String>(1)?,
                    "hash": r.get::<String>(2)?,
                    "commitment": r.get::<String>(3)?,
                }))
            },
        )
    }
}

impl Db {
    pub(super) fn prune_forward_receipts(&self, ttl_secs: u64) -> Result<()> {
        let cutoff = now_ms().saturating_sub(ttl_secs.min(365 * 86400) as i64 * 1000);
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                let raw: Option<String> = tx
                    .query_row(
                        "SELECT value FROM relay_meta WHERE key='forward_log_head'",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(raw) = raw {
                    let mut head: LogHead = serde_json::from_str(&raw)?;
                    let first:i64=tx.query_row("SELECT COALESCE(MIN(seq),?1) FROM forward_receipts WHERE created_at_ms>=?2",params![head.sequence as i64+1,cutoff],|r|r.get(0))?;
                    let trim = first.saturating_sub(1) as u64;
                    if trim > head.anchor_sequence {
                        let hash: String = tx.query_row(
                            "SELECT entry_hash FROM forward_receipts WHERE seq=?1",
                            [trim as i64],
                            |r| r.get(0),
                        )?;
                        head.anchor_sequence = trim;
                        head.anchor_hash = hash;
                        tx.execute("DELETE FROM forward_receipts WHERE seq<=?1", [trim as i64])?;
                        tx.execute(
                            "UPDATE relay_meta SET value=?1 WHERE key='forward_log_head'",
                            [serde_json::to_string(&head)?],
                        )?;
                    }
                }
                tx.commit()?;
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                let rows = tx.query(
                    "SELECT value FROM relay_meta WHERE key='forward_log_head' FOR UPDATE",
                    &[],
                )?;
                if let Some(row) = rows.first() {
                    let raw: String = row.get(0);
                    let mut head: LogHead = serde_json::from_str(&raw)?;
                    let first:i64=tx.query_one("SELECT COALESCE(MIN(seq),$1) FROM forward_receipts WHERE created_at_ms>=$2",&[&(head.sequence as i64+1),&cutoff])?.get(0);
                    let trim = first.saturating_sub(1) as u64;
                    if trim > head.anchor_sequence {
                        let hash: String = tx
                            .query_one(
                                "SELECT entry_hash FROM forward_receipts WHERE seq=$1",
                                &[&(trim as i64)],
                            )?
                            .get(0);
                        head.anchor_sequence = trim;
                        head.anchor_hash = hash;
                        tx.execute(
                            "DELETE FROM forward_receipts WHERE seq<=$1",
                            &[&(trim as i64)],
                        )?;
                        tx.execute(
                            "UPDATE relay_meta SET value=$1 WHERE key='forward_log_head'",
                            &[&serde_json::to_string(&head)?],
                        )?;
                    }
                }
                tx.commit()?;
            }
        }
        Ok(())
    }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Which notes the relay may store and show, and how deleted ones disappear.
//!
//! Relay search, peer sync and the offline outbox cache are readable by anyone,
//! so only notes addressed to the public collection belong there. Removed notes
//! leave a tombstone: it stops a peer that still has the note from bringing it
//! back, and tells peers to remove their copy.
use super::sql::pg;
use super::*;
use std::collections::HashSet;

const PUBLIC_NOTES_PURGE_KEY: &str = "public_notes_purge_v1";
const PURGE_BATCH: i64 = 500;
const MAX_SYNC_TOMBSTONES: i64 = 500;
/// Peers ask for changes since the newest note they saw. The overlap covers
/// deletions that were being written while that note was served.
const TOMBSTONE_OVERLAP_MS: i64 = 60_000;

fn names_public(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(s) => matches!(
            s.as_str(),
            "https://www.w3.org/ns/activitystreams#Public" | "as:Public" | "Public"
        ),
        serde_json::Value::Array(items) => items.iter().any(names_public),
        _ => false,
    }
}

/// Public and unlisted notes. A note without an audience counts as private.
pub(super) fn is_public(object: &serde_json::Value) -> bool {
    ["to", "cc", "audience"]
        .iter()
        .any(|key| object.get(*key).is_some_and(names_public))
}

/// Copies the audience of a `Create`/`Update` to its note when the note has none.
pub(super) fn with_activity_audience(
    note: &serde_json::Value,
    activity: &serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    let mut note = note.clone();
    let keys = ["to", "cc", "audience"];
    if keys.iter().all(|key| note.get(*key).is_none()) {
        for key in keys {
            if let Some(value) = activity.get(key) {
                note[key] = value.clone();
            }
        }
    }
    note
}

/// The answer to these requests may include what only the caller may read.
pub(super) fn request_is_authenticated(headers: &HeaderMap) -> bool {
    [
        "signature",
        "signature-input",
        "authorization",
        "cookie",
        "x-fedi3-internal",
    ]
    .iter()
    .any(|name| headers.contains_key(*name))
}

fn note_of_item(item: &serde_json::Value) -> Option<&serde_json::Value> {
    if item.get("type").and_then(|t| t.as_str()) == Some("Note") {
        return Some(item);
    }
    item.get("object").filter(|object| object.is_object())
}

fn item_is_public(item: &serde_json::Value) -> bool {
    match note_of_item(item) {
        Some(note)
            if ["to", "cc", "audience"]
                .iter()
                .any(|k| note.get(*k).is_some()) =>
        {
            is_public(note)
        }
        _ => is_public(item),
    }
}

/// Removes non-public entries from an outbox document, whatever its shape.
pub(super) fn retain_public_items(value: &mut serde_json::Value) {
    for key in ["items", "orderedItems"] {
        if let Some(items) = value.get_mut(key).and_then(|v| v.as_array_mut()) {
            items.retain(item_is_public);
        }
    }
}

pub(super) fn public_outbox(json: &str) -> Option<String> {
    let mut value: serde_json::Value = serde_json::from_str(json).ok()?;
    retain_public_items(&mut value);
    serde_json::to_string(&value).ok()
}

/// Removes deleted notes from the outbox copy served while the user is offline.
pub(super) async fn without_deleted_items(state: &AppState, json: String) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&json) else {
        return json;
    };
    let ids = ["items", "orderedItems"]
        .iter()
        .filter_map(|key| value.get(*key).and_then(|v| v.as_array()))
        .flatten()
        .filter_map(|item| note_id(note_of_item(item)?))
        .collect::<Vec<_>>();
    let deleted = tombstoned(state, ids).await;
    if deleted.is_empty() {
        return json;
    }
    for key in ["items", "orderedItems"] {
        if let Some(items) = value.get_mut(key).and_then(|v| v.as_array_mut()) {
            items.retain(|item| {
                note_of_item(item)
                    .and_then(note_id)
                    .is_none_or(|id| !deleted.contains(&id))
            });
        }
    }
    value.to_string()
}

pub(super) fn note_id(note: &serde_json::Value) -> Option<String> {
    note.get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(super) async fn tombstoned(state: &AppState, ids: Vec<String>) -> HashSet<String> {
    if ids.is_empty() {
        return HashSet::new();
    }
    state
        .db
        .run(move |db| db.tombstoned_notes(&ids))
        .await
        .unwrap_or_default()
}

/// Whether the actor that signed a request may change the note.
///
/// Accounts of one Fedi3 relay hold their own keys, so sharing the host is not
/// enough when the note address names an account.
fn signer_owns_note(signer: &str, note_id: &str, author: Option<&str>) -> bool {
    note_id.starts_with(&format!("{}/", signer.trim_end_matches('/')))
        || (author == Some(signer)
            && !note_id.contains("/users/")
            && origin_of(note_id).is_some()
            && origin_of(note_id) == origin_of(signer))
}

/// Whether `relay_url` is the home of the note, so that its word on it counts.
pub(super) fn relay_hosts_note(relay_url: &str, note_id: &str) -> bool {
    let authority = |url: &str| Some(url.parse::<http::Uri>().ok()?.authority()?.to_string());
    match (authority(relay_url), authority(note_id)) {
        (Some(relay), Some(note)) => note == relay || note.ends_with(&format!(".{relay}")),
        _ => false,
    }
}

/// The public post of a local user at `path`, as their device last published it.
pub(super) async fn public_copy(state: &AppState, user: &str, path: &str) -> Option<String> {
    if !path.starts_with(&format!("/users/{user}/objects/")) {
        return None;
    }
    let id = format!("{}{path}", user_base_url(&state.cfg, user));
    if !tombstoned(state, vec![id.clone()]).await.is_empty() {
        return None;
    }
    let json = state
        .db
        .run(move |db| db.relay_note_json(&id))
        .await
        .ok()
        .flatten()?;
    let mut note: serde_json::Value = serde_json::from_str(&json).ok()?;
    if !is_public(&note) || relay_story_expired(&note) {
        return None;
    }
    fedi3_protocol::jsonld::add_context(&mut note);
    Some(note.to_string())
}

fn is_note_of_local_user(user: &str, note_id: &str) -> bool {
    note_id.contains(&format!("/users/{user}/"))
}

pub(super) fn meili_note_doc(note: &RelayNoteIndex) -> MeiliNoteDoc {
    MeiliNoteDoc {
        id: meili_doc_id(&note.note_id),
        note_json: note.note_json.clone(),
        content_text: note.content_text.clone(),
        content_html: note.content_html.clone(),
        tags: note.tags.clone(),
        created_at_ms: note.created_at_ms,
    }
}

/// Returns whether the index is up to date for this note.
async fn index_note(state: &AppState, note: &serde_json::Value, from_author: bool) -> bool {
    let Some(indexed) = note_to_index(note) else {
        return true;
    };
    // The relay answers for its own users with these copies: nobody else may write one.
    if !from_author && relay_hosts_note(&relay_self_base(&state.cfg), &indexed.note_id) {
        return true;
    }
    match state.db.upsert_relay_note(&indexed, from_author).await {
        Ok(stored) => {
            if stored {
                state.meili_index_note(meili_note_doc(&indexed));
            }
            true
        }
        Err(e) => {
            error!("relay note indexing failed: {e:#}");
            false
        }
    }
}

pub(super) async fn remove_notes(
    state: &AppState,
    ids: Vec<String>,
    signed: bool,
) -> Result<usize> {
    if ids.is_empty() {
        return Ok(0);
    }
    let removed = state
        .db
        .run(move |db| db.delete_relay_notes(&ids, signed))
        .await?;
    if !removed.is_empty() {
        if let Some(cache) = state.search_cache.as_ref() {
            cache.clear_notes().await;
        }
        if let Some(indexer) = state.meili_indexer.as_ref() {
            indexer.delete_notes(removed.iter().map(|id| meili_doc_id(id)).collect());
        }
    }
    Ok(removed.len())
}

async fn is_known_author(state: &AppState, signer: &str, note_id: &str) -> bool {
    let note_id = note_id.to_string();
    let author = state
        .db
        .run(move |db| db.relay_note_author(&note_id))
        .await
        .ok()
        .flatten()
        .flatten();
    author.as_deref() == Some(signer)
}

/// Indexes the public notes of an activity whose signature was verified, and
/// withdraws a note that its author made private.
pub(super) async fn index_signed_activity(state: &AppState, signer: &str, body: &Bytes) {
    let Ok(activity) = serde_json::from_slice::<serde_json::Value>(body) else {
        return;
    };
    for note in extract_notes_from_value(&activity) {
        let Some(id) = note_id(&note) else { continue };
        let author = note.get("attributedTo").and_then(|v| v.as_str());
        // The address does not say it when the identity lives on another host than the
        // posts. Then only the author of the copy we already have may change it.
        let from_author = signer_owns_note(signer, &id, author)
            || (author == Some(signer) && is_known_author(state, signer, &id).await);
        if is_public(&note) {
            index_note(state, &note, from_author).await;
        } else if from_author {
            if let Err(e) = remove_notes(state, vec![id], false).await {
                error!("relay note withdrawal failed: {e:#}");
            }
        }
    }
}

/// Applies a verified `Delete`. Returns whether the body was one.
pub(super) async fn apply_signed_delete(
    state: &AppState,
    signer: &str,
    body: &Bytes,
) -> Result<bool> {
    let Ok(activity) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Ok(false);
    };
    if activity.get("type").and_then(|t| t.as_str()) != Some("Delete") {
        return Ok(false);
    }
    let Some(target) = activity.get("object").and_then(|object| {
        object
            .as_str()
            .map(|s| s.trim().to_string())
            .or_else(|| note_id(object))
    }) else {
        return Ok(true);
    };
    let ids = if target == signer {
        let actors = vec![signer.to_string()];
        state
            .db
            .run(move |db| db.relay_notes_of(&actors, None))
            .await?
            .into_iter()
            .filter(|id| signer_owns_note(signer, id, Some(signer)))
            .collect()
    } else {
        let wanted = target.clone();
        match state
            .db
            .run(move |db| db.relay_note_author(&wanted))
            .await?
        {
            Some(author) if signer_owns_note(signer, &target, author.as_deref()) => vec![target],
            _ => Vec::new(),
        }
    };
    remove_notes(state, ids, true).await?;
    Ok(true)
}

/// Removes the notes that a peer relay reports as deleted, limited to notes
/// that live on that relay: anyone can announce a relay.
pub(super) async fn apply_peer_deletions(state: &AppState, relay_url: &str, ids: Vec<String>) {
    let self_url = relay_self_base(&state.cfg);
    let ids = ids
        .into_iter()
        .take(MAX_SYNC_TOMBSTONES as usize)
        .filter(|id| relay_hosts_note(relay_url, id) && !relay_hosts_note(&self_url, id))
        .collect();
    if let Err(e) = remove_notes(state, ids, false).await {
        error!(%relay_url, "peer note deletion failed: {e:#}");
    }
}

/// What a full read of a local outbox showed.
#[derive(Clone, Default)]
pub(super) struct OutboxScan {
    seen: HashSet<String>,
    published: Vec<i64>,
}

impl OutboxScan {
    /// Adds the page that follows the ones already scanned.
    pub(super) fn extend(&mut self, page: &OutboxScan) {
        self.seen.extend(page.seen.iter().cloned());
        self.published.extend(&page.published);
    }

    /// Returns whether every note of the page was indexed.
    pub(super) async fn index_page(
        &mut self,
        state: &AppState,
        user: &str,
        page: &serde_json::Value,
    ) -> bool {
        let mut indexed = true;
        for note in extract_notes_from_value(page) {
            let Some(id) = note_id(&note).filter(|_| is_public(&note)) else {
                continue;
            };
            let own = is_note_of_local_user(user, &id);
            indexed &= index_note(state, &note, own).await;
            if own {
                self.published.extend(published_ms(&note));
                self.seen.insert(id);
            }
        }
        indexed
    }

    /// Oldest publication date the scan covers: `Some(None)` when it reached the
    /// end of the outbox, `None` when its order does not allow a conclusion.
    fn covered_from(&self, complete: bool) -> Option<Option<i64>> {
        if complete {
            return Some(None);
        }
        let ordered = self.published.windows(2).all(|pair| pair[0] >= pair[1]);
        self.published.last().filter(|_| ordered).map(|v| Some(*v))
    }

    /// Removes the indexed notes of the user that the outbox no longer shows.
    /// Clients do not send the relay their own deletions, so this is how the
    /// relay learns about them.
    pub(super) async fn remove_missing(
        self,
        state: &AppState,
        user: &str,
        complete: bool,
    ) -> Result<usize> {
        let Some(after) = self.covered_from(complete) else {
            return Ok(0);
        };
        let mut actors = vec![format!("{}/users/{user}", user_base_url(&state.cfg, user))];
        if let Some(json) = state.db.get_actor_cache(user).await? {
            actors.extend(extract_actor_ids_from_json(&json).0);
        }
        let missing = state
            .db
            .run(move |db| db.relay_notes_of(&actors, after))
            .await?
            .into_iter()
            .filter(|id| is_note_of_local_user(user, id) && !self.seen.contains(id))
            .collect();
        remove_notes(state, missing, false).await
    }
}

/// One-time removal of what earlier versions stored without checking the
/// audience. Reads filter as well, so nothing private is served meanwhile.
pub(super) async fn purge_private_notes(state: &AppState) -> Result<()> {
    if state
        .db
        .relay_meta_get(PUBLIC_NOTES_PURGE_KEY)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let mut removed = 0usize;
    let mut after = String::new();
    loop {
        let from = after.clone();
        let batch = state
            .db
            .run(move |db| db.relay_notes_page(&from, PURGE_BATCH))
            .await?;
        let Some((last, _, _)) = batch.last() else {
            break;
        };
        after = last.clone();
        let private = batch
            .into_iter()
            .filter(|(_, json, _)| {
                !serde_json::from_str::<serde_json::Value>(json).is_ok_and(|note| is_public(&note))
            })
            .map(|(id, _, _)| id)
            .collect::<Vec<_>>();
        removed += private.len();
        state
            .db
            .run(move |db| db.purge_relay_notes(&private))
            .await?;
    }
    let outboxes = state.db.run(|db| db.purge_cached_outboxes()).await?;
    if let Some(search) = state.search.as_ref() {
        rebuild_meili_notes(state, search).await?;
    }
    state
        .db
        .relay_meta_set(PUBLIC_NOTES_PURGE_KEY, &now_ms().to_string())
        .await?;
    info!(
        removed,
        outboxes, "removed non-public notes from the relay index"
    );
    Ok(())
}

/// Meilisearch has no usable audience field, so its notes are written again
/// from the cleaned database.
async fn rebuild_meili_notes(state: &AppState, search: &MeiliSearch) -> Result<()> {
    search.delete_all_notes().await?;
    let mut after = String::new();
    loop {
        let from = after.clone();
        let batch = state
            .db
            .run(move |db| db.relay_notes_page(&from, PURGE_BATCH))
            .await?;
        let Some((last, _, _)) = batch.last() else {
            break;
        };
        after = last.clone();
        let docs = batch
            .iter()
            .filter_map(|(_, json, created_at_ms)| {
                let mut note = note_to_index(&serde_json::from_str(json).ok()?)?;
                note.created_at_ms = *created_at_ms;
                Some(meili_note_doc(&note))
            })
            .collect::<Vec<_>>();
        search.upsert_notes(&docs).await?;
    }
    Ok(())
}

impl Db {
    /// Removes notes without a tombstone.
    fn purge_relay_notes(&self, ids: &[String]) -> Result<()> {
        self.remove_relay_notes(ids, None).map(|_| ())
    }

    /// Removes notes and remembers it. Returns the notes that were stored.
    fn delete_relay_notes(&self, ids: &[String], signed: bool) -> Result<Vec<String>> {
        self.remove_relay_notes(ids, Some(signed))
    }

    fn remove_relay_notes(&self, ids: &[String], tombstone: Option<bool>) -> Result<Vec<String>> {
        const DELETE_NOTE: &str = "DELETE FROM relay_notes WHERE note_id=?1";
        const DELETE_TAGS: &str = "DELETE FROM relay_note_tags WHERE note_id=?1";
        const ADD_TOMBSTONE: &str = "INSERT INTO relay_note_tombstones(note_id, deleted_at_ms, signed) VALUES (?1, ?2, ?3)
            ON CONFLICT(note_id) DO UPDATE SET deleted_at_ms=excluded.deleted_at_ms, signed=excluded.signed";
        const CONFIRM_TOMBSTONE: &str =
            "UPDATE relay_note_tombstones SET signed=1 WHERE note_id=?1";
        let mut removed = Vec::new();
        if ids.is_empty() {
            return Ok(removed);
        }
        let now = now_ms();
        match self.driver {
            DbDriver::Sqlite => {
                let mut conn = self.open_sqlite_conn()?;
                let tx =
                    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                for id in ids {
                    if tx.execute(DELETE_NOTE, params![id])? > 0 {
                        tx.execute(DELETE_TAGS, params![id])?;
                        if let Some(signed) = tombstone {
                            tx.execute(ADD_TOMBSTONE, params![id, now, i64::from(signed)])?;
                        }
                        removed.push(id.clone());
                    } else if tombstone == Some(true) {
                        tx.execute(CONFIRM_TOMBSTONE, params![id])?;
                    }
                }
                tx.commit()?;
            }
            DbDriver::Postgres => {
                let mut conn = self.open_pg_conn()?;
                let mut tx = conn.transaction()?;
                for id in ids {
                    if tx.execute(&pg(DELETE_NOTE), &[id])? > 0 {
                        tx.execute(&pg(DELETE_TAGS), &[id])?;
                        if let Some(signed) = tombstone {
                            tx.execute(&pg(ADD_TOMBSTONE), &[id, &now, &i64::from(signed)])?;
                        }
                        removed.push(id.clone());
                    } else if tombstone == Some(true) {
                        tx.execute(&pg(CONFIRM_TOMBSTONE), &[id])?;
                    }
                }
                tx.commit()?;
            }
        }
        Ok(removed)
    }

    /// `None` when the note is not stored, `Some(None)` when it has no author.
    fn relay_note_author(&self, id: &str) -> Result<Option<Option<String>>> {
        self.query_opt(
            "SELECT actor_id FROM relay_notes WHERE note_id=?1",
            &[&id],
            |r| r.get(0),
        )
    }

    fn relay_note_json(&self, id: &str) -> Result<Option<String>> {
        self.query_opt(
            "SELECT note_json FROM relay_notes WHERE note_id=?1",
            &[&id],
            |r| r.get(0),
        )
    }

    /// Notes written by `actors`, optionally only those published after a date.
    fn relay_notes_of(&self, actors: &[String], after: Option<i64>) -> Result<Vec<String>> {
        let after = after.unwrap_or(i64::MIN);
        let mut out = Vec::new();
        for actor in actors {
            out.extend(self.query(
                "SELECT note_id FROM relay_notes WHERE actor_id=?1 AND COALESCE(published_ms, created_at_ms) > ?2",
                &[actor, &after],
                |r| r.get::<String>(0),
            )?);
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    /// `(note_id, note_json, created_at_ms)` in `note_id` order.
    fn relay_notes_page(&self, after: &str, limit: i64) -> Result<Vec<(String, String, i64)>> {
        self.query(
            "SELECT note_id, note_json, created_at_ms FROM relay_notes WHERE note_id > ?1 ORDER BY note_id LIMIT ?2",
            &[&after, &limit],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    fn tombstoned_notes(&self, ids: &[String]) -> Result<HashSet<String>> {
        const SQL: &str = "SELECT 1 FROM relay_note_tombstones WHERE note_id=?1";
        let mut out = HashSet::new();
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                let mut stmt = conn.prepare(SQL)?;
                for id in ids {
                    if stmt.exists(params![id])? {
                        out.insert(id.clone());
                    }
                }
            }
            DbDriver::Postgres => {
                let rows = self.open_pg_conn()?.query(
                    "SELECT note_id FROM relay_note_tombstones WHERE note_id = ANY($1)",
                    &[&ids],
                )?;
                out.extend(rows.iter().map(|r| r.get::<_, String>(0)));
            }
        }
        Ok(out)
    }

    /// Newest deletions for peer sync.
    pub(super) fn relay_note_tombstones(&self, since: Option<i64>) -> Result<Vec<String>> {
        const SQL: &str = "SELECT note_id FROM relay_note_tombstones WHERE deleted_at_ms >= ?1 ORDER BY deleted_at_ms DESC LIMIT ?2";
        let since = since.unwrap_or(0).saturating_sub(TOMBSTONE_OVERLAP_MS);
        match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                let mut stmt = conn.prepare(SQL)?;
                let rows = stmt.query_map(params![since, MAX_SYNC_TOMBSTONES], |r| r.get(0))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            }
            DbDriver::Postgres => Ok(self
                .open_pg_conn()?
                .query(&pg(SQL), &[&since, &MAX_SYNC_TOMBSTONES])?
                .iter()
                .map(|r| r.get(0))
                .collect()),
        }
    }

    /// Tombstones outlive the notes, so a peer's older copy cannot come back.
    pub(super) fn cleanup_note_tombstones(&self, notes_ttl_secs: u64) -> Result<u64> {
        const SQL: &str = "DELETE FROM relay_note_tombstones WHERE deleted_at_ms < ?1";
        let cutoff = now_ms().saturating_sub((notes_ttl_secs as i64).saturating_mul(2_000));
        match self.driver {
            DbDriver::Sqlite => Ok(self.open_sqlite_conn()?.execute(SQL, params![cutoff])? as u64),
            DbDriver::Postgres => Ok(self.open_pg_conn()?.execute(&pg(SQL), &[&cutoff])?),
        }
    }

    /// Rewrites cached outboxes that hold private entries. Returns how many.
    fn purge_cached_outboxes(&self) -> Result<usize> {
        const LIST: &str = "SELECT username FROM user_collection_cache WHERE kind='outbox'";
        let users: Vec<String> = match self.driver {
            DbDriver::Sqlite => {
                let conn = self.open_sqlite_conn()?;
                let mut stmt = conn.prepare(LIST)?;
                let rows = stmt.query_map([], |r| r.get(0))?;
                rows.collect::<rusqlite::Result<_>>()?
            }
            DbDriver::Postgres => self
                .open_pg_conn()?
                .query(LIST, &[])?
                .iter()
                .map(|r| r.get(0))
                .collect(),
        };
        let mut changed = 0;
        for user in users {
            let Some(json) = self.get_collection_cache(&user, "outbox")? else {
                continue;
            };
            let Ok(before) = serde_json::from_str::<serde_json::Value>(&json) else {
                continue;
            };
            let mut after = before.clone();
            retain_public_items(&mut after);
            if after != before {
                self.upsert_collection_cache(&user, "outbox", &after.to_string())?;
                changed += 1;
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{test_cfg, test_db, test_state};
    use super::*;

    const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";
    const BOB: &str = "https://remote.example/users/bob";

    fn note(id: &str, to: serde_json::Value) -> serde_json::Value {
        serde_json::json!({"id": id, "type": "Note", "attributedTo": BOB, "content": "x #tag",
            "tag": [{"type": "Hashtag", "name": "#tag"}], "to": to})
    }

    fn stored(note: &serde_json::Value) -> RelayNoteIndex {
        note_to_index(note).unwrap()
    }

    /// A row as written by versions that did not check the audience.
    fn unchecked(id: &str, json: &serde_json::Value) -> RelayNoteIndex {
        let mut row = stored(&note(id, PUBLIC.into()));
        row.note_json = json.to_string();
        row
    }

    fn ids(db: &Db) -> Vec<String> {
        db.relay_notes_page("", 100)
            .unwrap()
            .into_iter()
            .map(|row| row.0)
            .collect()
    }

    #[test]
    fn only_public_and_unlisted_notes_are_indexed() {
        let followers = format!("{BOB}/followers");
        assert!(is_public(&note("n", PUBLIC.into())));
        assert!(is_public(&note("n", serde_json::json!(["as:Public"]))));
        assert!(is_public(
            &serde_json::json!({"to": [followers], "cc": [PUBLIC]})
        ));
        assert!(note_to_index(&note("n", serde_json::json!([followers]))).is_none());
        assert!(note_to_index(&note("n", "https://a.example/users/a".into())).is_none());
        assert!(note_to_index(&serde_json::json!({"id": "n", "type": "Note"})).is_none());

        // The note takes the audience of its Create, never the one of a boost.
        let bare = serde_json::json!({"id": "n", "type": "Note"});
        let wrap = |ty: &str| serde_json::json!({"type": ty, "to": [PUBLIC], "object": bare});
        assert!(is_public(&extract_notes_from_value(&wrap("Create"))[0]));
        assert!(!is_public(&extract_notes_from_value(&wrap("Announce"))[0]));
    }

    #[test]
    fn cached_outbox_keeps_only_public_items() {
        let page = serde_json::json!({"next": "n", "orderedItems": [
            {"type": "Create", "to": [PUBLIC], "object": note("a", PUBLIC.into())},
            {"type": "Create", "to": [PUBLIC], "object": note("b", format!("{BOB}/followers").into())},
            {"type": "Announce", "to": [PUBLIC], "object": "https://x.example/n"},
            {"type": "Announce", "to": [format!("{BOB}/followers")], "object": "https://x.example/n"},
        ]});
        let kept: serde_json::Value =
            serde_json::from_str(&public_outbox(&page.to_string()).unwrap()).unwrap();
        assert_eq!(kept["orderedItems"].as_array().unwrap().len(), 2);
        assert_eq!(kept["orderedItems"][0]["object"]["id"], "a");
        assert_eq!(kept["next"], "n");
    }

    #[test]
    fn accounts_of_one_relay_cannot_delete_each_others_notes() {
        let bob = "https://relay.example/users/bob";
        let bob_note = "https://relay.example/users/bob/objects/1";
        let eve = "https://relay.example/users/eve";
        assert!(signer_owns_note(bob, bob_note, Some(bob)));
        assert!(!signer_owns_note(eve, bob_note, Some(bob)));
        assert!(!signer_owns_note(eve, bob_note, Some(eve)));
        assert!(!signer_owns_note(
            "https://relay.example/users/bo",
            bob_note,
            None
        ));
        // Addresses that do not name the account.
        let misskey = "https://mk.example/notes/9";
        let author = "https://mk.example/users/42";
        assert!(signer_owns_note(author, misskey, Some(author)));
        assert!(!signer_owns_note(eve, misskey, Some(eve)));
    }

    #[test]
    fn a_relay_speaks_only_for_its_own_notes() {
        assert!(relay_hosts_note(
            "https://r.example/",
            "https://r.example/users/a/objects/1"
        ));
        assert!(relay_hosts_note(
            "https://r.example",
            "https://a.r.example/users/a/objects/1"
        ));
        assert!(!relay_hosts_note(
            "https://r.example",
            "https://evilr.example/1"
        ));
        assert!(!relay_hosts_note(
            "https://r.example",
            "https://other.example/1"
        ));
    }

    fn check_tombstones(db: &Db) {
        let public = stored(&note("https://remote.example/users/bob/1", PUBLIC.into()));
        let id = vec![public.note_id.clone()];
        assert!(db.upsert_relay_note(&public, false).unwrap());

        // Inferred: others cannot bring the note back, its author can.
        assert_eq!(db.delete_relay_notes(&id, false).unwrap(), id);
        assert_eq!(db.relay_note_tombstones(Some(now_ms())).unwrap(), id);
        assert!(!db.upsert_relay_note(&public, false).unwrap());
        assert!(db.upsert_relay_note(&public, true).unwrap());
        assert!(db.relay_note_tombstones(None).unwrap().is_empty());

        // Signed: final, also when it follows an inferred one.
        db.delete_relay_notes(&id, false).unwrap();
        assert!(db.delete_relay_notes(&id, true).unwrap().is_empty());
        assert!(!db.upsert_relay_note(&public, true).unwrap());
        assert!(ids(db).is_empty());
        assert_eq!(db.tombstoned_notes(&id).unwrap().len(), 1);
        assert_eq!(db.cleanup_note_tombstones(3600).unwrap(), 0);

        // A note that was never stored leaves nothing behind.
        let unknown = vec!["https://remote.example/users/bob/2".to_string()];
        assert!(db.delete_relay_notes(&unknown, true).unwrap().is_empty());
        assert!(db.tombstoned_notes(&unknown).unwrap().is_empty());

        // The other statements, on a second note.
        let mut second = stored(&note("https://remote.example/users/bob/3", PUBLIC.into()));
        second.published_ms = Some(1_000);
        db.upsert_relay_note(&second, true).unwrap();
        let bob = vec![BOB.to_string()];
        assert_eq!(db.relay_notes_of(&bob, None).unwrap().len(), 1);
        assert_eq!(db.relay_notes_of(&bob, Some(999)).unwrap().len(), 1);
        assert!(db.relay_notes_of(&bob, Some(1_000)).unwrap().is_empty());
        assert_eq!(
            db.relay_note_author(&second.note_id).unwrap(),
            Some(Some(BOB.into()))
        );
        assert_eq!(db.relay_note_author("missing").unwrap(), None);
        let tagged = fedi3_protocol::search::SearchQuery::parse("#tag");
        let found = db
            .search_relay_notes(&tagged, 10, None, None, SearchTotalMode::Exact)
            .unwrap();
        assert_eq!((found.items.len(), found.total), (1, 1));
        for (cursor, since) in [(Some(i64::MAX), None), (None, Some(0))] {
            let page = db
                .search_relay_notes(&tagged, 10, cursor, since, SearchTotalMode::None)
                .unwrap();
            assert_eq!(page.items.len(), 1);
        }
        assert_eq!(
            db.search_relay_tags("ta", 10).unwrap(),
            vec![("tag".into(), 1)]
        );
        db.purge_relay_notes(&[second.note_id.clone()]).unwrap();
        assert!(db.tombstoned_notes(&[second.note_id]).unwrap().is_empty());
    }

    async fn check_purge(state: &AppState) {
        let secret = note("private", format!("{BOB}/followers").into());
        let outbox = serde_json::json!({"orderedItems": [
            {"type": "Create", "to": [PUBLIC], "object": note("open", PUBLIC.into())},
            {"type": "Create", "to": [BOB], "object": secret}]});
        state
            .db
            .run(move |db| {
                db.upsert_relay_note(&stored(&note("open", PUBLIC.into())), true)?;
                db.upsert_relay_note(&unchecked("private", &secret), true)?;
                db.upsert_relay_note(&unchecked("broken", &"not a note".into()), true)?;
                db.upsert_collection_cache("alice", "outbox", &outbox.to_string())
            })
            .await
            .unwrap();
        purge_private_notes(state).await.unwrap();
        let (left, cached) = state
            .db
            .run(|db| {
                Ok((
                    ids(db),
                    db.get_collection_cache("alice", "outbox")?.unwrap(),
                ))
            })
            .await
            .unwrap();
        assert_eq!(left, vec!["open"]);
        assert!(cached.contains("\"open\"") && !cached.contains("private"));
        assert!(state
            .db
            .relay_meta_get(PUBLIC_NOTES_PURGE_KEY)
            .await
            .unwrap()
            .is_some());
    }

    #[test]
    fn deleted_notes_stay_deleted_and_hashtags_are_searchable() {
        let (db, _dir) = test_db();
        check_tombstones(&db);
    }

    #[tokio::test]
    async fn private_notes_of_earlier_versions_are_purged() {
        let (state, _dir) = test_state(test_cfg()).await;
        check_purge(&state).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "requires an isolated FEDI3_TEST_POSTGRES_URL database"]
    async fn postgres_note_visibility_matches_sqlite() {
        let (mut state, _dir) = test_state(test_cfg()).await;
        let db = tokio::task::spawn_blocking(|| {
            let (mut db, _dir) = test_db();
            db.driver = DbDriver::Postgres;
            db.db_url = Some(std::env::var("FEDI3_TEST_POSTGRES_URL").unwrap());
            db.pg_pool = OnceLock::new();
            db.init().unwrap();
            check_tombstones(&db);
            db
        })
        .await
        .unwrap();
        state.db = Arc::new(DbDispatch::new(db));
        check_purge(&state).await;
    }

    #[tokio::test]
    async fn peers_pass_on_public_notes_and_their_deletion() {
        let mut cfg = test_cfg();
        cfg.allow_private_remote_fetch = true;
        let (state, _dir) = test_state(cfg).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let own = format!("{url}/users/carol/objects/1");
        let foreign = "https://remote.example/users/bob/1";
        let answer = Arc::new(std::sync::Mutex::new(
            serde_json::json!({"next": null, "items": [
            {"created_at_ms": 5, "note": note(&own, PUBLIC.into())},
            {"created_at_ms": 5, "note": note(foreign, PUBLIC.into())},
            {"created_at_ms": 5, "note": note("https://remote.example/dm", BOB.into())}]}),
        ));
        let served = answer.clone();
        let server = tokio::spawn(async move {
            let app = Router::new().route(
                "/_fedi3/relay/sync/notes",
                get(move || {
                    let body = served.lock().unwrap().clone();
                    async move { axum::Json(body) }
                }),
            );
            axum::serve(listener, app).await.unwrap();
        });
        sync_relay_notes(&state, &url).await.unwrap();
        let mut expected = vec![own.clone(), foreign.to_string()];
        expected.sort();
        assert_eq!(state.db.run(|db| Ok(ids(db))).await.unwrap(), expected);

        // The relay may retract its own note, not one that lives elsewhere.
        *answer.lock().unwrap() =
            serde_json::json!({"next": null, "items": [], "deleted": [own, foreign]});
        sync_relay_notes(&state, &url).await.unwrap();
        assert_eq!(state.db.run(|db| Ok(ids(db))).await.unwrap(), vec![foreign]);
        server.abort();
    }

    #[test]
    fn an_unordered_partial_outbox_proves_nothing() {
        let scan = |published: Vec<i64>| OutboxScan {
            published,
            ..Default::default()
        };
        assert_eq!(scan(vec![9, 7, 7]).covered_from(false), Some(Some(7)));
        assert_eq!(scan(vec![7, 9]).covered_from(false), None);
        assert_eq!(scan(vec![]).covered_from(false), None);
        assert_eq!(scan(vec![7, 9]).covered_from(true), Some(None));
    }
}

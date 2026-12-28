/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Search of posts, people and hashtags on this device.
//!
//! Public posts and accounts are copied to `search_index` as plain text when they are
//! stored, together with an index of their trigrams. A search then reads no JSON and
//! finds a text also in the middle of a word. A post that is not public never enters it,
//! so it cannot be found, whoever wrote it.
use super::*;
use fedi3_protocol::search::{self as rules, SearchQuery};
use rusqlite::types::Value as SqlValue;

pub(super) fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Types of the objects that describe an account.
pub(crate) const ACTOR_TYPES: &[&str] =
    &["Person", "Service", "Organization", "Group", "Application"];
/// Types of the objects that are posts.
const POST_TYPES: &[&str] = &["Note", "Question", "Article"];

const POST: i64 = 0;
const ACCOUNT: i64 = 1;
/// Set in `local_meta` once the objects stored by earlier versions are in the index.
const BACKFILL_DONE: &str = "search_index_v1";
const BACKFILL_BATCH: usize = 300;
/// The trigram index finds only texts of at least three characters.
const TRIGRAM: usize = 3;

pub(super) const SEARCH_SCHEMA: &str = r#"
    CREATE TABLE IF NOT EXISTS search_index (
      id INTEGER PRIMARY KEY,
      object_id TEXT NOT NULL UNIQUE,
      kind INTEGER NOT NULL,
      sort_ms INTEGER NOT NULL,
      author TEXT NOT NULL,
      tags TEXT NOT NULL,
      flags INTEGER NOT NULL,
      text TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_search_index_sort ON search_index(kind, sort_ms DESC);
    CREATE VIRTUAL TABLE IF NOT EXISTS search_index_fts
      USING fts5(text, content='search_index', content_rowid='id', tokenize='trigram');
    CREATE TRIGGER IF NOT EXISTS search_index_insert AFTER INSERT ON search_index BEGIN
      INSERT INTO search_index_fts(rowid, text) VALUES (new.id, new.text);
    END;
    CREATE TRIGGER IF NOT EXISTS search_index_delete AFTER DELETE ON search_index BEGIN
      INSERT INTO search_index_fts(search_index_fts, rowid, text)
        VALUES ('delete', old.id, old.text);
    END;
    CREATE TRIGGER IF NOT EXISTS search_index_update AFTER UPDATE OF text ON search_index
    WHEN old.text IS NOT new.text BEGIN
      INSERT INTO search_index_fts(search_index_fts, rowid, text)
        VALUES ('delete', old.id, old.text);
      INSERT INTO search_index_fts(rowid, text) VALUES (new.id, new.text);
    END;
"#;

/// What the index keeps of one object.
struct Entry {
    kind: i64,
    /// When it was published, if it says so.
    published_ms: Option<i64>,
    /// `name@server` of who wrote a post.
    author: String,
    /// Hashtags between spaces, so that each one is found whole.
    tags: String,
    flags: u8,
    text: String,
}

fn text_of<'a>(object: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    object.get(key).and_then(|v| v.as_str())
}

fn handle(actor_url: &str) -> Option<String> {
    let author = rules::author_of(actor_url)?;
    Some(format!("{}@{}", author.user, author.host?))
}

/// The entry of a public post or of an account, `None` for everything else.
fn entry(object: &serde_json::Value, seen_ms: i64) -> Option<Entry> {
    let ty = text_of(object, "type")?;
    if POST_TYPES.contains(&ty) {
        if !rules::is_public(object) {
            return None;
        }
        let text = rules::note_text(object);
        let by = object.get("attributedTo");
        let by = by.and_then(|by| by.as_str().or_else(|| by.get("id")?.as_str()));
        let tags = rules::note_tags(object);
        Some(Entry {
            kind: POST,
            published_ms: rules::published_ms(object, seen_ms),
            author: by.and_then(handle).unwrap_or_default(),
            tags: if tags.is_empty() {
                String::new()
            } else {
                format!(" {} ", tags.join(" "))
            },
            flags: rules::note_has(object, &text),
            text,
        })
    } else if ACTOR_TYPES.contains(&ty) {
        let mut parts = Vec::new();
        for key in ["preferredUsername", "name"] {
            parts.extend(text_of(object, key).map(|text| text.to_lowercase()));
        }
        parts.extend(text_of(object, "id").and_then(handle));
        parts.extend(text_of(object, "summary").map(rules::plain_text));
        Some(Entry {
            kind: ACCOUNT,
            published_ms: None,
            author: String::new(),
            tags: String::new(),
            flags: 0,
            text: parts.join("\n"),
        })
    } else {
        None
    }
}

/// Puts a stored object in the index, or takes it out when it must not be found.
pub(super) fn index_object(
    conn: &Connection,
    object_id: &str,
    object_json: &[u8],
    seen_ms: i64,
) -> Result<()> {
    let entry = serde_json::from_slice::<serde_json::Value>(object_json)
        .ok()
        .and_then(|object| entry(&object, seen_ms));
    let Some(entry) = entry else {
        return unindex_object(conn, object_id);
    };
    conn.prepare_cached(
        "INSERT INTO search_index(object_id, kind, sort_ms, author, tags, flags, text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(object_id) DO UPDATE SET
           kind=excluded.kind, author=excluded.author, tags=excluded.tags,
           flags=excluded.flags, text=excluded.text,
           sort_ms=CASE WHEN ?8 THEN excluded.sort_ms ELSE search_index.sort_ms END",
    )?
    .execute(params![
        object_id,
        entry.kind,
        entry.published_ms.unwrap_or(seen_ms),
        entry.author,
        entry.tags,
        entry.flags,
        entry.text,
        entry.published_ms.is_some(),
    ])?;
    Ok(())
}

pub(super) fn unindex_object(conn: &Connection, object_id: &str) -> Result<()> {
    conn.prepare_cached("DELETE FROM search_index WHERE object_id=?1")?
        .execute([object_id])?;
    Ok(())
}

/// The JSON of an object. A row copied from another device can hold it as text.
fn json_column(row: &rusqlite::Row, column: usize) -> rusqlite::Result<Vec<u8>> {
    Ok(row
        .get_ref(column)?
        .as_bytes()
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                column,
                rusqlite::types::Type::Blob,
                Box::new(e),
            )
        })?
        .to_vec())
}

/// Brings the index in line with an object written by another path than
/// [`SocialDb::upsert_object`], such as the copy of a post from another device.
pub(crate) fn reindex_object(conn: &Connection, object_id: &str) -> Result<()> {
    let stored: Option<(i64, Vec<u8>)> = conn
        .query_row(
            "SELECT created_at_ms, object_json FROM objects WHERE object_id=?1 AND deleted=0",
            [object_id],
            |r| Ok((r.get(0)?, json_column(r, 1)?)),
        )
        .optional()?;
    match stored {
        Some((created_at_ms, object_json)) => {
            index_object(conn, object_id, &object_json, created_at_ms)
        }
        None => unindex_object(conn, object_id),
    }
}

/// Indexes the objects stored before the index existed. It can be interrupted: the
/// next start begins again, and indexing an object twice changes nothing.
fn backfill_search_index(conn: &mut Connection) -> Result<()> {
    let mut after = String::new();
    loop {
        let tx = conn.transaction()?;
        let batch: Vec<(String, i64, Vec<u8>)> = tx
            .prepare(
                "SELECT object_id, created_at_ms, object_json FROM objects
                 WHERE deleted=0 AND object_id > ?1 ORDER BY object_id LIMIT ?2",
            )?
            .query_map(params![after, BACKFILL_BATCH as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, json_column(r, 2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (object_id, created_at_ms, object_json) in &batch {
            index_object(&tx, object_id, object_json, *created_at_ms)?;
        }
        if batch.len() < BACKFILL_BATCH {
            tx.execute(
                "INSERT OR REPLACE INTO local_meta(key, value) VALUES (?1, '1')",
                [BACKFILL_DONE],
            )?;
            return Ok(tx.commit()?);
        }
        tx.commit()?;
        after = batch.last().map(|row| row.0.clone()).unwrap_or_default();
        // Whoever is storing new posts goes first.
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Starts the indexing of what earlier versions stored, without making the start wait:
/// a phone can hold tens of thousands of posts.
pub(super) fn start_search_backfill(path: &Path, conn: &mut Connection) -> Result<()> {
    let done: Option<String> = conn
        .query_row(
            "SELECT value FROM local_meta WHERE key=?1",
            [BACKFILL_DONE],
            |r| r.get(0),
        )
        .optional()?;
    if done.is_some() {
        return Ok(());
    }
    let any: Option<i64> = conn
        .query_row("SELECT 1 FROM objects LIMIT 1", [], |r| r.get(0))
        .optional()?;
    if any.is_none() {
        return backfill_search_index(conn);
    }
    let path = path.to_path_buf();
    std::thread::Builder::new()
        .name("fedi3-search-index".into())
        .spawn(move || {
            let indexed = open_pooled(&path).and_then(|mut conn| backfill_search_index(&mut conn));
            if let Err(e) = indexed {
                tracing::warn!("search index of stored posts not built: {e:#}");
            }
        })?;
    Ok(())
}

/// A post found by a search.
pub struct FoundPost {
    /// When it was published: the order of the results and the cursor of the next page.
    pub sort_ms: i64,
    pub object_json: Vec<u8>,
}

/// Conditions of a query on `search_index s`, with their values.
struct Conditions {
    sql: String,
    values: Vec<SqlValue>,
}

impl Conditions {
    fn of(kind: i64) -> Self {
        Self {
            sql: "s.kind=?".to_string(),
            values: vec![kind.into()],
        }
    }

    fn and(&mut self, condition: &str, value: impl Into<SqlValue>) {
        self.sql.push_str(" AND ");
        self.sql.push_str(condition);
        self.values.push(value.into());
    }

    /// Every text of `terms` is in the entry. The long ones are found through the trigram
    /// index, the others by reading the entries those leave.
    fn contain(&mut self, terms: &[String]) {
        let (long, short): (Vec<_>, Vec<_>) = terms
            .iter()
            .partition(|term| term.chars().count() >= TRIGRAM);
        if !long.is_empty() {
            let phrases: Vec<String> = long
                .iter()
                .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
                .collect();
            self.and(
                "s.id IN (SELECT rowid FROM search_index_fts WHERE search_index_fts MATCH ?)",
                phrases.join(" AND "),
            );
        }
        for term in short {
            self.and("s.text LIKE ? ESCAPE '\\'", rules::like_contains(term));
        }
    }
}

impl SocialDb {
    /// Newest public posts that `query` asks for, published before `before`.
    pub fn search_posts(
        &self,
        query: &SearchQuery,
        limit: u32,
        before: Option<i64>,
    ) -> Result<CollectionPage<FoundPost>> {
        if query.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let mut wanted = Conditions::of(POST);
        wanted.contain(&query.terms);
        for term in &query.excluded {
            wanted.and("s.text NOT LIKE ? ESCAPE '\\'", rules::like_contains(term));
        }
        for tag in &query.tags {
            wanted.and(
                "s.tags LIKE ? ESCAPE '\\'",
                rules::like_contains(&format!(" {tag} ")),
            );
        }
        match &query.from {
            Some(rules::Author {
                user,
                host: Some(host),
            }) => wanted.and("s.author=?", format!("{user}@{host}")),
            Some(rules::Author { user, host: None }) => wanted.and(
                "s.author LIKE ? ESCAPE '\\'",
                format!("{}@%", escape_like(user)),
            ),
            None => {}
        }
        if query.has != 0 {
            let has = i64::from(query.has);
            wanted.and("s.flags & ? = ?", has);
            wanted.values.push(has.into());
        }
        if let Some(after) = query.after_ms {
            wanted.and("s.sort_ms >= ?", after);
        }
        if let Some(before) = query.before_ms {
            wanted.and("s.sort_ms < ?", before);
        }

        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM search_index s WHERE {}", wanted.sql),
            rusqlite::params_from_iter(&wanted.values),
            |r| r.get(0),
        )?;
        if let Some(before) = before {
            wanted.and("s.sort_ms < ?", before);
        }
        let limit = limit.clamp(1, 200) as usize;
        wanted.values.push((limit as i64).into());
        let items: Vec<FoundPost> = conn
            .prepare(&format!(
                "SELECT s.sort_ms, o.object_json FROM search_index s
                 JOIN objects o ON o.object_id=s.object_id
                 WHERE {} AND o.deleted=0 ORDER BY s.sort_ms DESC LIMIT ?",
                wanted.sql
            ))?
            .query_map(rusqlite::params_from_iter(&wanted.values), |r| {
                Ok(FoundPost {
                    sort_ms: r.get(0)?,
                    object_json: json_column(r, 1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let next = (items.len() == limit).then(|| items[limit - 1].sort_ms.to_string());
        Ok(CollectionPage {
            total: total as u64,
            items,
            next,
        })
    }

    /// Accounts whose name, address or biography contains every word of `q`.
    pub fn search_actors_by_text(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
    ) -> Result<CollectionPage<ObjectRow>> {
        let words: Vec<String> = rules::plain_text(q)
            .split(' ')
            .map(|word| word.trim_start_matches('@').to_string())
            .filter(|word| !word.is_empty())
            .take(8)
            .collect();
        if words.is_empty() {
            return Ok(CollectionPage {
                total: 0,
                items: Vec::new(),
                next: None,
            });
        }
        let mut wanted = Conditions::of(ACCOUNT);
        wanted.contain(&words);
        let conn = self.connect()?;
        let total: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM search_index s WHERE {}", wanted.sql),
            rusqlite::params_from_iter(&wanted.values),
            |r| r.get(0),
        )?;
        if let Some(cursor) = cursor {
            wanted.and("s.sort_ms < ?", cursor);
        }
        let limit = limit.clamp(1, 200) as usize;
        wanted.values.push((limit as i64).into());
        let items: Vec<ObjectRow> = conn
            .prepare(&format!(
                "SELECT o.object_id, s.sort_ms, o.actor_id, o.object_json FROM search_index s
                 JOIN objects o ON o.object_id=s.object_id
                 WHERE {} AND o.deleted=0 ORDER BY s.sort_ms DESC LIMIT ?",
                wanted.sql
            ))?
            .query_map(rusqlite::params_from_iter(&wanted.values), |r| {
                Ok(ObjectRow {
                    object_id: r.get(0)?,
                    created_at_ms: r.get(1)?,
                    actor_id: r.get(2)?,
                    object_json: json_column(r, 3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let next = (items.len() == limit).then(|| items[limit - 1].created_at_ms.to_string());
        Ok(CollectionPage {
            total: total as u64,
            items,
            next,
        })
    }

    /// Profile history must not depend on the first page of a busy timeline.
    /// This is used only by the authenticated local UI.
    pub fn list_actor_activities(
        &self,
        actor: &str,
        own: bool,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<Vec<u8>>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT activity_json FROM (
                SELECT activity_id, created_at_ms, activity_json FROM inbox_items
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT activity_id, created_at_ms, activity_json FROM federated_feed
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT activity_id, created_at_ms, activity_json FROM global_feed
                WHERE rtrim(actor_id, '/') = rtrim(?1, '/')
                UNION
                SELECT id AS activity_id, created_at_ms, activity_json FROM outbox_items
                WHERE ?2
            ) ORDER BY created_at_ms DESC, activity_id DESC LIMIT ?3 OFFSET ?4",
        )?;
        let rows = stmt.query_map(params![actor, own, limit.clamp(1, 200), offset], |r| {
            r.get(0)
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_suggested_actor_ids(&self, exclude: &[String], limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let limit = limit.min(20).max(1) as i64;
        let mut sql = String::from(
            "SELECT actor_id, COUNT(*) AS c FROM federated_feed \
             WHERE actor_id IS NOT NULL AND actor_id != '' \
             AND NOT EXISTS (SELECT 1 FROM following f \
                 WHERE rtrim(f.actor_id, '/') = rtrim(federated_feed.actor_id, '/'))",
        );
        if !exclude.is_empty() {
            sql.push_str(" AND actor_id NOT IN (");
            for i in 0..exclude.len() {
                if i > 0 {
                    sql.push(',');
                }
                sql.push_str(&format!("?{}", i + 1));
            }
            sql.push(')');
        }
        sql.push_str(&format!(
            " GROUP BY actor_id ORDER BY c DESC, actor_id ASC LIMIT ?{}",
            exclude.len() + 1
        ));
        let mut stmt = conn.prepare(&sql)?;
        let mut params_vec: Vec<&dyn rusqlite::ToSql> = Vec::new();
        for id in exclude {
            params_vec.push(id);
        }
        let limit_ref = &limit;
        params_vec.push(limit_ref);
        let rows = stmt.query_map(params_vec.as_slice(), |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The hashtags of the public posts stored here, most used first.
    pub fn list_trending_hashtags(&self, limit: u32) -> Result<Vec<(String, u64)>> {
        let conn = self.connect()?;
        let limit = limit.min(50).max(1) as i64;
        let mut stmt = conn.prepare(
            r#"
            SELECT t.name, COUNT(*)
            FROM object_tags t
            JOIN search_index s ON s.object_id = t.object_id AND s.kind = 0
            WHERE t.name != ''
              AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
            GROUP BY t.name
            ORDER BY COUNT(*) DESC
            LIMIT ?1
            "#,
        )?;
        let mut rows = stmt.query(params![limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let count = count as u64;
            out.push((name, count));
        }
        Ok(out)
    }

    pub fn search_hashtags(&self, q: &str, limit: u32) -> Result<Vec<(String, u64)>> {
        let q = q.trim().trim_start_matches('#').to_lowercase();
        let conn = self.connect()?;
        let limit = limit.min(200).max(1) as i64;
        let q_like = if q.is_empty() {
            "%".to_string()
        } else {
            format!("%{}%", escape_like(&q))
        };
        let mut stmt = conn.prepare(
            r#"
            SELECT t.name, COUNT(*)
            FROM object_tags t
            JOIN search_index s ON s.object_id = t.object_id AND s.kind = 0
            WHERE t.name != ''
              AND (t.tag_type='Hashtag' OR t.name LIKE '#%')
              AND lower(t.name) LIKE ?1 ESCAPE '\'
            GROUP BY t.name
            ORDER BY COUNT(*) DESC
            LIMIT ?2
            "#,
        )?;
        let mut rows = stmt.query(params![q_like, limit])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let count = count as u64;
            out.push((name, count));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod text_search_tests {
    use super::*;
    use serde_json::json;

    const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

    /// Stores the objects one hour apart, the first one the oldest.
    fn db_with(objects: &[serde_json::Value]) -> (SocialDb, crate::test_support::TempDir) {
        let dir = crate::test_support::TempDir::new("text-search");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        for (n, object) in objects.iter().enumerate() {
            let mut object = object.clone();
            if object["type"] == "Note" && object.get("published").is_none() {
                object["published"] = json!(format!("2026-03-01T{n:02}:00:00Z"));
            }
            let id = object["id"].as_str().unwrap();
            db.upsert_object(id, serde_json::to_vec(&object).unwrap())
                .unwrap();
        }
        (db, dir)
    }

    fn note(id: &str, content: &str) -> serde_json::Value {
        json!({"id": id, "type": "Note", "to": [PUBLIC], "content": content})
    }

    fn found(db: &SocialDb, q: &str) -> Vec<String> {
        let page = db.search_posts(&SearchQuery::parse(q), 10, None).unwrap();
        assert_eq!(page.total as usize, page.items.len(), "{q}");
        page.items
            .into_iter()
            .map(|post| {
                let note: serde_json::Value = serde_json::from_slice(&post.object_json).unwrap();
                note["id"].as_str().unwrap().to_string()
            })
            .collect()
    }

    #[test]
    fn posts_are_found_by_what_they_say() {
        let (db, _dir) = db_with(&[
            note(
                "1",
                "<p>Un <b>CAFF</b>È</p><p>con \u{2764}\u{fe0f} &amp; zucchero</p>",
            ),
            note("2", "<a href=\"https://x.example/caff%C3%A8\">link</a>"),
            json!({"id": "3", "type": "Note", "cc": PUBLIC, "content": 7, "summary": "Caffè"}),
            note("4", "100% fatto, foo_bar e \"virgolette\""),
            note("5", "1000 fatti, fooXbar"),
        ]);
        let search = |q| found(&db, q);
        assert_eq!(search("caffè"), ["3", "1"]);
        assert_eq!(search("aff"), ["3", "1"]);
        assert_eq!(search("Caffè  con"), ["1"]);
        assert_eq!(search("zucchero un"), ["1"]);
        assert_eq!(search("\"un caffè\""), ["1"]);
        assert!(search("\"caffè un\"").is_empty());
        assert_eq!(search("\u{2764}\u{fe0f} & zucchero"), ["1"]);
        assert_eq!(search("caffè -zucchero"), ["3"]);
        assert_eq!(search("100%"), ["4"]);
        assert_eq!(search("foo_bar"), ["4"]);
        assert_eq!(search("o_"), ["4"]);
        assert_eq!(search("e \"virgolette\""), ["4"]);
        assert_eq!(search("fo"), ["5", "4"]);
        for not_text in [
            "content",
            "href",
            "note",
            "%%",
            " ",
            "-caffè",
            "\" OR \"",
            "NEAR(a b)",
            "caffè*",
        ] {
            assert!(search(not_text).is_empty(), "{not_text}");
        }

        let first = db
            .search_posts(&SearchQuery::parse("caffè"), 1, None)
            .unwrap();
        assert_eq!(first.total, 2);
        let next = first.next.unwrap().parse().unwrap();
        assert_eq!(next, first.items[0].sort_ms);
        let second = db
            .search_posts(&SearchQuery::parse("caffè"), 1, Some(next))
            .unwrap();
        assert_eq!(second.items.len(), 1);
        assert!(second.items[0].sort_ms < next);
    }

    #[test]
    fn filters_narrow_a_search() {
        let alice = "https://relay.example/users/alice";
        let mut with_picture = note(
            "1",
            "mare <a href=\"https://t.example/tags/estate\">#Estate</a>",
        );
        with_picture["attributedTo"] = json!(alice);
        with_picture["tag"] = json!([{"type": "Hashtag", "name": "#Estate"}]);
        with_picture["attachment"] =
            json!([{"type": "Document", "mediaType": "image/webp", "name": "Una spiaggia"}]);
        with_picture["published"] = json!("2026-07-01T10:00:00Z");
        let mut other = note("2", "mare d'inverno https://example.org/neve");
        other["attributedTo"] = json!("https://other.example/users/Alice");
        other["published"] = json!("2026-01-15T10:00:00+01:00");
        let mut bob = note("3", "montagna, estate");
        bob["attributedTo"] = json!({"id": "https://relay.example/users/bob"});
        bob["published"] = json!("2026-07-02T10:00:00Z");
        let (db, _dir) = db_with(&[with_picture, other, bob]);
        let search = |q| found(&db, q);

        assert_eq!(search("mare"), ["1", "2"]);
        assert_eq!(search("spiaggia"), ["1"]);
        assert_eq!(search("#estate"), ["1"]);
        assert!(search("#est").is_empty());
        assert_eq!(search("from:alice"), ["1", "2"]);
        assert_eq!(search("from:@alice@relay.example"), ["1"]);
        assert_eq!(search("from:bob estate"), ["3"]);
        assert!(search("from:ali").is_empty());
        assert_eq!(search("has:image"), ["1"]);
        assert_eq!(search("has:link"), ["2"]);
        assert!(search("has:media has:link").is_empty());
        assert_eq!(search("after:2026-07-01"), ["3", "1"]);
        assert_eq!(search("after:2026-07-02"), ["3"]);
        assert_eq!(search("mare before:2026-07-01"), ["2"]);
    }

    /// The store also holds what only this account may read.
    #[test]
    fn only_public_posts_can_be_found() {
        let followers = "https://relay.example/users/alice/followers";
        let (db, _dir) = db_with(&[
            json!({"id": "followers", "type": "Note", "to": [followers], "content": "segreto"}),
            json!({"id": "direct", "type": "Note", "to": ["https://b.example/users/bob"],
                "content": "segreto", "tag": [{"type": "Hashtag", "name": "#segreto"}]}),
            json!({"id": "none", "type": "Note", "content": "segreto"}),
            json!({"id": "message", "type": "ChatMessage", "to": [PUBLIC], "content": "segreto"}),
            note("public", "segreto di Pulcinella"),
        ]);
        assert_eq!(found(&db, "segreto"), ["public"]);
        assert!(found(&db, "#segreto").is_empty());
        assert!(db.search_hashtags("segreto", 10).unwrap().is_empty());
        assert!(db.list_trending_hashtags(10).unwrap().is_empty());

        // An edit that narrows the audience, and a deletion, take the post out.
        let mut edited = note("public", "segreto di Pulcinella");
        edited["to"] = json!([followers]);
        db.upsert_object("public", serde_json::to_vec(&edited).unwrap())
            .unwrap();
        assert!(found(&db, "segreto").is_empty());
        db.upsert_object(
            "again",
            serde_json::to_vec(&note("again", "segreto")).unwrap(),
        )
        .unwrap();
        assert_eq!(found(&db, "segreto"), ["again"]);
        db.mark_object_deleted("again").unwrap();
        assert!(found(&db, "segreto").is_empty());
        let rows: i64 = db
            .connect()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM search_index", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn posts_of_earlier_versions_are_indexed_once() {
        let dir = crate::test_support::TempDir::new("search-backfill");
        let path = dir.path().join("social.db");
        let db = SocialDb::open(&path).unwrap();
        let mut conn = open_pooled(&path).unwrap();
        for n in 0..(BACKFILL_BATCH + 5) {
            let object = note(&format!("old-{n:04}"), "vecchio post");
            conn.execute(
                "INSERT INTO objects(object_id,created_at_ms,updated_at_ms,deleted,object_json)
                 VALUES (?1,?2,?2,0,?3)",
                params![
                    object["id"].as_str(),
                    n as i64,
                    serde_json::to_vec(&object).unwrap()
                ],
            )
            .unwrap();
        }
        conn.execute(
            "UPDATE objects SET deleted=1 WHERE object_id='old-0000'",
            [],
        )
        .unwrap();
        let query = SearchQuery::parse("vecchio");
        assert_eq!(db.search_posts(&query, 10, None).unwrap().total, 0);
        backfill_search_index(&mut conn).unwrap();
        backfill_search_index(&mut conn).unwrap();
        let page = db.search_posts(&query, 10, None).unwrap();
        assert_eq!(page.total as usize, BACKFILL_BATCH + 4);
        // Without a date of their own the posts are in the order they were stored.
        assert_eq!(page.items[0].sort_ms, (BACKFILL_BATCH + 4) as i64);

        reindex_object(&conn, "old-0001").unwrap();
        conn.execute("DELETE FROM objects WHERE object_id='old-0002'", [])
            .unwrap();
        reindex_object(&conn, "old-0002").unwrap();
        assert_eq!(
            db.search_posts(&query, 10, None).unwrap().total as usize,
            BACKFILL_BATCH + 3
        );
    }

    /// The newest objects naming someone are their posts: they must not hide the account.
    #[test]
    fn accounts_are_found_behind_their_posts() {
        let alice = "https://a.example/users/alice";
        let mut objects = vec![
            json!({"id": alice, "type": "Person", "preferredUsername": "alice", "name": "Zoë",
                "summary": "<p>Fotografa a <b>Palermo</b></p>"}),
        ];
        for n in 0..5 {
            let mut post = note(&format!("{alice}/notes/{n}"), "alice");
            post["attributedTo"] = json!(alice);
            objects.push(post);
        }
        let (db, _dir) = db_with(&objects);
        for q in [
            "alice",
            "ZOË",
            "a.example",
            "@alice@a.example",
            "zo",
            "palermo fotografa",
        ] {
            let page = db.search_actors_by_text(q, 3, None).unwrap();
            let ids: Vec<_> = page.items.into_iter().map(|o| o.object_id).collect();
            assert_eq!(ids, [alice], "{q}");
        }
        for q in ["bob", "alice bob", "", "@"] {
            let page = db.search_actors_by_text(q, 3, None).unwrap();
            assert!(page.items.is_empty(), "{q}");
        }
    }
}

#[cfg(test)]
mod hashtag_tests {
    use super::*;

    #[test]
    fn search_and_trending_hashtags_read_object_tags() {
        let path = std::env::temp_dir().join(format!(
            "fedi3_hashtag_test_{}_{}.db",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).expect("open db");
        {
            let conn = db.connect().expect("connect");
            let note_json: Vec<u8> =
                r##"{"type":"Note","id":"https://fedi3.test/notes/1","to":"as:Public","content":"#fedi3","tag":[{"type":"Hashtag","name":"#fedi3"}]}"##
                    .as_bytes()
                    .to_vec();
            for id in ["obj-1", "obj-2"] {
                conn.execute(
                    "INSERT INTO objects(object_id,created_at_ms,updated_at_ms,deleted,object_json) VALUES (?1,?2,?2,0,?3)",
                    params![id, 1i64, note_json.clone()],
                )
                .expect("insert object");
            }
            for id in ["obj-1", "obj-2"] {
                reindex_object(&conn, id).expect("index object");
            }
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["obj-1", "fedi3", "https://fedi3.test/tags/fedi3"],
            )
            .expect("insert tag 1");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["obj-2", "fedi3", "https://fedi3.test/tags/fedi3"],
            )
            .expect("insert tag 2");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params![
                    "obj-1",
                    "activitypub",
                    "https://fedi3.test/tags/activitypub"
                ],
            )
            .expect("insert tag 3");
            conn.execute(
                "INSERT INTO object_tags(object_id,tag_type,name,href) VALUES (?1,'Hashtag',?2,?3)",
                params!["missing-object", "orphan", "https://fedi3.test/tags/orphan"],
            )
            .expect("insert orphan tag");
        }
        let search = db.search_hashtags("fedi3", 10).expect("search");
        assert_eq!(search, vec![("fedi3".to_string(), 2)]);
        let trending = db.list_trending_hashtags(10).expect("trending");
        assert_eq!(trending.first(), Some(&("fedi3".to_string(), 2)));
        assert!(!trending.iter().any(|(name, _)| name == "orphan"));
        let notes = db
            .search_posts(&SearchQuery::parse("#fedi3"), 10, None)
            .expect("notes");
        assert_eq!(notes.total, 2);
        assert_eq!(notes.items.len(), 2);
        {
            let conn = db.connect().expect("connect");
            for (id, actor) in [
                ("fed-1", "https://a.test/users/a"),
                ("fed-2", "https://a.test/users/b"),
                ("fed-3", "https://a.test/users/b"),
            ] {
                conn.execute(
                    "INSERT INTO federated_feed(activity_id,created_at_ms,actor_id,size_bytes,last_access_ms,activity_json) VALUES (?1,1,?2,2,1,?3)",
                    params![id, actor, b"{}".to_vec()],
                )
                .expect("insert federated feed");
            }
        }
        let suggested = db
            .list_suggested_actor_ids(&["https://a.test/users/a".to_string()], 10)
            .expect("suggested");
        assert_eq!(suggested, vec!["https://a.test/users/b".to_string()]);
        // Pending follows must disappear from suggestions too, including URL
        // variants with a trailing slash, without relying on a capped caller list.
        db.connect()
            .unwrap()
            .execute(
                "INSERT INTO following(actor_id,status,created_at_ms) VALUES (?1,0,1)",
                params!["https://a.test/users/b/"],
            )
            .unwrap();
        assert!(db
            .list_suggested_actor_ids(&["https://a.test/users/a".to_string()], 10)
            .unwrap()
            .is_empty());
        let history = db
            .list_actor_activities("https://a.test/users/b/", false, 0, 200)
            .unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(
            db.list_actor_activities("https://a.test/users/b", false, 1, 200)
                .unwrap()
                .len(),
            1
        );
        assert!(db
            .list_actor_activities("https://unknown.test/u", false, 0, 200)
            .unwrap()
            .is_empty());

        let _ = std::fs::remove_file(&path);
    }
}

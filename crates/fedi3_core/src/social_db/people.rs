/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The people this account knows: who it follows, its followers and who it chats with.
//!
//! Their profiles are kept here as short copies, so that a few letters of a name find them
//! on the device, without asking their servers while somebody is typing.
use super::*;
use fedi3_protocol::search as rules;
use rusqlite::types::Value as SqlValue;

pub(super) const PEOPLE_SCHEMA: &str = r#"
    CREATE TABLE IF NOT EXISTS known_people (
      actor_id TEXT PRIMARY KEY,
      next_ms INTEGER NOT NULL,
      failures INTEGER NOT NULL DEFAULT 0,
      text TEXT NOT NULL,
      actor_json BLOB NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_known_people_next ON known_people(next_ms);
    CREATE INDEX IF NOT EXISTS idx_search_index_author ON search_index(author) WHERE kind=0;
"#;

/// Followers whose profile is kept, the latest ones: an account can have very many.
const MAX_FOLLOWERS: u32 = 2000;

/// What a profile keeps here: enough to show a person and to open their page.
const KEPT: &[&str] = &[
    "id",
    "type",
    "preferredUsername",
    "name",
    "icon",
    "url",
    "inbox",
    "outbox",
    "followers",
    "following",
    "fedi3PeerId",
    "endpoints",
    "tag",
];

/// A person found by a few letters of their name.
#[derive(Debug, Clone)]
pub struct KnownPerson {
    pub actor: serde_json::Value,
    /// `following`, `chat`, `follower` or nothing.
    pub relation: &'static str,
}

/// The words of a search of people: `@nick`, `nick@server` and parts of them, or a name.
pub(crate) fn people_words(typed: &str) -> Vec<String> {
    rules::plain_text(typed)
        .split(' ')
        .map(|word| word.trim_start_matches('@').to_string())
        .filter(|word| !word.is_empty())
        .take(8)
        .collect()
}

/// A profile of which only the address is known.
fn stub(actor_id: &str) -> Option<serde_json::Value> {
    let author = rules::author_of(actor_id)?;
    // The address as it is written: a name can have capital letters.
    let name = actor_id.trim_end_matches('/').rsplit('/').next()?;
    let name = if name.to_lowercase().trim_start_matches('@') == author.user {
        name.trim_start_matches('@')
    } else {
        &author.user
    };
    Some(serde_json::json!({"type": "Person", "id": actor_id, "preferredUsername": name}))
}

/// Username, name and `name@server`, each on its line.
fn person_text(actor_id: &str, actor: &serde_json::Value) -> String {
    let field = |key: &str| {
        actor
            .get(key)
            .and_then(|v| v.as_str())
            .map(rules::plain_text)
            .unwrap_or_default()
    };
    let username = field("preferredUsername");
    let host = rules::author_of(actor_id)
        .and_then(|author| author.host)
        .unwrap_or_default();
    format!("{username}\n{}\n{username}@{host}", field("name"))
}

/// Whether a line or a word of `text` begins with `word`.
fn begins(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        text[..at]
            .chars()
            .next_back()
            .is_none_or(|before| !before.is_alphanumeric())
    })
}

impl SocialDb {
    /// Adds the people met since the last time, by their address: the profile follows.
    fn add_known_people(&self, conn: &Connection) -> Result<()> {
        let new: Vec<String> = conn
            .prepare_cached(
                "SELECT actor_id FROM (
                   SELECT actor_id FROM following
                   UNION SELECT actor_id FROM chat_members
                   UNION SELECT actor_id FROM
                     (SELECT actor_id FROM followers ORDER BY created_at_ms DESC LIMIT ?1)
                 ) WHERE actor_id NOT IN (SELECT actor_id FROM known_people)",
            )?
            .query_map([MAX_FOLLOWERS], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if new.is_empty() {
            return Ok(());
        }
        let tx = conn.unchecked_transaction()?;
        for actor_id in new {
            let Some(actor) = stub(&actor_id) else {
                continue;
            };
            tx.execute(
                "INSERT OR IGNORE INTO known_people(actor_id, next_ms, text, actor_json)
                 VALUES (?1, 0, ?2, ?3)",
                params![
                    actor_id,
                    person_text(&actor_id, &actor),
                    serde_json::to_vec(&actor)?
                ],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// People whose profile was never read, or too long ago.
    pub fn people_to_refresh(&self, limit: u32) -> Result<Vec<String>> {
        let conn = self.connect()?;
        self.add_known_people(&conn)?;
        let due = conn
            .prepare_cached(
                "SELECT actor_id FROM known_people WHERE next_ms<=?1 ORDER BY next_ms LIMIT ?2",
            )?
            .query_map(params![now_ms(), limit], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(due)
    }

    /// Keeps the profile of a person, to be read again after `next_ms`.
    pub fn keep_person(
        &self,
        actor_id: &str,
        actor: &serde_json::Value,
        next_ms: i64,
    ) -> Result<()> {
        let mut kept: serde_json::Map<String, serde_json::Value> = KEPT
            .iter()
            .filter_map(|key| Some((key.to_string(), actor.get(*key)?.clone())))
            .collect();
        kept.insert("id".into(), actor_id.into());
        let kept = serde_json::Value::Object(kept);
        self.connect()?.execute(
            "UPDATE known_people SET next_ms=?2, failures=0, text=?3, actor_json=?4 WHERE actor_id=?1",
            params![
                actor_id,
                next_ms,
                person_text(actor_id, &kept),
                serde_json::to_vec(&kept)?
            ],
        )?;
        Ok(())
    }

    /// The profile could not be read: what was known stays. It is asked again after ten
    /// minutes, then less and less often, up to about once a week.
    pub fn retry_person(&self, actor_id: &str) -> Result<()> {
        self.connect()?.execute(
            "UPDATE known_people SET next_ms=?2 + (600000 << MIN(failures, 10)),
               failures=failures+1 WHERE actor_id=?1",
            params![actor_id, now_ms()],
        )?;
        Ok(())
    }

    /// People whose name or address holds every word of `typed`. First those whose name
    /// begins with it, then who is followed, who one chats with, the followers, and at the
    /// end who wrote a post that is on this device.
    pub fn search_known_people(&self, typed: &str, limit: u32) -> Result<Vec<KnownPerson>> {
        let words = people_words(typed);
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, 200) as usize;
        let conn = self.connect()?;
        self.add_known_people(&conn)?;
        let likes: Vec<SqlValue> = words
            .iter()
            .map(|word| rules::like_contains(word).into())
            .collect();
        let contain = |column: &str| vec![format!("{column} LIKE ? ESCAPE '\\'"); words.len()];

        let mut found: Vec<(bool, i64, String, serde_json::Value)> = conn
            .prepare(&format!(
                "SELECT p.text, p.actor_json, CASE
                   WHEN EXISTS(SELECT 1 FROM following f WHERE f.actor_id=p.actor_id) THEN 0
                   WHEN EXISTS(SELECT 1 FROM chat_members m WHERE m.actor_id=p.actor_id) THEN 1
                   WHEN EXISTS(SELECT 1 FROM followers f WHERE f.actor_id=p.actor_id) THEN 2
                   ELSE 3 END
                 FROM known_people p WHERE {}",
                contain("p.text").join(" AND ")
            ))?
            .query_map(rusqlite::params_from_iter(&likes), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter_map(|(text, json, rank)| {
                let actor = serde_json::from_slice(&json).ok()?;
                let inside = !words.iter().all(|word| begins(&text, word));
                Some((inside, rank, text, actor))
            })
            .collect();

        if found.len() < limit {
            // One post of each author is enough to learn the address of the author.
            let posts: Vec<(String, Vec<u8>)> = conn
                .prepare(&format!(
                    "SELECT a.author, o.object_json FROM
                       (SELECT s.author, MAX(s.id) AS id FROM search_index s
                        WHERE s.kind=0 AND {} GROUP BY s.author LIMIT ?) a
                     JOIN search_index s ON s.id=a.id
                     JOIN objects o ON o.object_id=s.object_id AND o.deleted=0",
                    contain("s.author").join(" AND ")
                ))?
                .query_map(
                    rusqlite::params_from_iter(
                        likes.iter().cloned().chain([(limit as i64).into()]),
                    ),
                    |r| Ok((r.get(0)?, super::search::json_column(r, 1)?)),
                )?
                .collect::<rusqlite::Result<_>>()?;
            for (author, post) in posts {
                let Ok(post) = serde_json::from_slice::<serde_json::Value>(&post) else {
                    continue;
                };
                let by = &post["attributedTo"];
                let Some(by) = by.as_str().or_else(|| by["id"].as_str()) else {
                    continue;
                };
                if found.iter().any(|(.., known)| known["id"] == by) {
                    continue;
                }
                if let Some(actor) = stub(by) {
                    let inside = !words.iter().all(|word| begins(&author, word));
                    found.push((inside, 3, author, actor));
                }
            }
        }
        found.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
        found.truncate(limit);
        Ok(found
            .into_iter()
            .map(|(_, rank, _, actor)| KnownPerson {
                actor,
                relation: ["following", "chat", "follower", ""][rank as usize],
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn open() -> (SocialDb, crate::test_support::TempDir) {
        let dir = crate::test_support::TempDir::new("people");
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        (db, dir)
    }

    fn ids(db: &SocialDb, typed: &str) -> Vec<String> {
        db.search_known_people(typed, 10)
            .unwrap()
            .into_iter()
            .map(|p| p.actor["id"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn a_piece_of_the_name_or_of_the_address_is_enough() {
        let (db, _dir) = open();
        let mario = "https://one.example/users/Mario";
        let note = "https://key.example/users/9xk2abcd";
        db.set_following(mario, FollowingStatus::Accepted).unwrap();
        db.add_follower(note).unwrap();
        // Before the profile is read, the address says the name.
        for typed in ["mar", "@mar", "mario@", "@mario@one", "ARIO", "one.exa"] {
            assert_eq!(ids(&db, typed), [mario], "{typed}");
        }
        assert!(ids(&db, "lucia").is_empty());

        assert_eq!(db.people_to_refresh(10).unwrap().len(), 2);
        db.keep_person(
            note,
            &json!({"id": note, "type": "Person", "preferredUsername": "lucy",
                "name": "Lucia <b>Bianchi</b>", "publicKey": {"publicKeyPem": "x"}}),
            i64::MAX,
        )
        .unwrap();
        db.retry_person(mario).unwrap();
        assert!(db.people_to_refresh(10).unwrap().is_empty());
        for typed in ["lucia", "bianchi lu", "@lucy@key.example", "bia"] {
            assert_eq!(ids(&db, typed), [note], "{typed}");
        }
        let person = &db.search_known_people("lucy", 10).unwrap()[0];
        assert_eq!(person.relation, "follower");
        assert!(person.actor.get("publicKey").is_none());
        for typed in ["", "@", " "] {
            assert!(ids(&db, typed).is_empty(), "{typed}");
        }
        assert!(ids(&db, "%").is_empty());
    }

    #[test]
    fn who_begins_with_it_and_who_is_followed_come_first() {
        let (db, _dir) = open();
        let emma = "https://a.example/users/emma";
        let marco = "https://a.example/users/marco";
        let maya = "https://a.example/users/maya";
        let max = "https://a.example/users/max";
        db.set_following(emma, FollowingStatus::Accepted).unwrap();
        db.set_following(maya, FollowingStatus::Accepted).unwrap();
        db.add_follower(marco).unwrap();
        for n in 0..2 {
            let id = format!("{max}/notes/{n}");
            let post = json!({"id": id, "type": "Note", "attributedTo": max, "content": "x",
                "to": ["https://www.w3.org/ns/activitystreams#Public"]});
            db.upsert_object(&id, serde_json::to_vec(&post).unwrap())
                .unwrap();
        }
        assert_eq!(ids(&db, "ma"), [maya, marco, max, emma]);
    }
}

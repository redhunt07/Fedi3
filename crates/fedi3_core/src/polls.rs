/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Polls, as Mastodon and the servers that follow it write them.
//!
//! A poll is a `Question` whose options are the notes of `oneOf` (one answer) or
//! `anyOf` (several). A vote is a `Create` of a note without text, named after
//! the option, in reply to the poll and sent to its author alone. The author
//! counts the votes and tells the followers the totals, never the names.
//!
//! Votes are rows of `reactions` with the type [`VOTE`]: that table is already
//! copied between the devices of an account, so every device knows who voted on
//! the polls of the account and what the account itself voted elsewhere.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Map, Value};

use crate::social_db::SocialDb;

/// Type of the `reactions` rows that hold a vote. No activity has this type, so
/// nothing that arrives from the network can write one except [`record`].
pub const VOTE: &str = "Vote";
pub const MIN_OPTIONS: usize = 2;
pub const MAX_OPTIONS: usize = 6;
/// As Mastodon allows.
pub const MAX_OPTION_CHARS: usize = 50;
pub const MIN_DURATION_SECS: i64 = 5 * 60;
pub const MAX_DURATION_SECS: i64 = 30 * 24 * 60 * 60;
/// How long a new poll lasts, written by the app in place of `endTime`: a poll
/// scheduled for later starts its time when it is published.
pub const EXPIRES_IN: &str = "fedi3PollExpiresIn";
/// What the account voted, added to the polls shown by the app.
pub const OWN_VOTES: &str = "fedi3PollVotes";

/// The parts of a `Question` that decide whether a vote is valid.
#[derive(Debug, Clone, PartialEq)]
pub struct Poll {
    pub multiple: bool,
    pub options: Vec<String>,
    pub end_ms: Option<i64>,
    pub closed: bool,
}

fn options_key(object: &Value) -> Option<&'static str> {
    // A poll that changed kind keeps both lists: the fuller one is current.
    let len = |key: &str| object[key].as_array().map_or(0, Vec::len);
    match (len("oneOf"), len("anyOf")) {
        (0, 0) => None,
        (one, any) if any > one => Some("anyOf"),
        _ => Some("oneOf"),
    }
}

pub fn parse_time(value: &Value) -> Option<i64> {
    let time = time::OffsetDateTime::parse(
        value.as_str()?,
        &time::format_description::well_known::Rfc3339,
    )
    .ok()?;
    i64::try_from(time.unix_timestamp_nanos() / 1_000_000).ok()
}

fn format_time(ms: i64) -> Option<String> {
    time::OffsetDateTime::from_unix_timestamp(ms.div_euclid(1000))
        .ok()?
        .format(&time::format_description::well_known::Rfc3339)
        .ok()
}

impl Poll {
    pub fn of(object: &Value) -> Option<Self> {
        if object["type"] != "Question" {
            return None;
        }
        let key = options_key(object)?;
        let options = object[key]
            .as_array()?
            .iter()
            .filter_map(|option| option["name"].as_str())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        Some(Self {
            multiple: key == "anyOf",
            options,
            end_ms: parse_time(&object["endTime"]),
            closed: !matches!(
                object.get("closed"),
                None | Some(Value::Null | Value::Bool(false))
            ),
        })
    }

    pub fn open(&self, now_ms: i64) -> bool {
        !self.closed && self.end_ms.is_none_or(|end| now_ms < end)
    }
}

/// Checks and completes a poll that the account is about to publish. Does
/// nothing to other posts.
pub fn prepare(object: &mut Map<String, Value>, now_ms: i64) -> Result<(), &'static str> {
    if object.get("type").and_then(Value::as_str) != Some("Question") {
        return Ok(());
    }
    let key = match (object.contains_key("oneOf"), object.contains_key("anyOf")) {
        (true, false) => "oneOf",
        (false, true) => "anyOf",
        _ => return Err("a poll has either oneOf or anyOf"),
    };
    let mut names = Vec::new();
    for option in object[key]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        let name = match option {
            Value::String(name) => name.as_str(),
            option => option["name"].as_str().unwrap_or(""),
        }
        .trim();
        if name.is_empty() || name.chars().count() > MAX_OPTION_CHARS {
            return Err("poll option empty or too long");
        }
        if names.iter().any(|known| known == name) {
            return Err("poll options must differ");
        }
        names.push(name.to_owned());
    }
    if !(MIN_OPTIONS..=MAX_OPTIONS).contains(&names.len()) {
        return Err("a poll has from 2 to 6 options");
    }
    let end_ms = match object.remove(EXPIRES_IN) {
        Some(seconds) => seconds
            .as_i64()
            .and_then(|seconds| now_ms.checked_add(seconds.checked_mul(1000)?)),
        None => object.get("endTime").and_then(parse_time),
    };
    let end = end_ms
        .filter(|end| {
            (MIN_DURATION_SECS * 1000..=MAX_DURATION_SECS * 1000).contains(&(end - now_ms))
        })
        .and_then(format_time)
        .ok_or("a poll lasts from 5 minutes to 30 days")?;
    let options = names
        .into_iter()
        .map(|name| {
            json!({
                "type": "Note",
                "name": name,
                "replies": {"type": "Collection", "totalItems": 0},
            })
        })
        .collect();
    object.insert(key.into(), Value::Array(options));
    object.insert("endTime".into(), Value::String(end));
    object.insert("votersCount".into(), json!(0));
    object.remove("closed");
    Ok(())
}

/// A vote is a note with a name, no text and a poll it answers.
pub fn is_vote(object: &Value) -> bool {
    object["type"] == "Note"
        && object["name"].as_str().is_some_and(|name| !name.is_empty())
        && object["content"].as_str().is_none_or(str::is_empty)
        && object["inReplyTo"].is_string()
}

/// Writes the totals in a poll. Options without votes get zero.
pub fn set_counts(object: &mut Value, counts: &HashMap<String, u64>, voters: u64) {
    let Some(key) = options_key(object) else {
        return;
    };
    for option in object[key].as_array_mut().into_iter().flatten() {
        let count = option["name"]
            .as_str()
            .and_then(|name| counts.get(name))
            .copied()
            .unwrap_or(0);
        option["replies"] = json!({"type": "Collection", "totalItems": count});
    }
    object["votersCount"] = json!(voters);
}

/// Adds the vote of the account to the totals its server last declared.
pub fn add_own_vote(object: &mut Value, choices: &[String]) {
    let Some(key) = options_key(object) else {
        return;
    };
    for option in object[key].as_array_mut().into_iter().flatten() {
        if option["name"]
            .as_str()
            .is_some_and(|name| choices.iter().any(|c| c == name))
        {
            let count = option["replies"]["totalItems"].as_u64().unwrap_or(0);
            option["replies"] = json!({"type": "Collection", "totalItems": count + 1});
        }
    }
    if let Some(voters) = object["votersCount"].as_u64() {
        object["votersCount"] = json!(voters + 1);
    }
}

fn actor_key(actor: &str) -> &str {
    actor.trim().trim_end_matches('/')
}

/// The options `actor` chose in `poll`.
pub fn votes_of(db: &SocialDb, poll: &str, actor: &str) -> Result<Vec<String>> {
    let conn = db.connect()?;
    let mut stmt = conn.prepare_cached(
        "SELECT content FROM reactions
          WHERE object_id=?1 AND type=?2 AND RTRIM(actor_id,'/')=?3 AND content IS NOT NULL
          ORDER BY created_at_ms",
    )?;
    let votes = stmt
        .query_map(params![poll, VOTE, actor_key(actor)], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(votes)
}

/// Records a vote. The id comes from who votes what: the same vote sent twice
/// is one row, and no vote can replace the row of somebody else.
pub fn record(db: &SocialDb, poll: &str, actor: &str, choice: &str) -> Result<()> {
    use sha2::Digest as _;
    let actor = actor_key(actor);
    let digest = sha2::Sha256::digest(format!("{actor}\n{choice}"));
    let id = format!("{poll}#vote-{}", hex::encode(&digest[..12]));
    db.upsert_reaction_with_content(&id, VOTE, actor, poll, Some(choice))
}

/// Votes for each option, and how many people voted.
pub fn tally(db: &SocialDb, poll: &str) -> Result<(HashMap<String, u64>, u64)> {
    let conn = db.connect()?;
    let mut stmt = conn.prepare_cached(
        "SELECT content, COUNT(DISTINCT RTRIM(actor_id,'/')) FROM reactions
          WHERE object_id=?1 AND type=?2 AND content IS NOT NULL GROUP BY content",
    )?;
    let counts = stmt
        .query_map(params![poll, VOTE], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let voters: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT RTRIM(actor_id,'/')) FROM reactions WHERE object_id=?1 AND type=?2",
        params![poll, VOTE],
        |r| r.get(0),
    )?;
    Ok((counts, voters as u64))
}

/// Asks for the totals of `poll` to be sent at `due_at_ms`, or earlier if that
/// was already asked.
pub fn announce_at(db: &SocialDb, poll: &str, due_at_ms: i64) -> Result<()> {
    db.connect()?.execute(
        "INSERT INTO poll_updates(poll_id,due_at_ms) VALUES(?1,?2)
         ON CONFLICT(poll_id) DO UPDATE SET due_at_ms=MIN(due_at_ms,excluded.due_at_ms)",
        params![poll, due_at_ms],
    )?;
    Ok(())
}

pub fn due_announcements(db: &SocialDb, now_ms: i64) -> Result<Vec<String>> {
    let conn = db.connect()?;
    let mut stmt =
        conn.prepare_cached("SELECT poll_id FROM poll_updates WHERE due_at_ms<=?1 LIMIT 50")?;
    let polls = stmt
        .query_map([now_ms], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(polls)
}

/// After the totals were sent: waits for the end of the poll, or forgets it.
pub fn announced(db: &SocialDb, poll: &str, next_ms: Option<i64>) -> Result<()> {
    let conn = db.connect()?;
    match next_ms {
        Some(next) => conn.execute(
            "UPDATE poll_updates SET due_at_ms=?2 WHERE poll_id=?1",
            params![poll, next],
        )?,
        None => conn.execute("DELETE FROM poll_updates WHERE poll_id=?1", [poll])?,
    };
    Ok(())
}

pub fn next_announcement(db: &SocialDb) -> Result<Option<i64>> {
    Ok(db
        .connect()?
        .query_row("SELECT MIN(due_at_ms) FROM poll_updates", [], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn question(extra: Value) -> Map<String, Value> {
        let mut object = json!({"type": "Question", "content": "Tea or coffee?"});
        object
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        object.as_object().unwrap().clone()
    }

    #[test]
    fn a_new_poll_gets_its_end_and_empty_totals() {
        let mut object =
            question(json!({"oneOf": ["Tea", {"name": " Coffee "}], EXPIRES_IN: 3600}));
        prepare(&mut object, NOW).unwrap();
        let object = Value::Object(object);
        assert_eq!(object["oneOf"][1]["name"], "Coffee");
        assert_eq!(object["oneOf"][0]["replies"]["totalItems"], 0);
        assert_eq!(object["votersCount"], 0);
        assert!(object.get(EXPIRES_IN).is_none());
        let poll = Poll::of(&object).unwrap();
        assert_eq!(poll.end_ms, Some(NOW + 3_600_000));
        assert!(!poll.multiple && poll.open(NOW) && !poll.open(NOW + 3_600_000));
    }

    #[test]
    fn a_poll_that_cannot_be_voted_is_refused() {
        for bad in [
            json!({"oneOf": ["Only"], EXPIRES_IN: 3600}),
            json!({"oneOf": ["Same", "Same"], EXPIRES_IN: 3600}),
            json!({"oneOf": ["A", ""], EXPIRES_IN: 3600}),
            json!({"oneOf": ["A", "x".repeat(51)], EXPIRES_IN: 3600}),
            json!({"oneOf": ["A", "B"], "anyOf": ["A", "B"], EXPIRES_IN: 3600}),
            json!({"oneOf": ["A", "B"], EXPIRES_IN: 10}),
            json!({"oneOf": ["A", "B"], EXPIRES_IN: i64::MAX}),
            json!({"oneOf": ["A", "B"]}),
            json!({"anyOf": ["1", "2", "3", "4", "5", "6", "7"], EXPIRES_IN: 3600}),
        ] {
            assert!(prepare(&mut question(bad.clone()), NOW).is_err(), "{bad}");
        }
        // A note is left alone.
        let mut note = json!({"type": "Note"}).as_object().unwrap().clone();
        assert!(prepare(&mut note, NOW).is_ok());
    }

    #[test]
    fn a_vote_is_a_named_note_without_text() {
        let vote = json!({"type": "Note", "name": "Tea", "inReplyTo": "https://a.test/1"});
        assert!(is_vote(&vote));
        let mut reply = vote.clone();
        reply["content"] = json!("I prefer tea");
        assert!(!is_vote(&reply));
        assert!(!is_vote(&json!({"type": "Note", "name": "Tea"})));
    }

    #[test]
    fn each_person_counts_once_for_an_option() {
        let dir = crate::test_support::TempDir::new("poll-tally");
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        let poll = "https://a.test/users/a/objects/1";
        record(&db, poll, "https://b.test/users/b", "Tea").unwrap();
        record(&db, poll, "https://b.test/users/b/", "Tea").unwrap();
        record(&db, poll, "https://c.test/users/c", "Tea").unwrap();
        record(&db, poll, "https://c.test/users/c", "Coffee").unwrap();
        let (counts, voters) = tally(&db, poll).unwrap();
        assert_eq!((counts["Tea"], counts["Coffee"], voters), (2, 1, 2));
        assert_eq!(
            votes_of(&db, poll, "https://c.test/users/c/")
                .unwrap()
                .len(),
            2
        );

        let mut object = json!({"type": "Question", "anyOf": [
            {"name": "Tea"}, {"name": "Coffee"}, {"name": "Water"}]});
        set_counts(&mut object, &counts, voters);
        assert_eq!(object["anyOf"][0]["replies"]["totalItems"], 2);
        assert_eq!(object["anyOf"][2]["replies"]["totalItems"], 0);
        assert_eq!(object["votersCount"], 2);
        add_own_vote(&mut object, &["Water".into()]);
        assert_eq!(object["anyOf"][2]["replies"]["totalItems"], 1);
        assert_eq!(object["votersCount"], 3);
    }

    #[test]
    fn totals_are_announced_at_the_earliest_time_asked() {
        let dir = crate::test_support::TempDir::new("poll-updates");
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        announce_at(&db, "p", 500).unwrap();
        announce_at(&db, "p", 100).unwrap();
        announce_at(&db, "p", 300).unwrap();
        assert_eq!(next_announcement(&db).unwrap(), Some(100));
        assert!(due_announcements(&db, 99).unwrap().is_empty());
        assert_eq!(due_announcements(&db, 100).unwrap(), ["p"]);
        announced(&db, "p", Some(500)).unwrap();
        assert_eq!(next_announcement(&db).unwrap(), Some(500));
        announced(&db, "p", None).unwrap();
        assert_eq!(next_announcement(&db).unwrap(), None);
    }
}

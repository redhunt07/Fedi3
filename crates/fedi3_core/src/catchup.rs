/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! "What I missed": the few posts worth finding again after some hours away.
//!
//! Two groups, taken from what the followed accounts sent while the app was closed:
//!
//! * **who posts rarely**: a post by an account that published very little in the last
//!   month would be buried under the ones that post all day;
//! * **shared by several**: a post boosted by two or more followed accounts, once, with
//!   the names of who boosted it.
//!
//! Like the order of the feed (`ranking.rs`), this never profiles the reader. It looks at
//! who the reader chose to follow and at how much those accounts publish and boost; what
//! the reader watches, likes, opens or searches is never an input. When the app was last
//! open only bounds the period, and stays on the device. See `docs/feed_ranking.md`.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::params;

use crate::social_db::{FollowingStatus, GlobalFeedItem, SocialDb};

const HOUR_MS: i64 = 60 * 60 * 1000;
const DAY_MS: i64 = 24 * HOUR_MS;
/// Away for less than this, nothing was missed: the feed itself is enough.
const AWAY_MS: i64 = 4 * HOUR_MS;
/// The first time, and the furthest back a period can start.
const FIRST_PERIOD_MS: i64 = 2 * DAY_MS;
const MAX_PERIOD_MS: i64 = 7 * DAY_MS;
/// An account is quiet when it sent at most this many posts and boosts in a month.
pub const QUIET_MAX_POSTS: u32 = 4;
const QUIET_MONTH_MS: i64 = 30 * DAY_MS;
/// Followed for less than this, too little of an account is known to call it quiet.
const QUIET_FOLLOWED_MS: i64 = 7 * DAY_MS;
const QUIET_PER_AUTHOR: usize = 2;
const MAX_PER_GROUP: usize = 20;
const MIN_BOOSTERS: usize = 2;
/// Activities read for one period: a week of a busy Home.
pub const MAX_ROWS: u32 = 2000;

const LAST_OPEN_META: &str = "catchup_last_open_ms";
const SINCE_META: &str = "catchup_since_ms";
const UNTIL_META: &str = "catchup_until_ms";

/// The time away that the catch-up covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    pub since_ms: i64,
    pub until_ms: i64,
}

/// The period to show now that the app is open at `now_ms`, given the one shown before
/// and when the app was last open. A return after [`AWAY_MS`] starts a new period; until
/// then the same one stays, so the posts do not change under the reader.
pub fn period(last_open_ms: Option<i64>, shown: Option<Period>, now_ms: i64) -> Period {
    let fresh = match last_open_ms {
        None => Some(now_ms - FIRST_PERIOD_MS),
        Some(last) if now_ms - last >= AWAY_MS => Some(last),
        Some(_) => None,
    };
    match (fresh, shown) {
        (Some(since), _) => Period {
            since_ms: since.max(now_ms - MAX_PERIOD_MS),
            until_ms: now_ms,
        },
        (None, Some(shown)) => shown,
        // The app was open all along, or the user closed the card.
        (None, None) => Period {
            since_ms: now_ms,
            until_ms: now_ms,
        },
    }
}

/// One activity that a followed account sent during the period.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    /// The post, whoever brings it here.
    pub object_id: String,
    /// Who sent the activity: the author, or who boosted the post.
    pub actor: String,
    pub at_ms: i64,
    pub boost: bool,
    pub reply: bool,
}

/// What was picked, as positions in the entries given to [`pick`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Picked {
    /// Posts of quiet accounts, newest first.
    pub quiet: Vec<usize>,
    /// The newest boost of each shared post, with the other accounts that boosted it,
    /// from the most shared.
    pub shared: Vec<(usize, Vec<String>)>,
}

/// Chooses among `entries`. `quiet` holds the followed accounts that post rarely.
pub fn pick(entries: &[Entry], quiet: &HashSet<String>) -> Picked {
    let mut newest: Vec<usize> = (0..entries.len()).collect();
    newest.sort_by(|a, b| {
        let (a, b) = (&entries[*a], &entries[*b]);
        b.at_ms
            .cmp(&a.at_ms)
            .then_with(|| a.object_id.cmp(&b.object_id))
    });

    let mut picked = Picked::default();
    let mut posts = HashSet::new();
    let mut per_author: HashMap<&str, usize> = HashMap::new();
    for &index in &newest {
        let entry = &entries[index];
        if entry.boost || entry.reply || !quiet.contains(&entry.actor) {
            continue;
        }
        let shown = per_author.entry(&entry.actor).or_default();
        if *shown < QUIET_PER_AUTHOR && posts.insert(entry.object_id.as_str()) {
            *shown += 1;
            picked.quiet.push(index);
        }
    }
    picked.quiet.truncate(MAX_PER_GROUP);

    // Per post: its newest boost, then who boosted it, each account once.
    let mut boosts: HashMap<&str, (usize, Vec<&str>)> = HashMap::new();
    for &index in &newest {
        let entry = &entries[index];
        if !entry.boost || posts.contains(entry.object_id.as_str()) {
            continue;
        }
        let (_, actors) = boosts
            .entry(&entry.object_id)
            .or_insert_with(|| (index, Vec::new()));
        if !actors.contains(&entry.actor.as_str()) {
            actors.push(&entry.actor);
        }
    }
    let mut shared: Vec<(usize, Vec<&str>)> = boosts
        .into_values()
        .filter(|(_, actors)| actors.len() >= MIN_BOOSTERS)
        .collect();
    shared.sort_by(|(a, a_actors), (b, b_actors)| {
        b_actors
            .len()
            .cmp(&a_actors.len())
            .then_with(|| entries[*b].at_ms.cmp(&entries[*a].at_ms))
            .then_with(|| entries[*a].object_id.cmp(&entries[*b].object_id))
    });
    shared.truncate(MAX_PER_GROUP);
    picked.shared = shared
        .into_iter()
        .map(|(index, actors)| {
            let others = actors[1..].iter().map(|a| a.to_string()).collect();
            (index, others)
        })
        .collect();
    picked
}

fn trimmed(actor: &str) -> String {
    actor.trim().trim_end_matches('/').to_string()
}

impl SocialDb {
    /// The period to show, kept across restarts. Opening the app is what moves it.
    pub fn catchup_period(&self, now_ms: i64) -> Result<Period> {
        let read = |key: &str| -> Result<Option<i64>> {
            Ok(self.get_local_meta(key)?.and_then(|v| v.parse().ok()))
        };
        let shown = match (read(SINCE_META)?, read(UNTIL_META)?) {
            (Some(since_ms), Some(until_ms)) => Some(Period { since_ms, until_ms }),
            _ => None,
        };
        let period = period(read(LAST_OPEN_META)?, shown, now_ms);
        self.set_local_meta(LAST_OPEN_META, &now_ms.to_string())?;
        if shown != Some(period) {
            self.set_catchup_period(period)?;
        }
        Ok(period)
    }

    /// The user has read the catch-up, or does not want it: nothing until the next time
    /// away.
    pub fn close_catchup(&self, now_ms: i64) -> Result<()> {
        self.set_local_meta(LAST_OPEN_META, &now_ms.to_string())?;
        self.set_catchup_period(Period {
            since_ms: now_ms,
            until_ms: now_ms,
        })
    }

    fn set_catchup_period(&self, period: Period) -> Result<()> {
        self.set_local_meta(SINCE_META, &period.since_ms.to_string())?;
        self.set_local_meta(UNTIL_META, &period.until_ms.to_string())
    }

    /// Posts and boosts that the followed accounts sent during `period`, newest first.
    pub fn list_followed_between(&self, period: Period) -> Result<Vec<GlobalFeedItem>> {
        let conn = self.connect()?;
        // The `+` keeps SQLite on the index on time, as for the pages of Home.
        let mut statement = conn.prepare_cached(
            "SELECT activity_id, created_at_ms, actor_id, activity_json FROM inbox_items
             WHERE created_at_ms >= ?1 AND created_at_ms < ?2
               AND type IN ('Create', 'Announce')
               AND +actor_id IN (SELECT actor_id FROM following WHERE status=?3)
             ORDER BY created_at_ms DESC LIMIT ?4",
        )?;
        let rows = statement
            .query_map(
                params![
                    period.since_ms,
                    period.until_ms,
                    FollowingStatus::Accepted as u32,
                    MAX_ROWS
                ],
                |row| {
                    Ok(GlobalFeedItem {
                        activity_id: row.get(0)?,
                        created_at_ms: row.get(1)?,
                        actor_id: row.get(2)?,
                        activity_json: row.get(3)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Among `actors`, the ones followed for a while that sent very little in the month
    /// before `now_ms`.
    pub fn quiet_accounts(&self, actors: &HashSet<String>, now_ms: i64) -> Result<HashSet<String>> {
        if actors.is_empty() {
            return Ok(HashSet::new());
        }
        let conn = self.connect()?;
        let mut settled = conn.prepare_cached(
            "SELECT actor_id FROM following WHERE status=?1 AND created_at_ms <= ?2",
        )?;
        let mut quiet: HashSet<String> = settled
            .query_map(
                params![FollowingStatus::Accepted as u32, now_ms - QUIET_FOLLOWED_MS],
                |row| row.get::<_, String>(0),
            )?
            .map(|actor| actor.map(|a| trimmed(&a)))
            .collect::<rusqlite::Result<_>>()?;
        quiet.retain(|actor| actors.contains(actor));
        if quiet.is_empty() {
            return Ok(quiet);
        }
        let mut sent = conn.prepare_cached(
            "SELECT actor_id, COUNT(*) FROM inbox_items
             WHERE created_at_ms >= ?1 AND type IN ('Create', 'Announce')
             GROUP BY actor_id HAVING COUNT(*) > ?2",
        )?;
        let busy = sent
            .query_map(params![now_ms - QUIET_MONTH_MS, QUIET_MAX_POSTS], |row| {
                row.get::<_, Option<String>>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for actor in busy.into_iter().flatten() {
            quiet.remove(&trimmed(&actor));
        }
        Ok(quiet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn post(id: &str, actor: &str, hours_ago: i64) -> Entry {
        Entry {
            object_id: id.into(),
            actor: actor.into(),
            at_ms: NOW - hours_ago * HOUR_MS,
            ..Default::default()
        }
    }

    fn boost(id: &str, actor: &str, hours_ago: i64) -> Entry {
        Entry {
            boost: true,
            ..post(id, actor, hours_ago)
        }
    }

    fn quiet(actors: &[&str]) -> HashSet<String> {
        actors.iter().map(|a| a.to_string()).collect()
    }

    fn ids<'a>(entries: &'a [Entry], picked: &[usize]) -> Vec<&'a str> {
        picked
            .iter()
            .map(|i| entries[*i].object_id.as_str())
            .collect()
    }

    #[test]
    fn the_first_time_covers_two_days() {
        let period = period(None, None, NOW);
        assert_eq!(period.since_ms, NOW - 2 * DAY_MS);
        assert_eq!(period.until_ms, NOW);
    }

    #[test]
    fn a_return_after_hours_away_starts_where_the_app_was_closed() {
        let closed = NOW - 9 * HOUR_MS;
        let shown = Period {
            since_ms: NOW - 3 * DAY_MS,
            until_ms: NOW - DAY_MS,
        };
        let expected = Period {
            since_ms: closed,
            until_ms: NOW,
        };
        assert_eq!(period(Some(closed), Some(shown), NOW), expected);
        // The app open again a minute later: the same posts, not the ones that arrive.
        assert_eq!(period(Some(NOW), Some(expected), NOW + 60_000), expected);
    }

    #[test]
    fn a_short_break_or_a_closed_card_show_nothing_new() {
        let empty = period(Some(NOW - HOUR_MS), None, NOW);
        assert_eq!(empty.since_ms, empty.until_ms);
    }

    #[test]
    fn a_month_away_goes_back_one_week() {
        let period = period(Some(NOW - 30 * DAY_MS), None, NOW);
        assert_eq!(period.since_ms, NOW - 7 * DAY_MS);
    }

    #[test]
    fn posts_of_quiet_accounts_come_newest_first_without_replies_and_boosts() {
        let mut reply = post("reply", "rare", 1);
        reply.reply = true;
        let entries = [
            post("old", "rare", 30),
            post("busy", "chatty", 2),
            reply,
            boost("boosted", "rare", 3),
            post("new", "rare", 5),
            post("third", "rare", 40),
            post("other", "shy", 20),
        ];
        let picked = pick(&entries, &quiet(&["rare", "shy"]));
        // At most two for each account.
        assert_eq!(ids(&entries, &picked.quiet), ["new", "other", "old"]);
        assert!(picked.shared.is_empty());
    }

    #[test]
    fn a_post_boosted_by_several_is_one_entry_with_their_names() {
        let entries = [
            boost("cat", "anna", 6),
            boost("cat", "bruno", 2),
            boost("cat", "bruno", 1),
            boost("dog", "anna", 3),
            boost("fox", "carla", 9),
            boost("fox", "anna", 8),
            boost("fox", "bruno", 7),
        ];
        let picked = pick(&entries, &HashSet::new());
        let shared: Vec<(&str, &str, Vec<&str>)> = picked
            .shared
            .iter()
            .map(|(index, others)| {
                let entry = &entries[*index];
                (
                    entry.object_id.as_str(),
                    entry.actor.as_str(),
                    others.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        // The most shared first; "dog" has one boost and stays in the feed.
        assert_eq!(
            shared,
            [
                ("fox", "bruno", vec!["anna", "carla"]),
                ("cat", "bruno", vec!["anna"]),
            ]
        );
    }

    #[test]
    fn a_quiet_post_that_was_also_boosted_appears_once() {
        let entries = [
            post("gem", "rare", 5),
            boost("gem", "anna", 4),
            boost("gem", "bruno", 3),
        ];
        let picked = pick(&entries, &quiet(&["rare"]));
        assert_eq!(ids(&entries, &picked.quiet), ["gem"]);
        assert!(picked.shared.is_empty());
    }

    #[test]
    fn the_groups_have_a_limit() {
        let entries: Vec<Entry> = (0..60)
            .map(|i| post(&format!("p{i}"), &format!("a{i}"), i))
            .collect();
        let all: HashSet<String> = entries.iter().map(|e| e.actor.clone()).collect();
        assert_eq!(pick(&entries, &all).quiet.len(), MAX_PER_GROUP);
    }

    fn db(name: &str) -> (crate::test_support::TempDir, SocialDb) {
        let dir = crate::test_support::TempDir::new(name);
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        (dir, db)
    }

    fn follow(db: &SocialDb, actor: &str, days_ago: i64) {
        db.connect()
            .unwrap()
            .execute(
                "INSERT INTO following(actor_id, status, created_at_ms) VALUES (?1, ?2, ?3)",
                params![
                    actor,
                    FollowingStatus::Accepted as u32,
                    NOW - days_ago * DAY_MS
                ],
            )
            .unwrap();
    }

    fn receive(db: &SocialDb, id: &str, actor: &str, kind: &str, hours_ago: i64) {
        db.connect()
            .unwrap()
            .execute(
                "INSERT INTO inbox_items(activity_id, created_at_ms, actor_id, type, activity_json)
                 VALUES (?1, ?2, ?3, ?4, X'7B7D')",
                params![id, NOW - hours_ago * HOUR_MS, actor, kind],
            )
            .unwrap();
    }

    #[test]
    fn the_period_is_kept_and_closing_empties_it() {
        let (_dir, db) = db("catchup_period");
        let first = db.catchup_period(NOW).unwrap();
        assert_eq!(first.since_ms, NOW - 2 * DAY_MS);
        assert_eq!(db.catchup_period(NOW + HOUR_MS).unwrap(), first);
        db.close_catchup(NOW + HOUR_MS).unwrap();
        let closed = db.catchup_period(NOW + 2 * HOUR_MS).unwrap();
        assert_eq!(closed.since_ms, closed.until_ms);
        let back = db.catchup_period(NOW + 12 * HOUR_MS).unwrap();
        assert_eq!(back.since_ms, NOW + 2 * HOUR_MS);
        assert_eq!(back.until_ms, NOW + 12 * HOUR_MS);
    }

    #[test]
    fn only_followed_accounts_and_only_the_period_are_read() {
        let (_dir, db) = db("catchup_rows");
        follow(&db, "anna", 30);
        receive(&db, "in", "anna", "Create", 5);
        receive(&db, "boost", "anna", "Announce", 6);
        receive(&db, "like", "anna", "Like", 5);
        receive(&db, "stranger", "zoe", "Create", 5);
        receive(&db, "before", "anna", "Create", 30);
        receive(&db, "after", "anna", "Create", 0);
        let period = Period {
            since_ms: NOW - 10 * HOUR_MS,
            until_ms: NOW - HOUR_MS,
        };
        let rows: Vec<String> = db
            .list_followed_between(period)
            .unwrap()
            .into_iter()
            .map(|row| row.activity_id)
            .collect();
        assert_eq!(rows, ["in", "boost"]);
    }

    #[test]
    fn quiet_is_who_sent_little_in_a_month_and_is_followed_for_a_while() {
        let (_dir, db) = db("catchup_quiet");
        for (actor, days) in [("rare", 60), ("chatty", 60), ("fresh", 2), ("silent/", 60)] {
            follow(&db, actor, days);
        }
        for n in 0..QUIET_MAX_POSTS {
            receive(
                &db,
                &format!("rare{n}"),
                "rare",
                "Create",
                24 * i64::from(n),
            );
        }
        for n in 0..=QUIET_MAX_POSTS {
            receive(
                &db,
                &format!("chatty{n}"),
                "chatty",
                "Announce",
                24 * i64::from(n),
            );
        }
        // Likes are not posts, and what is older than a month does not count.
        for n in 0..10 {
            receive(&db, &format!("like{n}"), "rare", "Like", n);
            receive(&db, &format!("old{n}"), "rare", "Create", 24 * 40 + n);
        }
        receive(&db, "fresh0", "fresh", "Create", 1);
        let actors = quiet(&["rare", "chatty", "fresh", "silent", "stranger"]);
        assert_eq!(
            db.quiet_accounts(&actors, NOW).unwrap(),
            quiet(&["rare", "silent"])
        );
        assert!(db
            .quiet_accounts(&quiet(&["chatty"]), NOW)
            .unwrap()
            .is_empty());
    }
}

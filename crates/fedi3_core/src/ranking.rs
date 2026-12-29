/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Order of the "Highlights" feed and of the reels, without profiling anyone.
//!
//! A post starts from the time it was published and is moved by some hours, for reasons
//! that the reader can see: who they chose to follow, how many people reacted, how much
//! its author has just posted. What the reader watches, likes, opens or searches is never
//! an input, and no author has a score. See `docs/feed_ranking.md`.
//!
//! Popularity adapts to the network. It is measured against the other posts of the same
//! moment, so ten reactions are many on a small network and few on a large one, and it
//! weighs more the more posts arrive: with few posts the feed is almost chronological.

use std::collections::{HashMap, HashSet, VecDeque};

const HOUR_MS: f64 = 3_600_000.0;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// Posts of one author that count when measuring how much arrives in a day: who floods
/// the network must not decide how much popularity weighs.
const COUNTED_PER_AUTHOR: usize = 3;
/// Entries examined to keep the posts of one author apart.
const LOOK_AHEAD: usize = 60;
/// How many hours behind the best waiting post another may be and still pass it to keep
/// two posts of one author apart.
const GAP_REACH_HOURS: f64 = 12.0;

/// Weights of one feed, in hours.
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    pub followed: f64,
    pub reply: f64,
    /// Lost for every more recent post of the same author in a day, up to `burst_max`, on a
    /// network with endless posts. Like popularity, it weighs less the fewer posts arrive.
    pub burst: f64,
    pub burst_max: f64,
    /// Popularity is worth this at most, on a network with endless posts.
    pub popularity_max: f64,
    /// Posts in a day at which popularity is worth half of the maximum.
    pub half_volume: f64,
    /// Entries between two posts of the same author.
    pub author_gap: usize,
    /// One place every so many goes to a drawn post that few have seen; 0 for none.
    pub trial_every: usize,
}

pub const HOME: Tuning = Tuning {
    followed: 6.0,
    reply: -4.0,
    burst: -2.0,
    burst_max: -12.0,
    popularity_max: 36.0,
    half_volume: 60.0,
    author_gap: 3,
    trial_every: 0,
};

/// Reels stay a day: here popularity soon weighs more than time.
pub const REELS: Tuning = Tuning {
    followed: 4.0,
    reply: 0.0,
    burst: -2.0,
    burst_max: -12.0,
    popularity_max: 48.0,
    half_volume: 10.0,
    author_gap: 3,
    trial_every: 5,
};

/// Below this many points a reel can be drawn for a trial place.
const TRIAL_POINTS: u64 = 3;
/// The strongest post of a quiet moment is not "very popular" with one reaction.
const MIN_VERIFIED_REFERENCE: u64 = 5;
const MIN_DECLARED_REFERENCE: u64 = 10;
/// Share of the popularity that totals declared by a server can give. It can invent them.
const DECLARED_SHARE: f64 = 0.5;

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    /// The post, whoever brings it here.
    pub object_id: String,
    /// Who published this entry: the author, or who boosted the post.
    pub actor: String,
    pub at_ms: i64,
    pub followed: bool,
    pub reply: bool,
    /// Points of the reactions received here with the signature of who made them.
    pub verified: u64,
    /// Points of the totals declared by the server of the post.
    pub declared: u64,
    /// Already watched: goes after everything else.
    pub seen: bool,
}

/// Hours that moved an entry, shown to the reader.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reasons {
    pub followed: f64,
    pub popularity: f64,
    pub reply: f64,
    pub burst: f64,
    pub trial: bool,
}

#[derive(Clone, Debug)]
pub struct Placed {
    /// Position in the candidates given to [`rank`].
    pub index: usize,
    pub score: f64,
    pub reasons: Reasons,
}

fn hours(ms: i64) -> f64 {
    ms as f64 / HOUR_MS
}

/// The level of a very popular post. The top 5% is left out, and always the first one:
/// a single invented total must not make everything else look unpopular.
fn reference(points: impl Iterator<Item = u64>, floor: u64) -> f64 {
    let mut points: Vec<u64> = points.filter(|p| *p > 0).collect();
    points.sort_unstable_by(|a, b| b.cmp(a));
    let skipped = (points.len() / 20).max(1);
    let level = points.get(skipped).copied().unwrap_or(0).max(floor);
    (1.0 + level as f64).log2()
}

/// How much the reasons that depend on the traffic weigh, from 0 to 1. With few posts
/// the feed is almost chronological.
fn traffic(posts_in_a_day: usize, tuning: &Tuning) -> f64 {
    let volume = posts_in_a_day as f64;
    volume / (volume + tuning.half_volume)
}

/// Hours that the most popular post of the moment gains.
pub fn popularity_hours(posts_in_a_day: usize, tuning: &Tuning) -> f64 {
    tuning.popularity_max * traffic(posts_in_a_day, tuning)
}

/// Orders `candidates`, one entry per post. `seed` decides the trial places: the same seed
/// gives the same order.
pub fn rank(candidates: &[Candidate], tuning: &Tuning, now_ms: i64, seed: u64) -> Vec<Placed> {
    let base = |c: &Candidate| {
        hours(c.at_ms)
            + if c.followed { tuning.followed } else { 0.0 }
            + if c.reply { tuning.reply } else { 0.0 }
    };
    // A post and its boosts are one entry: the one that is worth more to this reader.
    let mut best: HashMap<&str, usize> = HashMap::new();
    for (index, candidate) in candidates.iter().enumerate() {
        let kept = best.entry(&candidate.object_id).or_insert(index);
        if base(candidate) > base(&candidates[*kept]) {
            *kept = index;
        }
    }
    let mut entries: Vec<usize> = best.into_values().collect();
    entries.sort_unstable_by(|a, b| {
        let (a, b) = (&candidates[*a], &candidates[*b]);
        b.at_ms
            .cmp(&a.at_ms)
            .then_with(|| a.object_id.cmp(&b.object_id))
    });

    let mut today: HashMap<&str, usize> = HashMap::new();
    for index in &entries {
        let candidate = &candidates[*index];
        if candidate.at_ms > now_ms - DAY_MS {
            *today.entry(&candidate.actor).or_default() += 1;
        }
    }
    let volume = today.values().map(|n| (*n).min(COUNTED_PER_AUTHOR)).sum();
    let weight = popularity_hours(volume, tuning);
    // Where little arrives, the earlier posts of who wrote twice must not sink under
    // everything else: they would look lost.
    let busy = traffic(volume, tuning);
    let verified = reference(
        entries.iter().map(|i| candidates[*i].verified),
        MIN_VERIFIED_REFERENCE,
    );
    let declared = reference(
        entries.iter().map(|i| candidates[*i].declared),
        MIN_DECLARED_REFERENCE,
    );
    let level = |points: u64, reference: f64| ((1.0 + points as f64).log2() / reference).min(1.0);

    let mut recent: HashMap<&str, VecDeque<i64>> = HashMap::new();
    let mut placed: Vec<Placed> = entries
        .iter()
        .map(|&index| {
            let c = &candidates[index];
            // Newest first, so these are the later posts of the same author.
            let later = recent.entry(&c.actor).or_default();
            while later.front().is_some_and(|at| at - c.at_ms >= DAY_MS) {
                later.pop_front();
            }
            let burst = busy * (later.len() as f64 * tuning.burst).max(tuning.burst_max);
            later.push_back(c.at_ms);
            let popularity = (level(c.verified, verified)
                + DECLARED_SHARE * level(c.declared, declared))
            .min(1.0);
            let reasons = Reasons {
                followed: if c.followed { tuning.followed } else { 0.0 },
                popularity: weight * popularity,
                reply: if c.reply { tuning.reply } else { 0.0 },
                burst,
                trial: false,
            };
            Placed {
                index,
                score: base(c) + reasons.popularity + reasons.burst,
                reasons,
            }
        })
        .collect();
    placed.sort_by(|a, b| {
        b.score.total_cmp(&a.score).then_with(|| {
            candidates[a.index]
                .object_id
                .cmp(&candidates[b.index].object_id)
        })
    });
    let (seen, new): (Vec<Placed>, Vec<Placed>) =
        placed.into_iter().partition(|p| candidates[p.index].seen);
    let mut out = arrange(new, candidates, tuning, seed, Vec::new());
    out = arrange(seen, candidates, tuning, seed, out);
    out
}

/// Appends `entries` to `out`, keeping the posts of one author apart and giving the trial
/// places.
fn arrange(
    entries: Vec<Placed>,
    candidates: &[Candidate],
    tuning: &Tuning,
    seed: u64,
    mut out: Vec<Placed>,
) -> Vec<Placed> {
    let mut drawn: VecDeque<usize> = VecDeque::new();
    if tuning.trial_every > 0 {
        let mut quiet: Vec<(u64, usize)> = entries
            .iter()
            .map(|p| p.index)
            .filter(|i| {
                candidates[*i]
                    .verified
                    .saturating_add(candidates[*i].declared)
                    < TRIAL_POINTS
            })
            .map(|i| (draw(seed, &candidates[i].object_id), i))
            .collect();
        quiet.sort_unstable();
        // One post per author, or who floods would win every draw.
        let mut authors = HashSet::new();
        drawn = quiet
            .into_iter()
            .map(|(_, i)| i)
            .filter(|i| authors.insert(&candidates[*i].actor))
            .collect();
    }
    let mut left: VecDeque<Placed> = entries.into();
    while !left.is_empty() {
        let near: Vec<&str> = out
            .iter()
            .rev()
            .take(tuning.author_gap)
            .map(|p| candidates[p.index].actor.as_str())
            .collect();
        let apart = |i: usize| !near.contains(&candidates[i].actor.as_str());
        let trial = tuning.trial_every > 0 && (out.len() + 1).is_multiple_of(tuning.trial_every);
        let mut next = None;
        if trial {
            next = drawn
                .iter()
                .find(|i| apart(**i) && left.iter().any(|p| p.index == **i))
                .copied()
                .and_then(|i| left.iter().position(|p| p.index == i));
            if let Some(at) = next {
                drawn.retain(|i| *i != left[at].index);
                left[at].reasons.trial = true;
            }
        }
        let at = next
            .or_else(|| {
                // Keeping an author apart may bring forward a post of the same hours, not
                // one of days ago: with few authors the feed would otherwise be a round of
                // one post each, however old.
                let reach = left
                    .front()
                    .map_or(0.0, |best| best.score - GAP_REACH_HOURS);
                left.iter()
                    .take(LOOK_AHEAD)
                    .take_while(|p| p.score >= reach)
                    .position(|p| apart(p.index))
            })
            .unwrap_or(0);
        out.extend(left.remove(at));
    }
    out
}

/// FNV-1a: the draw must only be even and repeatable.
fn draw(seed: u64, id: &str) -> u64 {
    seed.to_le_bytes()
        .iter()
        .chain(id.as_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn post(id: &str, actor: &str, hours_ago: f64) -> Candidate {
        Candidate {
            object_id: id.into(),
            actor: actor.into(),
            at_ms: NOW - (hours_ago * HOUR_MS) as i64,
            ..Default::default()
        }
    }

    fn order<'a>(posts: &'a [Candidate], tuning: &Tuning) -> Vec<&'a str> {
        rank(posts, tuning, NOW, 1)
            .iter()
            .map(|p| posts[p.index].object_id.as_str())
            .collect()
    }

    /// `n` posts without reactions, each by its own author, over the last day.
    fn quiet(n: usize) -> Vec<Candidate> {
        (0..n)
            .map(|i| {
                post(
                    &format!("quiet{i}"),
                    &format!("author{i}"),
                    24.0 * i as f64 / n as f64,
                )
            })
            .collect()
    }

    fn position(posts: &[Candidate], tuning: &Tuning, id: &str) -> usize {
        order(posts, tuning).iter().position(|p| *p == id).unwrap()
    }

    #[test]
    fn without_reactions_the_newest_come_first() {
        let posts = [post("old", "a", 5.0), post("new", "b", 1.0)];
        assert_eq!(order(&posts, &HOME), ["new", "old"]);
        assert_eq!(order(&posts, &REELS), ["new", "old"]);
    }

    #[test]
    fn popularity_weighs_more_the_more_posts_arrive() {
        let hours_gained = |n| {
            let mut posts = quiet(n);
            posts.push(Candidate {
                verified: 40,
                ..post("popular", "star", 20.0)
            });
            let index = posts.len() - 1;
            rank(&posts, &HOME, NOW, 1)
                .into_iter()
                .find(|p| p.index == index)
                .unwrap()
                .reasons
                .popularity
        };
        assert!(hours_gained(5) < 5.0);
        assert!(hours_gained(60) > 15.0);
        assert!(hours_gained(600) > 30.0);

        let mut few = quiet(5);
        let mut many = quiet(600);
        let popular = Candidate {
            verified: 40,
            ..post("popular", "star", 20.0)
        };
        few.push(popular.clone());
        many.push(popular);
        assert!(position(&few, &HOME, "popular") >= 3);
        assert_eq!(position(&many, &HOME, "popular"), 0);
    }

    #[test]
    fn popularity_is_measured_against_the_posts_of_the_moment() {
        let gained = |others: u64| {
            let mut posts = quiet(50);
            for p in posts.iter_mut().take(10) {
                p.verified = others;
            }
            posts.push(Candidate {
                verified: 10,
                ..post("ten", "me", 1.0)
            });
            let index = posts.len() - 1;
            rank(&posts, &HOME, NOW, 1)
                .into_iter()
                .find(|p| p.index == index)
                .unwrap()
                .reasons
                .popularity
        };
        assert!(gained(2) > 2.0 * gained(5000));
    }

    #[test]
    fn invented_totals_are_worth_half_and_do_not_hide_the_others() {
        let mut posts = quiet(100);
        posts.push(Candidate {
            verified: 20,
            ..post("real", "a", 10.0)
        });
        posts.push(Candidate {
            declared: 1_000_000,
            ..post("fake", "b", 10.0)
        });
        posts.push(Candidate {
            declared: 10,
            ..post("modest", "c", 10.0)
        });
        assert!(position(&posts, &HOME, "real") < position(&posts, &HOME, "fake"));
        let placed = rank(&posts, &HOME, NOW, 1);
        let gained = |index: usize| {
            placed
                .iter()
                .find(|p| p.index == index)
                .unwrap()
                .reasons
                .popularity
        };
        assert_eq!(gained(101), gained(102));
    }

    #[test]
    fn who_floods_the_feed_gets_neither_the_top_nor_more_weight() {
        let mut posts: Vec<_> = (0..50)
            .map(|i| post(&format!("flood{i:02}"), "flooder", i as f64 / 60.0))
            .collect();
        posts.extend((0..6).map(|i| post(&format!("calm{i}"), &format!("a{i}"), 6.0)));
        let ordered = order(&posts, &HOME);
        let flood = ordered[..8]
            .iter()
            .filter(|id| id.starts_with("flood"))
            .count();
        assert!(flood <= 4, "{ordered:?}");
        let gap = ordered[..8]
            .windows(4)
            .all(|w| w.iter().filter(|id| id.starts_with("flood")).count() <= 1);
        assert!(gap, "{ordered:?}");
    }

    #[test]
    fn with_few_authors_old_posts_do_not_take_turns_with_the_new_ones() {
        // Three posts in a few minutes, and what three other accounts wrote days ago.
        let posts = vec![
            post("third", "me", 0.02),
            post("second", "me", 0.05),
            post("first", "me", 0.08),
            post("news", "agency", 0.1),
            post("old-a", "alice", 70.0),
            post("old-b", "bob", 72.0),
            post("old-c", "carol", 75.0),
        ];
        let ordered = order(&posts, &HOME);
        assert_eq!(ordered[..4], ["third", "news", "second", "first"]);
    }

    #[test]
    fn on_a_quiet_network_who_writes_twice_keeps_both_posts_near_the_top() {
        // Three posts in ten minutes, and an older one of somebody else.
        let mut posts = vec![
            post("third", "friend", 0.05),
            post("second", "friend", 0.1),
            post("first", "friend", 0.15),
            post("other", "stranger", 0.75),
        ];
        let lost = |posts: &[Candidate], index: usize| {
            let placed = rank(posts, &HOME, NOW, 1);
            placed.iter().find(|p| p.index == index).unwrap().score - hours(posts[index].at_ms)
        };
        // Less than the 36 minutes that separate it from the older post.
        assert!(lost(&posts, 2) > -0.6, "{}", lost(&posts, 2));
        // On a busy network the same post gives way, as before.
        posts.extend(quiet(600));
        assert!(lost(&posts, 2) < -3.0, "{}", lost(&posts, 2));
    }

    #[test]
    fn a_post_and_its_boosts_are_one_entry() {
        let boost = Candidate {
            followed: true,
            ..post("p", "friend", 1.0)
        };
        let posts = [post("p", "author", 30.0), boost, post("p", "other", 2.0)];
        let placed = rank(&posts, &HOME, NOW, 1);
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].index, 1);
    }

    #[test]
    fn reels_put_the_popular_first_then_a_drawn_one_and_the_watched_last() {
        let mut posts = quiet(30);
        for i in 0..6 {
            posts.push(Candidate {
                verified: 20 + i,
                ..post(&format!("hit{i}"), &format!("star{i}"), 15.0)
            });
        }
        posts.push(Candidate {
            verified: 500,
            seen: true,
            ..post("watched", "star9", 1.0)
        });
        let ordered = order(&posts, &REELS);
        assert!(
            ordered[..4].iter().all(|id| id.starts_with("hit")),
            "{ordered:?}"
        );
        assert!(ordered[4].starts_with("quiet"));
        assert_eq!(*ordered.last().unwrap(), "watched");
        assert_eq!(ordered.len(), posts.len());
        // Another draw, another trial reel; the same draw, the same order.
        let trial = |seed| {
            rank(&posts, &REELS, NOW, seed)
                .iter()
                .find(|p| p.reasons.trial)
                .unwrap()
                .index
        };
        assert_eq!(trial(1), trial(1));
        assert!((2..20).any(|seed| trial(seed) != trial(1)));
    }
}

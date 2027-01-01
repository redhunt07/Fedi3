/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What the server of a post shows of it to everybody: how many people reacted, with which
//! emoji, and the whole conversation under it.
//!
//! ActivityPub says little of this: Mastodon lists the direct replies only, Misskey and Lemmy
//! none. Their public interfaces, the ones behind their own web pages, say the rest. They are
//! trusted for numbers and for the addresses of the replies, never for what somebody wrote:
//! every reply is then asked to its own server.

use super::*;
use crate::social_db::ReactionTotals;
use serde_json::json;

const MAX_ANSWER_BYTES: usize = 6 * 1024 * 1024;
/// Requests for one conversation to a server that lists one level at a time.
const MAX_LEVEL_REQUESTS: usize = 12;
const MAX_LEMMY_PAGES: usize = 4;
/// Different emoji kept for one post.
const MAX_EMOJI: usize = 40;

/// Numbers of a post. `totals.likes` counts every reaction, `emoji` those made with an emoji.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Counts {
    pub totals: ReactionTotals,
    pub emoji: Vec<Emoji>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Emoji {
    pub content: String,
    pub count: u64,
    /// Picture of a custom emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// A reply as the server of the conversation lists it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Listed {
    pub id: String,
    /// The post it answers.
    pub parent: String,
    /// Its web page, and `@user@host` of its author: shown when its own server is silent.
    pub page: String,
    pub author: String,
    pub counts: Counts,
}

#[derive(Debug, PartialEq)]
enum Place {
    /// Mastodon and what shares its interface.
    Mastodon(String),
    Misskey(String),
    LemmyPost(String),
    LemmyComment(String),
}

/// Which interface answers for a post, from the form of its address.
fn place_of(url: &str) -> Option<(String, Place)> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let base = parsed.origin().ascii_serialization();
    let parts: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let word = |s: &str| s.len() >= 10 && s.bytes().all(|b| b.is_ascii_alphanumeric());
    let place = match parts.as_slice() {
        [.., "statuses", id] if digits(id) => Place::Mastodon(id.to_string()),
        [user, id] if user.starts_with('@') && digits(id) => Place::Mastodon(id.to_string()),
        ["notes", id] if word(id) => Place::Misskey(id.to_string()),
        ["post", id] if digits(id) => Place::LemmyPost(id.to_string()),
        ["comment", id] if digits(id) => Place::LemmyComment(id.to_string()),
        ["c", _, "p", id, ..] if digits(id) => Place::LemmyPost(id.to_string()),
        _ => return None,
    };
    Some((base, place))
}

async fn read(response: reqwest::Response) -> Option<Value> {
    if !response.status().is_success() {
        return None;
    }
    let bytes = crate::net_policy::read_capped(response, MAX_ANSWER_BYTES)
        .await
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn get(url: &str) -> Option<Value> {
    let mut headers = HeaderMap::new();
    headers.insert("Accept", "application/json".parse().ok()?);
    read(crate::net_policy::get_checked(url, headers).await.ok()?).await
}

async fn post(url: &str, body: Value) -> Option<Value> {
    read(
        crate::net_policy::post_json_checked(url, &body)
            .await
            .ok()?,
    )
    .await
}

/// Numbers of the post at `id`, as its server shows them now.
pub(super) async fn counts(state: &ApState, id: &str) -> Option<Counts> {
    if let Some((base, place)) = place_of(id) {
        let found = match place {
            Place::Mastodon(n) => get(&format!("{base}/api/v1/statuses/{n}"))
                .await
                .filter(|status| status["id"].is_string())
                .map(|status| mastodon_counts(&status)),
            Place::Misskey(n) => post(&format!("{base}/api/notes/show"), json!({ "noteId": n }))
                .await
                .filter(|note| note["id"].is_string())
                .map(|note| misskey_counts(&note)),
            Place::LemmyPost(n) => lemmy_get(&base, &format!("post?id={n}"))
                .await
                .map(|post| lemmy_counts(&post["post_view"]["counts"])),
            Place::LemmyComment(n) => lemmy_get(&base, &format!("comment?id={n}"))
                .await
                .map(|comment| lemmy_counts(&comment["comment_view"]["counts"])),
        };
        if found.is_some() {
            return found;
        }
    }
    let response = request_object(state, id).await.ok()?.ok()?;
    let object = read(response).await?;
    (object["id"].as_str() == Some(id)).then(|| Counts {
        totals: totals_of(&object),
        emoji: vec![],
    })
}

/// The numbers that an ActivityPub object declares.
fn totals_of(object: &Value) -> ReactionTotals {
    let total = |key: &str| object[key]["totalItems"].as_u64().unwrap_or(0);
    ReactionTotals {
        likes: total("likes"),
        shares: total("shares"),
        // A video of PeerTube has comments.
        replies: total("replies").max(total("comments")),
        views: object["views"].as_u64().unwrap_or(0),
    }
}

/// The conversation under the post at `id`, each reply after the one it answers. `None`
/// when its server has no interface for it, or does not open it to everybody.
pub(super) async fn conversation(id: &str) -> Option<Vec<Listed>> {
    let (base, place) = place_of(id)?;
    match place {
        Place::Mastodon(n) => {
            let context = get(&format!("{base}/api/v1/statuses/{n}/context")).await?;
            Some(mastodon_thread(&base, id, &n, &context))
        }
        Place::Misskey(n) => misskey_thread(&base, id, n).await,
        Place::LemmyPost(n) => lemmy_thread(&base, id, &format!("post_id={n}"), None).await,
        Place::LemmyComment(n) => {
            lemmy_thread(&base, id, &format!("parent_id={n}"), Some(&n)).await
        }
    }
}

fn host_of(base: &str) -> &str {
    base.split_once("://").map_or(base, |(_, host)| host)
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn mastodon_counts(status: &Value) -> Counts {
    let number = |key: &str| status[key].as_u64().unwrap_or(0);
    // Mastodon has no emoji reactions; its relatives give them under one of these names.
    let reactions = [
        &status["emoji_reactions"],
        &status["pleroma"]["emoji_reactions"],
        &status["reactions"],
    ]
    .into_iter()
    .find_map(Value::as_array);
    let emoji = emoji_list(reactions.into_iter().flatten().filter_map(|reaction| {
        let icon = text(&reaction["url"]).or_else(|| text(&reaction["static_url"]));
        let name = text(&reaction["name"])?;
        let content = match icon {
            Some(_) => format!(":{}:", name.trim_matches(':')),
            None => name.to_string(),
        };
        Some(Emoji {
            content,
            count: reaction["count"].as_u64()?,
            icon: icon.map(str::to_owned),
        })
    }));
    Counts {
        totals: ReactionTotals {
            likes: number("favourites_count") + emoji.iter().map(|e| e.count).sum::<u64>(),
            shares: number("reblogs_count"),
            replies: number("replies_count"),
            views: 0,
        },
        emoji,
    }
}

fn mastodon_thread(base: &str, root: &str, root_id: &str, context: &Value) -> Vec<Listed> {
    let statuses = context["descendants"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    // What the author adds to the post comes first, so a reply can precede the one it answers.
    let mut address: HashMap<&str, &str> = statuses
        .iter()
        .filter_map(|status| Some((text(&status["id"])?, text(&status["uri"])?)))
        .collect();
    address.insert(root_id, root);
    let mut out = Vec::new();
    for status in statuses {
        let Some(uri) = text(&status["uri"]) else {
            continue;
        };
        let Some(parent) = text(&status["in_reply_to_id"]).and_then(|id| address.get(id)) else {
            continue;
        };
        let acct = text(&status["account"]["acct"]).unwrap_or_default();
        out.push(Listed {
            id: uri.to_string(),
            parent: parent.to_string(),
            page: text(&status["url"]).unwrap_or(uri).to_string(),
            author: if acct.is_empty() || acct.contains('@') {
                format!("@{acct}")
            } else {
                format!("@{acct}@{}", host_of(base))
            },
            counts: mastodon_counts(status),
        });
    }
    out
}

/// A plain like is a heart for Misskey.
fn is_heart(emoji: &str) -> bool {
    matches!(emoji.trim_end_matches('\u{fe0f}'), "❤" | "♥")
}

fn misskey_counts(note: &Value) -> Counts {
    let number = |key: &str| note[key].as_u64().unwrap_or(0);
    let reactions = note["reactions"].as_object();
    let all: u64 = reactions
        .into_iter()
        .flatten()
        .filter_map(|(_, count)| count.as_u64())
        .sum();
    let emoji = emoji_list(
        reactions
            .into_iter()
            .flatten()
            .filter(|(name, _)| !is_heart(name))
            .filter_map(|(name, count)| {
                // `:name@.:` is an emoji of this server, `:name@host:` one of another: a
                // reaction travels with its name alone, so the two are counted together.
                let bare = name.trim_matches(':');
                let icon = text(&note["reactionEmojis"][bare]).map(str::to_owned);
                Some(Emoji {
                    content: match bare.split_once('@') {
                        Some((name, _)) => format!(":{name}:"),
                        None => name.clone(),
                    },
                    count: count.as_u64()?,
                    icon,
                })
            }),
    );
    Counts {
        totals: ReactionTotals {
            likes: all,
            shares: number("renoteCount"),
            replies: number("repliesCount"),
            views: 0,
        },
        emoji,
    }
}

async fn misskey_thread(base: &str, root: &str, root_id: String) -> Option<Vec<Listed>> {
    let mut out: Vec<Listed> = Vec::new();
    let mut level = vec![(root_id, root.to_string())];
    let mut asked = 0;
    while !level.is_empty() && asked < MAX_LEVEL_REQUESTS {
        level.truncate(MAX_LEVEL_REQUESTS - asked);
        asked += level.len();
        let answers = futures_util::future::join_all(level.iter().map(|(id, _)| {
            let url = format!("{base}/api/notes/children");
            let question = json!({"noteId": id, "limit": 100});
            async move { post(&url, question).await }
        }))
        .await;
        let mut next = Vec::new();
        for ((id, address), answer) in level.iter().zip(answers) {
            let Some(Value::Array(notes)) = answer else {
                if out.is_empty() && address == root {
                    return None;
                }
                continue;
            };
            // The newest comes first, and the quotes are among the replies.
            for note in notes.iter().rev() {
                let Some(child) = text(&note["id"]) else {
                    continue;
                };
                if text(&note["replyId"]) != Some(id) {
                    continue;
                }
                let page = format!("{base}/notes/{child}");
                let uri = text(&note["uri"]).unwrap_or(&page).to_string();
                let user = text(&note["user"]["username"]).unwrap_or_default();
                let host = text(&note["user"]["host"]).unwrap_or_else(|| host_of(base));
                let listed = Listed {
                    id: uri.clone(),
                    parent: address.clone(),
                    page: text(&note["url"]).unwrap_or(&uri).to_string(),
                    author: format!("@{user}@{host}"),
                    counts: misskey_counts(note),
                };
                if listed.counts.totals.replies > 0 {
                    next.push((child.to_string(), uri));
                }
                out.push(listed);
            }
        }
        level = next;
    }
    Some(out)
}

/// Lemmy, or PieFed, which has the same answers at another address.
async fn lemmy_get(base: &str, path: &str) -> Option<Value> {
    match get(&format!("{base}/api/v3/{path}")).await {
        Some(answer) => Some(answer),
        None => get(&format!("{base}/api/alpha/{path}")).await,
    }
}

fn lemmy_counts(counts: &Value) -> Counts {
    let number = |key: &str| counts[key].as_u64().unwrap_or(0);
    Counts {
        totals: ReactionTotals {
            likes: number("upvotes"),
            shares: 0,
            replies: number("comments").max(number("child_count")),
            views: 0,
        },
        emoji: vec![],
    }
}

async fn lemmy_thread(
    base: &str,
    root: &str,
    of: &str,
    root_comment: Option<&str>,
) -> Option<Vec<Listed>> {
    let mut comments = Vec::new();
    for page in 1..=MAX_LEMMY_PAGES {
        let path = format!("comment/list?{of}&type_=All&sort=Old&limit=50&max_depth=8&page={page}");
        let Some(mut answer) = lemmy_get(base, &path).await else {
            if page == 1 {
                return None;
            }
            break;
        };
        let Value::Array(found) = answer["comments"].take() else {
            break;
        };
        let before = comments.len();
        for comment in found {
            let id = comment["comment"]["id"].clone();
            if !comments.iter().any(|c: &Value| c["comment"]["id"] == id) {
                comments.push(comment);
            }
        }
        // With a depth some versions ignore the pages and repeat the first one.
        if comments.len() < before + 50 {
            break;
        }
    }
    Some(lemmy_tree(base, root, root_comment, comments))
}

fn lemmy_tree(
    base: &str,
    root: &str,
    root_comment: Option<&str>,
    mut comments: Vec<Value>,
) -> Vec<Listed> {
    // `path` is `0.<first comment>.<its answer>...`: a shorter one is higher in the tree.
    let depth = |c: &Value| {
        c["comment"]["path"]
            .as_str()
            .unwrap_or("")
            .matches('.')
            .count()
    };
    comments.sort_by_key(depth);
    let mut address = HashMap::from([(root_comment.unwrap_or("0").to_string(), root.to_string())]);
    let mut out = Vec::new();
    for view in &comments {
        let comment = &view["comment"];
        let (Some(id), Some(path)) = (comment["id"].as_u64(), text(&comment["path"])) else {
            continue;
        };
        let Some(parent) = path
            .rsplit('.')
            .nth(1)
            .and_then(|parent| address.get(parent))
            .cloned()
        else {
            continue;
        };
        let Some(uri) = text(&comment["ap_id"]) else {
            continue;
        };
        address.insert(id.to_string(), uri.to_string());
        let creator = &view["creator"];
        let name = text(&creator["name"])
            .or_else(|| text(&creator["user_name"]))
            .unwrap_or_default();
        let host = text(&creator["actor_id"])
            .and_then(|url| reqwest::Url::parse(url).ok())
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| host_of(base).to_string());
        out.push(Listed {
            id: uri.to_string(),
            parent,
            page: uri.to_string(),
            author: format!("@{name}@{host}"),
            counts: lemmy_counts(&view["counts"]),
        });
    }
    out
}

fn emoji_list(found: impl Iterator<Item = Emoji>) -> Vec<Emoji> {
    let mut out: Vec<Emoji> = Vec::new();
    for emoji in found.filter(|e| e.count > 0 && e.content.chars().count() <= 120) {
        match out.iter_mut().find(|e| e.content == emoji.content) {
            Some(same) => {
                same.count += emoji.count;
                same.icon = same.icon.take().or(emoji.icon);
            }
            None => out.push(emoji),
        }
    }
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.content.cmp(&b.content)));
    out.truncate(MAX_EMOJI);
    out
}

/// Asks the server of `id` for its numbers and keeps them.
pub(super) async fn refresh_counts(state: &ApState, id: &str) {
    let found = counts(state, id).await;
    store_counts(state, id, found.as_ref());
}

pub(super) fn store_counts(state: &ApState, id: &str, found: Option<&Counts>) {
    let stored = state
        .social
        .store_declared_totals(id, found.map(|c| c.totals))
        .and_then(|()| match found {
            Some(counts) => state
                .social
                .store_declared_emoji(id, &serde_json::to_string(&counts.emoji)?),
            None => Ok(()),
        });
    if let Err(e) = stored {
        warn!("reaction totals not stored: {e:#}");
    }
}

/// Reactions to a post for the app: what its server declares together with what reached this
/// device, whichever is more. A reaction just made here is in neither answer of the server.
pub(super) fn reaction_counts(state: &ApState, id: &str) -> Vec<Value> {
    let me = canonical_actor_url(&state.cfg);
    let declared = state
        .social
        .declared_totals(&[id.to_string()])
        .ok()
        .and_then(|mut all| all.remove(id));
    let (totals, checked) = declared.unwrap_or_default();
    let declared_emoji: Vec<Emoji> = state
        .social
        .declared_emoji(id)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let local = state
        .social
        .reaction_counts_with_own(id, &me, checked)
        .unwrap_or_default();

    let (mut likes, mut shares) = ((0, 0), (0, 0));
    let mut emoji = declared_emoji.clone();
    let mut known_emoji = 0;
    for (ty, content, count, just_made) in local {
        match (ty.as_str(), content) {
            ("Like", _) => likes = (likes.0 + count, likes.1 + just_made),
            ("Announce", _) => shares = (shares.0 + count, shares.1 + just_made),
            (_, Some(content)) if !content.trim().is_empty() => {
                known_emoji += count.saturating_sub(just_made);
                match emoji.iter_mut().find(|e| e.content == content) {
                    Some(same) => same.count = count.max(same.count + just_made),
                    None => emoji.push(Emoji {
                        icon: state.social.reaction_icon(id, &content).ok().flatten(),
                        content,
                        count,
                    }),
                }
            }
            _ => {}
        }
    }
    emoji.sort_by(|a, b| b.count.cmp(&a.count).then(a.content.cmp(&b.content)));
    // For a server without emoji reactions each of them is a like.
    let in_likes = declared_emoji
        .iter()
        .map(|e| e.count)
        .sum::<u64>()
        .max(known_emoji);
    let likes = likes.0.max(totals.likes.saturating_sub(in_likes) + likes.1);
    let shares = shares.0.max(totals.shares + shares.1);

    let mut out = Vec::new();
    for (ty, count) in [("Like", likes), ("Announce", shares)] {
        if count > 0 {
            out.push(json!({"type": ty, "content": null, "count": count}));
        }
    }
    out.extend(emoji.into_iter().filter(|e| e.count > 0).map(|e| {
        let mut item = json!({"type": "EmojiReact", "content": e.content, "count": e.count});
        if let Some(icon) = e.icon {
            item["icon"] = icon.into();
        }
        item
    }));
    out
}

/// Replies to a post: those listed here or, if more, those its server counts.
pub(super) fn reply_count(state: &ApState, id: &str) -> u64 {
    let listed = state.social.note_reply_count(id).unwrap_or(0);
    let declared = state
        .social
        .declared_totals(&[id.to_string()])
        .ok()
        .and_then(|all| all.get(id).map(|(totals, _)| totals.replies))
        .unwrap_or(0);
    listed.max(declared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_of_an_address_says_which_interface_answers() {
        let place = |url: &str| place_of(url).map(|(_, place)| place);
        let mastodon = |id: &str| Some(Place::Mastodon(id.into()));
        assert_eq!(
            place("https://m.test/users/ann/statuses/1178"),
            mastodon("1178")
        );
        assert_eq!(
            place("https://m.test/ap/users/11/statuses/1179"),
            mastodon("1179")
        );
        assert_eq!(place("https://m.test/@ann/1180"), mastodon("1180"));
        assert_eq!(
            place("https://k.test/notes/avgl1vvo77l94k41"),
            Some(Place::Misskey("avgl1vvo77l94k41".into()))
        );
        assert_eq!(
            place("https://l.test/post/7"),
            Some(Place::LemmyPost("7".into()))
        );
        assert_eq!(
            place("https://p.test/c/cats@l.test/p/8/a-title"),
            Some(Place::LemmyPost("8".into()))
        );
        // Fedi3, and GoToSocial, which answers only to who has an account.
        assert_eq!(place("https://f.test/users/ann/objects/1-2"), None);
        assert_eq!(place("https://g.test/users/ann/statuses/01HXYZ"), None);
    }

    #[test]
    fn a_conversation_of_mastodon_keeps_who_answers_whom() {
        let status = |id: &str, parent: &str, acct: &str| {
            json!({"id": id, "in_reply_to_id": parent, "uri": format!("https://x.test/{id}"),
                "url": format!("https://x.test/page/{id}"), "account": {"acct": acct},
                "favourites_count": 2, "replies_count": 1, "reblogs_count": 0})
        };
        let context = json!({"descendants": [
            status("3", "2", "eve@y.test"), status("2", "1", "bob"), status("9", "8", "lost"),
        ]});
        let thread = mastodon_thread("https://m.test", "https://m.test/root", "1", &context);
        let lines: Vec<_> = thread
            .iter()
            .map(|l| (l.id.as_str(), l.parent.as_str(), l.author.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("https://x.test/3", "https://x.test/2", "@eve@y.test"),
                ("https://x.test/2", "https://m.test/root", "@bob@m.test"),
            ]
        );
        assert_eq!(thread[0].counts.totals.likes, 2);
    }

    #[test]
    fn reactions_of_misskey_keep_their_emoji_and_picture() {
        let counts = misskey_counts(&json!({
            "repliesCount": 1, "renoteCount": 73,
            "reactions": {"❤": 17, ":menkoi@.:": 1, ":kawaii@udon.test:": 4, "👍": 2},
            "reactionEmojis": {"kawaii@udon.test": "https://udon.test/k.png"},
        }));
        assert_eq!(counts.totals.likes, 24);
        let emoji: Vec<_> = counts
            .emoji
            .iter()
            .map(|e| (e.content.as_str(), e.count, e.icon.as_deref()))
            .collect();
        assert_eq!(
            emoji,
            [
                (":kawaii:", 4, Some("https://udon.test/k.png")),
                ("👍", 2, None),
                (":menkoi:", 1, None),
            ]
        );
    }

    #[test]
    fn comments_of_lemmy_are_placed_by_their_path() {
        let comment = |id: u64, path: &str| {
            json!({"comment": {"id": id, "path": path, "ap_id": format!("https://l.test/comment/{id}")},
                "creator": {"name": "ann", "actor_id": "https://o.test/u/ann"},
                "counts": {"upvotes": 3, "child_count": 0}})
        };
        let tree = lemmy_tree(
            "https://l.test",
            "https://l.test/post/1",
            None,
            vec![comment(12, "0.11.12"), comment(11, "0.11")],
        );
        assert_eq!(tree[0].parent, "https://l.test/post/1");
        assert_eq!(tree[1].parent, "https://l.test/comment/11");
        assert_eq!(tree[1].author, "@ann@o.test");
    }
}

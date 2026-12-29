/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Words and hashtags that the user does not want to read.
//!
//! A post that holds one is left out of timelines, search and notifications, as the
//! posts of a muted account are. Nobody is told, chat is never filtered, and the user's
//! own posts stay.
//!
//! * A **word** (or a phrase) matches whole words, in any case, in the text of a post,
//!   its content warning, the descriptions of its media, the options of its poll and its
//!   hashtags. `cat` hides "Cat!" and `#cat`, not "category".
//! * A **hashtag** (`#cat`) matches only that hashtag.
//!
//! The entries reach the other devices of the account as rows of `muted_actors` under
//! [`PREFIX`]. A family of their own would stop the synchronisation of every relay and
//! device not yet updated, which refuse a batch that holds a family they do not know.

use std::collections::HashSet;

use axum::response::{IntoResponse, Response};
use http::StatusCode;
use serde_json::Value;

use crate::ap::ApState;
use crate::social_db::SocialDb;

/// Marks a row of `muted_actors` that is a word. No account id starts like this.
pub const PREFIX: &str = "fedi3:word:";
pub const MAX_ENTRIES: usize = 200;
const MAX_CHARS: usize = 80;

/// Part of a word: what a match must not continue into.
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// What the user typed, as it is stored and compared: lower case, single spaces, and a
/// leading `#` for a hashtag. `None` when there is nothing to match.
pub fn normalize(input: &str) -> Option<String> {
    let text = input.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.to_lowercase();
    let entry = match text.strip_prefix('#') {
        Some(tag) => {
            let tag = tag.trim_start_matches('#');
            if tag.is_empty() || !tag.chars().all(word_char) {
                return None;
            }
            format!("#{tag}")
        }
        None => text,
    };
    let valid = entry.chars().any(char::is_alphanumeric) && entry.chars().count() <= MAX_CHARS;
    valid.then_some(entry)
}

/// The muted words of the account, ready to be compared with many posts.
#[derive(Default)]
pub struct MutedWords {
    phrases: Vec<String>,
    hashtags: HashSet<String>,
}

impl MutedWords {
    /// From entries as [`normalize`] returns them.
    pub fn new(entries: impl IntoIterator<Item = String>) -> Self {
        let mut words = Self::default();
        for entry in entries {
            match entry.strip_prefix('#') {
                Some(tag) => {
                    words.hashtags.insert(tag.to_string());
                }
                None => words.phrases.push(entry),
            }
        }
        words
    }

    pub fn load(db: &SocialDb) -> Self {
        Self::new(db.list_muted_words().unwrap_or_default())
    }

    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty() && self.hashtags.is_empty()
    }

    /// Whether `post` (a Note, a Question, a video…) holds a muted word or hashtag.
    pub fn hides(&self, post: &Value) -> bool {
        if self.is_empty() {
            return false;
        }
        let tags: Vec<String> = post["tag"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|tag| tag["type"].as_str() == Some("Hashtag"))
            .filter_map(|tag| tag["name"].as_str())
            .map(|name| name.trim_start_matches('#').to_lowercase())
            .collect();
        if tags.iter().any(|tag| self.hashtags.contains(tag)) {
            return true;
        }
        let mut text = post_text(post);
        // A hashtag that the server lists without writing it in the text.
        for tag in &tags {
            text.push_str(" #");
            text.push_str(tag);
        }
        self.hashtags
            .iter()
            .any(|tag| contains_word(&text, &format!("#{tag}")))
            || self.phrases.iter().any(|p| contains_word(&text, p))
    }
}

/// Whether `text` holds `word` as whole words. Both are in lower case.
fn contains_word(text: &str, word: &str) -> bool {
    let (Some(first), Some(last)) = (word.chars().next(), word.chars().next_back()) else {
        return false;
    };
    let mut from = 0;
    while let Some(at) = text[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        // "c++" may follow a letter-free edge; "cat" may not sit inside "category".
        let before = !word_char(first) || !text[..start].chars().next_back().is_some_and(word_char);
        let after = !word_char(last) || !text[end..].chars().next().is_some_and(word_char);
        if before && after {
            return true;
        }
        from = start + first.len_utf8();
    }
    false
}

/// Everything a reader sees of a post, as plain text in lower case.
fn post_text(post: &Value) -> String {
    let mut text = String::new();
    let mut add = |value: &Value| {
        if let Some(html) = value.as_str() {
            push_plain(html, &mut text);
            text.push(' ');
        }
    };
    add(&post["summary"]);
    add(&post["name"]);
    add(&post["content"]);
    for key in ["attachment", "oneOf", "anyOf"] {
        for item in post[key].as_array().into_iter().flatten() {
            add(&item["name"]);
        }
    }
    text.to_lowercase()
}

/// Tags that end a line or a block: the words around them are not one word.
const BREAKING_TAGS: &[&str] = &[
    "p",
    "br",
    "div",
    "li",
    "ul",
    "ol",
    "blockquote",
    "pre",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "tr",
    "td",
    "hr",
];

/// Appends the text of `html` without its tags. Mastodon writes a hashtag as
/// `#<span>cat</span>`: tags inside a line leave no gap.
fn push_plain(html: &str, out: &mut String) {
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        push_decoded(&rest[..open], out);
        let Some(close) = rest[open..].find('>') else {
            // Not a tag: a "<" that someone typed.
            push_decoded(&rest[open..], out);
            return;
        };
        let tag = &rest[open + 1..open + close];
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if BREAKING_TAGS.iter().any(|t| name.eq_ignore_ascii_case(t)) {
            out.push(' ');
        }
        rest = &rest[open + close + 1..];
    }
    push_decoded(rest, out);
}

/// Appends `text` with its character references read. Servers write the few of
/// [`entity`] and the numeric ones; any other stays as it is.
fn push_decoded(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest
            .char_indices()
            .take(12)
            .find(|(_, c)| *c == ';')
            .and_then(|(end, _)| Some((entity(&rest[1..end])?, end + 1)));
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

fn json(value: Value) -> Response {
    axum::Json(value).into_response()
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, message.to_string()).into_response()
}

/// `GET /_fedi3/muted_words`
pub(crate) fn list(state: &ApState) -> Response {
    match state.social.list_muted_words() {
        Ok(words) => json(serde_json::json!({"words": words})),
        Err(e) => error(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

#[derive(serde::Deserialize)]
struct WordRequest {
    word: String,
    muted: bool,
}

/// `POST /_fedi3/muted_words`: answers with the entry as it was stored.
pub(crate) fn update(state: &ApState, body: &[u8]) -> Response {
    let Ok(request) = serde_json::from_slice::<WordRequest>(body) else {
        return error(StatusCode::BAD_REQUEST, "invalid json");
    };
    let Some(word) = normalize(&request.word) else {
        return error(StatusCode::BAD_REQUEST, "invalid word");
    };
    match state.social.set_word_muted(&word, request.muted) {
        Ok(true) => json(serde_json::json!({"ok": true, "word": word})),
        Ok(false) => error(StatusCode::CONFLICT, "too many muted words"),
        Err(e) => error(StatusCode::BAD_GATEWAY, &format!("db error: {e}")),
    }
}

impl SocialDb {
    /// `false` when the list is full.
    pub fn set_word_muted(&self, word: &str, muted: bool) -> anyhow::Result<bool> {
        let key = format!("{PREFIX}{word}");
        if muted {
            let words = self.list_muted_words()?;
            if words.len() >= MAX_ENTRIES && !words.iter().any(|w| w == word) {
                return Ok(false);
            }
        }
        self.set_actor_muted(&key, muted)?;
        Ok(true)
    }

    /// Newest first, as [`normalize`] wrote them.
    pub fn list_muted_words(&self) -> anyhow::Result<Vec<String>> {
        let conn = self.connect()?;
        let mut statement = conn.prepare_cached(
            "SELECT substr(actor_id, ?1) FROM muted_actors
             WHERE substr(actor_id, 1, ?2) = ?3 ORDER BY created_at_ms DESC, actor_id",
        )?;
        let rows = statement
            .query_map(
                rusqlite::params![PREFIX.len() as i64 + 1, PREFIX.len() as i64, PREFIX],
                |row| row.get(0),
            )?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn muted(entries: &[&str]) -> MutedWords {
        MutedWords::new(entries.iter().map(|e| normalize(e).unwrap()))
    }

    fn note(content: &str) -> Value {
        json!({"type": "Note", "content": content})
    }

    #[test]
    fn what_is_typed_becomes_one_spelling() {
        assert_eq!(
            normalize("  Elezioni   2027 ").as_deref(),
            Some("elezioni 2027")
        );
        assert_eq!(normalize("#Gatti").as_deref(), Some("#gatti"));
        assert_eq!(normalize("##Gatti").as_deref(), Some("#gatti"));
        assert_eq!(normalize("C++").as_deref(), Some("c++"));
        for nothing in ["", "   ", "#", "!!!", "#due parole", "#no-dash"] {
            assert_eq!(normalize(nothing), None, "{nothing:?}");
        }
        assert_eq!(normalize(&"a".repeat(MAX_CHARS + 1)), None);
    }

    #[test]
    fn a_word_matches_whole_words_in_any_case() {
        let words = muted(&["gatti"]);
        assert!(words.hides(&note("<p>Adoro i GATTI!</p>")));
        assert!(words.hides(&note("gatti")));
        assert!(words.hides(&note("guarda #gatti")));
        assert!(!words.hides(&note("<p>i gattini e i miagolagatti</p>")));
        assert!(!words.hides(&note("gatti_neri")));
        assert!(!words.hides(&note("<p>niente da vedere</p>")));
    }

    #[test]
    fn a_phrase_and_a_word_with_symbols_match() {
        let words = muted(&["grande fratello", "c++", "è"]);
        assert!(words.hides(&note("Stasera il Grande Fratello.")));
        assert!(!words.hides(&note("un grande, fratello")));
        assert!(words.hides(&note("scrivo in C++ da anni")));
        assert!(words.hides(&note("com'è andata")));
        assert!(!words.hides(&note("perché")));
    }

    #[test]
    fn tags_do_not_join_nor_split_words() {
        let words = muted(&["spoiler", "#gatti"]);
        // Two paragraphs are two words; Mastodon's hashtag markup is one.
        assert!(!muted(&["ciaomondo"]).hides(&note("<p>ciao</p><p>mondo</p>")));
        assert!(muted(&["mondo"]).hides(&note("<p>ciao</p><p>mondo</p>")));
        assert!(muted(&["mondo"]).hides(&note("ciao<br>mondo")));
        let mastodon = r##"<p>foto <a href="https://m.example/tags/gatti" class="mention hashtag" rel="tag">#<span>Gatti</span></a></p>"##;
        assert!(words.hides(&note(mastodon)));
        assert!(words.hides(&note("no &lt;spoiler&gt; qui")));
        assert!(muted(&["l'ora"]).hides(&note("l&#x27;ora &quot;tarda&quot;")));
        assert!(muted(&["l'ora"]).hides(&note("L&#39;ora")));
        assert!(!words.hides(&note("a < b e spoilerone")));
    }

    #[test]
    fn a_hashtag_matches_only_the_hashtag() {
        let words = muted(&["#gatti"]);
        assert!(!words.hides(&note("parlo di gatti")));
        assert!(words.hides(&note("parlo di #Gatti.")));
        assert!(!words.hides(&note("#gattini")));
        let listed = json!({"type": "Note", "content": "<p>foto</p>",
            "tag": [{"type": "Mention", "name": "#gatti"}, {"type": "Hashtag", "name": "#Gatti"}]});
        assert!(words.hides(&listed));
        // A plain word also hides the hashtag a server lists apart from the text.
        assert!(muted(&["gatti"]).hides(&listed));
        let mention = json!({"type": "Note", "content": "x",
            "tag": [{"type": "Mention", "name": "#gatti"}]});
        assert!(!words.hides(&mention));
    }

    #[test]
    fn warnings_descriptions_and_poll_options_count() {
        let words = muted(&["calcio"]);
        assert!(words.hides(&json!({"summary": "Calcio", "content": "…"})));
        assert!(
            words.hides(&json!({"content": "", "attachment": [{"name": "Una partita di calcio"}]}))
        );
        assert!(words.hides(&json!({"type": "Question", "content": "sport?",
            "oneOf": [{"name": "Tennis"}, {"name": "Calcio"}]})));
        assert!(!MutedWords::default().hides(&json!({"content": "calcio"})));
    }

    #[test]
    fn words_are_stored_apart_from_the_muted_accounts() {
        let dir = crate::test_support::TempDir::new("muted_words");
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        db.set_actor_muted("https://a.example/users/bob", true)
            .unwrap();
        assert!(db.set_word_muted("gatti", true).unwrap());
        assert!(db.set_word_muted("#calcio", true).unwrap());
        assert!(db.set_word_muted("gatti", true).unwrap());
        let mut words = db.list_muted_words().unwrap();
        words.sort();
        assert_eq!(words, ["#calcio", "gatti"]);
        assert_eq!(
            db.list_muted_actors().unwrap(),
            ["https://a.example/users/bob"]
        );
        db.set_word_muted("gatti", false).unwrap();
        assert_eq!(db.list_muted_words().unwrap(), ["#calcio"]);
    }

    #[test]
    fn the_list_has_a_limit() {
        let dir = crate::test_support::TempDir::new("muted_words_limit");
        let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
        for n in 0..MAX_ENTRIES {
            assert!(db.set_word_muted(&format!("parola{n}"), true).unwrap());
        }
        assert!(!db.set_word_muted("una di troppo", true).unwrap());
        assert!(db.set_word_muted("parola0", true).unwrap());
        assert!(db.set_word_muted("parola0", false).unwrap());
        assert!(db.set_word_muted("una di troppo", true).unwrap());
    }
}

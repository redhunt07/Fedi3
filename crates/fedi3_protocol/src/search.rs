/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What a search of posts asks for, and how a post is compared with it.
//!
//! Devices and relays keep different indexes, so the rules live here: both find the same
//! posts for the same words, and a device can check what a relay answered.
//!
//! A search is made of words that must all be in the post, and of these filters:
//!
//! | Written as            | Finds posts                                      |
//! |-----------------------|--------------------------------------------------|
//! | `"two words"`         | with exactly this text                           |
//! | `-word`, `-"a b"`     | without this text                                |
//! | `#tag`                | with this hashtag                                |
//! | `from:alice`          | of this account, also `from:@alice@example.org`  |
//! | `has:media`           | with `media`, `image`, `video`, `audio`, `link` or `poll` |
//! | `after:2026-01-31`    | published on that day (UTC) or later             |
//! | `before:2026-01-31`   | published before that day (UTC)                  |

use serde_json::Value;

/// The public collection, as ActivityPub and the servers that shorten it write it.
fn names_public(value: &Value) -> bool {
    match value {
        Value::String(s) => matches!(
            s.as_str(),
            "https://www.w3.org/ns/activitystreams#Public" | "as:Public" | "Public"
        ),
        Value::Array(items) => items.iter().any(names_public),
        _ => false,
    }
}

/// Public and unlisted posts: the only ones a search may show. A post without an audience
/// counts as private.
pub fn is_public(object: &Value) -> bool {
    ["to", "cc", "audience"]
        .iter()
        .any(|key| object.get(*key).is_some_and(names_public))
}

/// Text as it is compared in a search: lowercase, without HTML, with single spaces.
pub fn plain_text(text: &str) -> String {
    readable_text(text).to_lowercase()
}

/// Text as a person reads it: without HTML, with single spaces.
pub fn readable_text(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        plain.push_str(&rest[..start]);
        let tag = &rest[start + 1..];
        let is_tag = tag.starts_with(|c: char| c == '/' || c == '!' || c.is_ascii_alphabetic());
        match tag.find('>').filter(|_| is_tag) {
            Some(end) => {
                let name = tag.trim_start_matches('/').to_ascii_lowercase();
                // Links and formatting can split a word, paragraphs cannot.
                if ["p", "br", "div", "li", "h", "blockquote", "tr"]
                    .iter()
                    .any(|block| name.starts_with(block))
                {
                    plain.push(' ');
                }
                rest = &tag[end + 1..];
            }
            None => {
                plain.push('<');
                rest = tag;
            }
        }
    }
    plain.push_str(rest);
    if plain.contains('&') {
        for (entity, c) in [
            ("&lt;", "<"),
            ("&gt;", ">"),
            ("&quot;", "\""),
            ("&#39;", "'"),
            ("&#x27;", "'"),
            ("&apos;", "'"),
            ("&nbsp;", " "),
            ("&amp;", "&"),
        ] {
            plain = plain.replace(entity, c);
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn items(value: Option<&Value>) -> &[Value] {
    match value {
        Some(Value::Array(items)) => items,
        Some(one) => std::slice::from_ref(one),
        None => &[],
    }
}

/// Everything a post says, as a person reads it: its text, content warning, title, the
/// descriptions of its media and the choices of its poll. The parts are on lines of their
/// own, so that no text is found across two of them.
pub fn note_readable_text(note: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["content", "summary", "name"] {
        parts.extend(note.get(key).and_then(Value::as_str).map(readable_text));
    }
    for attachment in items(note.get("attachment")) {
        parts.extend(
            attachment
                .get("name")
                .and_then(Value::as_str)
                .map(readable_text),
        );
    }
    for choice in items(note.get("oneOf").or_else(|| note.get("anyOf"))) {
        parts.extend(
            choice
                .get("name")
                .and_then(Value::as_str)
                .map(readable_text),
        );
    }
    parts.retain(|part| !part.is_empty());
    parts.join("\n")
}

/// Everything a post says, as it is compared in a search.
pub fn note_text(note: &Value) -> String {
    note_readable_text(note).to_lowercase()
}

/// Hashtags of a post, lowercase and without `#`.
pub fn note_tags(note: &Value) -> Vec<String> {
    let mut tags = Vec::new();
    for tag in items(note.get("tag")) {
        let name = match tag {
            Value::String(name) if name.trim_start().starts_with('#') => name.as_str(),
            Value::Object(_) if tag.get("type").and_then(Value::as_str) == Some("Hashtag") => {
                tag.get("name").and_then(Value::as_str).unwrap_or("")
            }
            _ => continue,
        };
        let name = name.trim().trim_start_matches('#').to_lowercase();
        if !name.is_empty() && !tags.contains(&name) {
            tags.push(name);
        }
    }
    tags
}

/// What a post carries besides its text, for the `has:` filter.
pub mod has {
    pub const MEDIA: u8 = 1;
    pub const IMAGE: u8 = 2;
    pub const VIDEO: u8 = 4;
    pub const AUDIO: u8 = 8;
    pub const LINK: u8 = 16;
    pub const POLL: u8 = 32;
}

/// The `has:` bits of a post. `text` is its [`note_text`].
pub fn note_has(note: &Value, text: &str) -> u8 {
    let mut found = 0;
    for attachment in items(note.get("attachment")) {
        let ty = attachment.get("type").and_then(Value::as_str).unwrap_or("");
        let media_type = attachment
            .get("mediaType")
            .and_then(Value::as_str)
            .unwrap_or("");
        let kind = if ty == "Image" || media_type.starts_with("image/") {
            has::IMAGE
        } else if ty == "Video" || media_type.starts_with("video/") {
            has::VIDEO
        } else if ty == "Audio" || media_type.starts_with("audio/") {
            has::AUDIO
        } else if ty == "Document" {
            0
        } else {
            continue;
        };
        found |= has::MEDIA | kind;
    }
    if text.contains("https://") || text.contains("http://") {
        found |= has::LINK;
    }
    if note.get("type").and_then(Value::as_str) == Some("Question")
        || note.get("oneOf").is_some()
        || note.get("anyOf").is_some()
    {
        found |= has::POLL;
    }
    found
}

/// Days from 1970-01-01 to a date of the Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn number(text: &str, digits: usize) -> Option<i64> {
    (text.len() == digits && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// Milliseconds since 1970 of the start of a `YYYY-MM-DD` day, in UTC.
pub fn day_ms(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-');
    let year = number(parts.next()?, 4)?;
    let month = number(parts.next()?, 2)?;
    let day = number(parts.next()?, 2)?;
    ((1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| days_from_civil(year, month, day) * 86_400_000)
}

/// Milliseconds since 1970 of an RFC 3339 time, such as the `published` of a post.
pub fn time_ms(time: &str) -> Option<i64> {
    let time = time.trim();
    let (date, clock) = time.split_at_checked(10)?;
    let clock = clock.strip_prefix(['T', 't', ' '])?;
    let offset_at = clock.find(['Z', 'z', '+', '-'])?;
    let (clock, offset) = clock.split_at(offset_at);
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut clock = clock.splitn(3, ':');
    let hour = number(clock.next()?, 2)?;
    let minute = number(clock.next()?, 2)?;
    let second = number(clock.next()?, 2)?;
    let millis: i64 = match fraction {
        "" => 0,
        digits if digits.bytes().all(|b| b.is_ascii_digit()) => {
            format!("{digits:0<3}")[..3].parse().ok()?
        }
        _ => return None,
    };
    let offset_minutes = match offset {
        "Z" | "z" => 0,
        _ => {
            let (hours, minutes) = offset[1..].split_once(':')?;
            let minutes = number(hours, 2)? * 60 + number(minutes, 2)?;
            if offset.starts_with('-') {
                -minutes
            } else {
                minutes
            }
        }
    };
    Some(day_ms(date)? + ((hour * 60 + minute - offset_minutes) * 60 + second) * 1000 + millis)
}

/// When a post was published, never later than `seen_ms`: a post that claims a date in the
/// future would otherwise stay on top of every search.
pub fn published_ms(note: &Value, seen_ms: i64) -> Option<i64> {
    note.get("published")
        .and_then(Value::as_str)
        .and_then(time_ms)
        .map(|published| published.min(seen_ms))
}

/// The account of a `from:` filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    /// Lowercase, without `@`.
    pub user: String,
    /// Lowercase. Without it the account can be on any server.
    pub host: Option<String>,
}

/// Name and server of an account, read from its address. Fedi3 and most servers end the
/// address with the name of the account.
pub fn author_of(actor_url: &str) -> Option<Author> {
    let rest = actor_url
        .trim()
        .strip_prefix("https://")
        .or_else(|| actor_url.trim().strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    let user = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()?
        .trim_start_matches('@');
    (!host.is_empty() && !user.is_empty()).then(|| Author {
        user: user.to_lowercase(),
        host: Some(host.to_lowercase()),
    })
}

impl Author {
    fn parse(text: &str) -> Option<Self> {
        if text.starts_with("https://") || text.starts_with("http://") {
            return author_of(text);
        }
        let text = text.trim_start_matches('@').to_lowercase();
        let (user, host) = match text.split_once('@') {
            Some((user, host)) => (user.to_string(), Some(host.to_string())),
            None => (text, None),
        };
        (!user.is_empty() && host.as_deref() != Some("")).then_some(Author { user, host })
    }

    /// Whether the account at `actor_url` is this one.
    pub fn is(&self, actor_url: &str) -> bool {
        author_of(actor_url).is_some_and(|author| {
            author.user == self.user && (self.host.is_none() || author.host == self.host)
        })
    }
}

/// A search of posts, as typed by a person.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    /// Lowercase texts that must all be in the post. A quoted one can hold spaces.
    pub terms: Vec<String>,
    /// Lowercase texts that must not be in the post.
    pub excluded: Vec<String>,
    /// Hashtags the post must have, lowercase and without `#`.
    pub tags: Vec<String>,
    pub from: Option<Author>,
    /// Bits of [`has`] the post must have.
    pub has: u8,
    /// The post was published at this time or later.
    pub after_ms: Option<i64>,
    /// The post was published before this time.
    pub before_ms: Option<i64>,
}

/// Longest search a store has to accept.
pub const MAX_QUERY_CHARS: usize = 512;
/// Most texts and hashtags of one search: each one is a condition for the database.
const MAX_CONDITIONS: usize = 16;

/// Splits at spaces, keeping `"quoted texts"` whole. The flag says whether it was quoted.
fn tokens(input: &str) -> Vec<(String, bool, bool)> {
    let mut found = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&first) = chars.peek() {
        if first.is_whitespace() {
            chars.next();
            continue;
        }
        let excluded = first == '-';
        if excluded {
            chars.next();
        }
        let quoted = chars.peek() == Some(&'"');
        let text: String = if quoted {
            chars.next();
            chars.by_ref().take_while(|c| *c != '"').collect()
        } else {
            let mut word = String::new();
            while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                word.push(c);
            }
            word
        };
        found.push((text, quoted, excluded));
    }
    found
}

impl SearchQuery {
    pub fn parse(input: &str) -> Self {
        let input: String = input.chars().take(MAX_QUERY_CHARS).collect();
        let mut query = Self::default();
        for (text, quoted, excluded) in tokens(&input) {
            let text = plain_text(&text);
            if text.is_empty() {
                continue;
            }
            if excluded {
                query.excluded.push(text);
            } else if quoted || !query.filter(&text) {
                query.terms.push(text);
            }
        }
        query.terms.truncate(MAX_CONDITIONS);
        query.excluded.truncate(MAX_CONDITIONS);
        query.tags.truncate(MAX_CONDITIONS);
        query
    }

    /// Reads `word` as a filter. A filter that makes no sense is a word like the others.
    fn filter(&mut self, word: &str) -> bool {
        if let Some(tag) = word.strip_prefix('#') {
            let tag = tag.trim_start_matches('#');
            if tag.is_empty() {
                return false;
            }
            self.tags.push(tag.to_string());
            return true;
        }
        let Some((key, value)) = word.split_once(':') else {
            return false;
        };
        match key {
            "from" => match Author::parse(value) {
                Some(author) => self.from = Some(author),
                None => return false,
            },
            "has" => {
                self.has |= match value {
                    "media" => has::MEDIA,
                    "image" => has::IMAGE,
                    "video" => has::VIDEO,
                    "audio" => has::AUDIO,
                    "link" => has::LINK,
                    "poll" => has::POLL,
                    _ => return false,
                }
            }
            "after" | "before" => {
                let Some(day) = day_ms(value) else {
                    return false;
                };
                if key == "after" {
                    self.after_ms = Some(day);
                } else {
                    self.before_ms = Some(day);
                }
            }
            _ => return false,
        }
        true
    }

    /// A search that asks for nothing finds nothing.
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
            && self.tags.is_empty()
            && self.from.is_none()
            && self.has == 0
            && self.after_ms.is_none()
            && self.before_ms.is_none()
    }

    /// Whether a post is one of those searched for. `seen_ms` is when the post was stored,
    /// or now. A relay may answer anything, so a device checks its posts with this too.
    pub fn matches(&self, note: &Value, seen_ms: i64) -> bool {
        if !is_public(note) {
            return false;
        }
        let text = note_text(note);
        if !self.terms.iter().all(|term| text.contains(term.as_str()))
            || self
                .excluded
                .iter()
                .any(|term| text.contains(term.as_str()))
            || note_has(note, &text) & self.has != self.has
        {
            return false;
        }
        if !self.tags.is_empty() {
            let tags = note_tags(note);
            if !self.tags.iter().all(|tag| tags.contains(tag)) {
                return false;
            }
        }
        if let Some(author) = &self.from {
            let by = note.get("attributedTo");
            let by = by.and_then(|by| by.as_str().or_else(|| by.get("id")?.as_str()));
            if !by.is_some_and(|by| author.is(by)) {
                return false;
            }
        }
        if self.after_ms.is_some() || self.before_ms.is_some() {
            let Some(published) = published_ms(note, seen_ms) else {
                return false;
            };
            if self.after_ms.is_some_and(|after| published < after)
                || self.before_ms.is_some_and(|before| published >= before)
            {
                return false;
            }
        }
        true
    }
}

/// `text` as a `LIKE` pattern that finds it anywhere, with `\` as the escape character.
pub fn like_contains(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() + 2);
    pattern.push('%');
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

    #[test]
    fn a_search_is_words_and_filters() {
        let query = SearchQuery::parse(
            r#"Caffè "due  Parole" -tè -"non questo" #Fedi3 from:@Alice@Example.org has:media has:link after:2026-01-31 before:2026-03-01"#,
        );
        assert_eq!(query.terms, ["caffè", "due parole"]);
        assert_eq!(query.excluded, ["tè", "non questo"]);
        assert_eq!(query.tags, ["fedi3"]);
        assert_eq!(
            query.from,
            Some(Author {
                user: "alice".into(),
                host: Some("example.org".into())
            })
        );
        assert_eq!(query.has, has::MEDIA | has::LINK);
        assert_eq!(query.after_ms, Some(1_769_817_600_000));
        assert_eq!(query.before_ms, Some(1_772_323_200_000));
        assert!(!query.is_empty());
    }

    #[test]
    fn what_is_not_a_filter_is_a_word() {
        for word in [
            "has:nothing",
            "after:yesterday",
            "after:2026-13-01",
            "https://example.org/a",
            "from:",
            "from:@",
            "#",
            "\"from:alice\"",
        ] {
            let query = SearchQuery::parse(word);
            assert_eq!(query.terms.len(), 1, "{word}");
            assert_eq!(
                SearchQuery {
                    terms: Vec::new(),
                    ..query
                },
                SearchQuery::default(),
                "{word}"
            );
        }
        for nothing in ["", "  ", "\"\"", "-x", "-\"a b\""] {
            assert!(SearchQuery::parse(nothing).is_empty(), "{nothing}");
        }
        assert_eq!(SearchQuery::parse(&"a ".repeat(400)).terms.len(), 16);
    }

    #[test]
    fn times_are_read_in_any_zone() {
        assert_eq!(day_ms("1970-01-01"), Some(0));
        assert_eq!(day_ms("2024-02-29"), Some(1_709_164_800_000));
        assert_eq!(time_ms("2026-01-31T00:00:00Z"), Some(1_769_817_600_000));
        assert_eq!(
            time_ms("2026-01-31T01:30:00.5+01:30"),
            Some(1_769_817_600_500)
        );
        assert_eq!(
            time_ms("2026-01-30T22:00:00.123456-02:00"),
            Some(1_769_817_600_123)
        );
        for wrong in [
            "",
            "2026-01-31",
            "2026-01-31T00:00:00",
            "yesterday",
            "2026-01-31Tàà:00:00Z",
        ] {
            assert_eq!(time_ms(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_post_is_compared_with_every_part_of_the_search() {
        let note = json!({
            "type": "Note",
            "to": [PUBLIC],
            "attributedTo": "https://relay.example/users/Alice",
            "published": "2026-02-10T12:00:00Z",
            "content": "<p>Un <b>CAFF</b>È al <a href=\"https://bar.example/menu\">https://bar.example/menu</a></p>",
            "summary": "Colazione",
            "tag": [{"type": "Hashtag", "name": "#Fedi3"}, {"type": "Mention", "name": "@bob"}],
            "attachment": [{"type": "Document", "mediaType": "image/png", "name": "Una tazzina"}],
        });
        let now = 1_800_000_000_000;
        let found = |q: &str| SearchQuery::parse(q).matches(&note, now);
        for q in [
            "caffè",
            "caff",
            "\"caffè al\"",
            "colazione tazzina",
            "#fedi3",
            "from:alice",
            "from:alice@relay.example",
            "from:https://relay.example/users/Alice",
            "has:image has:media has:link",
            "after:2026-02-10 before:2026-02-11",
            "caffè -tè",
        ] {
            assert!(found(q), "{q}");
        }
        for q in [
            "tè",
            "\"caffè colazione\"",
            "href",
            "menu.pdf",
            "#bob",
            "#fedi",
            "from:bob",
            "from:alice@other.example",
            "has:video",
            "has:poll",
            "after:2026-02-11",
            "before:2026-02-10",
            "caffè -tazzina",
        ] {
            assert!(!found(q), "{q}");
        }

        // Followers only: never found, whatever is asked.
        let mut private = note.clone();
        private["to"] = json!(["https://relay.example/users/Alice/followers"]);
        assert!(!SearchQuery::parse("caffè").matches(&private, now));
        private.as_object_mut().unwrap().remove("to");
        assert!(!SearchQuery::parse("caffè").matches(&private, now));

        // A date in the future is not believed.
        let mut early = note.clone();
        early["published"] = json!("2999-01-01T00:00:00Z");
        assert_eq!(published_ms(&early, now), Some(now));

        let poll = json!({"type": "Question", "cc": "as:Public", "oneOf": [{"name": "Mare"}]});
        assert!(SearchQuery::parse("mare has:poll").matches(&poll, now));
    }

    #[test]
    fn patterns_find_the_text_itself() {
        assert_eq!(like_contains("100%_x\\y"), "%100\\%\\_x\\\\y%");
    }
}

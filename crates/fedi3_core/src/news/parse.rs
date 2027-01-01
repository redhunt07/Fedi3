/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reading of what a site publishes for news readers: RSS 2.0, RSS 1.0, Atom, JSON
//! Feed and the OPML lists that readers exchange.
//!
//! Everything here comes from a site chosen by the user and is still untrusted: sizes
//! are bounded, addresses are kept only when they are `http(s)`, and the text of an
//! article is stored as received, to be cleaned by whoever shows it.
use anyhow::{bail, Context, Result};
use reqwest::Url;
use time::{format_description::well_known, OffsetDateTime};
use xml::{
    attribute::OwnedAttribute,
    reader::{EventReader, ParserConfig, XmlEvent},
};

pub const MAX_ITEMS_PER_FEED: usize = 100;
pub const MAX_TITLE_CHARS: usize = 300;
pub const MAX_SUMMARY_CHARS: usize = 320;
pub const MAX_CONTENT_BYTES: usize = 256 * 1024;
const MAX_URL_BYTES: usize = 2048;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ParsedFeed {
    pub title: String,
    pub site_url: String,
    pub icon_url: String,
    pub items: Vec<ParsedItem>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ParsedItem {
    /// What tells the article apart inside its feed: its id, else its address, else
    /// its title.
    pub guid: String,
    pub link: String,
    pub title: String,
    pub author: String,
    /// Plain text, a few lines.
    pub summary: String,
    pub content_html: String,
    pub image_url: String,
    pub published_ms: Option<i64>,
}

/// One feed of an OPML list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpmlFeed {
    pub feed_url: String,
    pub title: String,
    pub site_url: String,
    pub folder: String,
}

/// The text shortened to `max` characters, on a character boundary.
pub fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_string(),
    }
}

fn clip_bytes(mut text: String, max: usize) -> String {
    if text.len() > max {
        let mut at = max;
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        text.truncate(at);
    }
    text
}

/// An address of the web, absolute. Relative ones are read from `base`.
pub fn web_url(raw: &str, base: Option<&Url>) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > MAX_URL_BYTES {
        return None;
    }
    let url = match base {
        Some(base) => base.join(raw).ok()?,
        None => Url::parse(raw).ok()?,
    };
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()).then(|| url.to_string())
}

fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "hellip" => "…",
        "ndash" => "–",
        "mdash" => "—",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "euro" => "€",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "deg" => "°",
        "middot" => "·",
        "bull" => "•",
        "agrave" => "à",
        "egrave" => "è",
        "eacute" => "é",
        "igrave" => "ì",
        "ograve" => "ò",
        "ugrave" => "ù",
        "Agrave" => "À",
        "Egrave" => "È",
        "Eacute" => "É",
        "Igrave" => "Ì",
        "Ograve" => "Ò",
        "Ugrave" => "Ù",
        _ => return None,
    })
}

/// Replaces the character references of HTML that are in use in titles and summaries.
pub fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest[1..].find(';').filter(|end| *end <= 10);
        let decoded = end.and_then(|end| {
            let name = &rest[1..=end];
            if let Some(number) = name.strip_prefix('#') {
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code).map(String::from)
            } else {
                entity(name).map(String::from)
            }
        });
        match (decoded, end) {
            (Some(decoded), Some(end)) => {
                out.push_str(&decoded);
                rest = &rest[end + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The words of a piece of HTML, on one line: no tags, scripts or styles.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len().min(4096));
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let lower: String = rest.chars().take(8).collect::<String>().to_lowercase();
        let hidden = ["<script", "<style"]
            .iter()
            .find(|tag| lower.starts_with(*tag))
            .map(|tag| format!("</{}", &tag[1..]));
        if let Some(close) = hidden {
            let lower_rest = rest.to_lowercase();
            rest = match lower_rest.find(&close) {
                // Lowercasing keeps the length of what these tags are made of.
                Some(end) if rest.is_char_boundary(end) => &rest[end..],
                _ => "",
            };
        }
        match rest.find('>') {
            Some(end) => {
                out.push(' ');
                rest = &rest[end + 1..];
            }
            None => rest = "",
        }
    }
    out.push_str(rest);
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Attributes of the tags named `tag` in a piece of HTML, names in lowercase.
fn html_tags(html: &str, tag: &str) -> Vec<Vec<(String, String)>> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{tag}");
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&open) {
        let start = from + at + open.len();
        from = start;
        let Some(len) = lower[start..].find('>') else {
            break;
        };
        let body = &html[start..start + len];
        if !body.starts_with(|c: char| c.is_whitespace() || c == '/') && !body.is_empty() {
            continue;
        }
        found.push(html_attributes(body));
        from = start + len;
    }
    found
}

fn html_attributes(body: &str) -> Vec<(String, String)> {
    let mut attributes = Vec::new();
    let mut rest = body.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
    while !rest.is_empty() {
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=' || c == '/')
            .unwrap_or(rest.len());
        let name = rest[..name_end].to_ascii_lowercase();
        rest = rest[name_end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let (text, tail) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => match after[1..].find(quote) {
                    Some(end) => (&after[1..=end], &after[end + 2..]),
                    None => (&after[1..], ""),
                },
                _ => {
                    let end = after.find(char::is_whitespace).unwrap_or(after.len());
                    (&after[..end], &after[end..])
                }
            };
            value = decode_entities(text);
            rest = tail;
        }
        if !name.is_empty() {
            attributes.push((name, value));
        }
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
    }
    attributes
}

fn attribute<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// The first picture of an article that is not a tracking pixel.
/// Whether more than half of the text is web addresses, as in the feeds that
/// describe an article with the links to it and to its comments.
fn mostly_links(text: &str) -> bool {
    let links: usize = text
        .split_whitespace()
        .filter(|word| word.starts_with("http://") || word.starts_with("https://"))
        .map(str::len)
        .sum();
    links * 2 > text.len()
}

fn first_image(html: &str, base: Option<&Url>) -> Option<String> {
    html_tags(html, "img").into_iter().find_map(|attributes| {
        let tiny = ["width", "height"].iter().any(|side| {
            attribute(&attributes, side)
                .and_then(|v| v.trim().parse::<u32>().ok())
                .is_some_and(|px| px <= 2)
        });
        if tiny {
            return None;
        }
        web_url(attribute(&attributes, "src")?, base)
    })
}

/// Feeds that a web page declares for readers, in the order of the page.
pub fn discover_feeds(html: &str, base: &Url) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for attributes in html_tags(html, "link") {
        let rel = attribute(&attributes, "rel").unwrap_or("").to_lowercase();
        let kind = attribute(&attributes, "type").unwrap_or("").to_lowercase();
        let feed = ["rss+xml", "atom+xml", "feed+json"]
            .iter()
            .any(|k| kind.contains(k));
        if !(rel.split_whitespace().any(|r| r == "alternate") && feed) {
            continue;
        }
        if let Some(url) = attribute(&attributes, "href").and_then(|h| web_url(h, Some(base))) {
            if !found.contains(&url) {
                found.push(url);
            }
        }
    }
    found
}

/// The date of an article in the formats that feeds use.
pub fn parse_date(text: &str) -> Option<i64> {
    let text = text.trim();
    let parsed = OffsetDateTime::parse(text, &well_known::Rfc3339)
        .or_else(|_| OffsetDateTime::parse(text, &well_known::Rfc2822))
        .ok()
        .or_else(|| {
            // Dates of RSS with the name of a time zone, which RFC 2822 made obsolete.
            let (date, zone) = text.rsplit_once(' ')?;
            let offset = match zone {
                "GMT" | "UT" | "UTC" | "Z" => "+0000",
                "EST" => "-0500",
                "EDT" => "-0400",
                "CST" => "-0600",
                "CDT" => "-0500",
                "MST" => "-0700",
                "MDT" => "-0600",
                "PST" => "-0800",
                "PDT" => "-0700",
                "CET" => "+0100",
                "CEST" => "+0200",
                _ => return None,
            };
            OffsetDateTime::parse(&format!("{date} {offset}"), &well_known::Rfc2822).ok()
        })
        .or_else(|| {
            // A day without a time, as some Atom and Dublin Core dates are written.
            OffsetDateTime::parse(&format!("{text}T00:00:00Z"), &well_known::Rfc3339).ok()
        })?;
    Some((parsed.unix_timestamp_nanos() / 1_000_000) as i64)
}

fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

fn xml_attribute<'a>(attributes: &'a [OwnedAttribute], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|a| a.name.local_name == name)
        .map(|a| a.value.as_str())
}

/// A field of the feed or of an article that is being read.
struct Field {
    name: String,
    prefix: String,
    /// Depth of its element.
    depth: usize,
    /// Text that is already markup, or to be turned into it.
    markup: bool,
    text: String,
}

#[derive(Default)]
struct Draft {
    item: ParsedItem,
    content: String,
    description: String,
    /// `published` wins over `updated`.
    updated_ms: Option<i64>,
    guid_is_link: bool,
    /// How wide the chosen picture is said to be; 0 when the feed does not say.
    image_width: u32,
}

impl Draft {
    /// Takes a picture of the article. Sites that give the same picture in
    /// several sizes are asked for the widest, which is sharp when shown large.
    fn offer_image(&mut self, attributes: &[OwnedAttribute]) {
        let Some(url) = xml_attribute(attributes, "url") else {
            return;
        };
        let width = xml_attribute(attributes, "width")
            .and_then(|w| w.trim().parse::<u32>().ok())
            .unwrap_or(0);
        if self.item.image_url.is_empty() || width > self.image_width {
            self.item.image_url = url.to_string();
            self.image_width = width;
        }
    }
}

fn is_image(attributes: &[OwnedAttribute]) -> bool {
    let kind = xml_attribute(attributes, "type").unwrap_or("");
    let medium = xml_attribute(attributes, "medium").unwrap_or("");
    let url = xml_attribute(attributes, "url")
        .unwrap_or("")
        .to_lowercase();
    let path = url.split(['?', '#']).next().unwrap_or("");
    kind.starts_with("image/")
        || medium == "image"
        || (kind.is_empty()
            && medium.is_empty()
            && [".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif"]
                .iter()
                .any(|ext| path.ends_with(ext)))
}

/// RSS writes an author as `address (Name)`: the name alone is shown, and an address
/// alone is not a name.
fn author_name(text: &str) -> String {
    let text = text.trim();
    match text.split_once(" (") {
        Some((address, name)) if address.contains('@') => {
            name.trim_end_matches(')').trim().to_string()
        }
        _ if text.contains('@') && !text.contains(' ') => String::new(),
        _ => text.to_string(),
    }
}

fn finish(draft: Draft, base: Option<&Url>) -> Option<ParsedItem> {
    let Draft {
        mut item,
        content,
        description,
        updated_ms,
        guid_is_link,
        image_width: _,
    } = draft;
    item.title = clip(&html_to_text(&item.title), MAX_TITLE_CHARS);
    item.author = clip(&author_name(&html_to_text(&item.author)), 120);
    item.link = web_url(&item.link, base)
        .or_else(|| guid_is_link.then(|| web_url(&item.guid, None)).flatten())
        .unwrap_or_default();
    let body = if content.trim().is_empty() {
        description.clone()
    } else {
        content
    };
    let lead = if description.trim().is_empty() {
        &body
    } else {
        &description
    };
    let summary = html_to_text(lead);
    // A description that only points elsewhere says nothing in a list.
    item.summary = if mostly_links(&summary) {
        String::new()
    } else {
        clip(&summary, MAX_SUMMARY_CHARS)
    };
    item.image_url = web_url(&item.image_url, base)
        .or_else(|| first_image(&body, base))
        .unwrap_or_default();
    item.content_html = clip_bytes(body, MAX_CONTENT_BYTES);
    item.published_ms = item.published_ms.or(updated_ms);
    let guid = [&item.guid, &item.link, &item.title]
        .into_iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())?
        .to_string();
    item.guid = guid;
    (!item.title.is_empty() || !item.summary.is_empty()).then_some(item)
}

fn parser(bytes: &[u8]) -> EventReader<&[u8]> {
    let mut config = ParserConfig::new()
        .cdata_to_characters(true)
        .whitespace_to_characters(true)
        .coalesce_characters(true)
        .ignore_comments(true);
    // Feeds written by hand use the names of HTML without declaring them.
    for name in [
        "nbsp", "hellip", "ndash", "mdash", "lsquo", "rsquo", "ldquo", "rdquo", "laquo", "raquo",
        "euro", "copy", "reg", "trade", "deg", "middot", "bull", "agrave", "egrave", "eacute",
        "igrave", "ograve", "ugrave", "Agrave", "Egrave", "Eacute", "Igrave", "Ograve", "Ugrave",
    ] {
        config = config.add_entity(name, entity(name).unwrap_or_default());
    }
    EventReader::new_with_config(bytes, config)
}

fn parse_xml(bytes: &[u8], base: Option<&Url>) -> Result<ParsedFeed> {
    let mut feed = ParsedFeed::default();
    let mut draft: Option<(Draft, usize)> = None;
    let mut field: Option<Field> = None;
    let mut path: Vec<String> = Vec::new();
    let mut recognised = false;
    for event in parser(bytes) {
        let event = match event {
            Ok(event) => event,
            // What was read before a broken tag is still worth showing.
            Err(_) if recognised && !feed.items.is_empty() => break,
            Err(e) => bail!("not well formed: {e}"),
        };
        match event {
            XmlEvent::StartElement {
                name, attributes, ..
            } => {
                let local = name.local_name.as_str();
                let prefix = name.prefix.as_deref().unwrap_or("");
                if path.is_empty() {
                    recognised = matches!(local, "rss" | "feed" | "RDF");
                    if !recognised {
                        bail!("not a feed");
                    }
                }
                path.push(local.to_string());
                let depth = path.len();
                if let Some(field) = field.as_mut() {
                    // Atom may carry XHTML as elements: they are written back as markup.
                    if field.markup {
                        field.text.push('<');
                        field.text.push_str(local);
                        for a in &attributes {
                            field.text.push(' ');
                            field.text.push_str(&a.name.local_name);
                            field.text.push_str("=\"");
                            escape(&a.value, &mut field.text);
                            field.text.push('"');
                        }
                        field.text.push('>');
                    }
                    continue;
                }
                if draft.is_none() && matches!(local, "item" | "entry") {
                    draft = Some((Draft::default(), depth));
                    continue;
                }
                let xhtml = xml_attribute(&attributes, "type") == Some("xhtml");
                match draft.as_mut() {
                    Some((draft, item_depth)) => {
                        let direct = depth == *item_depth + 1;
                        match (prefix, local) {
                            ("" | "atom", "link") if direct => {
                                if let Some(href) = xml_attribute(&attributes, "href") {
                                    let rel =
                                        xml_attribute(&attributes, "rel").unwrap_or("alternate");
                                    if rel == "alternate" && draft.item.link.is_empty() {
                                        draft.item.link = href.to_string();
                                    } else if rel == "enclosure"
                                        && draft.item.image_url.is_empty()
                                        && xml_attribute(&attributes, "type")
                                            .is_some_and(|t| t.starts_with("image/"))
                                    {
                                        draft.item.image_url = href.to_string();
                                    }
                                    continue;
                                }
                            }
                            ("media", "thumbnail") => {
                                draft.offer_image(&attributes);
                                continue;
                            }
                            ("media", "content") | ("", "enclosure") => {
                                if is_image(&attributes) {
                                    draft.offer_image(&attributes);
                                }
                                continue;
                            }
                            ("", "guid") if direct => {
                                draft.guid_is_link =
                                    xml_attribute(&attributes, "isPermaLink") != Some("false");
                            }
                            _ => {}
                        }
                        let wanted = (direct
                            && matches!(
                                (prefix, local),
                                ("" | "atom", "title" | "link" | "guid" | "id" | "description"
                                    | "summary" | "content" | "pubDate" | "published" | "updated"
                                    | "author")
                                    | ("content", "encoded")
                                    | ("dc", "creator" | "date")
                            ))
                            // The name of the author of an Atom entry.
                            || (depth == *item_depth + 2
                                && local == "name"
                                && path[depth - 2] == "author");
                        if wanted && !(local == "author" && prefix != "dc" && path[0] == "feed") {
                            field = Some(Field {
                                name: local.to_string(),
                                prefix: prefix.to_string(),
                                depth,
                                markup: xhtml,
                                text: String::new(),
                            });
                        }
                    }
                    None => {
                        // The feed itself: direct children of `channel` or of `feed`.
                        let of_feed = (depth == 3 && path[1] == "channel")
                            || (depth == 2 && path[0] == "feed");
                        if of_feed && local == "link" && matches!(prefix, "" | "atom") {
                            if let Some(href) = xml_attribute(&attributes, "href") {
                                let rel = xml_attribute(&attributes, "rel").unwrap_or("alternate");
                                if rel == "alternate" && prefix.is_empty() {
                                    feed.site_url = href.to_string();
                                }
                                continue;
                            }
                        }
                        let wanted = of_feed
                            && prefix.is_empty()
                            && matches!(local, "title" | "link" | "icon");
                        if wanted {
                            field = Some(Field {
                                name: local.to_string(),
                                prefix: String::new(),
                                depth,
                                markup: xhtml,
                                text: String::new(),
                            });
                        }
                    }
                }
            }
            XmlEvent::Characters(text) => {
                if let Some(field) = field.as_mut() {
                    if field.text.len() <= MAX_CONTENT_BYTES * 2 {
                        if field.markup {
                            escape(&text, &mut field.text);
                        } else {
                            field.text.push_str(&text);
                        }
                    }
                }
            }
            XmlEvent::EndElement { name } => {
                let depth = path.len();
                path.pop();
                if let Some(open) = field.as_mut() {
                    if open.depth != depth {
                        if open.markup {
                            open.text.push_str("</");
                            open.text.push_str(&name.local_name);
                            open.text.push('>');
                        }
                        continue;
                    }
                }
                if let Some(done) = field.take() {
                    let text = done.text;
                    match draft.as_mut() {
                        Some((draft, _)) => match (done.prefix.as_str(), done.name.as_str()) {
                            (_, "title") => draft.item.title = text,
                            (_, "link") => {
                                if draft.item.link.is_empty() {
                                    draft.item.link = text.trim().to_string();
                                }
                            }
                            (_, "guid" | "id") => draft.item.guid = text.trim().to_string(),
                            (_, "encoded" | "content") => draft.content = text,
                            (_, "description") => draft.description = text,
                            // Beside a description it is a second, shorter copy.
                            (_, "summary") => {
                                if draft.description.trim().is_empty() {
                                    draft.description = text;
                                }
                            }
                            (_, "pubDate" | "published" | "date") => {
                                draft.item.published_ms =
                                    parse_date(&text).or(draft.item.published_ms);
                            }
                            (_, "updated") => draft.updated_ms = parse_date(&text),
                            (_, "creator" | "name" | "author") => {
                                if draft.item.author.is_empty() {
                                    draft.item.author = text;
                                }
                            }
                            _ => {}
                        },
                        None => match done.name.as_str() {
                            "title" => feed.title = clip(&html_to_text(&text), MAX_TITLE_CHARS),
                            "link" => {
                                if feed.site_url.is_empty() {
                                    feed.site_url = text.trim().to_string();
                                }
                            }
                            // The logos of RSS and Atom are wide banners: only the
                            // square picture of Atom fits beside a title.
                            "icon" => feed.icon_url = text.trim().to_string(),
                            _ => {}
                        },
                    }
                    continue;
                }
                if draft
                    .as_ref()
                    .is_some_and(|(_, item_depth)| *item_depth == depth)
                {
                    let (done, _) = draft.take().expect("checked");
                    if feed.items.len() < MAX_ITEMS_PER_FEED {
                        if let Some(item) = finish(done, base) {
                            feed.items.push(item);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if !recognised {
        bail!("not a feed");
    }
    Ok(feed)
}

fn parse_json(bytes: &[u8], base: Option<&Url>) -> Result<ParsedFeed> {
    let doc: serde_json::Value = serde_json::from_slice(bytes).context("not json")?;
    let text = |value: &serde_json::Value, key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    if !text(&doc, "version").contains("jsonfeed.org") {
        bail!("not a feed");
    }
    let mut feed = ParsedFeed {
        title: clip(&html_to_text(&text(&doc, "title")), MAX_TITLE_CHARS),
        site_url: text(&doc, "home_page_url"),
        icon_url: [text(&doc, "icon"), text(&doc, "favicon")]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        items: Vec::new(),
    };
    let items = doc.get("items").and_then(|v| v.as_array());
    for entry in items.into_iter().flatten().take(MAX_ITEMS_PER_FEED) {
        let id = match entry.get("id") {
            Some(serde_json::Value::String(id)) => id.clone(),
            Some(serde_json::Value::Number(id)) => id.to_string(),
            _ => String::new(),
        };
        let html = text(entry, "content_html");
        let plain = text(entry, "content_text");
        let content = if html.is_empty() && !plain.is_empty() {
            let mut escaped = String::from("<p>");
            escape(&plain, &mut escaped);
            escaped.push_str("</p>");
            escaped
        } else {
            html
        };
        let author = entry
            .get("authors")
            .and_then(|a| a.get(0))
            .or_else(|| entry.get("author"))
            .map(|a| text(a, "name"))
            .unwrap_or_default();
        let draft = Draft {
            item: ParsedItem {
                guid: id,
                link: text(entry, "url"),
                title: text(entry, "title"),
                author,
                image_url: [text(entry, "image"), text(entry, "banner_image")]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or_default(),
                published_ms: parse_date(&text(entry, "date_published")),
                ..Default::default()
            },
            content,
            description: text(entry, "summary"),
            updated_ms: parse_date(&text(entry, "date_modified")),
            guid_is_link: true,
            image_width: 0,
        };
        if let Some(item) = finish(draft, base) {
            feed.items.push(item);
        }
    }
    Ok(feed)
}

/// Reads a feed. `base` is its own address, for the relative ones it holds.
pub fn parse_feed(bytes: &[u8], base: Option<&Url>) -> Result<ParsedFeed> {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace() && !matches!(b, 0xEF | 0xBB | 0xBF))
        .unwrap_or(0);
    let mut feed = if bytes.get(start) == Some(&b'{') {
        parse_json(&bytes[start..], base)?
    } else {
        parse_xml(from_first_tag(bytes), base)?
    };
    feed.site_url = web_url(&feed.site_url, base).unwrap_or_default();
    let site = Url::parse(&feed.site_url).ok();
    feed.icon_url = web_url(&feed.icon_url, site.as_ref().or(base)).unwrap_or_default();
    Ok(feed)
}

/// Without what some sites leave before the XML declaration: a byte order mark or
/// blank lines, which XML forbids there.
fn from_first_tag(bytes: &[u8]) -> &[u8] {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes.trim_ascii_start()
}

/// The `&` that lists written by hand leave bare in their addresses, as XML wants it.
fn escape_bare_ampersands(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let name = rest.split_once(';').map_or("", |(name, _)| name);
        let reference = match name.strip_prefix('#') {
            Some(number) => match number.strip_prefix('x') {
                Some(hex) => !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()),
                None => !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()),
            },
            None => entity(name).is_some(),
        };
        out.push_str(if reference { "&" } else { "&amp;" });
    }
    out.push_str(rest);
    out
}

/// The address of a feed in a list. Some readers write `feed://` or `feed:https://`.
fn opml_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    match raw.strip_prefix("feed:") {
        Some(rest) if rest.starts_with("//") => web_url(&format!("https:{rest}"), None),
        Some(rest) => web_url(rest, None),
        None => web_url(raw, None),
    }
}

/// Feeds of an OPML list, each with the folder it is in. The text is already decoded:
/// the encoding that its declaration names does not count any more.
pub fn parse_opml(text: &str) -> Result<Vec<OpmlFeed>> {
    let text = text.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace());
    let text = match text.strip_prefix("<?xml") {
        Some(rest) => rest.split_once("?>").map_or("", |(_, body)| body),
        None => text,
    };
    let text = escape_bare_ampersands(text);
    // The names of attributes are not written the same way by every reader.
    let attribute = |attributes: &[OwnedAttribute], name: &str| {
        attributes
            .iter()
            .find(|a| a.name.local_name.eq_ignore_ascii_case(name))
            .map(|a| a.value.clone())
    };
    let mut feeds: Vec<OpmlFeed> = Vec::new();
    // The name of each open `outline`, `None` for the other elements.
    let mut open: Vec<Option<String>> = Vec::new();
    let mut is_opml = false;
    for event in parser(text.as_bytes()) {
        let event = match event {
            Ok(event) => event,
            // What was read before a broken tag is still worth following.
            Err(_) if !feeds.is_empty() => break,
            Err(e) => bail!("not well formed: {e}"),
        };
        match event {
            XmlEvent::StartElement {
                name, attributes, ..
            } => {
                if open.is_empty() {
                    is_opml = name.local_name.eq_ignore_ascii_case("opml");
                    if !is_opml {
                        bail!("not an OPML list");
                    }
                }
                if name.local_name != "outline" {
                    open.push(None);
                    continue;
                }
                let label = attribute(&attributes, "title")
                    .filter(|title| !title.trim().is_empty())
                    .or_else(|| attribute(&attributes, "text"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if let Some(feed_url) = attribute(&attributes, "xmlUrl").and_then(|u| opml_url(&u))
                {
                    let folder = open.iter().flatten().next().cloned().unwrap_or_default();
                    if !feeds.iter().any(|f| f.feed_url == feed_url) {
                        feeds.push(OpmlFeed {
                            feed_url,
                            title: clip(&label, MAX_TITLE_CHARS),
                            site_url: attribute(&attributes, "htmlUrl")
                                .and_then(|u| web_url(&u, None))
                                .unwrap_or_default(),
                            folder,
                        });
                    }
                    open.push(None);
                } else {
                    open.push(Some(label));
                }
            }
            XmlEvent::EndElement { .. } => {
                open.pop();
            }
            _ => {}
        }
    }
    if !is_opml {
        bail!("not an OPML list");
    }
    Ok(feeds)
}

/// The OPML list of `feeds`, grouped by folder, as other readers import it.
pub fn write_opml(feeds: &[OpmlFeed]) -> String {
    let outline = |feed: &OpmlFeed, indent: &str, out: &mut String| {
        out.push_str(indent);
        out.push_str("<outline type=\"rss\" text=\"");
        escape(&feed.title, out);
        out.push_str("\" title=\"");
        escape(&feed.title, out);
        out.push_str("\" xmlUrl=\"");
        escape(&feed.feed_url, out);
        if !feed.site_url.is_empty() {
            out.push_str("\" htmlUrl=\"");
            escape(&feed.site_url, out);
        }
        out.push_str("\"/>\n");
    };
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head><title>Fedi3</title></head>\n  <body>\n",
    );
    let mut folders: Vec<&str> = feeds.iter().map(|f| f.folder.as_str()).collect();
    folders.sort_unstable();
    folders.dedup();
    for folder in folders {
        let inside = feeds.iter().filter(|f| f.folder == folder);
        if folder.is_empty() {
            inside.for_each(|feed| outline(feed, "    ", &mut out));
            continue;
        }
        out.push_str("    <outline text=\"");
        escape(folder, &mut out);
        out.push_str("\">\n");
        inside.for_each(|feed| outline(feed, "      ", &mut out));
        out.push_str("    </outline>\n");
    }
    out.push_str("  </body>\n</opml>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://blog.example/feed.xml").unwrap()
    }

    #[test]
    fn rss_gives_the_articles_with_text_picture_and_date() {
        let rss = r#"<?xml version="1.0"?>
        <rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"
             xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:media="http://search.yahoo.com/mrss/"
             xmlns:atom="http://www.w3.org/2005/Atom">
          <channel>
            <title>Open &amp; Free</title>
            <link>https://blog.example/</link>
            <atom:link href="https://blog.example/feed.xml" rel="self"/>
            <image><url>/logo.png</url><title>ignored</title></image>
            <item>
              <title>First &lt;b&gt;post&lt;/b&gt;</title>
              <link>/posts/1</link>
              <guid isPermaLink="false">id-1</guid>
              <dc:creator>Giulia</dc:creator>
              <pubDate>Mon, 28 Dec 2026 10:00:00 GMT</pubDate>
              <description><![CDATA[<p>Short &egrave; <script>alert(1)</script>sweet</p>]]></description>
              <content:encoded><![CDATA[<p>Long text</p><img src="/pixel.gif" width="1" height="1"><img src="/a.jpg">]]></content:encoded>
            </item>
            <item>
              <title>Second</title>
              <guid>https://blog.example/posts/2</guid>
              <pubDate>Sun, 27 Dec 2026 09:30:00 +0100</pubDate>
              <media:thumbnail url="https://cdn.example/t.png"/>
              <author>news@blog.example (The Newsroom)</author>
              <atom:summary>ignored beside a description</atom:summary>
              <description>Only a summary&nbsp;here</description>
            </item>
            <item><description></description></item>
          </channel>
        </rss>"#;
        let feed = parse_feed(rss.as_bytes(), Some(&base())).unwrap();
        assert_eq!(feed.title, "Open & Free");
        assert_eq!(feed.site_url, "https://blog.example/");
        assert_eq!(feed.icon_url, "");
        assert_eq!(feed.items.len(), 2);
        let first = &feed.items[0];
        assert_eq!(first.title, "First post");
        assert_eq!(first.link, "https://blog.example/posts/1");
        assert_eq!(first.guid, "id-1");
        assert_eq!(first.author, "Giulia");
        assert_eq!(first.summary, "Short è sweet");
        assert!(first.content_html.starts_with("<p>Long text</p>"));
        assert_eq!(first.image_url, "https://blog.example/a.jpg");
        assert_eq!(first.published_ms, Some(1_798_452_000_000));
        let second = &feed.items[1];
        assert_eq!(second.link, "https://blog.example/posts/2");
        assert_eq!(second.image_url, "https://cdn.example/t.png");
        assert_eq!(second.summary, "Only a summary here");
        assert_eq!(second.author, "The Newsroom");
        assert_eq!(author_name("news@blog.example"), "");
        assert_eq!(author_name("Ada Lovelace"), "Ada Lovelace");
        assert_eq!(second.content_html, "Only a summary here");
        assert_eq!(second.published_ms, Some(1_798_360_200_000));
    }

    #[test]
    fn atom_gives_the_articles_also_when_the_text_is_xhtml() {
        let atom = r#"<?xml version="1.0" encoding="utf-8"?>
        <feed xmlns="http://www.w3.org/2005/Atom">
          <title type="text">Night Sky</title>
          <link rel="self" href="https://sky.example/atom.xml"/>
          <link href="https://sky.example/"/>
          <icon>/favicon.ico</icon>
          <author><name>Whole Site</name></author>
          <entry>
            <id>tag:sky.example,2026:1</id>
            <title type="html">Moon &amp;amp; Jupiter</title>
            <link rel="replies" href="https://sky.example/1/comments"/>
            <link rel="alternate" href="https://sky.example/1"/>
            <updated>2026-12-28T12:00:00Z</updated>
            <published>2026-12-28T10:00:00+01:00</published>
            <author><name>Luca</name><email>l@sky.example</email></author>
            <summary>Tonight</summary>
            <content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><p>Look <a href="/map">east</a> &amp; up</p></div></content>
          </entry>
          <entry>
            <id>tag:sky.example,2026:2</id>
            <title>Only updated</title>
            <updated>2026-12-27</updated>
          </entry>
        </feed>"#;
        let feed = parse_feed(atom.as_bytes(), Some(&base())).unwrap();
        assert_eq!(feed.title, "Night Sky");
        assert_eq!(feed.site_url, "https://sky.example/");
        assert_eq!(feed.icon_url, "https://sky.example/favicon.ico");
        let first = &feed.items[0];
        assert_eq!(first.title, "Moon & Jupiter");
        assert_eq!(first.link, "https://sky.example/1");
        assert_eq!(first.author, "Luca");
        assert_eq!(first.summary, "Tonight");
        assert_eq!(
            first.content_html,
            "<div><p>Look <a href=\"/map\">east</a> &amp; up</p></div>"
        );
        assert_eq!(first.published_ms, Some(1_798_448_400_000));
        assert_eq!(feed.items[1].title, "Only updated");
        assert_eq!(feed.items[1].published_ms, Some(1_798_329_600_000));
        assert_eq!(feed.items[1].author, "");
    }

    #[test]
    fn json_feed_and_rss_1_are_read_too() {
        let json = r#"{"version":"https://jsonfeed.org/version/1.1","title":"J","home_page_url":"https://j.example/",
          "items":[{"id":7,"url":"https://j.example/7","title":"Seven","content_text":"a < b",
                    "date_published":"2026-12-28T00:00:00Z","authors":[{"name":"Ada"}],"image":"https://j.example/7.png"}]}"#;
        let feed = parse_feed(json.as_bytes(), None).unwrap();
        assert_eq!((feed.title.as_str(), feed.items.len()), ("J", 1));
        let item = &feed.items[0];
        assert_eq!((item.guid.as_str(), item.author.as_str()), ("7", "Ada"));
        assert_eq!(item.content_html, "<p>a &lt; b</p>");
        assert_eq!(item.summary, "a < b");
        assert_eq!(item.image_url, "https://j.example/7.png");

        let rdf = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/"
            xmlns:dc="http://purl.org/dc/elements/1.1/">
          <channel><title>Old</title><link>https://old.example/</link></channel>
          <item><title>One</title><link>https://old.example/1</link><dc:date>2026-12-01T08:00:00Z</dc:date></item>
        </rdf:RDF>"#;
        let feed = parse_feed(rdf.as_bytes(), None).unwrap();
        assert_eq!(feed.title, "Old");
        assert_eq!(feed.items[0].link, "https://old.example/1");
        assert!(feed.items[0].published_ms.is_some());
    }

    #[test]
    fn what_is_not_a_feed_is_refused_and_a_broken_one_keeps_what_came_before() {
        for not_feed in ["<html><body>hi</body></html>", "", "{\"a\":1}", "plain"] {
            assert!(parse_feed(not_feed.as_bytes(), None).is_err(), "{not_feed}");
        }
        let broken = "<rss><channel><title>T</title><item><title>ok</title><link>https://x.example/1</link></item><item><title>cut";
        let feed = parse_feed(broken.as_bytes(), None).unwrap();
        assert_eq!(feed.items.len(), 1);
        // Addresses that are not of the web never leave the parser.
        let odd = "<rss><channel><item><title>t</title><link>javascript:alert(1)</link><enclosure url=\"file:///etc/passwd\" type=\"image/png\"/></item></channel></rss>";
        let item = &parse_feed(odd.as_bytes(), None).unwrap().items[0];
        assert_eq!((item.link.as_str(), item.image_url.as_str()), ("", ""));
    }

    #[test]
    fn sizes_are_bounded() {
        let many: String = (0..MAX_ITEMS_PER_FEED + 20)
            .map(|n| format!("<item><title>t{n}</title><guid>g{n}</guid></item>"))
            .collect();
        let long = "x".repeat(MAX_CONTENT_BYTES + 10);
        let rss = format!(
            "<rss><channel><item><title>{}</title><description>{long}</description></item>{many}</channel></rss>",
            "t".repeat(MAX_TITLE_CHARS + 50)
        );
        let feed = parse_feed(rss.as_bytes(), None).unwrap();
        assert_eq!(feed.items.len(), MAX_ITEMS_PER_FEED);
        assert_eq!(feed.items[0].title.chars().count(), MAX_TITLE_CHARS + 1);
        assert_eq!(feed.items[0].content_html.len(), MAX_CONTENT_BYTES);
        assert_eq!(feed.items[0].summary.chars().count(), MAX_SUMMARY_CHARS + 1);
    }

    #[test]
    fn a_page_tells_where_its_feeds_are() {
        let html = r#"<html><head>
          <LINK rel="stylesheet" href="/a.css">
          <link rel="alternate" type="application/rss+xml" title="RSS" href="/feed/">
          <link type='application/atom+xml' rel='alternate home' href='https://other.example/atom'>
          <link rel="alternate" type="text/html" href="/en">
          <link rel=alternate type=application/feed+json href=feed.json>
          </head></html>"#;
        let found = discover_feeds(html, &Url::parse("https://site.example/blog/").unwrap());
        assert_eq!(
            found,
            [
                "https://site.example/feed/",
                "https://other.example/atom",
                "https://site.example/blog/feed.json"
            ]
        );
    }

    #[test]
    fn text_is_taken_out_of_html() {
        assert_eq!(
            html_to_text("<p>Hi&nbsp;<b>there</b></p><STYLE>p{}</STYLE><script>x<y</script> &#233;&#x41; &unknown; a&b"),
            "Hi there éA &unknown; a&b"
        );
        assert_eq!(clip("città", 3), "cit…");
        assert_eq!(clip("abc", 3), "abc");
    }

    #[test]
    fn dates_of_feeds_are_understood() {
        let expected = Some(1_798_452_000_000);
        for date in [
            "Mon, 28 Dec 2026 10:00:00 GMT",
            "Mon, 28 Dec 2026 10:00:00 +0000",
            "Mon, 28 Dec 2026 11:00:00 CET",
            "28 Dec 2026 10:00:00 UT",
            "2026-12-28T10:00:00Z",
            "2026-12-28T11:00:00.000+01:00",
        ] {
            assert_eq!(parse_date(date), expected, "{date}");
        }
        assert_eq!(parse_date("yesterday"), None);
    }

    #[test]
    fn the_widest_of_the_same_picture_is_taken() {
        let rss = br#"<rss version="2.0" xmlns:media="http://search.yahoo.com/mrss/"><channel><title>Sizes</title>
            <item><title>One</title><link>https://example.org/1</link>
              <media:content width="140" url="https://img.example.org/p.jpg?width=140"/>
              <media:content width="700" url="https://img.example.org/p.jpg?width=700"/>
              <media:content width="460" url="https://img.example.org/p.jpg?width=460"/></item>
            <item><title>Two</title><link>https://example.org/2</link>
              <media:thumbnail url="https://img.example.org/first.jpg"/>
              <media:thumbnail url="https://img.example.org/second.jpg"/></item>
            </channel></rss>"#;
        let feed = parse_feed(rss, None).expect("feed");
        assert_eq!(
            feed.items[0].image_url,
            "https://img.example.org/p.jpg?width=700"
        );
        assert_eq!(feed.items[1].image_url, "https://img.example.org/first.jpg");
    }

    #[test]
    fn a_description_made_of_links_gives_no_summary() {
        let rss = br#"<rss version="2.0"><channel><title>Links</title>
            <item><title>One</title><link>https://example.org/1</link>
              <description><![CDATA[<p>Article URL: <a href="https://example.org/a/very/long/address/of/the/article">https://example.org/a/very/long/address/of/the/article</a></p>
              <p>Comments URL: <a href="https://news.example.org/item?id=51093501">https://news.example.org/item?id=51093501</a></p><p>Points: 59</p>]]></description></item>
            <item><title>Two</title><link>https://example.org/2</link>
              <description>Read the notes at https://example.org/notes before you update.</description></item>
            </channel></rss>"#;
        let feed = parse_feed(rss, None).expect("feed");
        assert_eq!(feed.items[0].summary, "");
        assert!(feed.items[0].content_html.contains("Comments URL"));
        assert!(feed.items[1].summary.starts_with("Read the notes"));
    }

    #[test]
    fn opml_lists_are_read_and_written_back() {
        let opml = r#"<opml version="1.0"><head><title>x</title></head><body>
          <outline text="Tech">
            <outline type="rss" text="A &amp; B" xmlUrl="https://a.example/rss" htmlUrl="https://a.example/"/>
            <outline text="Nested"><outline title="C" xmlUrl="https://c.example/rss"/></outline>
          </outline>
          <outline text="Loose" xmlUrl="https://l.example/feed"/>
          <outline text="Twice" xmlUrl="https://l.example/feed"/>
          <outline text="Bad" xmlUrl="ftp://x.example/feed"/>
        </body></opml>"#;
        let feeds = parse_opml(opml).unwrap();
        let seen: Vec<_> = feeds
            .iter()
            .map(|f| (f.title.as_str(), f.folder.as_str()))
            .collect();
        assert_eq!(seen, [("A & B", "Tech"), ("C", "Tech"), ("Loose", "")]);
        assert_eq!(feeds[0].site_url, "https://a.example/");
        let mut again = parse_opml(&write_opml(&feeds)).unwrap();
        again.sort_by(|a, b| a.feed_url.cmp(&b.feed_url));
        let mut sorted = feeds.clone();
        sorted.sort_by(|a, b| a.feed_url.cmp(&b.feed_url));
        assert_eq!(again, sorted);
        assert!(parse_opml("<rss/>").is_err());
        assert!(parse_opml("").is_err());
    }

    /// Lists as other readers, and people, really write them.
    #[test]
    fn opml_lists_that_are_not_quite_right_are_read_too() {
        let opml = "\u{feff}\n<?xml version=\"1.0\" encoding=\"windows-1252\"?>
          <OPML version=\"1.1\"><body>
          <outline text=\"Novità\">
            <outline title=\"\" text=\"Search\" xmlurl=\"https://a.example/rss?q=x&hl=it&copy=1&amp;n=2\"/>
            <outline text=\"R&D &#233; &egrave;\" xmlUrl=\"feed://b.example/rss\"/>
            <outline text=\"C\" xmlUrl=\"feed:https://c.example/rss\"/>
          </outline>
          <outline text=\"Cut";
        let feeds = parse_opml(opml).unwrap();
        let seen: Vec<_> = feeds
            .iter()
            .map(|f| (f.title.as_str(), f.feed_url.as_str(), f.folder.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (
                    "Search",
                    "https://a.example/rss?q=x&hl=it&copy=1&n=2",
                    "Novità"
                ),
                ("R&D é è", "https://b.example/rss", "Novità"),
                ("C", "https://c.example/rss", "Novità"),
            ]
        );
    }

    #[test]
    fn a_feed_with_blank_lines_before_its_declaration_is_read() {
        let feed = b"\xEF\xBB\xBF\n\n<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
            <rss version=\"2.0\"><channel><title>Late</title>\
            <item><title>One</title><link>https://blog.example/1</link></item></channel></rss>";
        let feed = parse_feed(feed, Some(&base())).unwrap();
        assert_eq!((feed.title.as_str(), feed.items.len()), ("Late", 1));
    }
}

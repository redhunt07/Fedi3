/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The dialects of the fediverse: one form for what arrives, and for what leaves the one
//! that most platforms understand. `docs/interop.md` says which platform needs what.
use super::*;

pub(super) const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

/// Writes a received activity the way Mastodon does, so that the rest of the code meets one
/// form only. It never changes who did what.
pub(crate) fn normalize_activity(activity: &mut Value) {
    let Some(map) = activity.as_object_mut() else {
        return;
    };
    single_type(map);
    // Friendica embeds the whole profile.
    id_only(map, "actor");
    normalize_audience(map);
    if let Some(Value::Array(objects)) = map.get_mut("object") {
        if objects.len() == 1 {
            let object = objects.remove(0);
            map.insert("object".into(), object);
        }
    }
    let ty = map.get("type").and_then(Value::as_str).unwrap_or("");
    match ty {
        "Follow" | "Block" => id_only(map, "object"),
        "Like" => {
            // Misskey and its family send a reaction as a like with the emoji in it.
            let emoji = ["content", "_misskey_reaction"]
                .iter()
                .filter_map(|key| map.get(*key).and_then(Value::as_str))
                .map(str::trim)
                .find(|emoji| !emoji.is_empty())
                .map(str::to_owned);
            if let Some(emoji) = emoji {
                map.insert("type".into(), "EmojiReact".into());
                map.insert("content".into(), emoji.into());
            }
        }
        _ => {}
    }
    if let Some(object) = map.get_mut("object").filter(|v| v.is_object()) {
        if object.get("actor").is_some() {
            normalize_activity(object);
        } else {
            normalize_object(object);
        }
    }
}

/// The same for a post or a profile.
pub(crate) fn normalize_object(object: &mut Value) {
    let Some(map) = object.as_object_mut() else {
        return;
    };
    single_type(map);
    // PeerTube names two authors, the account and its channel: that list stays.
    id_only(map, "attributedTo");
    first_only(map, "inReplyTo");
    id_only(map, "inReplyTo");
    normalize_audience(map);
    for key in ["tag", "attachment"] {
        if let Some(value) = map.get_mut(key).filter(|v| v.is_object()) {
            *value = Value::Array(vec![value.take()]);
        }
    }
    // The quoted post has a name for each family of servers.
    for key in ["quote", "quoteUri", "_misskey_quote"] {
        id_only(map, key);
        if map.contains_key("quoteUrl") {
            break;
        }
        if let Some(url) = map.get(key).and_then(Value::as_str) {
            let url = Value::from(url);
            map.insert("quoteUrl".into(), url);
        }
    }
    // The `Create{object: {object: Note}}` form of some relays.
    if let Some(inner) = map.get_mut("object") {
        normalize_object(inner);
    }
}

/// The types of a thing can be a list: the first one that is known counts.
fn single_type(map: &mut serde_json::Map<String, Value>) {
    first_only(map, "type");
}

fn first_only(map: &mut serde_json::Map<String, Value>, key: &str) {
    if let Some(value) = map.get_mut(key) {
        if let Some(first) = value.as_array().map(|list| list.first().cloned()) {
            *value = first.unwrap_or(Value::Null);
        }
    }
}

fn id_only(map: &mut serde_json::Map<String, Value>, key: &str) {
    if let Some(value) = map.get_mut(key) {
        if let Some(id) = value.get("id").and_then(Value::as_str) {
            *value = id.into();
        }
    }
}

/// Ghost, Hollo and all that use Fedify write `as:Public` for the public collection.
pub(crate) fn is_public_address(address: &str) -> bool {
    matches!(address, PUBLIC | "as:Public" | "Public")
}

fn normalize_audience(map: &mut serde_json::Map<String, Value>) {
    fn address(value: &mut Value) {
        if value.as_str().is_some_and(is_public_address) {
            *value = PUBLIC.into();
        } else if let Some(id) = value.get("id").and_then(Value::as_str) {
            *value = id.into();
        }
    }
    for key in ["to", "cc", "audience"] {
        match map.get_mut(key) {
            Some(Value::Array(list)) => list.iter_mut().for_each(address),
            Some(value) => address(value),
            None => {}
        }
    }
}

/// Who wrote an object. A video of PeerTube names its account and its channel.
pub(crate) fn object_author(object: &Value) -> Option<&str> {
    let author = match object.get("attributedTo").or_else(|| object.get("actor"))? {
        Value::Array(authors) => authors
            .iter()
            .find(|a| a.get("type").and_then(Value::as_str) == Some("Person"))
            .or_else(|| authors.first())?,
        author => author,
    };
    author
        .as_str()
        .or_else(|| author.get("id").and_then(Value::as_str))
}

/// The JSON-LD context of what this account publishes. Servers that read by it (Ghost,
/// Hollo, Friendica, Iceshrimp.NET) drop every property that has no definition here, and
/// refuse the whole document when an address in it does not answer.
pub(super) fn context() -> Value {
    serde_json::json!([
        "https://www.w3.org/ns/activitystreams",
        "https://w3id.org/security/v1",
        {
            "manuallyApprovesFollowers": "as:manuallyApprovesFollowers",
            "sensitive": "as:sensitive",
            "Hashtag": "as:Hashtag",
            "quoteUrl": "as:quoteUrl",
            "alsoKnownAs": { "@id": "as:alsoKnownAs", "@type": "@id" },
            "movedTo": { "@id": "as:movedTo", "@type": "@id" },
            "toot": "http://joinmastodon.org/ns#",
            "Emoji": "toot:Emoji",
            "blurhash": "toot:blurhash",
            "discoverable": "toot:discoverable",
            "indexable": "toot:indexable",
            "featured": { "@id": "toot:featured", "@type": "@id" },
            "featuredTags": { "@id": "toot:featuredTags", "@type": "@id" },
            "schema": "http://schema.org#",
            "PropertyValue": "schema:PropertyValue",
            "value": "schema:value",
            "litepub": "http://litepub.social/ns#",
            "EmojiReact": "litepub:EmojiReact",
            "misskey": "https://misskey-hub.net/ns#",
            "_misskey_reaction": "misskey:_misskey_reaction",
            "_misskey_quote": "misskey:_misskey_quote",
            "fedibird": "http://fedibird.com/ns#",
            "quoteUri": "fedibird:quoteUri",
            "quote": { "@id": "https://w3id.org/fep/044f#quote", "@type": "@id" },
            "quoteAuthorization": {
                "@id": "https://w3id.org/fep/044f#quoteAuthorization",
                "@type": "@id"
            },
            "QuoteAuthorization": "https://w3id.org/fep/044f#QuoteAuthorization",
            "QuoteRequest": "https://w3id.org/fep/044f#QuoteRequest",
            "gts": "https://gotosocial.org/ns#",
            "interactionPolicy": { "@id": "gts:interactionPolicy", "@type": "@id" },
            "canReply": { "@id": "gts:canReply", "@type": "@id" },
            "canQuote": { "@id": "gts:canQuote", "@type": "@id" },
            "automaticApproval": { "@id": "gts:automaticApproval", "@type": "@id" },
            "manualApproval": { "@id": "gts:manualApproval", "@type": "@id" },
            "interactingObject": { "@id": "gts:interactingObject", "@type": "@id" },
            "interactionTarget": { "@id": "gts:interactionTarget", "@type": "@id" }
        }
    ])
}

/// Puts [`context`] where there is none, or only the basic one.
pub(super) fn add_context(document: &mut Value) {
    let basic = match document.get("@context") {
        None => true,
        Some(Value::String(only)) => only == "https://www.w3.org/ns/activitystreams",
        Some(_) => false,
    };
    if basic && document.is_object() {
        document["@context"] = context();
    }
}

/// What the other servers receive of an activity. A reaction travels as Misskey writes it:
/// Misskey, Pleroma and Akkoma show the emoji, while Mastodon, Lemmy, GoToSocial and
/// Pixelfed, which ignore an `EmojiReact`, count a like.
pub(super) fn for_delivery(activity: &Value) -> Value {
    fn as_like(activity: &mut Value) {
        if activity.get("type").and_then(Value::as_str) == Some("EmojiReact") {
            activity["type"] = "Like".into();
            activity["_misskey_reaction"] = activity["content"].clone();
        }
    }
    let mut activity = activity.clone();
    as_like(&mut activity);
    if activity.get("type").and_then(Value::as_str) == Some("Undo") {
        as_like(&mut activity["object"]);
    }
    activity
}

/// A part of the text of a post. A mention is `name@host`, a hashtag has no `#`.
#[derive(Debug, PartialEq)]
enum Piece<'a> {
    Text(&'a str),
    Link(&'a str),
    Mention(&'a str),
    Hashtag(&'a str),
}

/// Splits a piece of escaped text, without tags, at its links, mentions and hashtags.
fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut at = 0;
    let mut before: Option<char> = None;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let free = before.is_none_or(|b| !(b.is_alphanumeric() || "_/&@.".contains(b)));
        let found = match c {
            'h' if free => link_length(rest).map(|n| Piece::Link(&rest[..n])),
            '@' if free => mention_length(&rest[1..]).map(|n| Piece::Mention(&rest[1..=n])),
            '#' if free => hashtag_length(&rest[1..]).map(|n| Piece::Hashtag(&rest[1..=n])),
            _ => None,
        };
        let Some(piece) = found else {
            before = Some(c);
            at += c.len_utf8();
            continue;
        };
        if from < at {
            out.push(Piece::Text(&text[from..at]));
        }
        at += match &piece {
            Piece::Link(link) | Piece::Text(link) => link.len(),
            Piece::Mention(name) | Piece::Hashtag(name) => name.len() + 1,
        };
        from = at;
        before = Some('x');
        out.push(piece);
    }
    if from < text.len() {
        out.push(Piece::Text(&text[from..]));
    }
    out
}

fn link_length(text: &str) -> Option<usize> {
    let start = ["https://", "http://"]
        .iter()
        .find(|scheme| text.starts_with(**scheme))?
        .len();
    let mut end = text
        .find(|c: char| c.is_whitespace() || c == '<')
        .unwrap_or(text.len());
    // An escaped quote or bracket closes the address, `&amp;` belongs to it.
    for (i, _) in text[..end].match_indices('&') {
        if !text[i..].starts_with("&amp;") {
            end = i;
            break;
        }
    }
    let link = text[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '~']);
    // `(https://example.org)`, but `https://example.org/a_(b)`.
    let link = match link.strip_suffix(')') {
        Some(open) if !link.contains('(') => open,
        _ => link,
    };
    (link.len() > start).then_some(link.len())
}

fn mention_length(text: &str) -> Option<usize> {
    let name = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c)))
        .filter(|n| *n > 0 && text[*n..].starts_with('@'))?;
    let host = &text[name + 1..];
    let end = host
        .find(|c: char| !(c.is_ascii_alphanumeric() || ".-:".contains(c)))
        .unwrap_or(host.len());
    let host = host[..end].trim_end_matches(['.', '-', ':']);
    host.contains('.').then_some(name + 1 + host.len())
}

/// A number alone is no hashtag: `#1`, or the `&#39;` of an apostrophe.
fn hashtag_length(text: &str) -> Option<usize> {
    let end = text
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    text[..end]
        .chars()
        .any(|c| !c.is_numeric() && c != '_')
        .then_some(end)
}

/// Goes through the text of `html` that is not already a link nor code. `write` receives
/// every piece, and the tags as they are.
fn walk_html<'a>(html: &'a str, mut write: impl FnMut(Result<Piece<'a>, &'a str>)) {
    let mut closed_by: Option<&str> = None;
    // Inside a link that the editor of the app made around a hashtag.
    let mut local_link = false;
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(end) = rest.starts_with('<').then(|| rest.find('>')).flatten() {
            let (tag, after) = rest.split_at(end + 1);
            let name = tag[1..end]
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            // `<a href="#tag">` leads nowhere outside the app: it is left out, and its
            // text is read as a hashtag like any other.
            if closed_by.is_none() {
                if local_link && tag.eq_ignore_ascii_case("</a>") {
                    local_link = false;
                    rest = after;
                    continue;
                }
                if name.eq_ignore_ascii_case("a") && points_to_itself(tag) {
                    local_link = true;
                    rest = after;
                    continue;
                }
            }
            match closed_by {
                Some(close) if tag.eq_ignore_ascii_case(close) => closed_by = None,
                Some(_) => {}
                None => {
                    closed_by = [("a", "</a>"), ("code", "</code>"), ("pre", "</pre>")]
                        .iter()
                        .find(|(open, _)| name.eq_ignore_ascii_case(open))
                        .map(|(_, close)| *close)
                }
            }
            write(Err(tag));
            rest = after;
            continue;
        }
        let skip = usize::from(rest.starts_with('<'));
        let end = rest[skip..].find('<').map_or(rest.len(), |n| n + skip);
        let (text, after) = rest.split_at(end);
        if closed_by.is_some() {
            write(Ok(Piece::Text(text)));
        } else {
            pieces(text).into_iter().for_each(|piece| write(Ok(piece)));
        }
        rest = after;
    }
}

/// Whether the `<a …>` tag has an address that begins with `#`.
fn points_to_itself(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    lower
        .find("href=")
        .map(|at| lower[at + 5..].trim_start_matches(['"', '\'']))
        .is_some_and(|address| address.starts_with('#'))
}

/// Hashtags in the text of a post, without the `#`, each one once.
pub(super) fn hashtags_in(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    walk_html(html, |piece| {
        if let Ok(Piece::Hashtag(tag)) = piece {
            if !out.iter().any(|known| known == tag) {
                out.push(tag.to_string());
            }
        }
    });
    out
}

fn handles_in(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    walk_html(html, |piece| {
        if let Ok(Piece::Mention(handle)) = piece {
            if !out.iter().any(|known| known == handle) {
                out.push(handle.to_string());
            }
        }
    });
    out
}

/// Turns the addresses, the hashtags and the known handles of a text into links: the other
/// servers show the text as it is.
pub(super) fn with_links(html: &str, base_url: &str, mentions: &HashMap<String, String>) -> String {
    let base_url = base_url.trim_end_matches('/');
    let mut out = String::with_capacity(html.len() + 64);
    walk_html(html, |piece| match piece {
        Err(tag) | Ok(Piece::Text(tag)) => out.push_str(tag),
        Ok(Piece::Link(link)) => {
            out.push_str(&format!(
                r#"<a href="{link}" rel="nofollow noopener">{link}</a>"#
            ));
        }
        Ok(Piece::Hashtag(tag)) => out.push_str(&format!(
            r##"<a href="{base_url}/tags/{}" class="mention hashtag" rel="tag">#{tag}</a>"##,
            urlencoding::encode(tag)
        )),
        Ok(Piece::Mention(handle)) => match mentions.get(handle) {
            Some(actor) => out.push_str(&format!(
                r#"<a href="{}" class="u-url mention">@{handle}</a>"#,
                html_escape_with_breaks(actor)
            )),
            None => out.push_str(&format!("@{handle}")),
        },
    });
    out
}

/// Gives the post the audience of its activity where it has none: whoever is added later
/// goes to both, and Mastodon reads who can see a post from the post itself.
fn share_audience(activity: &mut Value) {
    for key in ["to", "cc"] {
        if let Some(audience) = activity.get(key).cloned() {
            let object = &mut activity["object"];
            if object.is_object() && object.get(key).is_none() {
                object[key] = audience;
            }
        }
    }
}

/// Handles looked up for one post.
const MAX_MENTIONS: usize = 20;
/// Publishing does not wait longer than this for the servers of who is mentioned.
const MENTION_TIMEOUT: Duration = Duration::from_secs(8);

/// Resolves the handles written in a post: whoever is mentioned gets the post and a
/// notification. This is also how a post reaches a community of Lemmy or a group of
/// Friendica. A handle that nobody answers for stays text.
///
/// A direct message goes only to who was chosen, whatever its text says.
pub(super) async fn add_mentions(state: &ApState, activity: &mut Value) {
    let html = match activity.pointer("/object/content").and_then(Value::as_str) {
        Some("") => return,
        Some(text) if looks_like_html(text) => text.to_string(),
        Some(text) => html_escape_with_breaks(text),
        None => return,
    };
    let mut handles = handles_in(&html);
    handles.truncate(MAX_MENTIONS);
    let mentions: HashMap<String, String> = if state.post_delivery_mode == PostDeliveryMode::P2pOnly
    {
        HashMap::new()
    } else {
        let found = handles.iter().map(|handle| async move {
            let actor = tokio::time::timeout(MENTION_TIMEOUT, webfinger_actor(handle)).await;
            match actor {
                Ok(Ok(actor)) => Some((handle.clone(), actor)),
                Ok(Err(e)) => {
                    debug!(%handle, "mention not resolved: {e:#}");
                    None
                }
                Err(_) => None,
            }
        });
        futures_util::future::join_all(found)
            .await
            .into_iter()
            .flatten()
            .collect()
    };
    share_audience(activity);
    let followers = format!("{}/followers", local_actor(state));
    let direct = !is_public_activity(activity) && !activity_has_recipient(activity, &followers);
    let me = canonical_actor_url(&state.cfg);
    let base = state.cfg.public_base_url.trim_end_matches('/');
    let mut tags: Vec<Value> = hashtags_in(&html)
        .into_iter()
        .map(|tag| {
            serde_json::json!({
                "type": "Hashtag",
                "name": format!("#{tag}"),
                "href": format!("{base}/tags/{}", urlencoding::encode(&tag)),
            })
        })
        .collect();
    for (handle, actor) in &mentions {
        if is_blocked_actor(state, actor) {
            continue;
        }
        if !activity_has_recipient(activity, actor) {
            if direct || *actor == me {
                continue;
            }
            activity_add_cc(activity, actor);
            activity_add_cc(&mut activity["object"], actor);
        }
        tags.push(serde_json::json!({
            "type": "Mention",
            "name": format!("@{handle}"),
            "href": actor,
        }));
    }
    let object = &mut activity["object"];
    if !looks_like_html(object["content"].as_str().unwrap_or("")) && object.get("source").is_none()
    {
        object["source"] = serde_json::json!({
            "content": object["content"],
            "mediaType": "text/plain",
        });
    }
    let html = if looks_like_html(&html) {
        html
    } else {
        format!("<p>{html}</p>")
    };
    object["content"] = with_links(&html, &state.cfg.public_base_url, &mentions).into();
    if tags.is_empty() {
        return;
    }
    let mut all = match object["tag"].take() {
        Value::Array(tags) => tags,
        Value::Null => Vec::new(),
        tag => vec![tag],
    };
    all.retain(|tag| !tags.iter().any(|new| new["href"] == tag["href"]));
    all.extend(tags);
    object["tag"] = Value::Array(all);
}

/// The account behind `name@host`.
pub(super) async fn webfinger_actor(handle: &str) -> anyhow::Result<String> {
    let (_, host) = handle.split_once('@').context("no host in the handle")?;
    // Plain HTTP only where private addresses are allowed: tests and home networks.
    let scheme = if crate::net_policy::allow_private_fetch() && host.starts_with("127.0.0.1") {
        "http"
    } else {
        "https"
    };
    let mut headers = HeaderMap::new();
    headers.insert(
        header::ACCEPT,
        HeaderValue::from_static("application/jrd+json, application/json"),
    );
    let url = format!(
        "{scheme}://{host}/.well-known/webfinger?resource={}",
        urlencoding::encode(&format!("acct:{handle}"))
    );
    let answer = crate::net_policy::get_checked(&url, headers)
        .await?
        .error_for_status()?;
    let body =
        crate::net_policy::read_capped(answer, crate::net_policy::MAX_ACTOR_DOC_BYTES).await?;
    let answer: Value = serde_json::from_slice(&body)?;
    let actor = answer["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|link| link["rel"] == "self")
        .filter(|link| {
            let ty = link["type"].as_str().unwrap_or("");
            ty.contains("activity+json") || ty.contains("activitystreams")
        })
        .find_map(|link| link["href"].as_str())
        .context("no ActivityPub account in the answer")?;
    anyhow::ensure!(
        actor.starts_with("https://") || actor.starts_with(&format!("{scheme}://")),
        "not a web address"
    );
    Ok(actor.to_string())
}

/// Sends a public reply also to the community it was written in, which forwards it to
/// its members. Lemmy, PieFed and Mbin name it in the `audience` of the post.
pub(super) fn add_community(state: &ApState, activity: &mut Value) {
    if !is_public_activity(activity) {
        return;
    }
    let community = activity
        .pointer("/object/inReplyTo")
        .and_then(Value::as_str)
        .and_then(|parent| state.social.get_object_json(parent).ok().flatten())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|parent| match parent.get("audience")? {
            Value::Array(list) => list.first()?.as_str().map(str::to_owned),
            audience => audience.as_str().map(str::to_owned),
        })
        .filter(|a| a.starts_with("http") && !is_public_address(a) && !a.ends_with("/followers"));
    let Some(community) = community else { return };
    share_audience(activity);
    for target in [None, Some("object")] {
        let part = match target {
            None => &mut *activity,
            Some(key) => &mut activity[key],
        };
        if !activity_has_recipient(part, &community) {
            activity_add_cc(part, &community);
        }
        part["audience"] = community.clone().into();
    }
}

/// Reads an ActivityPub document for the app, signed as this account. Servers in secure
/// mode, mastodon.social and every GoToSocial among them, show nothing without a signature.
pub(super) async fn signed_fetch_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let url = query_text(parts.uri.query().unwrap_or(""), "url").unwrap_or_default();
    if url.is_empty() {
        return simple(StatusCode::BAD_REQUEST, "missing url");
    }
    let response = match request_object(state, &url).await {
        Ok(Ok(response)) => response,
        Ok(Err(e)) => return simple(StatusCode::BAD_GATEWAY, &format!("fetch failed: {e:#}")),
        Err(e) => return simple(StatusCode::BAD_REQUEST, &format!("address refused: {e:#}")),
    };
    let status = response.status();
    if !status.is_success() {
        return simple(status, "refused by the other server");
    }
    let body = crate::net_policy::read_capped(response, crate::net_policy::MAX_OBJECT_DOC_BYTES);
    let document = match body.await {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes).ok(),
        Err(e) => return simple(StatusCode::BAD_GATEWAY, &format!("fetch failed: {e:#}")),
    };
    match document.filter(Value::is_object) {
        Some(document) => axum::Json(document).into_response(),
        None => simple(StatusCode::BAD_GATEWAY, "not an ActivityPub document"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_forms_of_other_platforms_become_one() {
        // Friendica: whole profiles instead of addresses.
        let mut friendica = json!({
            "type": "Create",
            "actor": {"id": "https://f.test/profile/a", "type": "Person"},
            "to": ["https://www.w3.org/ns/activitystreams#Public"],
            "object": {
                "type": "Note", "id": "https://f.test/objects/1",
                "attributedTo": {"id": "https://f.test/profile/a", "type": "Person"},
                "tag": {"type": "Hashtag", "name": "#x"}
            }
        });
        normalize_activity(&mut friendica);
        assert_eq!(friendica["actor"], "https://f.test/profile/a");
        assert_eq!(
            friendica["object"]["attributedTo"],
            "https://f.test/profile/a"
        );
        assert_eq!(friendica["object"]["tag"][0]["name"], "#x");

        // Ghost and Hollo: the short name of the public collection.
        let mut ghost = json!({
            "type": "Create", "actor": "https://g.test/u", "to": "as:Public",
            "object": {"type": "Note", "to": ["as:Public", "https://g.test/u/followers"]}
        });
        normalize_activity(&mut ghost);
        assert!(is_public_activity(&ghost) && is_public_activity(&ghost["object"]));

        // Misskey: a reaction is a like with an emoji. A plain like stays one.
        let mut reaction = json!({"type": "Like", "actor": "https://m.test/users/1",
            "content": "🎉", "_misskey_reaction": "🎉", "object": "https://f.test/objects/1"});
        normalize_activity(&mut reaction);
        assert_eq!(
            (&reaction["type"], &reaction["content"]),
            (&json!("EmojiReact"), &json!("🎉"))
        );
        let mut undo = json!({"type": "Undo", "actor": {"id": "https://m.test/users/1"},
            "object": {"type": "Like", "actor": "https://m.test/users/1", "content": "🎉"}});
        normalize_activity(&mut undo);
        assert_eq!(undo["object"]["type"], "EmojiReact");
        let mut like = json!({"type": "Like", "actor": "https://m.test/users/1", "object": "x"});
        normalize_activity(&mut like);
        assert_eq!(like["type"], "Like");

        // Both authors of a video stay, and the account is the one that counts.
        let mut video = json!({"type": "Video", "_misskey_quote": "https://m.test/notes/1",
            "attributedTo": [
                {"type": "Group", "id": "https://p.test/video-channels/c"},
                {"type": "Person", "id": "https://p.test/accounts/a"}]});
        normalize_object(&mut video);
        assert_eq!(video["attributedTo"].as_array().unwrap().len(), 2);
        assert_eq!(object_author(&video), Some("https://p.test/accounts/a"));
        assert_eq!(video["quoteUrl"], "https://m.test/notes/1");
    }

    #[test]
    fn reactions_leave_as_likes_with_an_emoji() {
        let react = json!({"id": "r1", "type": "EmojiReact", "content": "🎉", "object": "x"});
        let sent = for_delivery(&react);
        assert_eq!((&sent["type"], &sent["id"]), (&json!("Like"), &json!("r1")));
        assert_eq!(sent["_misskey_reaction"], "🎉");
        let undo = for_delivery(&json!({"type": "Undo", "object": react}));
        assert_eq!(undo["object"]["type"], "Like");
        // Coming back to a Fedi3 account it is a reaction again.
        let mut back = sent;
        normalize_activity(&mut back);
        assert_eq!(back["type"], "EmojiReact");
    }

    #[test]
    fn a_hashtag_linked_by_the_editor_of_the_app_is_a_hashtag() {
        let html = "<p>Sera <a href=\"#palermo\" class=\"hashtag\">#palermo</a> \
                    <a href='#Sicilia'>#Sicilia</a> <a href=\"https://b.test/#c\">#d</a></p>";
        assert_eq!(hashtags_in(html), ["palermo", "Sicilia"]);
        let linked = with_links(html, "https://r.test", &HashMap::new());
        assert_eq!(
            linked,
            "<p>Sera <a href=\"https://r.test/tags/palermo\" class=\"mention hashtag\" \
             rel=\"tag\">#palermo</a> <a href=\"https://r.test/tags/Sicilia\" \
             class=\"mention hashtag\" rel=\"tag\">#Sicilia</a> \
             <a href=\"https://b.test/#c\">#d</a></p>"
        );
        assert_eq!(
            with_links(&linked, "https://r.test", &HashMap::new()),
            linked
        );
    }

    #[test]
    fn a_text_gets_links_but_not_inside_links_or_code() {
        let mentions = HashMap::from([(
            "bob@m.test".to_string(),
            "https://m.test/users/bob".to_string(),
        )]);
        let html = "<p>L&#39;amico @bob@m.test, @eve@m.test: #Roma #1 \
                    (https://a.test/x?a=1&amp;b=2). me@mail.test</p>\
                    <pre><code>#no @bob@m.test</code></pre><a href=\"https://b.test/#c\">#d</a>";
        assert_eq!(hashtags_in(html), ["Roma"]);
        assert_eq!(handles_in(html), ["bob@m.test", "eve@m.test"]);
        assert_eq!(
            with_links(html, "https://r.test/", &mentions),
            "<p>L&#39;amico <a href=\"https://m.test/users/bob\" class=\"u-url mention\">\
             @bob@m.test</a>, @eve@m.test: <a href=\"https://r.test/tags/Roma\" \
             class=\"mention hashtag\" rel=\"tag\">#Roma</a> #1 \
             (<a href=\"https://a.test/x?a=1&amp;b=2\" rel=\"nofollow noopener\">\
             https://a.test/x?a=1&amp;b=2</a>). me@mail.test</p>\
             <pre><code>#no @bob@m.test</code></pre><a href=\"https://b.test/#c\">#d</a>"
        );
        // A second pass, as after an edit, changes nothing.
        let once = with_links(html, "https://r.test/", &mentions);
        assert_eq!(with_links(&once, "https://r.test/", &mentions), once);
        assert_eq!(
            with_links("a < b è #però", "", &mentions)
                .matches("<a")
                .count(),
            1
        );
    }
}

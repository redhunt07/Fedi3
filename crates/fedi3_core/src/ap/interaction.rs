/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Who may reply to a post and who may quote it.
//!
//! A post says it with `interactionPolicy`, as GoToSocial (`canReply`) and Mastodon
//! (`canQuote`, FEP-044f) write it. The policy only tells what the author wants: a server
//! that ignores it can still publish a reply or a quote. So it is applied where this account
//! has a say: the app does not offer what the author refused, the core does not send it,
//! a refused reply is not taken in, and a refused quote gets neither a notification nor
//! the approval that Mastodon asks for before showing a quote.
//!
//! Nothing here touches signatures: an answer to a quote request is believed only when the
//! request that carried it was signed by the author of the quoted post.
use super::*;

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";
/// Ends the id of the request that asks the author of a quoted post for approval. The
/// rest of the id is the quoting post, so an answer names it without anything being kept.
const QUOTE_REQUEST_SUFFIX: &str = "#quote-request";
/// Publishing does not wait longer than this for the server of a quoted post.
const QUOTED_POST_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interaction {
    Reply,
    Quote,
}

impl Interaction {
    fn key(self) -> &'static str {
        match self {
            Self::Reply => "canReply",
            Self::Quote => "canQuote",
        }
    }
}

/// The post that `object` quotes. Each family of servers has its own name for it.
/// Where the quotes of `post` are listed: with its replies, under a name of their own.
pub(crate) fn quotes_key(post: &str) -> String {
    format!("quotes:{}", post.trim())
}

/// Lists a post among the quotes of the post it quotes, as replies are under theirs.
pub(crate) fn index_quote(state: &ApState, object: &Value, activity_id: &str) {
    if let Some(quoted) = quote_target(object).filter(|q| !q.trim().is_empty()) {
        let _ = state
            .social
            .upsert_note_reply(&quotes_key(quoted), activity_id, now_ms());
    }
}

pub(crate) fn quote_target(object: &Value) -> Option<&str> {
    object.as_object().and_then(quote_target_in)
}

fn quote_target_in(object: &serde_json::Map<String, Value>) -> Option<&str> {
    ["quote", "quoteUrl", "quoteUri", "_misskey_quote"]
        .iter()
        .filter_map(|key| object.get(*key)?.as_str())
        .map(str::trim)
        .find(|url| url.starts_with("https://") || url.starts_with("http://"))
}

fn strings(value: Option<&Value>) -> Vec<&str> {
    match value {
        Some(Value::String(one)) => vec![one.as_str()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// Everybody a post names for an interaction, or `None` when it says nothing, which
/// leaves the interaction open. Who needs the approval of the author is listed too: the
/// server of the author is the one that decides. `always` and `approvalRequired` are the
/// names GoToSocial used before 0.21.
fn named(post: &Value, kind: Interaction) -> Option<Vec<&str>> {
    let policy = post.get("interactionPolicy")?.get(kind.key())?;
    let names: Vec<&str> = [
        "automaticApproval",
        "manualApproval",
        "always",
        "approvalRequired",
    ]
    .iter()
    .flat_map(|list| strings(policy.get(*list)))
    .collect();
    (!names.is_empty()).then_some(names)
}

fn is_followers(address: &str) -> bool {
    address.trim_end_matches('/').ends_with("/followers")
}

fn is_following(address: &str) -> bool {
    address.trim_end_matches('/').ends_with("/following")
}

fn mentions(post: &Value, who: &str) -> bool {
    post.get("tag")
        .and_then(Value::as_array)
        .is_some_and(|tags| {
            tags.iter().any(|tag| {
                tag.get("type").and_then(Value::as_str) == Some("Mention")
                    && tag
                        .get("href")
                        .and_then(Value::as_str)
                        .is_some_and(|href| same_actor(href, who))
            })
        })
}

/// Whether `post` lets `who` in. `follows` and `followed` answer whether `who` follows the
/// author and is followed by the author, when this device can know it; they are asked only
/// for a post limited to those people.
fn permits_with(
    post: &Value,
    kind: Interaction,
    who: &str,
    follows: impl FnOnce() -> Option<bool>,
    followed: impl FnOnce() -> Option<bool>,
) -> bool {
    if object_author(post).is_some_and(|author| same_actor(author, who)) {
        return true;
    }
    let Some(names) = named(post, kind) else {
        return true;
    };
    if names
        .iter()
        .any(|name| is_public_address(name) || same_actor(name, who))
    {
        return true;
    }
    // Who is mentioned can always answer.
    if kind == Interaction::Reply && mentions(post, who) {
        return true;
    }
    // What this device cannot know is left to the server of the author.
    (names.iter().any(|name| is_followers(name)) && follows().unwrap_or(true))
        || (names.iter().any(|name| is_following(name)) && followed().unwrap_or(true))
}

fn is_me(state: &ApState, actor: &str) -> bool {
    same_actor(actor, &canonical_actor_url(&state.cfg)) || same_actor(actor, &local_actor(state))
}

/// Whether `post` lets `who` reply to it or quote it, with what this account knows of its
/// own followers and follows.
pub(crate) fn permits(state: &ApState, post: &Value, kind: Interaction, who: &str) -> bool {
    let author = object_author(post).unwrap_or("");
    let accepted = |actor: &str| {
        matches!(
            state.social.get_following_status(actor),
            Ok(Some(FollowingStatus::Accepted))
        )
    };
    let follows = || {
        if is_me(state, author) {
            state.social.is_follower(who).ok()
        } else if is_me(state, who) {
            Some(accepted(author))
        } else {
            None
        }
    };
    let followed = || {
        if is_me(state, author) {
            Some(accepted(who))
        } else if is_me(state, who) {
            state.social.is_follower(author).ok()
        } else {
            None
        }
    };
    permits_with(post, kind, who, follows, followed)
}

fn stored_post(state: &ApState, id: &str) -> Option<Value> {
    let bytes = state.social.get_object_json(id).ok().flatten()?;
    serde_json::from_slice(&bytes).ok()
}

/// A quote shows the post to everybody who reads the quote: only a public post is quoted.
fn quotable(state: &ApState, post: &Value, who: &str) -> bool {
    is_public_activity(post) && permits(state, post, Interaction::Quote, who)
}

/// What the app needs to know about a post that limits its interactions: whether this
/// account may reply and quote, and whom the author let in. `None` for a post open to all.
pub(super) fn for_app(state: &ApState, post: &Value) -> Option<Value> {
    let audience = |kind| match named(post, kind) {
        None => "everyone",
        Some(names) if names.iter().any(|name| is_public_address(name)) => "everyone",
        Some(names) if names.iter().any(|name| is_followers(name)) => "followers",
        Some(_) => "limited",
    };
    let me = canonical_actor_url(&state.cfg);
    let reply = permits(state, post, Interaction::Reply, &me);
    let quote = quotable(state, post, &me);
    let (reply_audience, quote_audience) =
        (audience(Interaction::Reply), audience(Interaction::Quote));
    if reply && quote && reply_audience == "everyone" && quote_audience == "everyone" {
        return None;
    }
    Some(serde_json::json!({
        "reply": reply,
        "quote": quote,
        "replyAudience": reply_audience,
        "quoteAudience": quote_audience,
    }))
}

/// The policy of an own post, with only what this account can keep: everybody, the
/// followers or nobody else, always without a wait for approval. A post says who may
/// quote it even when all may, because Mastodon reads silence as a refusal; a post that
/// is not public cannot be quoted.
fn own_policy(
    object: &mut serde_json::Map<String, Value>,
    me: &str,
    followers: &str,
    public: bool,
) {
    let asked = object.remove("interactionPolicy");
    let choice = |kind: Interaction| -> Option<String> {
        let names = strings(asked.as_ref()?.get(kind.key())?.get("automaticApproval"));
        Some(if names.iter().any(|name| is_public_address(name)) {
            PUBLIC.to_string()
        } else if names.iter().any(|name| is_followers(name)) {
            followers.to_string()
        } else {
            me.to_string()
        })
    };
    let rule =
        |who: String| serde_json::json!({ "automaticApproval": [who], "manualApproval": [] });
    let mut policy = serde_json::Map::new();
    if let Some(who) = choice(Interaction::Reply).filter(|who| who != PUBLIC) {
        policy.insert(Interaction::Reply.key().into(), rule(who));
    }
    let quote = match choice(Interaction::Quote) {
        _ if !public => me.to_string(),
        Some(who) => who,
        None => PUBLIC.to_string(),
    };
    policy.insert(Interaction::Quote.key().into(), rule(quote));
    object.insert("interactionPolicy".into(), Value::Object(policy));
}

fn escape_attribute(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Writes a quote in every form that is read: `quote` for Mastodon, `quoteUrl` and
/// `_misskey_quote` for Misskey and its family, `quoteUri` for Fedibird, a link tag
/// (FEP-e232) and, for servers that know none of them, a last line with the address.
/// Mastodon and Misskey hide that line when they show the quoted post.
fn write_quote(object: &mut serde_json::Map<String, Value>, target: &str) {
    for key in ["quote", "quoteUrl", "quoteUri", "_misskey_quote"] {
        object.insert(key.into(), target.into());
    }
    let mut tags = match object.remove("tag") {
        Some(Value::Array(tags)) => tags,
        Some(tag) => vec![tag],
        None => Vec::new(),
    };
    if !tags.iter().any(|tag| tag["href"] == target) {
        tags.push(serde_json::json!({
            "type": "Link",
            "mediaType": "application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\"",
            "rel": "https://misskey-hub.net/ns#_misskey_quote",
            "href": target,
            "name": format!("RE: {target}"),
        }));
    }
    object.insert("tag".into(), Value::Array(tags));
    let content = object
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !content.contains("quote-inline") {
        let address = escape_attribute(target);
        let line = format!("<p class=\"quote-inline\">RE: <a href=\"{address}\">{address}</a></p>");
        object.insert("content".into(), format!("{content}{line}").into());
    }
}

/// Checks and completes a post of this account before it is stored: a reply or a quote
/// that the author of the other post refused is not published, a quote is written for
/// every server, and the policy of the post is put in order.
pub(super) fn prepare_own_post(
    state: &ApState,
    object: &mut serde_json::Map<String, Value>,
    public: bool,
) -> Result<(), (StatusCode, &'static str)> {
    let me = canonical_actor_url(&state.cfg);
    let parent = object
        .get("inReplyTo")
        .and_then(Value::as_str)
        .and_then(|id| stored_post(state, id.trim()));
    if parent.is_some_and(|post| !permits(state, &post, Interaction::Reply, &me)) {
        return Err((
            StatusCode::FORBIDDEN,
            "interaction_refused: the author limited who can reply to this post",
        ));
    }
    if let Some(target) = quote_target_in(object).map(str::to_owned) {
        if stored_post(state, &target).is_some_and(|post| !quotable(state, &post, &me)) {
            return Err((
                StatusCode::FORBIDDEN,
                "interaction_refused: the author does not let this post be quoted",
            ));
        }
        write_quote(object, &target);
    }
    own_policy(
        object,
        &me,
        &format!("{}/followers", local_actor(state)),
        public,
    );
    Ok(())
}

/// The author of the post that a new post of this account quotes, to be told about it.
/// Nobody for a quote of an own post or of somebody who is blocked.
pub(super) async fn quoted_author(state: &ApState, activity: &Value) -> Option<String> {
    if activity.get("type").and_then(Value::as_str) != Some("Create") {
        return None;
    }
    let target = quote_target(activity.get("object")?)?;
    if stored_post(state, target).is_none() {
        let _ =
            tokio::time::timeout(QUOTED_POST_TIMEOUT, fetch_and_store_object(state, target)).await;
    }
    let post = stored_post(state, target)?;
    let author = object_author(&post)?;
    (!is_me(state, author) && !is_blocked_actor(state, author)).then(|| author.to_string())
}

/// Asks the author of a quoted post to approve the quote, as Mastodon wants before it
/// shows one (FEP-044f). The answer comes to the inbox, see [`quote_answered`].
pub(super) async fn request_quote(state: &ApState, activity: &Value, author: &str) {
    let Some(note) = activity.get("object").filter(|object| object.is_object()) else {
        return;
    };
    let (Some(id), Some(target)) = (note.get("id").and_then(Value::as_str), quote_target(note))
    else {
        return;
    };
    let mut request = serde_json::json!({
        "id": format!("{id}{QUOTE_REQUEST_SUFFIX}"),
        "type": "QuoteRequest",
        "actor": canonical_actor_url(&state.cfg),
        "to": [author],
        "object": target,
        "instrument": note,
    });
    add_context(&mut request);
    let Ok(bytes) = serde_json::to_vec(&request) else {
        return;
    };
    if let Err(e) = state
        .queue
        .enqueue_activity(bytes, vec![author.to_string()])
        .await
    {
        warn!("quote request not queued: {e:#}");
    }
}

fn reference(value: Option<&Value>) -> Option<&str> {
    let value = value?;
    value
        .as_str()
        .or_else(|| value.get("id").and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

async fn answer(state: &ApState, to: &str, activity: Value) -> anyhow::Result<()> {
    let mut activity = activity;
    add_context(&mut activity);
    state
        .queue
        .enqueue_activity(serde_json::to_vec(&activity)?, vec![to.to_string()])
        .await?;
    Ok(())
}

/// Somebody asks to quote a post of this account. Who the post lets in gets an `Accept`
/// that names a `QuoteAuthorization`: other servers read it here to see that the quote is
/// wanted. Everybody else gets a `Reject`.
pub(super) async fn quote_requested(state: &ApState, request: &Value) -> anyhow::Result<()> {
    let (Some(asker), Some(target), Some(quoting)) = (
        activity_actor(request),
        reference(request.get("object")),
        reference(request.get("instrument")),
    ) else {
        return Ok(());
    };
    // Only for an own post that is still there, and for a post written by who asks.
    let own = format!(
        "{}/users/{}/objects/",
        state.cfg.public_base_url.trim_end_matches('/'),
        state.cfg.username
    );
    let post = stored_post(state, target).filter(|post| {
        target.starts_with(&own)
            && object_author(post).is_some_and(|author| is_me(state, author))
            && !state.social.is_object_deleted(target).unwrap_or(true)
    });
    let Some(post) = post else {
        return Ok(());
    };
    let quoting_author = request["instrument"]
        .is_object()
        .then(|| object_author(&request["instrument"]))
        .flatten();
    if quoting_author.is_some_and(|author| !same_actor(author, asker))
        || !object_origin_matches(asker, quoting)
    {
        return Ok(());
    }
    let me = canonical_actor_url(&state.cfg);
    let asked = serde_json::json!({
        "id": request.get("id").cloned().unwrap_or(Value::Null),
        "type": "QuoteRequest",
        "actor": asker,
        "object": target,
        "instrument": quoting,
    });
    let mut reply = serde_json::json!({
        "id": state.social.new_activity_id(&me),
        "type": "Reject",
        "actor": me,
        "to": [asker],
        "object": asked,
    });
    if quotable(state, &post, asker) {
        let stamp = format!(
            "{own}{}",
            short_hash(&format!("quote\n{quoting}\n{target}"))
        );
        let mut authorization = serde_json::json!({
            "id": stamp,
            "type": "QuoteAuthorization",
            "attributedTo": me,
            "interactingObject": quoting,
            "interactionTarget": target,
        });
        add_context(&mut authorization);
        state.social.upsert_object_with_actor(
            &stamp,
            Some(&me),
            serde_json::to_vec(&authorization)?,
        )?;
        reply["type"] = "Accept".into();
        reply["result"] = stamp.into();
    }
    answer(state, asker, reply).await
}

/// The author of a quoted post approved a quote of this account: the post now names the
/// approval and is sent again, so that the servers that wait for one show the quote.
/// Returns whether `accept` answered a quote request, whatever came of it.
pub(super) async fn quote_answered(state: &ApState, accept: &Value) -> anyhow::Result<bool> {
    let Some(note_id) = reference(accept.get("object"))
        .and_then(|request| request.strip_suffix(QUOTE_REQUEST_SUFFIX))
    else {
        return Ok(false);
    };
    let (Some(approver), Some(stamp)) = (
        activity_actor(accept),
        accept.get("result").and_then(Value::as_str),
    ) else {
        return Ok(true);
    };
    let Some(mut note) = stored_post(state, note_id) else {
        return Ok(true);
    };
    let Some(target) = quote_target(&note).map(str::to_owned) else {
        return Ok(true);
    };
    // Only the author of the quoted post can approve, with an approval kept on the
    // server of that author. A post that is no longer here is judged by its address.
    let by_author = match stored_post(state, &target) {
        Some(post) => object_author(&post).is_some_and(|author| same_actor(author, approver)),
        None => same_origin(approver, &target),
    };
    if !object_author(&note).is_some_and(|author| is_me(state, author))
        || !by_author
        || !stamp.starts_with("http")
        || !same_origin(stamp, approver)
        || state.social.is_object_deleted(note_id).unwrap_or(true)
        || note.get("quoteAuthorization").and_then(Value::as_str) == Some(stamp)
    {
        return Ok(true);
    }
    note["quoteAuthorization"] = stamp.into();
    let me = canonical_actor_url(&state.cfg);
    state
        .social
        .upsert_object_with_actor(note_id, Some(&me), serde_json::to_vec(&note)?)?;
    let mut update = serde_json::json!({
        "id": state.social.new_activity_id(&me),
        "type": "Update",
        "actor": me,
        "to": note.get("to").cloned().unwrap_or(Value::Null),
        "cc": note.get("cc").cloned().unwrap_or(Value::Null),
        "object": note,
    });
    add_context(&mut update);
    let bytes = serde_json::to_vec(&update)?;
    if let Some(id) = update["id"].as_str() {
        state.social.store_outbox(id, bytes.clone())?;
    }
    let followers = format!("{}/followers", local_actor(state));
    if let Err(refusal) =
        enqueue_for_audience(state, &update, &followers, &[approver.to_string()]).await
    {
        warn!("approved quote not sent again: {}", refusal.status());
    }
    Ok(true)
}

/// Whether an incoming activity is a reply that the author of the post did not let in.
/// Only a post that is known here can refuse.
pub(super) fn reply_refused(state: &ApState, activity: &Value, actor: &str) -> bool {
    let Some(object) = activity.get("object") else {
        return false;
    };
    // `Create{object:{object:Note}}` wraps the post once more.
    let note = object
        .get("object")
        .filter(|v| v.is_object())
        .unwrap_or(object);
    note.get("inReplyTo")
        .and_then(Value::as_str)
        .and_then(|parent| stored_post(state, parent.trim()))
        .is_some_and(|post| !permits(state, &post, Interaction::Reply, actor))
}

/// Whether an incoming post quotes a post of this account, with its leave.
pub(super) fn quotes_own_post(state: &ApState, activity: &Value) -> bool {
    if activity.get("type").and_then(Value::as_str) != Some("Create") {
        return false;
    }
    let (Some(actor), Some(target)) = (
        activity_actor(activity),
        activity.get("object").and_then(quote_target),
    ) else {
        return false;
    };
    !is_me(state, actor)
        && stored_post(state, target).is_some_and(|post| {
            object_author(&post).is_some_and(|author| is_me(state, author))
                && quotable(state, &post, actor)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AUTHOR: &str = "https://a.test/users/ann";
    const BOB: &str = "https://b.test/users/bob";

    fn post(policy: Value) -> Value {
        json!({
            "attributedTo": AUTHOR,
            "tag": [{"type": "Mention", "href": "https://c.test/users/cy"}],
            "interactionPolicy": policy,
        })
    }

    fn permitted(post: &Value, kind: Interaction, who: &str, follows: Option<bool>) -> bool {
        permits_with(post, kind, who, || follows, || None)
    }

    #[test]
    fn a_post_without_a_policy_is_open() {
        for policy in [json!(null), json!({}), json!({"canReply": {}})] {
            assert!(permitted(
                &post(policy),
                Interaction::Reply,
                BOB,
                Some(false)
            ));
        }
    }

    #[test]
    fn followers_only_lets_in_followers_the_author_and_who_is_mentioned() {
        let followers = format!("{AUTHOR}/followers");
        let limited = post(json!({
            "canReply": {"automaticApproval": [followers]},
            "canQuote": {"automaticApproval": followers},
        }));
        for kind in [Interaction::Reply, Interaction::Quote] {
            assert!(permitted(&limited, kind, BOB, Some(true)));
            assert!(!permitted(&limited, kind, BOB, Some(false)));
            assert!(permitted(&limited, kind, AUTHOR, Some(false)));
            // Unknown here: the server of the author decides.
            assert!(permitted(&limited, kind, BOB, None));
        }
        let cy = "https://c.test/users/cy";
        assert!(permitted(&limited, Interaction::Reply, cy, Some(false)));
        assert!(!permitted(&limited, Interaction::Quote, cy, Some(false)));
    }

    #[test]
    fn nobody_means_only_the_author_in_old_and_new_words() {
        for list in ["automaticApproval", "always"] {
            let closed = post(json!({"canQuote": {list: [AUTHOR]}}));
            assert!(!permitted(&closed, Interaction::Quote, BOB, Some(true)));
            assert!(permitted(&closed, Interaction::Quote, AUTHOR, None));
            assert!(permitted(&closed, Interaction::Reply, BOB, None));
        }
        let asks = post(json!({"canQuote": {"automaticApproval": [], "manualApproval": [PUBLIC]}}));
        assert!(permitted(&asks, Interaction::Quote, BOB, None));
    }

    #[test]
    fn an_own_post_keeps_only_choices_this_account_can_honour() {
        let followers = "https://me.test/users/me/followers";
        let policy = |asked: Value, public: bool| {
            let mut object = json!({"interactionPolicy": asked});
            own_policy(
                object.as_object_mut().unwrap(),
                "https://me.test/users/me",
                followers,
                public,
            );
            object["interactionPolicy"].clone()
        };
        let open = policy(json!(null), true);
        assert_eq!(open["canQuote"]["automaticApproval"], json!([PUBLIC]));
        assert!(open.get("canReply").is_none());
        let limited = policy(
            json!({"canReply": {"automaticApproval": ["https://other.test/users/x/followers"]},
                "canQuote": {"automaticApproval": ["https://evil.test/users/x"], "manualApproval": [PUBLIC]},
                "canLike": {"automaticApproval": []}}),
            true,
        );
        assert_eq!(limited["canReply"]["automaticApproval"], json!([followers]));
        assert_eq!(
            limited["canQuote"],
            json!({"automaticApproval": ["https://me.test/users/me"], "manualApproval": []})
        );
        assert!(limited.get("canLike").is_none());
        let private = policy(json!({"canQuote": {"automaticApproval": [PUBLIC]}}), false);
        assert_eq!(
            private["canQuote"]["automaticApproval"],
            json!(["https://me.test/users/me"])
        );
    }

    #[test]
    fn a_quote_is_written_for_every_family_of_servers() {
        let mut note =
            json!({"content": "<p>Guardate</p>", "tag": [{"type": "Hashtag", "name": "#a"}]});
        let target = "https://a.test/notes/1?x=1&y=\"2\"";
        write_quote(note.as_object_mut().unwrap(), target);
        for key in ["quote", "quoteUrl", "quoteUri", "_misskey_quote"] {
            assert_eq!(note[key], target);
        }
        assert_eq!(quote_target(&note), Some(target));
        assert_eq!(note["tag"].as_array().unwrap().len(), 2);
        let content = note["content"].as_str().unwrap();
        assert!(content.starts_with("<p>Guardate</p><p class=\"quote-inline\">RE: "));
        assert!(content.contains("x=1&amp;y=&quot;2&quot;") && !content.contains("\"2\""));
        // Written once, also when the post is prepared again.
        write_quote(note.as_object_mut().unwrap(), target);
        assert_eq!(note["content"].as_str().unwrap().matches("RE: ").count(), 1);
        assert_eq!(note["tag"].as_array().unwrap().len(), 2);
    }
}

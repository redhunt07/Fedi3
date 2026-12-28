/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The dialects of the other platforms, end to end: a real core receives and sends what
//! GoToSocial, Friendica, Ghost, Misskey, Lemmy and the others write. The shapes come from
//! what public servers answer; names and texts are made up.

#![allow(clippy::field_reassign_with_default, clippy::let_unit_value)]

mod common;

use common::*;
use fedi3_core::social_db::{FollowingStatus, SocialDb};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

/// Another server: documents by path, and what is delivered to it.
struct Remote {
    base: String,
    documents: Arc<Mutex<HashMap<String, (u16, Value)>>>,
    received: Arc<Mutex<Vec<Value>>>,
    /// Like mastodon.social and every GoToSocial, shows nothing without a signature.
    secure: Arc<Mutex<Vec<String>>>,
}

impl Remote {
    async fn new() -> Self {
        ensure_test_env();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let documents = Arc::new(Mutex::new(HashMap::<String, (u16, Value)>::new()));
        let received = Arc::new(Mutex::new(Vec::new()));
        let secure = Arc::new(Mutex::new(Vec::<String>::new()));
        let (docs, inbox, closed) = (documents.clone(), received.clone(), secure.clone());
        let app = axum::Router::new().fallback(axum::routing::any(
            move |req: axum::http::Request<axum::body::Body>| {
                let (docs, inbox, closed) = (docs.clone(), inbox.clone(), closed.clone());
                async move {
                    let (parts, body) = req.into_parts();
                    let path = parts.uri.path_and_query().unwrap().to_string();
                    if parts.method == axum::http::Method::POST {
                        let body = axum::body::to_bytes(body, 1 << 20).await.unwrap();
                        inbox
                            .lock()
                            .unwrap()
                            .push(serde_json::from_slice(&body).unwrap());
                        return (axum::http::StatusCode::ACCEPTED, String::new());
                    }
                    if closed.lock().unwrap().contains(&path)
                        && !parts.headers.contains_key("signature")
                    {
                        return (axum::http::StatusCode::UNAUTHORIZED, String::new());
                    }
                    match docs.lock().unwrap().get(&path) {
                        Some((status, doc)) => (
                            axum::http::StatusCode::from_u16(*status).unwrap(),
                            doc.to_string(),
                        ),
                        None => (axum::http::StatusCode::NOT_FOUND, String::new()),
                    }
                }
            },
        ));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            base,
            documents,
            received,
            secure,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn serve(&self, path: &str, status: u16, doc: Value) {
        self.documents
            .lock()
            .unwrap()
            .insert(path.to_string(), (status, doc));
    }

    /// An account at `path`, whose key has the given address.
    fn account(&self, path: &str, key_id: &str) -> Value {
        let id = self.url(path);
        let doc = json!({
            "@context": "https://www.w3.org/ns/activitystreams",
            "id": id, "type": "Person", "preferredUsername": "bob",
            "inbox": format!("{id}/inbox"), "outbox": format!("{id}/outbox"),
            "publicKey": {"id": key_id, "owner": id, "publicKeyPem": shared_public_pem()},
        });
        self.serve(path, 200, doc.clone());
        doc
    }

    /// The usual account, with a key at `#main-key`.
    fn bob(&self) -> (String, Signer) {
        let id = self.url("/users/bob");
        let key = format!("{id}#main-key");
        self.account("/users/bob", &key);
        (id, Signer::new(key))
    }

    async fn received(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..150 {
            if let Some(found) = self.received.lock().unwrap().iter().find(|v| wanted(v)) {
                return found.clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("never received: {:#?}", self.received.lock().unwrap());
    }
}

fn is_type<'a>(ty: &'a str) -> impl Fn(&Value) -> bool + 'a {
    move |v| v["type"] == ty
}

fn db(core: &TestCore) -> SocialDb {
    SocialDb::open(core.db_path()).unwrap()
}

async fn deliver(core: &TestCore, signer: &Signer, activity: &Value) -> u16 {
    core.post_inbox_signed(signer, &json_body(activity))
        .await
        .status()
        .as_u16()
}

async fn publish(core: &TestCore, activity: Value) {
    let path = format!("/users/{}/outbox", core.username);
    let answer = core.post_internal(&path, &json_body(&activity)).await;
    assert_eq!(answer.status(), 202, "{}", answer.text().await.unwrap());
}

#[tokio::test]
async fn gotosocial_keys_have_their_own_address() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let actor = remote.url("/users/bob");
    let key_id = format!("{actor}/main-key");
    let account = remote.account("/users/bob", &key_id);
    // Without a signature only the key is shown, in a stub of the account.
    let stub = json!({"id": actor, "type": "Person", "publicKey": account["publicKey"]});
    remote.serve("/users/bob/main-key", 200, stub.clone());
    remote.secure.lock().unwrap().push("/users/bob".into());

    let follow = json!({"id": remote.url("/follows/1"), "type": "Follow",
        "actor": actor, "object": core.actor_url()});
    assert_eq!(deliver(&core, &Signer::new(&key_id), &follow).await, 202);
    assert!(db(&core).is_follower(&actor).unwrap());
    remote.received(is_type("Accept")).await;

    // A file on the same server cannot give somebody else's account a key of its own.
    let forged = remote.url("/media/file");
    let mut doc = stub;
    doc["publicKey"]["id"] = forged.clone().into();
    remote.serve("/media/file", 200, doc);
    let mut fake = follow;
    fake["id"] = remote.url("/follows/2").into();
    assert_eq!(deliver(&core, &Signer::new(&forged), &fake).await, 401);
}

#[tokio::test]
async fn friendica_embeds_whole_profiles() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (actor, signer) = remote.bob();
    let profile = json!({"id": actor, "type": "Person", "preferredUsername": "bob"});
    let follow = json!({"id": remote.url("/f/1"), "type": "Follow", "actor": profile,
        "object": {"id": core.actor_url(), "type": "Person"}});
    assert_eq!(deliver(&core, &signer, &follow).await, 202);
    assert!(db(&core).is_follower(&actor).unwrap());

    let post = "http://elsewhere.test/objects/1";
    let like = json!({"id": remote.url("/l/1"), "type": "Like", "actor": profile, "object": post});
    assert_eq!(deliver(&core, &signer, &like).await, 202);
    let counts = db(&core).list_reaction_counts(post, 5).unwrap();
    assert_eq!(counts, [("Like".to_string(), None, 1)]);

    let mut undo = json!({"id": remote.url("/f/2"), "type": "Undo", "actor": profile});
    undo["object"] = follow;
    assert_eq!(deliver(&core, &signer, &undo).await, 202);
    assert!(!db(&core).is_follower(&actor).unwrap());
}

#[tokio::test]
async fn ghost_and_hollo_posts_are_public() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (actor, signer) = remote.bob();
    let post = json!({"id": remote.url("/c/1"), "type": "Create", "actor": actor,
        "to": "as:Public",
        "object": {"id": remote.url("/users/bob/n/1"), "type": "Article", "name": "Title",
            "attributedTo": actor, "content": "<p>hello</p>", "to": "as:Public"}});
    assert_eq!(deliver(&core, &signer, &post).await, 202);
    let feed: Value = core
        .get("/_fedi3/timeline/federated?limit=5")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(feed["items"][0]["object"]["name"], "Title", "{feed}");
}

#[tokio::test]
async fn emoji_reactions_of_misskey_and_pleroma_come_and_go() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (actor, signer) = remote.bob();
    let post = "http://elsewhere.test/notes/1";
    let misskey = json!({"id": remote.url("/likes/1"), "type": "Like", "actor": actor,
        "object": post, "content": "🎉", "_misskey_reaction": "🎉"});
    let pleroma = json!({"id": remote.url("/likes/2"), "type": "EmojiReact", "actor": actor,
        "object": post, "content": "🔥"});
    for reaction in [&misskey, &pleroma] {
        assert_eq!(deliver(&core, &signer, reaction).await, 202);
    }
    let mut counts = db(&core).list_reaction_counts(post, 5).unwrap();
    counts.sort();
    assert_eq!(
        counts,
        [
            ("EmojiReact".to_string(), Some("🎉".to_string()), 1),
            ("EmojiReact".to_string(), Some("🔥".to_string()), 1)
        ]
    );
    for (n, reaction) in [misskey, pleroma].into_iter().enumerate() {
        let undo = json!({"id": remote.url(&format!("/undo/{n}")), "type": "Undo",
            "actor": actor, "object": reaction});
        assert_eq!(deliver(&core, &signer, &undo).await, 202);
    }
    assert!(db(&core).list_reaction_counts(post, 5).unwrap().is_empty());
}

#[tokio::test]
async fn an_account_that_moves_is_followed_only_where_it_says() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (old, signer) = remote.bob();
    let new = remote.url("/users/bob2");
    let mut account = remote.account("/users/bob2", &format!("{new}#main-key"));
    db(&core)
        .set_following(&old, FollowingStatus::Accepted)
        .unwrap();
    let moved = |n: u8| {
        json!({"id": remote.url(&format!("/move/{n}")), "type": "Move",
            "actor": old, "object": old, "target": new})
    };
    let status = |actor: &str| db(&core).get_following_status(actor).unwrap();
    assert_eq!(deliver(&core, &signer, &moved(1)).await, 202);
    assert_eq!(status(&old), Some(FollowingStatus::Accepted));
    assert_eq!(status(&new), None);

    account["alsoKnownAs"] = json!([old]);
    remote.serve("/users/bob2", 200, account);
    assert_eq!(deliver(&core, &signer, &moved(2)).await, 202);
    assert_eq!(status(&old), None);
    assert_eq!(status(&new), Some(FollowingStatus::Pending));
    let follow = remote.received(is_type("Follow")).await;
    assert_eq!(follow["object"], new);
}

#[tokio::test]
async fn deleted_and_blocking_accounts_are_forgotten() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (actor, signer) = remote.bob();
    let follow_both_ways = || {
        db(&core).add_follower(&actor).unwrap();
        db(&core)
            .set_following(&actor, FollowingStatus::Accepted)
            .unwrap();
    };
    let forgotten = || {
        !db(&core).is_follower(&actor).unwrap()
            && db(&core).get_following_status(&actor).unwrap().is_none()
    };
    follow_both_ways();
    let block = json!({"id": remote.url("/b/1"), "type": "Block", "actor": actor,
        "object": core.actor_url()});
    assert_eq!(deliver(&core, &signer, &block).await, 202);
    assert!(forgotten());

    // By the time the deletion arrives, the server has no key to show for it any more.
    follow_both_ways();
    let other = TestCore::new().unwrap();
    db(&other).add_follower(&actor).unwrap();
    remote.serve("/users/bob", 410, Value::Null);
    let delete = json!({"id": format!("{actor}#delete"), "type": "Delete", "actor": actor,
        "object": actor, "to": [PUBLIC]});
    assert_eq!(deliver(&other, &signer, &delete).await, 202);
    assert!(!db(&other).is_follower(&actor).unwrap());
    // Nobody else can say it.
    db(&other)
        .add_follower("http://127.0.0.1:1/users/eve")
        .unwrap();
    let mut forged = delete;
    forged["actor"] = "http://127.0.0.1:1/users/eve".into();
    forged["object"] = forged["actor"].clone();
    assert_eq!(deliver(&other, &signer, &forged).await, 401);
    assert!(db(&other)
        .is_follower("http://127.0.0.1:1/users/eve")
        .unwrap());
}

#[tokio::test]
async fn a_new_key_is_read_again() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (actor, signer) = remote.bob();
    let like = |n: u8| {
        json!({"id": remote.url(&format!("/l/{n}")), "type": "Like", "actor": actor,
            "object": "http://elsewhere.test/1"})
    };
    assert_eq!(deliver(&core, &signer, &like(1)).await, 202);
    let private_pem = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
    let public_pem = fedi3_protocol::crypto::rsa_public_pem(&private_pem).unwrap();
    let mut account = remote.account("/users/bob", &signer.key_id);
    account["publicKey"]["publicKeyPem"] = public_pem.clone().into();
    remote.serve("/users/bob", 200, account);
    let renewed = Signer {
        key_id: signer.key_id.clone(),
        private_pem,
        public_pem,
    };
    // A key read a moment ago is not asked for again at every wrong signature.
    assert_eq!(deliver(&core, &renewed, &like(2)).await, 401);
    tokio::time::sleep(std::time::Duration::from_secs(11)).await;
    assert_eq!(deliver(&core, &renewed, &like(3)).await, 202);
}

/// Lemmy refuses an `Undo` without the id of the follow.
#[tokio::test]
async fn unfollow_repeats_the_follow_and_web_pages_lead_to_the_account() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let id = remote.url("/c/science");
    let account = remote.account("/c/science", &format!("{id}#main-key"));
    remote.serve("/science", 200, account);
    let answer = core
        .post_internal(
            "/_fedi3/social/follow",
            &json_body(&json!({"actor": remote.url("/science")})),
        )
        .await;
    let answer: Value = answer.json().await.unwrap();
    assert_eq!(answer["target"], id);
    let follow = remote.received(is_type("Follow")).await;
    assert_eq!(follow["object"], id);

    // Some servers answer with the id of the follow only.
    let accept = json!({"id": remote.url("/a/1"), "type": "Accept", "actor": id,
        "object": follow["id"]});
    let signer = Signer::new(format!("{id}#main-key"));
    assert_eq!(deliver(&core, &signer, &accept).await, 202);
    assert_eq!(
        db(&core).get_following_status(&id).unwrap(),
        Some(FollowingStatus::Accepted)
    );

    core.post_internal("/_fedi3/social/unfollow", &json_body(&json!({"actor": id})))
        .await;
    let undo = remote.received(is_type("Undo")).await;
    for key in ["id", "type", "actor", "object"] {
        assert_eq!(undo["object"][key], follow[key], "{key}");
    }
}

#[tokio::test]
async fn posts_carry_links_mentions_and_their_community() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, _) = remote.bob();
    let host = remote.base.trim_start_matches("http://").to_string();
    remote.serve(
        &format!("/.well-known/webfinger?resource=acct%3Abob%40{}", host.replace(':', "%3A")),
        200,
        json!({"links": [
            {"rel": "http://webfinger.net/rel/profile-page", "type": "text/html", "href": remote.url("/@bob")},
            {"rel": "self", "href": bob,
             "type": "application/ld+json; profile=\"https://www.w3.org/ns/activitystreams\""}]}),
    );
    let community = remote.url("/c/science");
    remote.account("/c/science", &format!("{community}#main-key"));
    let author = remote.url("/u/eve");
    remote.account("/u/eve", &format!("{author}#main-key"));
    let parent = remote.url("/comment/1");
    db(&core)
        .upsert_object(
            &parent,
            json_body(&json!({"id": parent, "type": "Note", "audience": community})),
        )
        .unwrap();
    publish(
        &core,
        json!({"type": "Create", "to": [PUBLIC, author], "cc": format!("{}/followers", core.actor_url()),
            "object": {"type": "Note", "inReplyTo": parent,
                "content": format!("<p>L&#39;idea di @bob@{host} su https://a.test/x #Roma</p>")}}),
    )
    .await;
    let sent = remote.received(is_type("Create")).await;
    let note = &sent["object"];
    for part in [&sent, note] {
        assert_eq!(part["audience"], community);
        let cc = part["cc"].as_array().unwrap();
        assert!(
            cc.contains(&json!(bob)) && cc.contains(&json!(community)),
            "{part}"
        );
        assert!(cc.contains(&json!(format!("{}/followers", core.actor_url()))));
    }
    let content = note["content"].as_str().unwrap();
    for link in [
        format!("<a href=\"{bob}\" class=\"u-url mention\">@bob@{host}</a>"),
        "<a href=\"https://a.test/x\" rel=\"nofollow noopener\">".to_string(),
        "class=\"mention hashtag\" rel=\"tag\">#Roma</a>".to_string(),
    ] {
        assert!(content.contains(&link), "{content}");
    }
    let tags = note["tag"].as_array().unwrap();
    let hashtags: Vec<_> = tags.iter().filter(|t| t["type"] == "Hashtag").collect();
    assert_eq!(
        hashtags.len(),
        1,
        "no hashtag from the apostrophe: {tags:?}"
    );
    // Who is answered is mentioned too, whatever the form of the address.
    for person in [&bob, &author] {
        let named = |t: &&Value| t["type"] == "Mention" && t["href"] == person.as_str();
        assert_eq!(tags.iter().filter(named).count(), 1, "{person}: {tags:?}");
    }
    // JSON-LD readers know every word that is used.
    assert_eq!(sent["@context"][2]["Hashtag"], "as:Hashtag");
    let served: Value = TestCore::client()
        .get(note["id"].as_str().unwrap())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(served["@context"], sent["@context"]);
}

#[tokio::test]
async fn a_direct_message_reaches_only_who_was_chosen() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, _) = remote.bob();
    let host = remote.base.trim_start_matches("http://").to_string();
    let eve = remote.url("/users/eve");
    remote.account("/users/eve", &format!("{eve}#main-key"));
    remote.serve(
        &format!(
            "/.well-known/webfinger?resource=acct%3Aeve%40{}",
            host.replace(':', "%3A")
        ),
        200,
        json!({"links": [{"rel": "self", "type": "application/activity+json", "href": eve}]}),
    );
    publish(
        &core,
        json!({"type": "Create", "to": [bob],
            "object": {"type": "Note", "content": format!("<p>about @eve@{host}</p>")}}),
    )
    .await;
    let sent = remote.received(is_type("Create")).await;
    assert_eq!(
        (&sent["to"], &sent["object"]["to"]),
        (&json!([bob]), &json!([bob]))
    );
    assert!(sent.get("cc").is_none() && sent["object"].get("cc").is_none());
    let tags = sent["object"]["tag"].as_array().unwrap();
    assert!(tags.iter().all(|t| t["href"] != eve.as_str()), "{tags:?}");
}

#[tokio::test]
async fn reactions_are_sent_as_likes_and_undone_by_id() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, _) = remote.bob();
    let post = remote.url("/users/bob/n/1");
    let reaction = json!({"type": "EmojiReact", "content": "🎉", "object": post, "to": [bob]});
    publish(&core, reaction.clone()).await;
    let sent = remote.received(is_type("Like")).await;
    assert_eq!(
        (&sent["content"], &sent["_misskey_reaction"]),
        (&json!("🎉"), &json!("🎉"))
    );
    let mine = db(&core).list_reactions_for_actor_object(&core.actor_url(), &post, 5);
    assert_eq!(mine.unwrap()[0].1, "EmojiReact");
    publish(
        &core,
        json!({"type": "Undo", "object": reaction, "to": [bob]}),
    )
    .await;
    let undo = remote.received(is_type("Undo")).await;
    assert_eq!(undo["object"]["id"], sent["id"]);
    assert_eq!(undo["object"]["type"], "Like");
}

#[tokio::test]
async fn the_app_reads_profiles_of_servers_in_secure_mode() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, _) = remote.bob();
    remote.secure.lock().unwrap().push("/users/bob".into());
    let path = format!("/_fedi3/ap/fetch?url={}", urlencoding::encode(&bob));
    let answer = core.get(&path).await;
    assert_eq!(answer.status(), 200);
    assert_eq!(answer.json::<Value>().await.unwrap()["id"], bob);
    let anonymous = TestCore::client()
        .get(core.url(&path))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 403);
    let missing = format!(
        "/_fedi3/ap/fetch?url={}",
        urlencoding::encode(&remote.url("/no"))
    );
    assert_eq!(core.get(&missing).await.status(), 404);
}

fn kept_object(core: &TestCore, id: &str) -> Value {
    serde_json::from_slice(&db(core).get_object_json(id).unwrap().unwrap()).unwrap()
}

#[tokio::test]
async fn a_quote_reaches_the_author_and_carries_the_approval_of_mastodon() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, bob_key) = remote.bob();
    let eve = remote.url("/users/eve");
    remote.account("/users/eve", &format!("{eve}#main-key"));
    let eve_key = Signer::new(format!("{eve}#main-key"));
    let quoted = remote.url("/users/bob/statuses/1");
    let post = create_note(&bob, &quoted, "<p>Da citare</p>")["object"].clone();
    db(&core).upsert_object(&quoted, json_body(&post)).unwrap();

    publish(
        &core,
        json!({"type": "Create", "to": [PUBLIC],
            "object": {"type": "Note", "content": "<p>Leggete</p>", "quoteUrl": quoted}}),
    )
    .await;
    // The author is not mentioned, yet gets the post and the question of Mastodon.
    let sent = remote.received(is_type("Create")).await;
    let note = &sent["object"];
    for key in ["quote", "quoteUrl", "quoteUri", "_misskey_quote"] {
        assert_eq!(note[key], quoted, "{key}");
    }
    assert!(note["content"].as_str().unwrap().ends_with(
        "<p class=\"quote-inline\">RE: <a href=\"{0}\">{0}</a></p>"
            .replace("{0}", &quoted)
            .as_str()
    ));
    let tags = note["tag"].as_array().unwrap();
    assert!(tags.iter().all(|tag| tag["type"] != "Mention"), "{tags:?}");
    assert!(tags
        .iter()
        .any(|tag| tag["type"] == "Link" && tag["href"] == quoted));
    assert_eq!(
        note["interactionPolicy"]["canQuote"]["automaticApproval"],
        json!([PUBLIC])
    );
    assert_eq!(
        sent["@context"][2]["quote"]["@id"],
        "https://w3id.org/fep/044f#quote"
    );
    let request = remote.received(is_type("QuoteRequest")).await;
    assert_eq!(request["object"], quoted);
    assert_eq!(request["instrument"]["id"], note["id"]);
    assert_eq!(request["actor"], core.actor_url());

    // Only the author of the quoted post approves, with an approval on its own server.
    let note_id = note["id"].as_str().unwrap();
    let stamp = remote.url("/users/bob/quote_authorizations/1");
    let accept = |actor: &str, result: &str, n: u8| {
        json!({"@context": "https://www.w3.org/ns/activitystreams", "type": "Accept",
            "id": format!("{actor}/accepts/{n}"), "actor": actor, "to": [core.actor_url()],
            "object": request, "result": result})
    };
    assert_eq!(
        deliver(&core, &eve_key, &accept(&eve, &stamp, 1)).await,
        202
    );
    let elsewhere = "https://elsewhere.test/stamps/1";
    assert_eq!(
        deliver(&core, &bob_key, &accept(&bob, elsewhere, 2)).await,
        202
    );
    assert!(kept_object(&core, note_id)
        .get("quoteAuthorization")
        .is_none());

    assert_eq!(
        deliver(&core, &bob_key, &accept(&bob, &stamp, 3)).await,
        202
    );
    let update = remote.received(is_type("Update")).await;
    assert_eq!(update["object"]["id"], note["id"]);
    assert_eq!(update["object"]["quoteAuthorization"], stamp);
    assert_eq!(update["object"]["content"], note["content"]);
    assert_eq!(kept_object(&core, note_id)["quoteAuthorization"], stamp);
    // The pending follow of nobody was taken for accepted on the way.
    assert!(db(&core).get_following_status(&bob).unwrap().is_none());
}

#[tokio::test]
async fn a_post_answers_who_asks_to_quote_it() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, bob_key) = remote.bob();
    let followers = format!("{}/followers", core.actor_url());
    publish(
        &core,
        json!({"type": "Create", "to": [PUBLIC], "cc": [bob],
            "object": {"type": "Note", "content": "<p>Solo chi mi segue</p>",
                "interactionPolicy": {"canQuote": {"automaticApproval": [followers]}}}}),
    )
    .await;
    let mine = remote.received(is_type("Create")).await["object"].clone();
    assert_eq!(
        mine["interactionPolicy"]["canQuote"],
        json!({"automaticApproval": [followers], "manualApproval": []})
    );
    let target = mine["id"].as_str().unwrap();
    let ask = |n: u8| {
        let quoting = remote.url(&format!("/users/bob/statuses/{n}"));
        json!({"@context": "https://www.w3.org/ns/activitystreams", "type": "QuoteRequest",
            "id": remote.url(&format!("/users/bob/quote_requests/{n}")), "actor": bob,
            "object": target,
            "instrument": {"id": quoting, "type": "Note", "attributedTo": bob, "quote": target}})
    };
    assert_eq!(deliver(&core, &bob_key, &ask(1)).await, 202);
    let reject = remote.received(is_type("Reject")).await;
    assert_eq!(reject["object"]["id"], ask(1)["id"]);
    assert!(reject.get("result").is_none());

    db(&core).add_follower(&bob).unwrap();
    assert_eq!(deliver(&core, &bob_key, &ask(2)).await, 202);
    let accept = remote.received(is_type("Accept")).await;
    assert_eq!(accept["object"]["id"], ask(2)["id"]);
    assert_eq!(accept["to"], json!([bob]));
    // Anybody reads the approval where the Accept says it is.
    let stamp: Value = TestCore::client()
        .get(accept["result"].as_str().unwrap())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(stamp["type"], "QuoteAuthorization");
    assert_eq!(stamp["attributedTo"], core.actor_url());
    assert_eq!(stamp["interactionTarget"], target);
    assert_eq!(stamp["interactingObject"], ask(2)["instrument"]["id"]);
    assert_eq!(
        stamp["@context"][2]["QuoteAuthorization"],
        "https://w3id.org/fep/044f#QuoteAuthorization"
    );

    // A post of somebody else, or a quote written by a third account, gets no answer.
    let mut foreign = ask(3);
    foreign["object"] = json!(remote.url("/users/bob/statuses/9"));
    let mut forged = ask(4);
    forged["instrument"]["attributedTo"] = json!(remote.url("/users/eve"));
    for request in [foreign, forged] {
        assert_eq!(deliver(&core, &bob_key, &request).await, 202);
    }
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let answers = remote.received.lock().unwrap();
    let count = answers
        .iter()
        .filter(|v| v["type"] == "Accept" || v["type"] == "Reject")
        .count();
    assert_eq!(count, 2, "{answers:#?}");
}

#[tokio::test]
async fn a_refused_reply_or_quote_is_neither_sent_nor_taken_in() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, bob_key) = remote.bob();
    let me = core.actor_url();

    // Others: what the author of a post refused is not published.
    let closed = remote.url("/users/bob/statuses/1");
    let mut post = create_note(&bob, &closed, "<p>Chiuso</p>")["object"].clone();
    post["interactionPolicy"] = json!({
        "canReply": {"automaticApproval": [bob]},
        "canQuote": {"automaticApproval": [format!("{bob}/followers")]},
    });
    db(&core).upsert_object(&closed, json_body(&post)).unwrap();
    let outbox = format!("/users/{}/outbox", core.username);
    for object in [
        json!({"type": "Note", "content": "<p>Rispondo</p>", "inReplyTo": closed}),
        json!({"type": "Note", "content": "<p>Cito</p>", "quoteUrl": closed}),
    ] {
        let create = json!({"type": "Create", "to": [PUBLIC, bob], "object": object});
        let answer = core.post_internal(&outbox, &json_body(&create)).await;
        assert_eq!(answer.status(), 403, "{create}");
    }
    assert!(remote.received.lock().unwrap().is_empty());

    // Own post: only the followers reply, and who is mentioned.
    let eve = remote.url("/users/eve");
    remote.account("/users/eve", &format!("{eve}#main-key"));
    publish(
        &core,
        json!({"type": "Create", "to": [PUBLIC], "cc": [eve],
            "object": {"type": "Note", "content": "<p>Rispondono i follower</p>",
                "interactionPolicy": {"canReply": {"automaticApproval": [format!("{me}/followers")]}}}}),
    )
    .await;
    let mine = remote.received(is_type("Create")).await["object"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let reply = |n: u8| {
        let mut create = create_note(
            &bob,
            &remote.url(&format!("/users/bob/statuses/{n}")),
            "<p>Eccomi</p>",
        );
        create["object"]["inReplyTo"] = json!(mine);
        create["object"]["interactionPolicy"] = json!({"canQuote": {"automaticApproval": [bob]}});
        create
    };
    let replies = |core: &TestCore| {
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM note_replies WHERE note_id=?1",
            &[&mine],
        )
    };
    assert_eq!(deliver(&core, &bob_key, &reply(2)).await, 202);
    assert_eq!(replies(&core), 0);
    assert!(db(&core)
        .get_object_json(&remote.url("/users/bob/statuses/2"))
        .unwrap()
        .is_none());

    db(&core).add_follower(&bob).unwrap();
    assert_eq!(deliver(&core, &bob_key, &reply(3)).await, 202);
    assert_eq!(replies(&core), 1);

    // The app is told what this account may do with each post.
    let path = format!("/_fedi3/note/replies?note={}", urlencoding::encode(&mine));
    let shown: Value = core.get(&path).await.json().await.unwrap();
    let limits = &shown["items"][0]["object"]["fedi3Interaction"];
    assert_eq!(
        limits,
        &json!({"reply": true, "quote": false, "replyAudience": "everyone", "quoteAudience": "limited"})
    );
}

async fn internal_json(core: &TestCore, path: &str, body: Value) -> (u16, Value) {
    let answer = core.post_internal(path, &json_body(&body)).await;
    let status = answer.status().as_u16();
    let text = answer.text().await.unwrap();
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

async fn stored_object(core: &TestCore, id: &str) -> Value {
    let path = format!("/_fedi3/object?url={}", urlencoding::encode(id));
    core.get(&path).await.json().await.unwrap()
}

fn mastodon_vote(voter: &str, n: u32, poll: &str, choice: &str, to: &str) -> Value {
    json!({"@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{voter}#votes/{n}/activity"), "type": "Create", "actor": voter, "to": [to],
        "object": {"id": format!("{voter}#votes/{n}"), "type": "Note", "name": choice,
            "attributedTo": voter, "to": [to], "inReplyTo": poll}})
}

#[tokio::test]
async fn votes_of_mastodon_are_counted_once_and_never_shown_as_replies() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, signer) = remote.bob();
    let me = core.actor_url();
    let follow = json!({"id": remote.url("/follows/1"), "type": "Follow",
        "actor": bob, "object": me});
    assert_eq!(deliver(&core, &signer, &follow).await, 202);
    remote.received(is_type("Accept")).await;

    publish(
        &core,
        json!({"type": "Create", "actor": me, "to": [PUBLIC],
        "object": {"type": "Question", "content": "Tea or coffee?",
            "oneOf": ["Tea", "Coffee"], "fedi3PollExpiresIn": 3600}}),
    )
    .await;
    let created = remote.received(is_type("Create")).await;
    let poll = created["object"]["id"].as_str().unwrap().to_owned();
    assert_eq!(created["object"]["type"], "Question");
    assert_eq!(created["object"]["oneOf"][0]["replies"]["totalItems"], 0);
    assert!(created["object"]["endTime"].is_string());
    assert!(created["object"].get("fedi3PollExpiresIn").is_none());

    // The totals are due a minute after a vote: here, at once.
    rusqlite::Connection::open(core.db_path())
        .unwrap()
        .execute("UPDATE poll_updates SET due_at_ms=0", [])
        .unwrap();
    for (n, choice) in [(1, "Tea"), (2, "Tea"), (3, "Coffee"), (4, "Water")] {
        let vote = mastodon_vote(&bob, n, &poll, choice, &me);
        assert_eq!(deliver(&core, &signer, &vote).await, 202);
    }
    let object = stored_object(&core, &poll).await;
    assert_eq!(object["oneOf"][0]["replies"]["totalItems"], 1);
    assert_eq!(object["oneOf"][1]["replies"]["totalItems"], 0);
    assert_eq!(object["votersCount"], 1);
    let db = db(&core);
    assert_eq!(db.list_note_replies(&poll, 10, None).unwrap().total, 0);
    assert!(db.list_reaction_counts(&poll, 10).unwrap().is_empty());
    let voters = db.list_reaction_actors_for_object(&poll, "Vote", Some("Tea"), 10);
    assert!(voters.unwrap().is_empty());
    let (status, _) = internal_json(
        &core,
        "/_fedi3/polls/vote",
        json!({"poll": poll, "choices": ["Coffee"]}),
    )
    .await;
    assert_eq!(status, 409, "the author does not vote in the own poll");

    // The followers get the totals, without names and without an edit mark.
    let totals = remote.received(is_type("Update")).await;
    assert_eq!(totals["object"]["id"], poll.as_str());
    assert_eq!(totals["object"]["oneOf"][0]["replies"]["totalItems"], 1);
    assert_eq!(totals["object"]["votersCount"], 1);
    assert!(totals["object"].get("updated").is_none());
    assert!(!totals.to_string().contains("votes/"));

    // An edit of the text keeps the poll and its votes.
    publish(
        &core,
        json!({"type": "Update", "actor": me, "to": [PUBLIC],
        "object": {"id": poll, "type": "Note", "content": "Tea or coffee, then?",
            "oneOf": ["Forged"]}}),
    )
    .await;
    let edited = stored_object(&core, &poll).await;
    assert_eq!(edited["type"], "Question");
    assert_eq!(edited["oneOf"][0]["name"], "Tea");
    assert_eq!(edited["oneOf"][0]["replies"]["totalItems"], 1);
}

#[tokio::test]
async fn a_vote_in_a_poll_of_mastodon_goes_to_its_author_alone() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, signer) = remote.bob();
    let me = core.actor_url();
    let poll = remote.url("/users/bob/statuses/1");
    let question = |tea: u32, voters: u32| {
        json!({"id": poll, "type": "Question",
        "attributedTo": bob, "content": "Tea or coffee?", "to": [PUBLIC],
        "published": "2026-01-01T00:00:00Z", "endTime": "2999-01-01T00:00:00Z",
        "votersCount": voters,
        "anyOf": [
            {"type": "Note", "name": "Tea", "replies": {"type": "Collection", "totalItems": tea}},
            {"type": "Note", "name": "Coffee", "replies": {"type": "Collection", "totalItems": 2}}]})
    };
    let create = json!({"@context": "https://www.w3.org/ns/activitystreams",
        "id": remote.url("/users/bob/statuses/1/activity"), "type": "Create", "actor": bob,
        "to": [PUBLIC], "object": question(3, 4)});
    assert_eq!(deliver(&core, &signer, &create).await, 202);

    let (status, _) = internal_json(
        &core,
        "/_fedi3/polls/vote",
        json!({"poll": poll, "choices": ["Water"]}),
    )
    .await;
    assert_eq!(status, 400);
    let (status, voted) = internal_json(
        &core,
        "/_fedi3/polls/vote",
        json!({"poll": poll, "choices": ["Tea", "Coffee"]}),
    )
    .await;
    assert_eq!(status, 200, "{voted}");
    assert_eq!(voted["fedi3PollVotes"], json!(["Coffee", "Tea"]));
    assert_eq!(voted["anyOf"][0]["replies"]["totalItems"], 4);
    assert_eq!(voted["votersCount"], 5);
    let (status, _) = internal_json(
        &core,
        "/_fedi3/polls/vote",
        json!({"poll": poll, "choices": ["Tea"]}),
    )
    .await;
    assert_eq!(status, 409);

    let vote = remote.received(|v| v["object"]["name"] == "Tea").await;
    assert_eq!(vote["type"], "Create");
    assert_eq!(vote["actor"], me.as_str());
    assert_eq!(vote["to"], json!([bob]));
    assert!(vote.get("cc").is_none());
    assert_eq!(vote["object"]["inReplyTo"], poll.as_str());
    assert!(vote["object"].get("content").is_none());
    remote.received(|v| v["object"]["name"] == "Coffee").await;

    // The vote is not a post of the account, and nobody reads it in the outbox.
    let outbox = TestCore::client()
        .get(core.url("/users/alice/outbox?page=true"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(
        !outbox.contains("fedi3PollVotes") && !outbox.contains("\"Tea\""),
        "{outbox}"
    );

    // The totals of its server replace the ones counted here; the vote stays.
    remote.serve("/users/bob/statuses/1", 200, question(9, 10));
    let (status, fresh) =
        internal_json(&core, "/_fedi3/polls/refresh", json!({"poll": poll})).await;
    assert_eq!(status, 200, "{fresh}");
    assert_eq!(fresh["anyOf"][0]["replies"]["totalItems"], 9);
    assert_eq!(fresh["fedi3PollVotes"], json!(["Coffee", "Tea"]));

    // A closed poll takes no vote.
    let mut closed = question(9, 10);
    closed["id"] = remote.url("/users/bob/statuses/2").into();
    closed["endTime"] = "2020-01-01T00:00:00Z".into();
    let mut create = create.clone();
    create["id"] = remote.url("/users/bob/statuses/2/activity").into();
    create["object"] = closed;
    assert_eq!(deliver(&core, &signer, &create).await, 202);
    let (status, _) = internal_json(
        &core,
        "/_fedi3/polls/vote",
        json!({"poll": remote.url("/users/bob/statuses/2"), "choices": ["Tea"]}),
    )
    .await;
    assert_eq!(status, 409);
}

#[tokio::test]
async fn a_scheduled_post_goes_out_at_its_time_and_not_before() {
    let core = TestCore::new().unwrap();
    let remote = Remote::new().await;
    let (bob, signer) = remote.bob();
    let me = core.actor_url();
    let follow = json!({"id": remote.url("/follows/1"), "type": "Follow",
        "actor": bob, "object": me});
    assert_eq!(deliver(&core, &signer, &follow).await, 202);
    remote.received(is_type("Accept")).await;

    let at = |secs: i64| {
        (time::OffsetDateTime::now_utc() + time::Duration::seconds(secs))
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    };
    let note = |text: &str| {
        json!({"type": "Create", "actor": me, "to": [PUBLIC],
        "object": {"type": "Note", "content": text}})
    };
    let (status, _) = internal_json(
        &core,
        "/_fedi3/scheduled",
        json!({"publish_at": at(-5), "activity": note("too late")}),
    )
    .await;
    assert_eq!(status, 400);
    let (status, _) = internal_json(
        &core,
        "/_fedi3/scheduled",
        json!({"publish_at": at(3600), "activity": {"type": "Create",
            "actor": "https://other.test/users/eve", "to": [PUBLIC],
            "object": {"type": "Note", "content": "forged"}}}),
    )
    .await;
    assert_eq!(status, 400);

    let (status, soon) = internal_json(
        &core,
        "/_fedi3/scheduled",
        json!({"publish_at": at(3), "activity": note("on time")}),
    )
    .await;
    assert_eq!(status, 200, "{soon}");
    let (_, later) = internal_json(
        &core,
        "/_fedi3/scheduled",
        json!({"publish_at": at(3600), "activity": note("tomorrow")}),
    )
    .await;
    let (_, removed) = internal_json(
        &core,
        "/_fedi3/scheduled",
        json!({"publish_at": at(4), "activity": note("never")}),
    )
    .await;
    let (status, _) = internal_json(
        &core,
        "/_fedi3/scheduled/delete",
        json!({"id": removed["id"]}),
    )
    .await;
    assert_eq!(status, 200);

    let listed: Value = core.get("/_fedi3/scheduled").await.json().await.unwrap();
    assert_eq!(listed["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        listed["items"][0]["activity"]["object"]["content"],
        "on time"
    );
    assert!(remote
        .received
        .lock()
        .unwrap()
        .iter()
        .all(|v| v["type"] != "Create"));

    let sent = remote.received(is_type("Create")).await;
    assert!(sent["object"]["content"]
        .as_str()
        .unwrap()
        .contains("on time"));
    assert!(sent["object"]["published"].is_string());
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let creates = remote
        .received
        .lock()
        .unwrap()
        .iter()
        .filter(|v| v["type"] == "Create")
        .count();
    assert_eq!(creates, 1, "published once, and the deleted one never");

    let (status, _) = internal_json(
        &core,
        "/_fedi3/scheduled/update",
        json!({"id": later["id"], "activity": note("today")}),
    )
    .await;
    assert_eq!(status, 200);
    let (status, _) = internal_json(
        &core,
        "/_fedi3/scheduled/publish",
        json!({"id": later["id"]}),
    )
    .await;
    assert_eq!(status, 200);
    remote
        .received(|v| {
            v["object"]["content"]
                .as_str()
                .is_some_and(|c| c.contains("today"))
        })
        .await;
    let listed: Value = core.get("/_fedi3/scheduled").await.json().await.unwrap();
    assert!(listed["items"].as_array().unwrap().is_empty());
}

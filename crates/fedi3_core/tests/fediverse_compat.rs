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

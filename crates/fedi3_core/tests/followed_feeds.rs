/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Followed hashtags and lists of accounts, as the app uses them.

mod common;

use common::*;
use serde_json::{json, Value};

const PUBLIC: &str = "https://www.w3.org/ns/activitystreams#Public";

async fn post(core: &TestCore, path: &str, body: Value) -> reqwest::Response {
    core.post_internal(path, &json_body(&body)).await
}

async fn get(core: &TestCore, path: &str) -> Value {
    let resp = core.get(path).await;
    assert!(resp.status().is_success(), "{path}: {}", resp.status());
    resp.json().await.unwrap()
}

/// A post of `from` with its hashtags, public unless `to` says otherwise.
fn tagged_note(from: &MockActorServer, id: &str, text: &str, tags: &[&str], to: &str) -> Value {
    let mut note = create_note(
        &from.actor_url,
        &format!("{}/notes/{id}", from.actor_url),
        text,
    );
    let tags: Vec<Value> = tags
        .iter()
        .map(|name| json!({"type": "Hashtag", "name": name}))
        .collect();
    note["object"]["tag"] = tags.into();
    note["to"] = json!([to]);
    note["object"]["to"] = json!([to]);
    note
}

async fn receive(core: &TestCore, from: &MockActorServer, activity: &Value) {
    let resp = core
        .post_inbox_signed(&Signer::new(&from.key_id), &json_body(activity))
        .await;
    assert!(resp.status().is_success(), "{}", resp.status());
}

fn contents(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["object"]["content"].as_str())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_followed_hashtag_shows_its_public_posts_in_its_own_timeline() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let eve = MockActorServer::new("eve").await.unwrap();

    let follow = |tag: &str, followed| json!({"tag": tag, "followed": followed});
    assert!(post(&core, "/_fedi3/feeds/tags", follow("#Fedi3", true))
        .await
        .status()
        .is_success());
    assert_eq!(
        post(&core, "/_fedi3/feeds/tags", follow("#39", true))
            .await
            .status(),
        400
    );
    assert_eq!(get(&core, "/_fedi3/feeds").await["tags"], json!(["fedi3"]));

    receive(
        &core,
        &bob,
        &tagged_note(&bob, "1", "public and tagged", &["#fedi3"], PUBLIC),
    )
    .await;
    receive(
        &core,
        &bob,
        &tagged_note(&bob, "2", "another subject", &["#cats"], PUBLIC),
    )
    .await;
    receive(
        &core,
        &bob,
        &tagged_note(
            &bob,
            "3",
            "private and tagged",
            &["#fedi3"],
            &core.actor_url(),
        ),
    )
    .await;
    receive(
        &core,
        &eve,
        &tagged_note(&eve, "4", "tagged by eve", &["#FEDI3"], PUBLIC),
    )
    .await;

    let timeline = "/_fedi3/timeline/tag?tag=%23Fedi3&net=0";
    let page = get(&core, timeline).await;
    let mut found = contents(&page);
    found.sort();
    assert_eq!(found, ["public and tagged", "tagged by eve"]);
    assert_eq!(page["items"][0]["type"], "Create");

    // A muted account stays out of every timeline, this one too.
    post(
        &core,
        "/_fedi3/mutes",
        json!({"actor": eve.actor_url, "muted": true}),
    )
    .await;
    assert_eq!(contents(&get(&core, timeline).await), ["public and tagged"]);

    // Without a relay the timeline is what this device holds, not an error.
    let with_network = get(&core, "/_fedi3/timeline/tag?tag=fedi3").await;
    assert_eq!(contents(&with_network), ["public and tagged"]);

    assert_eq!(
        core.get("/_fedi3/timeline/tag?tag=fedi3&cursor=nonsense")
            .await
            .status(),
        400
    );
    assert_eq!(
        core.get("/_fedi3/timeline/tag?tag=%2339").await.status(),
        400
    );

    post(&core, "/_fedi3/feeds/tags", follow("fedi3", false)).await;
    assert_eq!(get(&core, "/_fedi3/feeds").await["tags"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_shows_only_the_posts_of_its_accounts() {
    let core = TestCore::new().unwrap();
    let bob = MockActorServer::new("bob").await.unwrap();
    let eve = MockActorServer::new("eve").await.unwrap();

    let created: Value = post(
        &core,
        "/_fedi3/feeds/lists",
        json!({"title": "  Close  friends "}),
    )
    .await
    .json()
    .await
    .unwrap();
    let list = created["id"].as_str().unwrap().to_string();
    assert_eq!(
        post(&core, "/_fedi3/feeds/lists", json!({"title": "  "}))
            .await
            .status(),
        400
    );

    let member = |actor: &str, member| json!({"id": list, "actor": actor, "member": member});
    assert!(post(
        &core,
        "/_fedi3/feeds/lists/members",
        member(&bob.actor_url, true)
    )
    .await
    .status()
    .is_success());
    // Nobody lists themselves, and a list that does not exist takes nobody.
    assert_eq!(
        post(
            &core,
            "/_fedi3/feeds/lists/members",
            member(&core.actor_url(), true)
        )
        .await
        .status(),
        400
    );
    assert_eq!(
        post(
            &core,
            "/_fedi3/feeds/lists/members",
            json!({"id": "missing", "actor": eve.actor_url, "member": true})
        )
        .await
        .status(),
        409
    );

    receive(
        &core,
        &bob,
        &tagged_note(&bob, "1", "from bob", &[], PUBLIC),
    )
    .await;
    receive(
        &core,
        &eve,
        &tagged_note(&eve, "2", "from eve", &[], PUBLIC),
    )
    .await;

    let timeline = format!("/_fedi3/timeline/list?id={list}");
    assert_eq!(contents(&get(&core, &timeline).await), ["from bob"]);

    let feeds = get(
        &core,
        &format!(
            "/_fedi3/feeds?actor={}",
            urlencoding::encode(&bob.actor_url)
        ),
    )
    .await;
    assert_eq!(
        feeds["lists"],
        json!([{"id": list, "title": "Close friends", "members": 1, "member": true}])
    );
    let members = get(&core, &format!("/_fedi3/feeds/lists/members?id={list}")).await;
    assert_eq!(members["actors"], json!([bob.actor_url]));

    assert!(post(
        &core,
        "/_fedi3/feeds/lists",
        json!({"id": list, "title": "Friends"})
    )
    .await
    .status()
    .is_success());
    assert_eq!(
        get(&core, "/_fedi3/feeds").await["lists"][0]["title"],
        "Friends"
    );

    post(
        &core,
        "/_fedi3/feeds/lists/members",
        member(&bob.actor_url, false),
    )
    .await;
    assert!(contents(&get(&core, &timeline).await).is_empty());

    assert!(post(
        &core,
        "/_fedi3/feeds/lists",
        json!({"id": list, "delete": true})
    )
    .await
    .status()
    .is_success());
    assert_eq!(get(&core, "/_fedi3/feeds").await["lists"], json!([]));
}

#[tokio::test]
async fn hashtags_and_lists_answer_only_to_the_app() {
    let core = TestCore::new().unwrap();
    for path in [
        "/_fedi3/feeds",
        "/_fedi3/feeds/lists/members?id=x",
        "/_fedi3/timeline/tag?tag=fedi3",
        "/_fedi3/timeline/list?id=x",
    ] {
        let status = TestCore::client()
            .get(core.url(path))
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(status, 403, "{path}");
    }
    for path in [
        "/_fedi3/feeds/tags",
        "/_fedi3/feeds/lists",
        "/_fedi3/feeds/lists/members",
    ] {
        let status = TestCore::client()
            .post(core.url(path))
            .body("{}")
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(status, 403, "{path}");
    }
}

/// A server with one account and its outbox, for an account nobody follows.
async fn server_with_outbox(posts: &[&str]) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let actor = format!("{base}/users/carol");
    let actor_doc = json!({
        "id": actor, "type": "Person", "preferredUsername": "carol",
        "inbox": format!("{actor}/inbox"), "outbox": format!("{actor}/outbox"),
        "publicKey": {"id": format!("{actor}#main-key"), "owner": actor, "publicKeyPem": shared_public_pem()},
    });
    let items: Vec<Value> = posts
        .iter()
        .enumerate()
        .map(|(n, text)| create_note(&actor, &format!("{actor}/notes/{n}"), text))
        .collect();
    let outbox = json!({"id": format!("{actor}/outbox"), "type": "OrderedCollection", "orderedItems": items});
    let router = axum::Router::new().fallback(axum::routing::any(
        move |req: axum::http::Request<axum::body::Body>| {
            let body = if req.uri().path().ends_with("/outbox") {
                outbox.clone()
            } else {
                actor_doc.clone()
            };
            async move { axum::Json(body) }
        },
    ));
    let join = tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });
    (actor, join)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_posts_of_a_listed_account_that_is_not_followed_are_read_from_its_server() {
    let core = TestCore::new().unwrap();
    let (carol, server) = server_with_outbox(&["first of carol", "second of carol"]).await;
    let created: Value = post(&core, "/_fedi3/feeds/lists", json!({"title": "Writers"}))
        .await
        .json()
        .await
        .unwrap();
    let list = created["id"].as_str().unwrap();
    assert!(post(
        &core,
        "/_fedi3/feeds/lists/members",
        json!({"id": list, "actor": carol, "member": true})
    )
    .await
    .status()
    .is_success());

    let timeline = format!("/_fedi3/timeline/list?id={list}");
    let mut found = Vec::new();
    for _ in 0..100 {
        let page = get(&core, &timeline).await;
        found = contents(&page).into_iter().map(str::to_string).collect();
        if found.len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    found.sort();
    assert_eq!(found, ["first of carol", "second of carol"]);
    // Home is for the accounts the user follows.
    assert!(contents(&get(&core, "/_fedi3/timeline/home").await).is_empty());
    server.abort();
}

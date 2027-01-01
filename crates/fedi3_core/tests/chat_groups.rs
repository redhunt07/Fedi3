//! Real local cores: the members of a group agree on who is in it and who decides.
mod common;

use common::*;
use fedi3_core::p2p::P2pConfig;
use serde_json::{json, Value};
use std::future::Future;
use std::time::Duration;

fn core() -> TestCore {
    let port = free_port();
    TestCore::with_config(|cfg| {
        cfg.p2p = Some(P2pConfig {
            enable: true,
            public_discovery_enable: Some(false),
            mdns_enable: Some(false),
            listen: Some(format!("/ip4/127.0.0.1/tcp/{port}")),
            announce: Some(vec![format!("/ip4/127.0.0.1/tcp/{port}")]),
            discovery_enable: Some(false),
            gossip_enable: Some(false),
            sync_enable: Some(false),
            device_sync_enable: Some(false),
            ..Default::default()
        });
    })
    .unwrap()
}

async fn try_post(core: &TestCore, path: &str, body: Value) -> (u16, Value) {
    let path = format!("/_fedi3/chat/{path}");
    let response = core
        .post_internal(&path, &serde_json::to_vec(&body).unwrap())
        .await;
    let status = response.status().as_u16();
    let text = response.text().await.unwrap();
    (status, serde_json::from_str(&text).unwrap_or(json!(text)))
}

async fn post(core: &TestCore, path: &str, body: Value) -> Value {
    let (status, answer) = try_post(core, path, body).await;
    assert_eq!(status, 200, "{path}: {answer}");
    answer
}

async fn get(core: &TestCore, path: &str) -> Value {
    let path = format!("/_fedi3/chat/{path}");
    core.get(&path).await.json().await.unwrap()
}

async fn until<F: Future<Output = bool>>(what: &str, check: impl Fn() -> F) {
    for _ in 0..200 {
        if check().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what}");
}

async fn info(core: &TestCore, thread: &str) -> Value {
    let thread = urlencoding::encode(thread);
    get(core, &format!("thread/members?thread_id={thread}")).await
}

/// The members with their roles, in the order of `of`. `-` for who is not in the group.
async fn roles(core: &TestCore, thread: &str, of: &[&TestCore]) -> String {
    let info = info(core, thread).await;
    let items = info["items"].as_array().unwrap();
    of.iter()
        .map(|who| {
            let who = items.iter().find(|m| m["actor_id"] == who.actor_url());
            who.map_or("-", |m| m["role"].as_str().unwrap())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

async fn roles_become(core: &TestCore, thread: &str, of: &[&TestCore], wanted: &str) {
    until(&format!("the roles must become {wanted}"), || async {
        roles(core, thread, of).await == wanted
    })
    .await;
}

async fn bodies(core: &TestCore, thread: &str) -> Vec<String> {
    let thread = urlencoding::encode(thread);
    let page = get(core, &format!("threads/{thread}")).await;
    let items = page["items"].as_array().unwrap().iter();
    items
        .filter(|m| m["deleted"] != true)
        .map(|m| m["body_json"].as_str().unwrap().to_string())
        .collect()
}

async fn has(core: &TestCore, thread: &str, text: &str) -> bool {
    bodies(core, thread).await.iter().any(|b| b.contains(text))
}

async fn create(by: &TestCore, others: &[&TestCore]) -> String {
    let recipients: Vec<String> = others.iter().map(|c| c.actor_url()).collect();
    let body = json!({"recipients": recipients, "kind": "group", "title": "Founders"});
    let created = post(by, "thread/create", body).await;
    created["thread_id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn roles_and_settings_reach_all_the_members() {
    let (a, b, c) = (core(), core(), core());
    let all = [&a, &b, &c];
    let group = create(&a, &[&b, &c]).await;
    for core in all {
        roles_become(core, &group, &all, "owner member member").await;
    }

    // A member decides nothing about the others.
    let promote =
        |who: &TestCore, role: &str| json!({"thread_id": group, "roles": {who.actor_url(): role}});
    let remove = |who: &TestCore| json!({"thread_id": group, "remove": [who.actor_url()]});
    for body in [promote(&c, "admin"), promote(&b, "admin"), remove(&c)] {
        assert_eq!(try_post(&b, "thread/members", body).await.0, 403);
    }

    post(&a, "thread/members", promote(&b, "admin")).await;
    for core in all {
        roles_become(core, &group, &all, "owner admin member").await;
    }

    // Only who administers the group writes from now on.
    let rules = json!({"send": false, "add": false, "info": false, "pin": false});
    post(
        &b,
        "thread/update",
        json!({"thread_id": group, "about": "Who started it", "rules": rules}),
    )
    .await;
    until("the settings must reach the others", || async {
        let info = info(&c, &group).await;
        info["group"]["about"] == "Who started it" && info["group"]["can_send"] == false
    })
    .await;
    let write = |text: &str| json!({"thread_id": group, "recipients": [], "text": text});
    assert_eq!(try_post(&c, "send", write("silenced")).await.0, 403);
    assert_eq!(
        try_post(
            &c,
            "thread/update",
            json!({"thread_id": group, "title": "Mine"})
        )
        .await
        .0,
        403
    );
    let sent = post(&a, "send", write("from the owner")).await;
    until("the owner still writes", || {
        has(&c, &group, "from the owner")
    })
    .await;

    // An administrator deletes the message of somebody else, for everybody.
    until("the message must arrive", || {
        has(&b, &group, "from the owner")
    })
    .await;
    let message = json!({"message_id": sent["message_id"]});
    assert_eq!(try_post(&c, "delete", message.clone()).await.0, 403);
    post(&b, "delete", message).await;
    until("the message must go", || async {
        !has(&c, &group, "from the owner").await
    })
    .await;

    post(&b, "thread/members", remove(&c)).await;
    for core in all {
        roles_become(core, &group, &all, "owner admin -").await;
    }
    assert_eq!(try_post(&c, "send", write("removed")).await.0, 403);

    // Who has the group leaves it to somebody else.
    post(&a, "thread/leave", json!({"thread_id": group})).await;
    roles_become(&b, &group, &all, "- owner -").await;
}

#[tokio::test]
async fn a_member_who_missed_the_start_learns_the_group() {
    let (a, b, c) = (core(), core(), core());
    let all = [&a, &b, &c];
    let group = create(&a, &[&b, &c]).await;
    for core in all {
        roles_become(core, &group, &all, "owner member member").await;
    }
    // As when the first notice was lost and a message of `b` opened the group.
    let db = rusqlite::Connection::open(c.db_path()).unwrap();
    db.execute_batch("UPDATE chat_groups SET owner_known=0, owner_since_ms=9223372036854775807;")
        .unwrap();
    db.execute("UPDATE chat_members SET role='member', changed_at_ms=0", [])
        .unwrap();
    db.execute(
        "DELETE FROM chat_members WHERE actor_id=?1",
        [a.actor_url()],
    )
    .unwrap();

    // What the unknown member writes waits until `b` tells who they are.
    let body = json!({"thread_id": group, "recipients": [], "text": "do you see me"});
    post(&a, "send", body).await;
    roles_become(&c, &group, &all, "owner member member").await;
    until("the message must show", || has(&c, &group, "do you see me")).await;
}

#[tokio::test]
async fn an_invitation_link_lets_in_until_it_is_replaced() {
    let (a, b, c, d) = (core(), core(), core(), core());
    let all = [&a, &b, &c, &d];
    let group = create(&a, &[&b]).await;
    roles_become(&b, &group, &all, "owner member - -").await;

    let key = |link: &Value| {
        let link = link["link"].as_str().unwrap();
        assert!(link.contains(&*urlencoding::encode(&group)));
        link.rsplit_once("key=").unwrap().1.to_string()
    };
    let first = key(&post(&b, "thread/invite", json!({"thread_id": group})).await);
    let join =
        |by: &TestCore, key: &str| json!({"thread_id": group, "key": key, "by": [by.actor_url()]});
    let answer = post(&c, "thread/join", join(&b, &first)).await;
    assert_eq!(answer["joined"], false);
    for core in [&a, &b, &c] {
        roles_become(core, &group, &all, "owner member member -").await;
    }

    // A member cannot replace the link, the owner can.
    let reset = json!({"thread_id": group, "reset": true});
    assert_eq!(try_post(&b, "thread/invite", reset.clone()).await.0, 403);
    let second = key(&post(&a, "thread/invite", reset).await);
    assert_ne!(first, second);
    post(&d, "thread/join", join(&a, &first)).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(roles(&a, &group, &all).await, "owner member member -");
    post(&d, "thread/join", join(&a, &second)).await;
    for core in all {
        roles_become(core, &group, &all, "owner member member member").await;
    }

    // Who was removed does not come back through the link.
    let remove = json!({"thread_id": group, "remove": [d.actor_url()]});
    post(&a, "thread/members", remove).await;
    roles_become(&d, &group, &all, "owner member member -").await;
    post(&d, "thread/join", join(&a, &second)).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(roles(&a, &group, &all).await, "owner member member -");
}

#[tokio::test]
async fn messages_are_deleted_for_one_account_and_counted_until_read() {
    let (a, b) = (core(), core());
    let mut last = Value::Null;
    for text in ["one", "two", "three"] {
        let body = json!({"recipients": [b.actor_url()], "text": text});
        last = post(&a, "send", body).await;
    }
    let thread = last["thread_id"].as_str().unwrap().to_string();
    until("the messages must arrive", || has(&b, &thread, "three")).await;
    let unread = || async { get(&b, "threads").await["items"][0]["unread"].clone() };
    assert_eq!(unread().await, 3);
    let seen = json!({"thread_id": thread, "message_id": last["message_id"]});
    post(&b, "seen", seen).await;
    assert_eq!(unread().await, 0);

    let body = json!({"message_id": last["message_id"], "for_me": true});
    post(&b, "delete", body).await;
    assert!(!has(&b, &thread, "three").await);
    assert!(has(&b, &thread, "two").await);
    post(&b, "thread/clear", json!({"thread_id": thread})).await;
    assert!(bodies(&b, &thread).await.is_empty());
    assert_eq!(bodies(&a, &thread).await.len(), 3);
}

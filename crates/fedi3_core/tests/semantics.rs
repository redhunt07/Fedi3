/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Regression tests for the H-17 / H-39 / H-44 / H-05 / H-19 semantics fixes.

#![allow(clippy::field_reassign_with_default, clippy::let_unit_value)]

mod common;

use base64::Engine as _;
use common::*;
use fedi3_core::chat::{ChatEnvelope, ChatPayload};
use fedi3_core::social_db::{FollowingStatus, SocialDb};
use reqwest::StatusCode;
use serde_json::{json, Value};

fn test_db(name: &str) -> (fedi3_core::test_support::TempDir, SocialDb) {
    let dir = fedi3_core::test_support::TempDir::new(name);
    let db = SocialDb::open(dir.path().join("fedi3.db")).expect("open test db");
    (dir, db)
}

fn envelope(thread_id: &str, sender: &str, message_id: &str) -> ChatEnvelope {
    ChatEnvelope {
        v: 1,
        thread_id: thread_id.to_string(),
        message_id: message_id.to_string(),
        sender_actor: sender.to_string(),
        sender_device: "dev-test".to_string(),
        sender_peer_id: String::new(),
        created_at_ms: 1_700_000_000_000,
        kem_alg: "kyber768".to_string(),
        kem_ciphertext_b64: String::new(),
        kem_key_id: "identity".to_string(),
        nonce_b64: String::new(),
        ciphertext_b64: String::new(),
        signature_b64: None,
        pq_signature_b64: None,
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn message_payload(text: &str) -> ChatPayload {
    ChatPayload {
        op: "message".to_string(),
        text: Some(text.to_string()),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: None,
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    }
}

#[test]
fn chat_mutations_require_the_original_author_and_receipts_stay_in_the_thread() {
    let (_dir, db) = test_db("chat-mutation-auth");
    let local = "https://local.test/users/alice";
    let bob = "https://remote.test/users/bob";
    let eve = "https://remote.test/users/eve";
    for thread in ["one", "two"] {
        db.create_chat_thread(thread, "group", None).unwrap();
        for member in [local, bob, eve] {
            db.upsert_chat_member(thread, member, "member").unwrap();
        }
    }
    fedi3_core::chat::store_incoming_payload_db(
        &db,
        local,
        &envelope("one", bob, "original"),
        &message_payload("Bob's text"),
    )
    .unwrap();
    for operation in ["edit", "delete"] {
        let mut payload = message_payload("forged");
        payload.op = operation.into();
        payload.message_id = Some("original".into());
        fedi3_core::chat::store_incoming_payload_db(
            &db,
            local,
            &envelope("one", eve, "forged"),
            &payload,
        )
        .unwrap();
        fedi3_core::chat::store_incoming_payload_db(
            &db,
            local,
            &envelope("two", bob, "wrong-thread"),
            &payload,
        )
        .unwrap();
        assert_eq!(
            db.get_chat_message_meta("original").unwrap(),
            Some((bob.into(), false))
        );
        assert!(db
            .get_chat_message_body("original")
            .unwrap()
            .unwrap()
            .contains("Bob's text"));
    }
    let mut receipt = message_payload("");
    receipt.op = "receipt".into();
    receipt.message_id = Some("original".into());
    receipt.status = Some("seen".into());
    fedi3_core::chat::store_incoming_payload_db(
        &db,
        local,
        &envelope("two", eve, "receipt"),
        &receipt,
    )
    .unwrap();
    assert!(!db.chat_message_seen_by_others("original", bob).unwrap());
    let mut edit = message_payload("Bob's revised text");
    edit.op = "edit".into();
    edit.message_id = Some("original".into());
    fedi3_core::chat::store_incoming_payload_db(
        &db,
        local,
        &envelope("one", bob, "legitimate"),
        &edit,
    )
    .unwrap();
    assert!(db
        .get_chat_message_body("original")
        .unwrap()
        .unwrap()
        .contains("revised text"));
}

// ---------------------------------------------------------------------------
// H-17: chat membership on inbound paths.
// ---------------------------------------------------------------------------

#[test]
fn h17_message_from_member_is_stored() {
    let (_dir, db) = test_db("h17-member");
    let local = "http://local.test/users/alice";
    let sender = "http://remote.test/users/bob";
    let thread = "thread-member";
    db.create_chat_thread(thread, "group", None).unwrap();
    db.upsert_chat_member(thread, local, "owner").unwrap();
    db.upsert_chat_member(thread, sender, "member").unwrap();

    let env = envelope(thread, sender, "msg-1");
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &message_payload("hello"))
        .unwrap();

    let page = db.list_chat_messages(thread, 10, None).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].sender_actor, sender);
}

#[test]
fn h17_message_from_non_member_into_existing_thread_is_dropped() {
    let (_dir, db) = test_db("h17-nonmember");
    let local = "http://local.test/users/alice";
    let sender = "http://remote.test/users/bob";
    let thread = "thread-existing";
    db.create_chat_thread(thread, "group", None).unwrap();
    db.upsert_chat_member(thread, local, "owner").unwrap();

    let env = envelope(thread, sender, "msg-2");
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &message_payload("intruder"))
        .unwrap();

    let page = db.list_chat_messages(thread, 10, None).unwrap();
    assert!(page.items.is_empty(), "non-member message must be dropped");
    assert!(db.chat_thread_exists(thread).unwrap());
}

#[test]
fn h17_unknown_thread_message_bootstraps_group_thread() {
    let (_dir, db) = test_db("h17-bootstrap");
    let local = "http://local.test/users/alice";
    let sender = "http://remote.test/users/eve";
    // A valid-looking thread id that is NOT the DM hash of (sender, local): the message
    // bootstraps a group thread instead of being dropped, so a manual-login client can
    // fill its chat list from the relay spool without a pairing snapshot.
    let thread = "urn:fedi3:chat:dm:deadbeef";

    let env = envelope(thread, sender, "msg-3");
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &message_payload("ghost"))
        .unwrap();

    assert!(
        db.chat_thread_exists(thread).unwrap(),
        "an unknown-thread message must bootstrap the thread"
    );
    assert_eq!(
        db.get_chat_thread_kind(thread).unwrap().as_deref(),
        Some("group"),
        "a non-DM thread id bootstraps a group thread"
    );
    let members = db.list_chat_members(thread).unwrap();
    assert!(members
        .iter()
        .any(|(actor, role)| actor == sender && role == "member"));
    assert!(members
        .iter()
        .any(|(actor, role)| actor == local && role == "member"));
    assert_eq!(
        db.list_chat_messages(thread, 10, None).unwrap().items.len(),
        1
    );
}

#[test]
fn h17_legitimate_first_dm_creates_thread_with_both_members() {
    let (_dir, db) = test_db("h17-first-dm");
    let local = "http://local.test/users/alice";
    let sender = "http://remote.test/users/bob";
    let mut members = vec![sender.to_string(), local.to_string()];
    members.sort();
    let thread = fedi3_core::ap::chat_dm_thread_id(&members);

    let env = envelope(&thread, sender, "msg-4");
    fedi3_core::chat::store_incoming_payload_db(
        &db,
        local,
        &env,
        &message_payload("first message"),
    )
    .unwrap();

    assert!(db.chat_thread_exists(&thread).unwrap());
    let mut stored: Vec<String> = db
        .list_chat_members(&thread)
        .unwrap()
        .into_iter()
        .map(|(actor, _role)| actor)
        .collect();
    stored.sort();
    assert_eq!(stored, members);
    assert_eq!(
        db.list_chat_messages(&thread, 10, None)
            .unwrap()
            .items
            .len(),
        1
    );
}

#[test]
fn h17_first_dm_call_invite_creates_thread_and_stores_signal() {
    let (_dir, db) = test_db("h17-first-dm-call");
    let local = "http://local.test/users/alice";
    let sender = "http://remote.test/users/bob";
    let mut members = vec![sender.to_string(), local.to_string()];
    members.sort();
    let thread = fedi3_core::ap::chat_dm_thread_id(&members);

    let mut payload = message_payload("");
    payload.op = "call".into();
    payload.message_id = Some("call-1".into());
    payload.action = Some("invite".into());
    payload.targets = Some(vec![local.to_string()]);
    payload.text = Some(json!({"media": "audio", "data": {"sdp": "offer"}}).to_string());

    let mut env = envelope(&thread, sender, "call-msg-1");
    // Call invites are dropped when the sender's timestamp is stale.
    env.created_at_ms = now_ms();
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &payload).unwrap();

    assert!(
        db.chat_thread_exists(&thread).unwrap(),
        "a call invite on the deterministic DM thread must create it"
    );
    let signals = db.list_chat_call_signals(&thread, local, 0, 50).unwrap();
    assert_eq!(
        signals.len(),
        1,
        "the invite must be stored as a call signal"
    );
    assert_eq!(signals[0].4, "invite");
    assert_eq!(signals[0].1, sender);
}

/// The phone was off while somebody called: it must not ring for a call that is over, but tell
/// of it once. What happened before the device was linked is not news.
#[test]
fn a_late_call_invite_becomes_one_missed_call() {
    let (_dir, db) = test_db("late-call-invite");
    let local = "http://local.test/users/alice";
    let sender = "http://remote.test/users/bob";
    db.create_chat_thread("t", "group", None).unwrap();
    for actor in [local, sender] {
        db.upsert_chat_member("t", actor, "member").unwrap();
    }
    let hour = 3_600_000;
    let receive = |from: &str, call: &str, action: &str, age: i64| {
        let mut payload = message_payload("");
        payload.op = "call".into();
        payload.message_id = Some(call.into());
        payload.action = Some(action.into());
        payload.text = Some(json!({"data": {"media": "video"}}).to_string());
        let mut env = envelope("t", from, "signal");
        env.created_at_ms = now_ms() - age;
        fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &payload).unwrap();
    };
    let signals = || {
        db.list_global_chat_call_signals(local, 0, 0, 50)
            .unwrap()
            .iter()
            .map(|s| format!("{} {}", s["call_id"], s["action"]).replace('"', ""))
            .collect::<Vec<_>>()
    };
    let linked = |at: i64| {
        db.set_local_meta("notification_alert_epoch", &at.to_string())
            .unwrap()
    };
    linked(now_ms());
    receive(sender, "before", "invite", hour);
    assert!(signals().is_empty(), "older than the link of this device");
    linked(now_ms() - 24 * hour);
    receive(sender, "call", "invite", hour);
    receive(sender, "call", "invite", hour - 3_000);
    receive(sender, "old", "invite", 8 * 24 * hour);
    receive(local, "mine", "invite", hour);
    assert_eq!(signals(), ["call missed"]);
    let rows = db.list_global_chat_call_signals(local, 0, 0, 50).unwrap();
    assert_eq!(rows[0]["data"]["media"], "video");
    assert!(rows[0]["data"]["at"].as_i64().unwrap() < now_ms() - hour + 1_000);

    // Another device answered: this one has to know, however late.
    receive(local, "call", "accept", hour);
    assert_eq!(signals(), ["call missed", "call accept"]);
    receive(sender, "rang", "invite", 0);
    receive(sender, "rang", "invite", 2 * 60_000);
    assert_eq!(signals().last().unwrap(), "rang invite");
}

#[test]
fn h40_add_member_system_message_creates_group_thread_on_the_new_member() {
    let (_dir, db) = test_db("h40-group-invite");
    let local = "http://local.test/users/alice";
    let owner = "http://remote.test/users/bob";
    let thread = "urn:fedi3:chat:group-invite-test";

    let mut payload = message_payload("Added: alice");
    payload.op = "system".into();
    payload.action = Some("add_member".into());
    payload.title = Some("Team".into());
    payload.targets = Some(vec![local.to_string()]);
    payload.members = Some(vec![owner.to_string(), local.to_string()]);

    let env = envelope(thread, owner, "sys-msg-1");
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &payload).unwrap();

    assert!(
        db.chat_thread_exists(thread).unwrap(),
        "an add_member system message must introduce an unknown group thread"
    );
    let members = db.list_chat_members(thread).unwrap();
    assert_eq!(members.len(), 2, "the announced members must be stored");
    let page = db.list_chat_threads(10, None).unwrap();
    let created = page
        .items
        .iter()
        .find(|t| t.thread_id == thread)
        .expect("the introduced thread must be listed");
    assert_eq!(created.kind, "group");
    assert_eq!(created.title.as_deref(), Some("Team"));
    assert_eq!(created.last_message_action.as_deref(), Some("add_member"));
}

#[test]
fn the_list_of_chats_follows_the_last_message_and_not_the_last_change_here() {
    let (_dir, db) = test_db("chat-list-order");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let future = now + 24 * 60 * 60 * 1000;
    for (thread, at) in [
        ("urn:chat:old", Some(1_000)),
        ("urn:chat:recent", Some(3_000)),
        ("urn:chat:future", Some(future)),
        ("urn:chat:empty", None),
    ] {
        db.create_chat_thread(thread, "dm", None).unwrap();
        if let Some(at) = at {
            let mut env = envelope(thread, "https://remote.test/users/bob", &format!("m-{at}"));
            env.created_at_ms = at;
            let payload = message_payload("hi");
            let local = "https://local.test/users/alice";
            db.upsert_chat_member(thread, &env.sender_actor, "member")
                .unwrap();
            fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &payload).unwrap();
        }
    }
    // A device that replays old messages, or a reaction, touches a chat at any time.
    db.touch_chat_thread("urn:chat:old").unwrap();
    // The future one counts as of now, later than the empty one.
    std::thread::sleep(std::time::Duration::from_millis(5));

    let ids = |limit, cursor| {
        let page = db.list_chat_threads(limit, cursor).unwrap();
        let ids: Vec<String> = page.items.into_iter().map(|t| t.thread_id).collect();
        (ids, page.next)
    };
    let (all, _) = ids(10, None);
    assert_eq!(
        all,
        [
            "urn:chat:future",
            "urn:chat:empty",
            "urn:chat:recent",
            "urn:chat:old"
        ]
    );
    // The next page starts after the last chat of the one before.
    let (first, next) = ids(3, None);
    assert_eq!(first, all[..3]);
    let (rest, _) = ids(3, next.and_then(|n| n.parse().ok()));
    assert_eq!(rest, ["urn:chat:old"]);
}

#[test]
fn the_list_of_chats_tells_what_a_message_without_text_holds() {
    let (_dir, db) = test_db("chat-list-preview");
    let store = |thread: &str, change: &dyn Fn(&mut ChatPayload)| {
        db.create_chat_thread(thread, "dm", None).unwrap();
        let env = envelope(thread, BOB, &format!("m-{thread}"));
        db.upsert_chat_member(thread, BOB, "member").unwrap();
        let mut payload = message_payload("");
        change(&mut payload);
        fedi3_core::chat::store_incoming_payload_db(&db, ALICE, &env, &payload).unwrap();
        let page = db.list_chat_threads(10, None).unwrap();
        let listed = page.items.into_iter().find(|t| t.thread_id == thread);
        serde_json::to_value(listed.unwrap()).unwrap()
    };

    let gif = store("urn:chat:gif", &|p| {
        p.attachments = serde_json::from_value(json!([{
            "id": "a", "url": "fedi3-secret-address", "mediaType": "image/gif", "name": "x.gif"
        }]))
        .unwrap();
    });
    assert_eq!(
        gif["last_message_attachments"],
        json!([{"mediaType": "image/gif", "name": "x.gif"}]),
        "the list needs the type and the name, not the address"
    );

    let emoji = store("urn:chat:emoji", &|p| {
        p.text = Some(":cat:".into());
        p.emojis =
            serde_json::from_value(json!([{"name": ":cat:", "url": "https://e/c.png"}])).unwrap();
    });
    assert_eq!(emoji["last_message_preview"], ":cat:");
    assert_eq!(emoji["last_message_emojis"][0]["url"], "https://e/c.png");
    assert_eq!(emoji["last_message_deleted"], false);
    assert_eq!(emoji["last_message_sender"], BOB);

    db.mark_chat_message_deleted("m-urn:chat:emoji").unwrap();
    let page = db.list_chat_threads(10, None).unwrap();
    let deleted = page.items.iter().find(|t| t.thread_id == "urn:chat:emoji");
    let deleted = deleted.unwrap();
    assert!(deleted.last_message_deleted);
    assert_eq!(deleted.last_message_preview, None);
    assert!(deleted.last_message_emojis.is_empty());
    assert!(deleted.last_message_ms.is_some(), "it keeps its place");
}

// ---------------------------------------------------------------------------
// Who may change a chat thread.
// ---------------------------------------------------------------------------

const ALICE: &str = "https://local.test/users/alice";
const BOB: &str = "https://remote.test/users/bob";
const CAROL: &str = "https://remote.test/users/carol";
const EVE: &str = "https://remote.test/users/eve";

/// Delivers a system message of `sender` to Alice.
fn system(
    db: &SocialDb,
    thread: &str,
    sender: &str,
    action: &str,
    targets: &[&str],
    members: Option<&[&str]>,
) {
    let mut payload = message_payload(action);
    payload.op = "system".into();
    payload.action = Some(action.into());
    payload.title = (action == "rename").then(|| "Renamed".into());
    payload.targets = Some(targets.iter().map(|v| v.to_string()).collect());
    payload.members = members.map(|list| list.iter().map(|v| v.to_string()).collect());
    let id = format!("{thread}-{sender}-{action}-{}", targets.join(","));
    let env = envelope(thread, sender, &id);
    fedi3_core::chat::store_incoming_payload_db(db, ALICE, &env, &payload).unwrap();
}

fn text(db: &SocialDb, thread: &str, sender: &str, id: &str) {
    let env = envelope(thread, sender, id);
    fedi3_core::chat::store_incoming_payload_db(db, ALICE, &env, &message_payload("hello"))
        .unwrap();
}

#[test]
fn strangers_open_only_a_few_groups_until_the_user_answers() {
    let (_dir, db) = test_db("stranger-groups");
    let invite = |sender: &str, n: usize| {
        let thread = format!("urn:fedi3:chat:{sender}-{n}");
        system(
            &db,
            &thread,
            sender,
            "create_group",
            &[],
            Some(&[sender, ALICE]),
        );
        db.chat_thread_exists(&thread).unwrap()
    };
    assert!((0..3).all(|n| invite(EVE, n)));
    assert!(!invite(EVE, 3));
    // Nor by writing in a group that this device does not know.
    text(&db, "urn:fedi3:chat:other", EVE, "eve-text");
    assert!(!db.chat_thread_exists("urn:fedi3:chat:other").unwrap());

    // The groups that exist keep working, and one more fits after an answer.
    let first = format!("urn:fedi3:chat:{EVE}-0");
    text(&db, &first, EVE, "eve-in-group");
    assert!(db.get_chat_message_meta("eve-in-group").unwrap().is_some());
    text(&db, &first, ALICE, "alice-answers");
    assert!(invite(EVE, 4));
    assert!(!invite(EVE, 5));

    // People the user follows or wrote to directly have no limit.
    db.set_following(BOB, FollowingStatus::Accepted).unwrap();
    assert!((0..6).all(|n| invite(BOB, n)));
    let direct = dm_id(CAROL);
    text(&db, &direct, CAROL, "carol-writes");
    assert!((0..3).all(|n| invite(CAROL, n)));
    assert!(!invite(CAROL, 3));
    text(&db, &direct, ALICE, "alice-writes");
    assert!((3..7).all(|n| invite(CAROL, n)));
}

#[test]
fn strangers_together_cannot_fill_the_list_of_chats() {
    let (_dir, db) = test_db("stranger-groups-total");
    let opened = (0..60)
        .filter(|n| {
            let sender = format!("https://remote.test/users/s{n}");
            let thread = format!("urn:fedi3:chat:group-{n}");
            text(&db, &thread, &sender, &format!("text-{n}"));
            db.chat_thread_exists(&thread).unwrap()
        })
        .count();
    assert_eq!(opened, 50);
}

fn member_ids(db: &SocialDb, thread: &str) -> Vec<String> {
    let mut ids: Vec<String> = db
        .list_chat_members(thread)
        .unwrap()
        .into_iter()
        .map(|(actor, _)| actor)
        .collect();
    ids.sort();
    ids
}

fn dm_id(peer: &str) -> String {
    let mut pair = vec![ALICE.to_string(), peer.to_string()];
    pair.sort();
    fedi3_core::ap::chat_dm_thread_id(&pair)
}

#[test]
fn direct_chat_keeps_its_two_members_and_its_history() {
    let (_dir, db) = test_db("dm-fixed");
    let dm = dm_id(BOB);
    text(&db, &dm, BOB, "m1");
    system(
        &db,
        &dm,
        BOB,
        "add_member",
        &[EVE],
        Some(&[ALICE, BOB, EVE]),
    );
    system(&db, &dm, BOB, "remove_member", &[ALICE], Some(&[BOB]));
    system(&db, &dm, BOB, "rename", &[], None);
    system(&db, &dm, BOB, "leave", &[], None);
    system(&db, &dm, BOB, "delete_thread", &[], None);
    assert_eq!(member_ids(&db, &dm), [ALICE, BOB]);
    assert_eq!(db.get_chat_thread_title(&dm).unwrap(), None);
    assert!(db.get_chat_message_body("m1").unwrap().is_some());
    // The other device of this account still deletes it.
    system(&db, &dm, ALICE, "delete_thread", &[], None);
    assert!(!db.chat_thread_exists(&dm).unwrap());
}

#[test]
fn nobody_can_prepare_the_direct_chat_of_two_other_people() {
    let (_dir, db) = test_db("dm-prepared");
    let dm = dm_id(BOB);
    system(&db, &dm, EVE, "create_group", &[], Some(&[ALICE, BOB, EVE]));
    assert!(!db.chat_thread_exists(&dm).unwrap());
    text(&db, &dm, EVE, "from-eve");
    text(&db, &dm, BOB, "from-bob");
    assert_eq!(member_ids(&db, &dm), [ALICE, BOB]);
    assert_eq!(db.get_chat_thread_kind(&dm).unwrap().as_deref(), Some("dm"));
    assert!(db.get_chat_message_body("from-bob").unwrap().is_some());
}

#[test]
fn group_is_deleted_only_by_its_creator() {
    let (_dir, db) = test_db("group-delete");
    let group = "urn:fedi3:chat:team";
    system(
        &db,
        group,
        BOB,
        "create_group",
        &[],
        Some(&[ALICE, BOB, EVE]),
    );
    text(&db, group, BOB, "m1");
    // A second announcement does not make its sender the creator.
    system(&db, group, EVE, "create_group", &[], Some(&[ALICE, EVE]));
    system(&db, group, EVE, "delete_thread", &[], None);
    assert!(db.get_chat_message_body("m1").unwrap().is_some());
    assert_eq!(member_ids(&db, group), [ALICE, BOB, EVE]);
    system(&db, group, BOB, "delete_thread", &[], None);
    assert!(!db.chat_thread_exists(group).unwrap());
}

#[test]
fn group_members_can_invite_and_leave_but_only_the_creator_removes() {
    let (_dir, db) = test_db("group-members");
    let group = "urn:fedi3:chat:team";
    system(
        &db,
        group,
        BOB,
        "create_group",
        &[],
        Some(&[ALICE, BOB, EVE]),
    );
    // The announced list cannot drop anybody, and the notice names who was added.
    system(&db, group, EVE, "add_member", &[], Some(&[CAROL, EVE]));
    assert_eq!(member_ids(&db, group), [ALICE, BOB, CAROL, EVE]);
    let notice = db
        .get_chat_message_body(&format!("{group}-{EVE}-add_member-"))
        .unwrap()
        .unwrap();
    assert!(notice.contains(&format!("Added: {CAROL}")), "{notice}");
    system(&db, group, EVE, "remove_member", &[BOB], Some(&[EVE]));
    assert_eq!(member_ids(&db, group), [ALICE, BOB, CAROL, EVE]);
    system(&db, group, EVE, "rename", &[], None);
    assert_eq!(
        db.get_chat_thread_title(group).unwrap().as_deref(),
        Some("Renamed")
    );
    system(&db, group, BOB, "remove_member", &[EVE], None);
    assert_eq!(member_ids(&db, group), [ALICE, BOB, CAROL]);
    system(&db, group, CAROL, "leave", &[], None);
    assert_eq!(member_ids(&db, group), [ALICE, BOB]);
}

#[test]
fn group_without_a_known_creator_keeps_its_history() {
    let (_dir, db) = test_db("group-unknown-creator");
    let group = "urn:fedi3:chat:old";
    text(&db, group, BOB, "m1");
    system(&db, group, BOB, "add_member", &[EVE], None);
    system(&db, group, EVE, "delete_thread", &[], None);
    assert!(db.get_chat_message_body("m1").unwrap().is_some());
    // Nobody could remove people otherwise.
    system(&db, group, BOB, "remove_member", &[EVE], None);
    assert_eq!(member_ids(&db, group), [ALICE, BOB]);
}

// ---------------------------------------------------------------------------
// H-39: outbox visibility.
// ---------------------------------------------------------------------------

fn create_note_activity(actor: &str, id: &str, to: Value, cc: Value) -> Value {
    json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": id,
        "type": "Create",
        "actor": actor,
        "to": to,
        "cc": cc,
        "object": {
            "id": format!("{id}/object"),
            "type": "Note",
            "attributedTo": actor,
            "content": "test",
            "to": to,
            "cc": cc,
        }
    })
}

#[test]
fn h39_direct_message_is_never_in_outbox() {
    let (_dir, db) = test_db("h39-dm");
    let dm = create_note_activity(
        "http://local.test/users/alice",
        "http://local.test/activities/dm",
        json!(["http://remote.test/users/bob"]),
        json!([]),
    );
    db.store_outbox("dm", serde_json::to_vec(&dm).unwrap())
        .unwrap();

    let anonymous = db.list_outbox_visible(10, None, None, false).unwrap();
    assert_eq!(anonymous.total, 0);
    assert!(anonymous.items.is_empty());

    let follower = db
        .list_outbox_visible(10, None, Some("http://remote.test/users/bob"), true)
        .unwrap();
    assert!(follower.items.is_empty(), "direct is never in the outbox");
}

#[test]
fn h39_followers_only_visibility_requires_a_follower() {
    let (_dir, db) = test_db("h39-followers");
    let followers_url = "http://local.test/users/alice/followers";
    let followers = create_note_activity(
        "http://local.test/users/alice",
        "http://local.test/activities/followers",
        json!([followers_url]),
        json!([]),
    );
    db.store_outbox("followers", serde_json::to_vec(&followers).unwrap())
        .unwrap();

    let anonymous = db.list_outbox_visible(10, None, None, false).unwrap();
    assert_eq!(anonymous.total, 0, "anonymous must not see followers-only");

    let non_follower = db
        .list_outbox_visible(10, None, Some("http://remote.test/users/bob"), false)
        .unwrap();
    assert_eq!(non_follower.total, 0, "non-follower must not see it");

    let follower = db
        .list_outbox_visible(10, None, Some("http://remote.test/users/bob"), true)
        .unwrap();
    assert_eq!(follower.total, 1, "follower must see followers-only");
    assert_eq!(follower.items.len(), 1);
}

#[test]
fn h39_public_and_unlisted_are_always_visible() {
    let (_dir, db) = test_db("h39-public");
    let public = create_note_activity(
        "http://local.test/users/alice",
        "http://local.test/activities/public",
        json!(["https://www.w3.org/ns/activitystreams#Public"]),
        json!(["http://local.test/users/alice/followers"]),
    );
    let unlisted = create_note_activity(
        "http://local.test/users/alice",
        "http://local.test/activities/unlisted",
        json!(["http://local.test/users/alice/followers"]),
        json!(["https://www.w3.org/ns/activitystreams#Public"]),
    );
    db.store_outbox("public", serde_json::to_vec(&public).unwrap())
        .unwrap();
    db.store_outbox("unlisted", serde_json::to_vec(&unlisted).unwrap())
        .unwrap();

    let anonymous = db.list_outbox_visible(10, None, None, false).unwrap();
    assert_eq!(anonymous.total, 2);
    assert_eq!(anonymous.items.len(), 2);
}

#[test]
fn h39_legacy_null_visibility_rows_are_treated_as_public() {
    let (dir, _db) = test_db("h39-legacy");
    {
        let conn = rusqlite::Connection::open(dir.path().join("fedi3.db")).unwrap();
        conn.execute(
            "INSERT INTO outbox_items(id, created_at_ms, activity_json) VALUES (?1, ?2, ?3)",
            rusqlite::params![
                "legacy",
                1i64,
                br#"{"id":"legacy","type":"Announce","actor":"http://local.test/users/alice"}"#
                    .to_vec()
            ],
        )
        .unwrap();
    }
    let db = SocialDb::open(dir.path().join("fedi3.db")).unwrap();
    let anonymous = db.list_outbox_visible(10, None, None, false).unwrap();
    assert_eq!(anonymous.total, 1);
}

#[tokio::test]
async fn h39_outbox_endpoint_hides_dm_from_anonymous_view() {
    let core = TestCore::new().unwrap();
    let dm = create_note_activity(
        &core.actor_url(),
        "http://local.test/activities/http-dm",
        json!(["http://remote.test/users/bob"]),
        json!([]),
    );
    let public = create_note_activity(
        &core.actor_url(),
        "http://local.test/activities/http-public",
        json!(["https://www.w3.org/ns/activitystreams#Public"]),
        json!([]),
    );
    assert_eq!(
        core.post_internal(&format!("/users/{}/outbox", core.username), &json_body(&dm))
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    assert_eq!(
        core.post_internal(
            &format!("/users/{}/outbox", core.username),
            &json_body(&public)
        )
        .await
        .status(),
        StatusCode::ACCEPTED
    );

    let resp = TestCore::client()
        .get(core.url(&format!("/users/{}/outbox?page=true", core.username)))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let v: Value = serde_json::from_str(&resp.text().await.unwrap()).unwrap();
    let ids: Vec<&str> = v["orderedItems"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(ids.contains(&"http://local.test/activities/http-public"));
    assert!(!ids.contains(&"http://local.test/activities/http-dm"));
}

#[tokio::test]
async fn h39_signed_follower_sees_followers_only_in_outbox() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    {
        let conn = rusqlite::Connection::open(core.db_path()).unwrap();
        conn.execute(
            "INSERT INTO followers(actor_id, created_at_ms) VALUES (?1, ?2)",
            rusqlite::params![mock.actor_url, 1i64],
        )
        .unwrap();
    }
    let followers_url = format!("{}/users/{}/followers", core.base_url, core.username);
    let followers_only = create_note_activity(
        &core.actor_url(),
        "http://local.test/activities/http-followers",
        json!([followers_url]),
        json!([]),
    );
    assert_eq!(
        core.post_internal(
            &format!("/users/{}/outbox", core.username),
            &json_body(&followers_only)
        )
        .await
        .status(),
        StatusCode::ACCEPTED
    );

    let outbox = core.url(&format!("/users/{}/outbox?page=true", core.username));
    let anonymous: Value = serde_json::from_str(
        &TestCore::client()
            .get(&outbox)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(anonymous["orderedItems"].as_array().unwrap().is_empty());

    let signed: Value = serde_json::from_str(
        &signer
            .signed_get(&outbox)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(signed["orderedItems"].as_array().unwrap().len(), 1);
}

// ---------------------------------------------------------------------------
// H-44: locked accounts (manuallyApprovesFollowers).
// ---------------------------------------------------------------------------

fn follow_activity(mock: &MockActorServer, core: &TestCore, suffix: &str) -> Value {
    json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/activities/{suffix}", mock.actor_url),
        "type": "Follow",
        "actor": mock.actor_url,
        "object": core.actor_url(),
    })
}

#[tokio::test]
async fn h44_locked_account_follow_is_pending_without_accept() {
    let core = TestCore::with_config(|cfg| cfg.manually_approves_followers = Some(true)).unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let follow = follow_activity(&mock, &core, "follow-locked");
    let resp = core.post_inbox_signed(&signer, &json_body(&follow)).await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);

    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM follow_requests WHERE actor_id=?1 AND state='pending'",
            &[&mock.actor_url],
        ),
        1
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM followers WHERE actor_id=?1",
            &[&mock.actor_url],
        ),
        0,
        "locked account must not add the follower before approval"
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM outbox_items WHERE CAST(activity_json AS TEXT) LIKE '%\"type\":\"Accept\"%'",
            &[],
        ),
        0,
        "locked account must not send Accept before approval"
    );

    let list: Value = serde_json::from_str(
        &core
            .get("/_fedi3/follow_requests")
            .await
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    let items = list.as_array().expect("JSON array");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["actor"], mock.actor_url);
    assert_eq!(items[0]["state"], "pending");
}

#[tokio::test]
async fn h44_approve_adds_follower_and_sends_accept() {
    let core = TestCore::with_config(|cfg| cfg.manually_approves_followers = Some(true)).unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let follow = follow_activity(&mock, &core, "follow-approve");
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&follow))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    let status_path = format!(
        "/_fedi3/social/status?actor={}",
        urlencoding::encode(&mock.actor_url)
    );
    let status = core.get(&status_path).await.text().await.unwrap();
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["follows_you"], false);

    let path = format!(
        "/_fedi3/follow_requests/{}/approve",
        urlencoding::encode(&mock.actor_url)
    );
    let resp = core.post_internal(&path, b"").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_str(&resp.text().await.unwrap()).unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["accept"]["type"], "Accept");
    assert_eq!(body["accept"]["object"]["type"], "Follow");
    assert_eq!(body["accept"]["object"]["actor"], mock.actor_url);

    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM followers WHERE actor_id=?1",
            &[&mock.actor_url],
        ),
        1
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM follow_requests WHERE actor_id=?1",
            &[&mock.actor_url],
        ),
        0
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM outbox_items WHERE CAST(activity_json AS TEXT) LIKE '%\"type\":\"Accept\"%'",
            &[],
        ),
        1
    );

    let status = core.get(&status_path).await.text().await.unwrap();
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["follows_you"], true);
    assert_eq!(status["status"], "none");
}

#[tokio::test]
async fn h44_reject_sends_reject_and_keeps_actor_out() {
    let core = TestCore::with_config(|cfg| cfg.manually_approves_followers = Some(true)).unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let follow = follow_activity(&mock, &core, "follow-reject");
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&follow))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    let path = format!(
        "/_fedi3/follow_requests/{}/reject",
        urlencoding::encode(&mock.actor_url)
    );
    let resp = core.post_internal(&path, b"").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_str(&resp.text().await.unwrap()).unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["reject"]["type"], "Reject");
    assert_eq!(body["reject"]["object"]["type"], "Follow");

    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM followers WHERE actor_id=?1",
            &[&mock.actor_url],
        ),
        0
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM follow_requests WHERE actor_id=?1",
            &[&mock.actor_url],
        ),
        0
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM outbox_items WHERE CAST(activity_json AS TEXT) LIKE '%\"type\":\"Reject\"%'",
            &[],
        ),
        1
    );
}

#[tokio::test]
async fn h44_unlocked_account_still_accepts_immediately() {
    let core = TestCore::new().unwrap();
    let mock = MockActorServer::new("bob").await.unwrap();
    let signer = Signer::new(mock.key_id.clone());
    let follow = follow_activity(&mock, &core, "follow-unlocked");
    assert_eq!(
        core.post_inbox_signed(&signer, &json_body(&follow))
            .await
            .status(),
        StatusCode::ACCEPTED
    );

    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM followers WHERE actor_id=?1",
            &[&mock.actor_url],
        ),
        1
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM follow_requests WHERE actor_id=?1",
            &[&mock.actor_url],
        ),
        0
    );
    assert_eq!(
        sqlite_count(
            &core.db_path(),
            "SELECT COUNT(*) FROM outbox_items WHERE CAST(activity_json AS TEXT) LIKE '%\"type\":\"Accept\"%'",
            &[],
        ),
        1
    );
}

// ---------------------------------------------------------------------------
// H-05: media decode limits.
// ---------------------------------------------------------------------------

fn pixel_png() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
        .unwrap()
}

async fn upload_media(
    core: &TestCore,
    filename: &str,
    content_type: &str,
    bytes: Vec<u8>,
) -> reqwest::Response {
    TestCore::client()
        .post(core.url(&format!("/users/{}/media", core.username)))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .header("X-Filename", filename)
        .header("Content-Type", content_type)
        .body(bytes)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn h05_oversize_body_is_rejected_before_buffering() {
    let core = TestCore::new().unwrap();
    let big = vec![0u8; 2 * 1024 * 1024];
    let resp = upload_media(&core, "big.png", "image/png", big).await;
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn h05_non_image_bytes_are_rejected() {
    let core = TestCore::new().unwrap();
    let resp = upload_media(&core, "fake.png", "image/png", b"not an image".to_vec()).await;
    assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[tokio::test]
async fn h05_oversized_dimensions_are_rejected() {
    let core = TestCore::new().unwrap();
    let img = image::RgbImage::from_pixel(9000, 1, image::Rgb([255u8, 0, 0]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    assert!(png.len() < 1024 * 1024, "test image must fit the body cap");
    let resp = upload_media(&core, "wide.png", "image/png", png).await;
    assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[tokio::test]
async fn h05_valid_small_image_is_accepted() {
    let core = TestCore::new().unwrap();
    let resp = upload_media(&core, "pixel.png", "image/png", pixel_png()).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let v: Value = serde_json::from_str(&resp.text().await.unwrap()).unwrap();
    assert_eq!(v["width"], 1);
    assert_eq!(v["height"], 1);
}

#[tokio::test]
async fn photos_are_smaller_at_standard_quality() {
    let core = TestCore::new().unwrap();
    let img = image::RgbImage::from_fn(2600, 260, |x, y| image::Rgb([x as u8, y as u8, 128]));
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100)
        .encode_image(&img)
        .unwrap();
    for (quality, width) in [("standard", 2048), ("high", 2600)] {
        for path in [
            format!("/users/{}/media", core.username),
            "/_fedi3/chat/media".to_string(),
        ] {
            let resp = TestCore::client()
                .post(core.url(&path))
                .header("X-Fedi3-Internal", INTERNAL_TOKEN)
                .header("X-Filename", "photo.jpg")
                .header("X-Fedi3-Quality", quality)
                .body(jpeg.clone())
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::CREATED);
            let v: Value = serde_json::from_str(&resp.text().await.unwrap()).unwrap();
            assert_eq!(v["width"], width, "{quality} {path}");
        }
    }
}

#[tokio::test]
async fn h05_multi_pixel_image_gets_a_blurhash_preview() {
    // Regression: the blurhash encoder requires RGBA bytes. Passing RGB bytes
    // made it index past the buffer and panic for any image larger than 2 px.
    let core = TestCore::new().unwrap();
    let img = image::RgbImage::from_fn(4, 4, |x, y| {
        image::Rgb([(x * 60) as u8, (y * 60) as u8, 128])
    });
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let resp = upload_media(&core, "grid.png", "image/png", png).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let v: Value = serde_json::from_str(&resp.text().await.unwrap()).unwrap();
    assert_eq!(v["width"], 4);
    assert_eq!(v["height"], 4);
    let blurhash = v["blurhash"].as_str().unwrap_or_default();
    assert!(
        !blurhash.is_empty(),
        "a multi-pixel image must get a blurhash preview"
    );
}

#[tokio::test]
async fn h05_image_upload_exposes_a_derived_preview() {
    let core = TestCore::new().unwrap();
    let resp = upload_media(&core, "pixel.png", "image/png", pixel_png()).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let v: Value = serde_json::from_str(&resp.text().await.unwrap()).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    let thumb = TestCore::client()
        .get(core.url(&format!("/users/{}/media/{}?thumb=1", core.username, id)))
        .send()
        .await
        .unwrap();
    assert_eq!(thumb.status(), StatusCode::OK);
    let content_type = thumb
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    assert!(content_type == "image/webp" || content_type == "image/jpeg");
    let bytes = thumb.bytes().await.unwrap();
    assert!(bytes.starts_with(b"RIFF") || bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
}

fn pixel_jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_pixel(8, 8, image::Rgb([40u8, 120, 200]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut out),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    out
}

fn fake_mp4() -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&24u32.to_be_bytes());
    v.extend_from_slice(b"ftypmp42");
    v.extend_from_slice(&0u32.to_be_bytes());
    v.extend_from_slice(b"mp42isom");
    v
}

#[tokio::test]
async fn video_poster_is_stored_and_served_as_preview() {
    let core = TestCore::new().unwrap();
    let upload = upload_media(&core, "clip.mp4", "video/mp4", fake_mp4()).await;
    assert_eq!(upload.status(), StatusCode::CREATED);
    let media: Value = upload.json().await.unwrap();
    let id = media["id"].as_str().unwrap().to_string();
    assert!(id.ends_with(".mp4"));

    let missing = TestCore::client()
        .get(core.url(&format!("/users/{}/media/{}?thumb=1", core.username, id)))
        .send()
        .await
        .unwrap();
    assert_eq!(
        missing.status(),
        StatusCode::NOT_FOUND,
        "a video without a poster must not stream the whole file for ?thumb=1"
    );

    let poster = pixel_jpeg();
    let stored = TestCore::client()
        .post(core.url(&format!("/users/{}/media/{}/poster", core.username, id)))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .header("Content-Type", "image/jpeg")
        .body(poster.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(stored.status(), StatusCode::CREATED);

    let invalid = TestCore::client()
        .post(core.url(&format!("/users/{}/media/{}/poster", core.username, id)))
        .header("X-Fedi3-Internal", INTERNAL_TOKEN)
        .header("Content-Type", "image/jpeg")
        .body("not an image")
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let thumb = TestCore::client()
        .get(core.url(&format!("/users/{}/media/{}?thumb=1", core.username, id)))
        .send()
        .await
        .unwrap();
    assert_eq!(thumb.status(), StatusCode::OK);
    assert_eq!(
        thumb
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .unwrap_or_default(),
        "image/jpeg"
    );
    assert_eq!(thumb.bytes().await.unwrap(), poster);
}

#[tokio::test]
async fn media_only_reply_keeps_parent_and_uploaded_attachment_in_outbox() {
    let core = TestCore::new().unwrap();
    let upload = upload_media(&core, "reply.png", "image/png", pixel_png()).await;
    assert_eq!(upload.status(), StatusCode::CREATED);
    let media: Value = upload.json().await.unwrap();
    let parent = format!("{}/notes/parent", core.base_url);
    let activity = json!({
        "type": "Create", "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "object": {"type": "Note", "content": "", "inReplyTo": parent,
                   "attachment": [media["id"]]}
    });
    let path = format!("/users/{}/outbox", core.username);
    let response = core.post_internal(&path, &json_body(&activity)).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let outbox: Value = core
        .get(&format!("{path}?page=true"))
        .await
        .json()
        .await
        .unwrap();
    let reply = outbox["orderedItems"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["object"]["inReplyTo"] == parent)
        .unwrap();
    assert_eq!(reply["object"]["content"], "");
    assert_eq!(reply["object"]["attachment"][0]["url"], media["url"]);
}

#[tokio::test]
async fn media_captions_are_published_as_attachment_names_in_order() {
    let core = TestCore::new().unwrap();
    let mut media = Vec::new();
    for name in ["one.png", "two.png", "three.png"] {
        let upload = upload_media(&core, name, "image/png", pixel_png()).await;
        assert_eq!(upload.status(), StatusCode::CREATED);
        media.push(upload.json::<Value>().await.unwrap());
    }
    let activity = json!({
        "type": "Create", "actor": core.actor_url(),
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "object": {"type": "Note", "content": "<p>captions</p>", "attachment": [
            {"fedi3MediaId": media[0]["id"], "name": "  Il lago all'alba  "},
            media[1]["id"],
            {"fedi3MediaId": media[2]["id"], "name": "è".repeat(2000)},
            {"fedi3MediaId": "missing", "name": "dropped"},
        ]}
    });
    let path = format!("/users/{}/outbox", core.username);
    let response = core.post_internal(&path, &json_body(&activity)).await;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let outbox: Value = core
        .get(&format!("{path}?page=true"))
        .await
        .json()
        .await
        .unwrap();
    let note = outbox["orderedItems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| &item["object"])
        .find(|object| object["content"] == "<p>captions</p>")
        .unwrap();
    let files = note["attachment"].as_array().unwrap();
    assert_eq!(files.len(), 3);
    for (file, uploaded) in files.iter().zip(&media) {
        assert_eq!(file["type"], "Image");
        assert_eq!(file["url"], uploaded["url"]);
        assert!(file.get("fedi3MediaId").is_none());
    }
    assert_eq!(files[0]["name"], "Il lago all'alba");
    assert!(files[1].get("name").is_none());
    assert_eq!(files[2]["name"].as_str().unwrap().chars().count(), 1500);
}

// ---------------------------------------------------------------------------
// H-19: SQLite file permissions.
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[tokio::test]
async fn h19_sqlite_db_file_is_0600() {
    use std::os::unix::fs::PermissionsExt as _;

    let core = TestCore::new().unwrap();
    let mode = std::fs::metadata(core.db_path())
        .expect("db metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "fedi3.db must be owner-only");

    for suffix in ["-wal", "-shm"] {
        let path = std::path::PathBuf::from(format!("{}{suffix}", core.db_path().display()));
        if path.exists() {
            let mode = std::fs::metadata(&path)
                .expect("journal metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "{suffix} must be owner-only");
        }
    }
}

#[test]
fn chat_receipt_status_never_regresses_when_transport_finishes_late() {
    let (_dir, db) = test_db("chat-status-order");
    let actor = "https://remote.test/users/bob";
    for status in [
        "queued",
        "sent",
        "delivered",
        "sent",
        "queued",
        "seen",
        "delivered",
    ] {
        db.upsert_chat_message_status("m1", actor, status).unwrap();
    }
    let statuses = db.list_chat_message_statuses(&["m1".to_string()]).unwrap();
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].2, "seen");
    db.upsert_chat_message_status("m2", actor, "delivered")
        .unwrap();
    db.upsert_chat_message_status("m2", actor, "sent").unwrap();
    let statuses = db.list_chat_message_statuses(&["m2".to_string()]).unwrap();
    assert_eq!(statuses[0].2, "delivered");
}

#[test]
fn call_signaling_requires_existing_thread_and_member_and_unwraps_data() {
    let (_dir, db) = test_db("call-membership");
    let local = "https://local.test/users/alice";
    let sender = "https://remote.test/users/bob";
    let mut payload = message_payload("");
    payload.op = "call".into();
    payload.action = Some("offer".into());
    payload.message_id = Some("call1".into());
    payload.targets = Some(vec![local.into()]);
    payload.text = Some(json!({"data": {"sdp": "test-sdp", "type": "offer"}}).to_string());
    let mut env = envelope("thread", sender, "signal1");
    // Call signals are dropped when the sender's timestamp is stale.
    env.created_at_ms = now_ms();
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &payload).unwrap();
    assert!(!db.chat_thread_exists("thread").unwrap());
    assert!(db
        .list_chat_call_signals("thread", local, 0, 10)
        .unwrap()
        .is_empty());
    db.create_chat_thread("thread", "dm", None).unwrap();
    db.upsert_chat_member("thread", local, "owner").unwrap();
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &payload).unwrap();
    assert!(db
        .list_chat_call_signals("thread", local, 0, 10)
        .unwrap()
        .is_empty());
    db.upsert_chat_member("thread", sender, "member").unwrap();
    fedi3_core::chat::store_incoming_payload_db(&db, local, &env, &payload).unwrap();
    let signals = db.list_chat_call_signals("thread", local, 0, 10).unwrap();
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].3, "call1");
    let data: Value = serde_json::from_str(&signals[0].5).unwrap();
    assert_eq!(data["sdp"], "test-sdp");
}

/// More is read than fits in a page, because not everything received is a notification:
/// what did not fit must open the next page.
#[tokio::test]
async fn notifications_are_all_there_when_scrolling_back() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    for i in 1..=10 {
        let follow = serde_json::json!({
            "id": format!("https://remote.example/follow/{i}"), "type": "Follow",
            "actor": format!("https://remote.example/users/{i}"), "object": core.actor_url(),
        });
        db.store_inbox_activity_at(
            follow["id"].as_str().unwrap(),
            i,
            follow["actor"].as_str(),
            Some("Follow"),
            json_body(&follow),
        )
        .unwrap();
    }
    let (mut seen, mut cursor) = (Vec::new(), String::new());
    while seen.len() < 10 {
        let page: serde_json::Value = core
            .get(&format!("/_fedi3/notifications?limit=2{cursor}"))
            .await
            .json()
            .await
            .unwrap();
        let items = page["items"].as_array().unwrap();
        assert!(!items.is_empty(), "stopped after {seen:?}");
        seen.extend(items.iter().map(|item| item["ts"].as_i64().unwrap()));
        cursor = format!("&cursor={}", page["next"].as_str().unwrap_or_default());
    }
    assert_eq!(seen, (1..=10).rev().collect::<Vec<_>>());
}

/// A busy feed must not hide who followed, answered or mentioned the account.
#[tokio::test]
async fn notifications_are_found_under_the_posts_of_the_feed() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    let me = core.actor_url();
    let store = |ts: i64, activity: Value| {
        db.store_inbox_activity_at(
            activity["id"].as_str().unwrap(),
            ts,
            activity["actor"].as_str(),
            activity["type"].as_str(),
            json_body(&activity),
        )
        .unwrap();
    };
    let post = |id: String, extra: Value| {
        let mut object = serde_json::json!({
            "id": format!("https://remote.example/notes/{id}"), "type": "Note",
            "attributedTo": "https://remote.example/users/bob", "content": "x",
        });
        object
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::json!({
            "id": format!("https://remote.example/a/{id}"), "type": "Create",
            "actor": "https://remote.example/users/bob", "object": object,
        })
    };
    store(
        1,
        serde_json::json!({
            "id": "https://remote.example/follow", "type": "Follow",
            "actor": "https://remote.example/users/bob", "object": me,
        }),
    );
    store(
        2,
        post(
            "mention".into(),
            serde_json::json!({"tag": [{"type": "Mention", "href": me}]}),
        ),
    );
    for i in 0..300 {
        store(10 + i, post(format!("post{i}"), serde_json::json!({})));
    }
    // More answers between other people than one read holds.
    for i in 0..300 {
        let reply = serde_json::json!({"inReplyTo": "https://remote.example/notes/0"});
        store(1000 + i, post(format!("reply{i}"), reply));
    }
    let page: Value = core
        .get("/_fedi3/notifications?limit=50")
        .await
        .json()
        .await
        .unwrap();
    let seen: Vec<_> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["ts"].as_i64().unwrap())
        .collect();
    assert_eq!(seen, [2, 1], "{page}");
}

/// Addresses carry accents and emoji as percent-encoded UTF-8.
#[tokio::test]
async fn searches_accept_accents_and_emoji() {
    let core = TestCore::new().unwrap();
    let db = SocialDb::open(core.db_path()).unwrap();
    let id = "https://remote.example/notes/1";
    let note = serde_json::json!({"id": id, "type": "Note", "attributedTo": "https://remote.example/users/bob", "to": "as:Public", "content": "<p>Caff\u{e8} \u{2764}</p>"});
    db.upsert_object(id, serde_json::to_vec(&note).unwrap())
        .unwrap();
    for q in ["caff%C3%A8", "CAFF%C3%88+%E2%9D%A4"] {
        let found: Value = core
            .get(&format!("/_fedi3/search/notes?source=local&q={q}"))
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(found["items"][0]["object"]["id"], id, "{q}: {found}");
    }
}

/// The address of a post finds it, also from its web page, but only its own server
/// can say what is in it.
#[tokio::test]
async fn searches_find_a_post_by_its_address() {
    let core = TestCore::new().unwrap();
    let origin = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin_url = format!("http://{}", origin.local_addr().unwrap());
    let other_url = format!("http://{}", other.local_addr().unwrap());
    let author = format!("{origin_url}/accounts/bob");
    let video = serde_json::json!({
        "id": format!("{origin_url}/videos/1"),
        "type": "Video",
        "name": "The real one",
        "attributedTo": [
            {"type": "Group", "id": format!("{origin_url}/channels/films")},
            {"type": "Person", "id": author},
        ],
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
    });
    let mut forged = video.clone();
    forged["name"] = "A forged one".into();
    let account = serde_json::json!({"id": author, "type": "Person"});
    let serve = |listener, pages: Vec<(&'static str, Value)>| {
        let mut app = axum::Router::new();
        for (path, page) in pages {
            app = app.route(
                path,
                axum::routing::get(move || async move { axum::Json(page) }),
            );
        }
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() })
    };
    let servers = [
        serve(
            origin,
            vec![
                ("/videos/1", video.clone()),
                ("/w/1", video.clone()),
                ("/accounts/bob", account),
            ],
        ),
        serve(other, vec![("/copy", forged)]),
    ];
    let search = |address: String| {
        let core = &core;
        async move {
            let found: Value = core
                .get(&format!("/_fedi3/search/notes?source=local&q={address}"))
                .await
                .json()
                .await
                .unwrap();
            found
        }
    };

    for address in [format!("{other_url}/copy"), format!("{origin_url}/w/1")] {
        let found = search(address.clone()).await;
        assert_eq!(
            found["items"].as_array().unwrap().len(),
            1,
            "{address}: {found}"
        );
        assert_eq!(found["items"][0]["object"]["id"], video["id"]);
        assert_eq!(found["items"][0]["object"]["name"], "The real one");
        assert_eq!(found["items"][0]["actor"], author);
    }
    for address in [author.clone(), format!("{origin_url}/missing")] {
        let found = search(address).await;
        assert_eq!(found["items"], serde_json::json!([]), "{found}");
    }

    // Found once, it is there without its server.
    for server in servers {
        server.abort();
    }
    let found = search(video["id"].as_str().unwrap().to_string()).await;
    assert_eq!(found["items"][0]["object"]["name"], "The real one");
}

#[test]
fn leaving_a_group_on_one_device_takes_it_from_the_others_of_the_account() {
    let (_dir, db) = test_db("chat-leave-own-device");
    let local = "https://local.test/users/alice";
    let bob = "https://remote.test/users/bob";
    db.create_chat_thread("group", "group", Some("test conferenza"))
        .unwrap();
    db.upsert_chat_member("group", local, "owner").unwrap();
    db.upsert_chat_member("group", bob, "member").unwrap();
    let mut leave = message_payload("Left the group");
    leave.op = "system".into();
    leave.action = Some("leave".into());
    leave.thread_id = Some("group".into());
    fedi3_core::chat::store_incoming_payload_db(
        &db,
        local,
        &envelope("group", local, "leave"),
        &leave,
    )
    .unwrap();
    assert!(!db.chat_thread_exists("group").unwrap());
    // A second copy of the notice does not bring the group back.
    fedi3_core::chat::store_incoming_payload_db(
        &db,
        local,
        &envelope("group", local, "leave-again"),
        &leave,
    )
    .unwrap();
    assert!(!db.chat_thread_exists("group").unwrap());
}

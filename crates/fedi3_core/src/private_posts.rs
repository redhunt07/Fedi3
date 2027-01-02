/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Posts for close friends and for private communities.
//!
//! A private post is a chat payload with the operation [`OP`]: it is encrypted for each
//! reader and signed by its author like a chat message, and it is delivered, retried and
//! copied to the linked devices by the same code. It never becomes an ActivityPub object,
//! so the outbox, the relay, the gossip network and the search never see it.
//!
//! There are two audiences, told apart by the thread id:
//! - the **friends** of an account ([`friends_thread_id`]): a list that only its owner
//!   knows. Each friend holds a thread with the owner alone, so nobody learns who the
//!   other friends are, and what a friend answers reaches the owner only;
//! - a **community** ([`COMMUNITY_PREFIX`]): an encrypted group whose members all read
//!   the posts and the answers.
use crate::chat::{ChatEnvelope, ChatPayload};
use crate::social_db::{ChatMessage, SocialDb};
use anyhow::Result;
use tracing::warn;

/// Operation of a chat payload that carries a post or an answer to one.
pub const OP: &str = "post";
/// Kind of the thread that holds the posts for the friends of one account.
pub const FRIENDS_KIND: &str = "friends";
const FRIENDS_PREFIX: &str = "urn:fedi3:friends:";
/// A community is a group whose id starts like this.
pub const COMMUNITY_PREFIX: &str = "urn:fedi3:community:";
/// Action of the notice that copies the list of friends to the owner's other devices.
pub const SET_FRIENDS: &str = "set_friends";

fn normal(actor: &str) -> &str {
    actor.trim().trim_end_matches('/')
}

/// Thread of the posts that `actor` writes for their friends. It names its owner, so a
/// post signed by somebody else cannot be passed off as theirs.
pub fn friends_thread_id(actor: &str) -> String {
    use sha2::Digest as _;
    let hash = sha2::Sha256::digest(normal(actor).as_bytes());
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    format!("{FRIENDS_PREFIX}{hex}")
}

pub fn is_friends_thread(thread_id: &str) -> bool {
    thread_id.starts_with(FRIENDS_PREFIX)
}

pub fn is_community_thread(thread_id: &str) -> bool {
    thread_id.starts_with(COMMUNITY_PREFIX)
}

/// Whether the thread holds posts and is therefore not shown among the chats.
pub fn is_feed_thread(thread_id: &str) -> bool {
    is_friends_thread(thread_id) || is_community_thread(thread_id)
}

/// Stores a post that passed the checks of its thread.
pub(crate) fn store_post(
    social: &SocialDb,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<()> {
    social.insert_chat_message(&ChatMessage {
        message_id: env.message_id.clone(),
        thread_id: env.thread_id.trim().to_string(),
        sender_actor: normal(&env.sender_actor).to_string(),
        sender_device: env.sender_device.clone(),
        created_at_ms: env.created_at_ms,
        edited_at_ms: None,
        deleted: false,
        body_json: serde_json::to_string(payload)?,
    })?;
    social.touch_chat_thread(env.thread_id.trim())
}

/// Applies what arrives in a friends thread. Nothing but the operations listed here is
/// accepted: a friends thread is not a chat, and its list belongs to its owner alone.
///
/// - The owner of the thread writes posts and answers. A new owner is accepted only when
///   the user follows them or wrote to them, as for a new group.
/// - A friend of the local account answers a post that exists, reacts, and may leave.
/// - The other devices of this account do all that the user does here.
pub(crate) fn store_friends_payload(
    social: &SocialDb,
    local_actor: &str,
    env: &ChatEnvelope,
    payload: &ChatPayload,
) -> Result<()> {
    let thread_id = env.thread_id.trim();
    let sender = normal(&env.sender_actor);
    let local = normal(local_actor);
    let refused = |reason: &str| {
        warn!(thread=%thread_id, sender=%sender, op=%payload.op, "friends payload refused: {reason}");
        Ok(())
    };
    if sender.is_empty() {
        return refused("no sender");
    }
    let own_device = sender == local;
    let senders_thread = thread_id == friends_thread_id(sender);
    let exists = social.chat_thread_exists(thread_id)?;
    let member = exists && social.get_chat_member_role(thread_id, sender)?.is_some();
    let in_thread = |message_id: &str| -> Result<bool> {
        Ok(social.get_chat_message_thread_id(message_id)?.as_deref() == Some(thread_id))
    };

    match payload.op.as_str() {
        "system" if own_device && senders_thread => {
            if payload.action.as_deref() != Some(SET_FRIENDS) {
                return refused("unknown notice");
            }
            let mut friends = payload.members.clone().unwrap_or_default();
            friends.retain(|actor| normal(actor) != local);
            social.set_friends(thread_id, local, &friends)
        }
        "system" => {
            // A friend takes themselves off the list. Nobody else changes it.
            if payload.action.as_deref() == Some("leave")
                && thread_id == friends_thread_id(local)
                && member
            {
                return social.remove_chat_member(thread_id, sender);
            }
            refused("not the owner")
        }
        OP => {
            let answers = payload.reply_to.as_deref().filter(|id| !id.is_empty());
            if own_device {
                if senders_thread {
                    social.ensure_friends_thread(thread_id, local, None)?;
                } else if !exists {
                    return refused("thread unknown here");
                }
            } else if senders_thread {
                if !exists {
                    if social.get_following_status(sender)?.is_none()
                        && !social.wrote_directly_to(local, sender)?
                    {
                        return refused("stranger");
                    }
                    social.ensure_friends_thread(thread_id, sender, Some(local))?;
                }
            } else {
                // Somebody answers in the thread of the local account.
                if thread_id != friends_thread_id(local) || !member {
                    return refused("not a friend");
                }
                match answers {
                    Some(parent) if in_thread(parent)? => {}
                    _ => return refused("not an answer"),
                }
            }
            store_post(social, env, payload)
        }
        "react" => {
            let (Some(message_id), Some(reaction)) =
                (payload.message_id.as_deref(), payload.reaction.as_deref())
            else {
                return Ok(());
            };
            if !(member || own_device) || !in_thread(message_id)? {
                return refused("reaction outside the thread");
            }
            if payload.action.as_deref() == Some("remove") {
                social.remove_chat_reaction(message_id, sender, reaction)
            } else {
                social.add_chat_reaction(message_id, sender, reaction)
            }
        }
        "delete" => {
            let Some(message_id) = payload.message_id.as_deref() else {
                return Ok(());
            };
            let author = social.get_chat_message_meta(message_id)?.map(|(a, _)| a);
            if !in_thread(message_id)? || author.as_deref().map(normal) != Some(sender) {
                return refused("not the author");
            }
            social.mark_chat_message_deleted(message_id)
        }
        _ => refused("not allowed in a friends thread"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "https://relay.test/users/me";
    const ANNA: &str = "https://relay.test/users/anna";
    const BRUNO: &str = "https://other.test/users/bruno";

    /// Removes the database when the test ends.
    struct TempDb(std::path::PathBuf);

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", self.0.display()));
            }
        }
    }

    fn db() -> (TempDb, SocialDb) {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "fedi3_private_posts_{}_{}.db",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&path);
        let db = SocialDb::open(&path).unwrap();
        (TempDb(path), db)
    }

    fn envelope(thread: &str, id: &str, sender: &str) -> ChatEnvelope {
        ChatEnvelope {
            v: 2,
            thread_id: thread.to_string(),
            message_id: id.to_string(),
            sender_actor: sender.to_string(),
            sender_device: "device".to_string(),
            sender_peer_id: String::new(),
            created_at_ms: 1_000,
            kem_alg: String::new(),
            kem_ciphertext_b64: String::new(),
            kem_key_id: String::new(),
            nonce_b64: String::new(),
            ciphertext_b64: String::new(),
            signature_b64: None,
            pq_signature_b64: None,
        }
    }

    fn payload(op: &str) -> ChatPayload {
        ChatPayload {
            op: op.to_string(),
            text: Some("ciao".to_string()),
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

    fn stored(db: &SocialDb, id: &str) -> bool {
        db.get_chat_message_thread_id(id).unwrap().is_some()
    }

    fn receive(db: &SocialDb, thread: &str, id: &str, sender: &str, payload: &ChatPayload) {
        crate::chat::store_incoming_payload_db(db, ME, &envelope(thread, id, sender), payload)
            .unwrap();
    }

    #[test]
    fn the_thread_names_its_owner() {
        assert_eq!(
            friends_thread_id(ANNA),
            friends_thread_id(&format!("{ANNA}/"))
        );
        assert_ne!(friends_thread_id(ANNA), friends_thread_id(BRUNO));
        assert!(is_friends_thread(&friends_thread_id(ANNA)));
        assert!(is_feed_thread("urn:fedi3:community:abc"));
        assert!(!is_feed_thread("urn:fedi3:chat:abc"));
    }

    #[test]
    fn a_post_of_somebody_followed_arrives_and_a_stranger_is_dropped() {
        let (_dir, db) = db();
        db.set_following(ANNA, crate::social_db::FollowingStatus::Accepted)
            .unwrap();
        receive(&db, &friends_thread_id(ANNA), "p1", ANNA, &payload(OP));
        assert!(stored(&db, "p1"));
        assert_eq!(
            db.get_chat_thread_kind(&friends_thread_id(ANNA))
                .unwrap()
                .as_deref(),
            Some(FRIENDS_KIND)
        );

        receive(&db, &friends_thread_id(BRUNO), "p2", BRUNO, &payload(OP));
        assert!(!stored(&db, "p2"));
        assert!(!db.chat_thread_exists(&friends_thread_id(BRUNO)).unwrap());
    }

    #[test]
    fn nobody_posts_in_the_thread_of_another_account() {
        let (_dir, db) = db();
        db.set_following(ANNA, crate::social_db::FollowingStatus::Accepted)
            .unwrap();
        db.set_following(BRUNO, crate::social_db::FollowingStatus::Accepted)
            .unwrap();
        receive(&db, &friends_thread_id(ANNA), "p1", ANNA, &payload(OP));
        // Bruno signs a post in Anna's thread: the id does not name him.
        receive(&db, &friends_thread_id(ANNA), "forged", BRUNO, &payload(OP));
        assert!(!stored(&db, "forged"));
    }

    #[test]
    fn a_friend_answers_but_neither_posts_nor_changes_the_list() {
        let (_dir, db) = db();
        let mine = friends_thread_id(ME);
        db.set_friends(&mine, ME, &[ANNA.to_string()]).unwrap();
        receive(&db, &mine, "p1", ME, &payload(OP));

        // A post of their own in my thread is refused, an answer is kept.
        receive(&db, &mine, "top", ANNA, &payload(OP));
        assert!(!stored(&db, "top"));
        let mut answer = payload(OP);
        answer.reply_to = Some("p1".to_string());
        receive(&db, &mine, "a1", ANNA, &answer);
        assert!(stored(&db, "a1"));
        // Somebody outside the list cannot answer.
        receive(&db, &mine, "a2", BRUNO, &answer);
        assert!(!stored(&db, "a2"));

        // The group notices that everybody may send in a chat do nothing here.
        for action in [
            "add_member",
            "create_group",
            "rename",
            "delete_thread",
            "remove_member",
        ] {
            let mut notice = payload("system");
            notice.action = Some(action.to_string());
            notice.members = Some(vec![ME.to_string(), ANNA.to_string(), BRUNO.to_string()]);
            notice.targets = Some(vec![BRUNO.to_string()]);
            notice.title = Some("renamed".to_string());
            receive(&db, &mine, &format!("n-{action}"), ANNA, &notice);
        }
        let members: Vec<String> = db
            .list_chat_members(&mine)
            .unwrap()
            .into_iter()
            .map(|(actor, _)| actor)
            .collect();
        assert_eq!(members.len(), 2);
        assert!(!members.contains(&BRUNO.to_string()));
        assert!(stored(&db, "p1"));

        // Chat messages and calls have no place in the thread.
        receive(&db, &mine, "m1", ANNA, &payload("message"));
        assert!(!stored(&db, "m1"));

        // A friend may leave.
        let mut leave = payload("system");
        leave.action = Some("leave".to_string());
        receive(&db, &mine, "l1", ANNA, &leave);
        assert!(db.get_chat_member_role(&mine, ANNA).unwrap().is_none());
    }

    #[test]
    fn another_device_of_the_account_brings_the_list_and_the_posts() {
        let (_dir, db) = db();
        let mine = friends_thread_id(ME);
        let mut notice = payload("system");
        notice.action = Some(SET_FRIENDS.to_string());
        notice.members = Some(vec![ANNA.to_string(), BRUNO.to_string()]);
        receive(&db, &mine, "n1", ME, &notice);
        assert_eq!(db.list_friends(&mine, ME).unwrap().len(), 2);
        assert_eq!(
            db.get_chat_member_role(&mine, ME).unwrap().as_deref(),
            Some("owner")
        );

        // The same notice signed by somebody else is not the owner's.
        let mut forged = notice.clone();
        forged.members = Some(vec![]);
        receive(&db, &mine, "n2", ANNA, &forged);
        assert_eq!(db.list_friends(&mine, ME).unwrap().len(), 2);

        receive(&db, &mine, "p1", ME, &payload(OP));
        assert!(stored(&db, "p1"));
    }

    #[test]
    fn only_the_author_deletes_and_reactions_stay_in_the_thread() {
        let (_dir, db) = db();
        let mine = friends_thread_id(ME);
        db.set_friends(&mine, ME, &[ANNA.to_string(), BRUNO.to_string()])
            .unwrap();
        receive(&db, &mine, "p1", ME, &payload(OP));

        let mut delete = payload("delete");
        delete.message_id = Some("p1".to_string());
        receive(&db, &mine, "d1", ANNA, &delete);
        assert!(!db.get_chat_message_meta("p1").unwrap().unwrap().1);

        let mut react = payload("react");
        react.message_id = Some("p1".to_string());
        react.reaction = Some("❤️".to_string());
        receive(&db, &mine, "r1", ANNA, &react);
        let reactions = db.list_chat_reactions(&["p1".to_string()], ME).unwrap();
        assert_eq!(reactions.len(), 1);

        receive(&db, &mine, "d2", ME, &delete);
        assert!(db.get_chat_message_meta("p1").unwrap().unwrap().1);
    }

    #[test]
    fn a_community_takes_posts_from_its_members_only() {
        let (_dir, db) = db();
        let thread = "urn:fedi3:community:abc";
        db.set_following(ANNA, crate::social_db::FollowingStatus::Accepted)
            .unwrap();
        // A post for a community this device was never invited to is dropped.
        receive(&db, thread, "early", ANNA, &payload(OP));
        assert!(!stored(&db, "early"));

        let mut create = payload("system");
        create.action = Some("create_group".to_string());
        create.title = Some("Orto".to_string());
        create.members = Some(vec![ANNA.to_string(), ME.to_string()]);
        receive(&db, thread, "c1", ANNA, &create);
        receive(&db, thread, "p1", ANNA, &payload(OP));
        assert!(stored(&db, "p1"));
        receive(&db, thread, "p2", BRUNO, &payload(OP));
        assert!(!stored(&db, "p2"));
    }
}

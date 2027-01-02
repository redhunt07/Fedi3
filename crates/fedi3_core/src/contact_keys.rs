/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Remembers the signing key of every chat contact and notices when it changes.
//!
//! A contact's chat keys are signed with the RSA key in its actor document, and that
//! document comes from a relay. A dishonest relay could hand out its own key and read
//! the conversation. So the first key seen is remembered, a different one is reported,
//! and two people can compare a safety number to be sure that nobody is in between.
//!
//! A changed key of a contact that was never verified is only reported: it usually
//! means a reinstalled app. For a verified contact nothing more is sent until the user
//! accepts the new key.

use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};
use tracing::warn;

use crate::ap::ApState;
use crate::chat::{ChatEnvelope, ChatPayload};
use crate::social_db::SocialDb;
use crate::ui_events::UiEvent;

/// Operation of the self-addressed chat payload that shares a decision about a key
/// with the account's other devices.
pub const OP: &str = "contact_key";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// The safety number was compared with the contact.
    Verify,
    /// The new key is used without comparing the number.
    Accept,
    /// The contact is no longer marked as verified.
    Unverify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactKey {
    pub actor: String,
    /// Fingerprint of the key the contact uses now.
    pub fingerprint: String,
    /// Fingerprint the user relies on: the first one seen, or the last one accepted.
    pub trusted: String,
    pub verified: bool,
    pub changed_at_ms: Option<i64>,
}

impl ContactKey {
    pub fn changed(&self) -> bool {
        self.fingerprint != self.trusted
    }

    /// Nothing is sent to a verified contact whose key changed.
    pub fn held(&self) -> bool {
        self.verified && self.changed()
    }

    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            actor: row.get(0)?,
            fingerprint: row.get(1)?,
            trusted: row.get(2)?,
            verified: row.get(3)?,
            changed_at_ms: row.get(4)?,
        })
    }
}

/// The key of a verified contact changed and the user has not accepted it yet.
#[derive(Debug)]
pub struct KeyHeld(pub String);

impl std::fmt::Display for KeyHeld {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the security key of {} changed", self.0)
    }
}

impl std::error::Error for KeyHeld {}

fn normalized(actor: &str) -> &str {
    actor.trim().trim_end_matches('/')
}

/// SHA-256 of the key itself, so that a different PEM layout is not a different key.
pub fn fingerprint(public_key_pem: &str) -> Result<String> {
    key_fingerprint(public_key_pem, None)
}

/// Fingerprint of everything an account signs with: its RSA key and, from 1.0 on, its
/// ML-DSA-65 key. A contact that stops showing the second one is a changed key.
pub fn key_fingerprint(public_key_pem: &str, pq_signing_key: Option<&[u8]>) -> Result<String> {
    let body: String = public_key_pem
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("-----"))
        .collect();
    let der = B64.decode(body).context("public key encoding")?;
    ensure!(!der.is_empty(), "empty public key");
    let mut hash = Sha256::new();
    if let Some(pq_signing_key) = pq_signing_key {
        hash.update(b"fedi3-contact-key/v2\0");
        hash.update((der.len() as u64).to_be_bytes());
        hash.update(&der);
        hash.update(pq_signing_key);
    } else {
        hash.update(&der);
    }
    Ok(hex::encode(hash.finalize()))
}

/// Sixty digits that both people see only if each holds the other's real key.
pub fn safety_number(a: &str, b: &str) -> String {
    let digits = |fingerprint: &str| {
        let mut hash = Sha512::new();
        hash.update(b"fedi3-safety-number/v1\0");
        hash.update(fingerprint.as_bytes());
        hash.finalize()[..30]
            .chunks(5)
            .map(|chunk| {
                let value = chunk.iter().fold(0u64, |n, byte| n << 8 | u64::from(*byte));
                format!("{:05}", value % 100_000)
            })
            .collect::<String>()
    };
    let mut halves = [digits(a), digits(b)];
    halves.sort();
    halves.concat()
}

const COLUMNS: &str = "actor_id, fingerprint, trusted, verified, changed_at_ms";

impl SocialDb {
    pub fn get_contact_key(&self, actor: &str) -> Result<Option<ContactKey>> {
        Ok(self
            .connect()?
            .query_row(
                &format!("SELECT {COLUMNS} FROM chat_contact_keys WHERE actor_id=?1"),
                [normalized(actor)],
                ContactKey::from_row,
            )
            .optional()?)
    }

    /// Records the key a contact uses now. Returns the entry and whether this key is
    /// a new surprise, as opposed to the usual one or a change already reported.
    pub fn observe_contact_key(
        &self,
        actor: &str,
        fingerprint: &str,
        now_ms: i64,
    ) -> Result<(ContactKey, bool)> {
        self.observe_contact_keys(actor, fingerprint, None, now_ms)
    }

    /// Like [`Self::observe_contact_key`]. `upgraded_from` is the fingerprint of the
    /// same RSA key alone: a contact that adds a post-quantum key to the key already
    /// known has updated the app, and that is not reported as a change.
    pub fn observe_contact_keys(
        &self,
        actor: &str,
        fingerprint: &str,
        upgraded_from: Option<&str>,
        now_ms: i64,
    ) -> Result<(ContactKey, bool)> {
        let actor = normalized(actor);
        let conn = self.connect()?;
        if let Some(previous) = upgraded_from.filter(|previous| *previous != fingerprint) {
            conn.execute(
                r#"
                UPDATE chat_contact_keys SET
                  fingerprint=?2,
                  trusted=CASE WHEN trusted=?3 THEN ?2 ELSE trusted END
                WHERE actor_id=?1 AND fingerprint=?3
                "#,
                params![actor, fingerprint, previous],
            )?;
        }
        // One statement, so that two envelopes arriving together agree on the first key.
        let news = conn.execute(
            r#"
            INSERT INTO chat_contact_keys(actor_id, fingerprint, trusted, verified, changed_at_ms, decided_at_ms)
            VALUES (?1, ?2, ?2, 0, NULL, 0)
            ON CONFLICT(actor_id) DO UPDATE SET
              fingerprint=excluded.fingerprint,
              changed_at_ms=CASE WHEN excluded.fingerprint=trusted THEN NULL ELSE ?3 END
            WHERE fingerprint<>excluded.fingerprint
            "#,
            params![actor, fingerprint, now_ms],
        )? > 0;
        let key = conn.query_row(
            &format!("SELECT {COLUMNS} FROM chat_contact_keys WHERE actor_id=?1"),
            [actor],
            ContactKey::from_row,
        )?;
        let changed = news && key.changed();
        if changed {
            // Its cached profile still carries chat keys signed with the old key.
            conn.execute(
                "UPDATE chat_actor_cache SET fetched_at_ms=MIN(fetched_at_ms, ?2) WHERE RTRIM(actor_id,'/')=?1",
                params![actor, now_ms - 3600 * 1000],
            )?;
        }
        Ok((key, changed))
    }

    /// Applies a decision about one exact key. An older decision never replaces a
    /// newer one, whichever device they were taken on.
    pub fn decide_contact_key(
        &self,
        actor: &str,
        fingerprint: &str,
        decision: Decision,
        decided_at_ms: i64,
    ) -> Result<bool> {
        let actor = normalized(actor);
        let conn = self.connect()?;
        let applied = conn.execute(
            r#"
            INSERT INTO chat_contact_keys(actor_id, fingerprint, trusted, verified, changed_at_ms, decided_at_ms)
            VALUES (?1, ?2, ?2, ?3, NULL, ?4)
            ON CONFLICT(actor_id) DO UPDATE SET
              trusted=excluded.trusted,
              verified=excluded.verified,
              changed_at_ms=CASE WHEN fingerprint=excluded.trusted THEN NULL ELSE COALESCE(changed_at_ms, ?4) END,
              decided_at_ms=excluded.decided_at_ms
            WHERE decided_at_ms<excluded.decided_at_ms
            "#,
            params![actor, fingerprint, decision == Decision::Verify, decided_at_ms],
        )? > 0;
        if applied {
            // Messages held back for this contact leave at once.
            conn.execute(
                "UPDATE chat_pending_deliveries SET next_at_ms=0 WHERE RTRIM(actor_id,'/')=?1",
                [actor],
            )?;
            self.chat_notify.notify_one();
        }
        Ok(applied)
    }
}

/// Called with the key that has just verified a signature of `actor`.
pub fn observe(
    state: &ApState,
    actor: &str,
    public_key_pem: &str,
    pq_signing_key: Option<&[u8]>,
) -> Result<ContactKey> {
    let rsa_only = fingerprint(public_key_pem)?;
    let (key, changed) = state.social.observe_contact_keys(
        actor,
        &key_fingerprint(public_key_pem, pq_signing_key)?,
        pq_signing_key.map(|_| rsa_only.as_str()),
        crate::client_auth::now_ms(),
    )?;
    if changed {
        warn!(actor=%key.actor, verified=key.verified, "chat contact uses a different key");
        notify_ui(state, &key.actor);
    }
    Ok(key)
}

/// Whether deliveries to `actor` wait for the user.
pub fn is_held(social: &SocialDb, actor: &str) -> bool {
    matches!(social.get_contact_key(actor), Ok(Some(key)) if key.held())
}

fn notify_ui(state: &ApState, actor: &str) {
    let _ = state.ui_events.send(UiEvent::new(
        "chat",
        Some(OP.to_string()),
        Some(actor.to_string()),
    ));
}

/// What the app shows about a contact.
pub fn describe(state: &ApState, key: &ContactKey) -> Result<serde_json::Value> {
    let own = key_fingerprint(
        &state.cfg.public_key_pem,
        Some(&crate::chat::own_keys(state)?.signing_public()),
    )?;
    Ok(serde_json::json!({
        "actor": key.actor,
        "fingerprint": key.fingerprint,
        "safety_number": safety_number(&own, &key.fingerprint),
        "verified": key.verified && !key.changed(),
        "was_verified": key.verified,
        "changed": key.changed(),
        "changed_at_ms": key.changed_at_ms,
    }))
}

#[derive(Debug, Serialize, Deserialize)]
struct SharedDecision {
    actor: String,
    fingerprint: String,
    decision: Decision,
    decided_at_ms: i64,
}

/// Applies a decision of the user and tells the account's other devices.
pub async fn decide(
    state: &ApState,
    actor: &str,
    fingerprint: &str,
    decision: Decision,
) -> Result<()> {
    let shared = SharedDecision {
        actor: normalized(actor).to_string(),
        fingerprint: fingerprint.to_string(),
        decision,
        decided_at_ms: crate::client_auth::now_ms(),
    };
    state.social.decide_contact_key(
        &shared.actor,
        &shared.fingerprint,
        decision,
        shared.decided_at_ms,
    )?;
    notify_ui(state, &shared.actor);
    let own = crate::ap::local_actor(state);
    let thread_id = crate::ap::chat_dm_thread_id(std::slice::from_ref(&own));
    let payload = ChatPayload {
        op: OP.to_string(),
        text: Some(serde_json::to_string(&shared)?),
        reply_to: None,
        message_id: None,
        status: None,
        thread_id: Some(thread_id.clone()),
        attachments: None,
        action: None,
        targets: None,
        members: None,
        title: None,
        reaction: None,
        emojis: None,
        link_preview: None,
    };
    let envelope_id = format!("urn:fedi3:chat:device:{}", crate::chat::random_id());
    crate::chat::self_sync_chat_payload(state, &thread_id, &payload, &envelope_id).await;
    Ok(())
}

/// Handles a decision taken on another device of the account.
pub fn handle_inbound(state: &ApState, env: &ChatEnvelope, payload: &ChatPayload) -> Result<()> {
    // The envelope signature proved the sender; nobody else decides for this account.
    if !crate::chat::is_local_actor(state, &env.sender_actor)
        || env.sender_device == crate::chat::device_id(&state.social)?
    {
        return Ok(());
    }
    let shared: SharedDecision = serde_json::from_str(payload.text.as_deref().unwrap_or(""))?;
    if state.social.decide_contact_key(
        &shared.actor,
        &shared.fingerprint,
        shared.decision,
        shared.decided_at_ms.min(env.created_at_ms),
    )? {
        notify_ui(state, normalized(&shared.actor));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOB: &str = "https://relay.example/users/bob";

    fn open() -> (crate::test_support::TempDir, SocialDb) {
        let dir = crate::test_support::TempDir::new("contact-keys");
        let db = SocialDb::open(dir.path().join("test.db")).unwrap();
        (dir, db)
    }

    #[test]
    fn the_first_key_is_trusted_and_another_one_is_reported_once() {
        let (_dir, db) = open();
        let (key, changed) = db.observe_contact_key(BOB, "k1", 1).unwrap();
        assert!(!changed && !key.changed() && !key.held());
        let (_, changed) = db.observe_contact_key(&format!("{BOB}/"), "k1", 2).unwrap();
        assert!(!changed);

        let (key, changed) = db.observe_contact_key(BOB, "k2", 3).unwrap();
        assert!(changed && key.changed());
        assert_eq!(key.changed_at_ms, Some(3));
        // Never verified: a reinstalled app must not block the conversation.
        assert!(!key.held());
        assert!(!db.observe_contact_key(BOB, "k2", 4).unwrap().1);

        // The original key coming back is not a change.
        let (key, changed) = db.observe_contact_key(BOB, "k1", 5).unwrap();
        assert!(!changed && !key.changed());
        assert_eq!(key.changed_at_ms, None);
    }

    #[test]
    fn a_verified_contact_is_held_until_the_new_key_is_accepted() {
        let (_dir, db) = open();
        db.observe_contact_key(BOB, "k1", 1).unwrap();
        db.enqueue_chat_delivery("thread", BOB, "m1", b"{}", 900, 900)
            .unwrap();
        assert!(db
            .decide_contact_key(BOB, "k1", Decision::Verify, 10)
            .unwrap());
        assert!(!is_held(&db, BOB));

        db.observe_contact_key(BOB, "k2", 20).unwrap();
        assert!(is_held(&db, BOB));

        // Approving a key that is no longer the current one does not release anything.
        db.decide_contact_key(BOB, "k1", Decision::Verify, 21)
            .unwrap();
        assert!(is_held(&db, BOB));

        db.reschedule_chat_delivery(1, 0, 900).unwrap();
        db.decide_contact_key(BOB, "k2", Decision::Accept, 22)
            .unwrap();
        let key = db.get_contact_key(BOB).unwrap().unwrap();
        assert!(!key.held() && !key.changed() && !key.verified);
        assert_eq!(db.pending_chat_actors().unwrap(), [(BOB.to_string(), 0)]);
    }

    #[test]
    fn a_post_quantum_key_added_by_an_update_is_not_a_change_and_losing_it_is() {
        let (_dir, db) = open();
        let pem = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/public.pem");
        let rsa_only = fingerprint(pem).unwrap();
        let with_pq = key_fingerprint(pem, Some(&[1; 1952])).unwrap();
        assert_ne!(rsa_only, with_pq);
        assert_ne!(with_pq, key_fingerprint(pem, Some(&[2; 1952])).unwrap());

        // Known and verified before the contact updated the app.
        db.observe_contact_key(BOB, &rsa_only, 1).unwrap();
        db.decide_contact_key(BOB, &rsa_only, Decision::Verify, 2)
            .unwrap();
        let (key, changed) = db
            .observe_contact_keys(BOB, &with_pq, Some(&rsa_only), 3)
            .unwrap();
        assert!(!changed && !key.changed() && key.verified && !key.held());
        assert_eq!(key.trusted, with_pq);

        // Somebody presents the RSA key alone, as if the contact had no other one.
        let (key, changed) = db.observe_contact_key(BOB, &rsa_only, 4).unwrap();
        assert!(changed && key.held());

        // Another post-quantum key next to the same RSA key is a change too.
        let other = key_fingerprint(pem, Some(&[2; 1952])).unwrap();
        let (key, _) = db
            .observe_contact_keys(BOB, &other, Some(&rsa_only), 5)
            .unwrap();
        assert!(key.held());
    }

    #[test]
    fn an_older_decision_of_another_device_does_not_win() {
        let (_dir, db) = open();
        assert!(db
            .decide_contact_key(BOB, "k1", Decision::Verify, 20)
            .unwrap());
        assert!(!db
            .decide_contact_key(BOB, "k1", Decision::Unverify, 10)
            .unwrap());
        assert!(db.get_contact_key(BOB).unwrap().unwrap().verified);
        // The decision arrived before this device ever met the contact.
        assert!(!db.observe_contact_key(BOB, "k1", 30).unwrap().1);
        assert!(db.observe_contact_key(BOB, "k2", 31).unwrap().0.held());
    }

    #[test]
    fn both_sides_see_the_same_number_and_a_middleman_changes_it() {
        let number = safety_number("alice", "bob");
        assert_eq!(number, safety_number("bob", "alice"));
        assert_eq!(number.len(), 60);
        assert!(number.bytes().all(|b| b.is_ascii_digit()));
        assert_ne!(number, safety_number("alice", "mallory"));
    }

    #[test]
    fn the_fingerprint_ignores_the_pem_layout() {
        let unix = "-----BEGIN PUBLIC KEY-----\nAAEC\nAwQF\n-----END PUBLIC KEY-----\n";
        let windows = "-----BEGIN PUBLIC KEY-----\r\nAAECAwQF\r\n-----END PUBLIC KEY-----";
        assert_eq!(fingerprint(unix).unwrap(), fingerprint(windows).unwrap());
        assert!(fingerprint("not a key").is_err());
    }
}

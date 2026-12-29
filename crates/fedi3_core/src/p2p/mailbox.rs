/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Client side of the store-and-forward mailbox kept by infrastructure peers.
use super::*;
use crate::relay_bridge::handle_waiting_request;

/// The infrastructure may keep a message this long, and the receiver accepts
/// a signature that much older than usual.
const MAX_MAILBOX_AGE_SECS: u64 = 7 * 24 * 3600;
/// A refused message is dropped after this many attempts over this much time:
/// it would otherwise stay at the head of the mailbox until it expires. The
/// time leaves room for a sender key that cannot be fetched right now.
const REFUSED_ATTEMPTS: u32 = 5;
const REFUSED_FOR: Duration = Duration::from_secs(3600);

#[derive(Debug, serde::Deserialize)]
pub(super) struct PollResponse {
    pub(super) messages: Vec<Message>,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct Message {
    id: String,
    req: RelayHttpRequest,
}

/// Outcome of one batch of messages, by message ID.
#[derive(Default)]
pub(super) struct Batch {
    pub(super) done: Vec<String>,
    refused: Vec<String>,
}

pub(super) fn poll_request(own_peer: &PeerId) -> RelayHttpRequest {
    request(
        "poll",
        serde_json::json!({ "for_peer_id": own_peer.to_string(), "limit": 50 }),
    )
}

pub(super) fn ack_request(own_peer: &PeerId, ids: &[String]) -> RelayHttpRequest {
    request(
        "ack",
        serde_json::json!({ "for_peer_id": own_peer.to_string(), "ids": ids }),
    )
}

fn request(action: &str, body: serde_json::Value) -> RelayHttpRequest {
    RelayHttpRequest {
        id: format!("mbx-{action}-{}", random_id()),
        method: "POST".to_string(),
        path: format!("/.fedi3/mailbox/{action}"),
        query: String::new(),
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body_b64: B64.encode(body.to_string()),
    }
}

/// Hands the messages to the local handler, each at most once.
pub(super) async fn deliver<S>(
    messages: Vec<Message>,
    handler: &mut S,
    social: &SocialDb,
    opener: &crate::crypto_envelope::RequestOpener,
) -> Batch
where
    S: Clone
        + tower::Service<
            Request<Body>,
            Response = http::Response<Body>,
            Error = std::convert::Infallible,
        >,
{
    let mut batch = Batch::default();
    for msg in messages {
        let dedup_key = format!("urn:fedi3:mbx:{}", msg.id);
        if social.has_inbox_seen(&dedup_key).unwrap_or(false) {
            batch.done.push(msg.id);
            continue;
        }
        let req = opener.open(msg.req);
        let status = handle_waiting_request(handler, req, MAX_MAILBOX_AGE_SECS)
            .await
            .status;
        match status {
            200..=299 => {
                let _ = social.mark_inbox_seen(&dedup_key);
                batch.done.push(msg.id);
            }
            408 | 425 | 429 => {}
            400..=499 => batch.refused.push(msg.id),
            _ => {}
        }
    }
    batch
}

/// Messages the local handler keeps refusing.
#[derive(Default)]
pub(super) struct Refusals(HashMap<String, (u32, Instant)>);

impl Refusals {
    /// IDs to acknowledge for this batch: what was handled, and what has been
    /// refused often enough to give up on it.
    pub(super) fn settle(&mut self, batch: Batch, now: Instant) -> Vec<String> {
        let mut ids = batch.done;
        for id in &ids {
            self.0.remove(id);
        }
        for id in batch.refused {
            let (attempts, since) = self.0.entry(id.clone()).or_insert((0, now));
            *attempts += 1;
            if *attempts >= REFUSED_ATTEMPTS && now.saturating_duration_since(*since) >= REFUSED_FOR
            {
                tracing::warn!(%id, "dropping a mailbox message that is always refused");
                self.0.remove(&id);
                ids.push(id);
            }
        }
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{http::StatusCode, routing::post, Router};

    fn message(id: &str, path: &str) -> Message {
        Message {
            id: id.into(),
            req: RelayHttpRequest {
                id: id.into(),
                method: "POST".into(),
                path: path.into(),
                query: String::new(),
                headers: Vec::new(),
                body_b64: String::new(),
            },
        }
    }

    #[tokio::test]
    async fn a_message_that_waited_for_days_is_delivered_once() {
        let dir = crate::test_support::TempDir::new("mailbox-age");
        let social = std::sync::Arc::new(SocialDb::open(dir.path().join("social.db")).unwrap());
        let opener = crate::crypto_envelope::RequestOpener::new(String::new(), social.clone());
        let mut router = Router::new().route(
            "/inbox",
            post(|req: Request<Body>| async move {
                let waited = req.extensions().get::<crate::ap::WaitedSecs>();
                if waited == Some(&crate::ap::WaitedSecs(604_800)) {
                    StatusCode::ACCEPTED
                } else {
                    StatusCode::UNAUTHORIZED
                }
            }),
        );
        let batch = deliver(vec![message("a", "/inbox")], &mut router, &social, &opener).await;
        assert_eq!(batch.done, ["a"]);
        // Seen before: acknowledged again without reaching the handler.
        let batch = deliver(
            vec![message("a", "/missing")],
            &mut router,
            &social,
            &opener,
        )
        .await;
        assert_eq!(batch.done, ["a"]);
        let batch = deliver(
            vec![message("b", "/missing")],
            &mut router,
            &social,
            &opener,
        )
        .await;
        assert!(batch.done.is_empty());
        assert_eq!(batch.refused, ["b"]);
    }

    #[test]
    fn a_refused_message_is_given_up_only_after_an_hour() {
        let refused = || Batch {
            done: vec!["ok".into()],
            refused: vec!["bad".into()],
        };
        let mut refusals = Refusals::default();
        let start = Instant::now();
        for _ in 0..REFUSED_ATTEMPTS * 2 {
            assert_eq!(refusals.settle(refused(), start), ["ok"]);
        }
        assert_eq!(
            refusals.settle(refused(), start + REFUSED_FOR),
            ["ok", "bad"]
        );
        assert!(refusals.0.is_empty());
    }
}

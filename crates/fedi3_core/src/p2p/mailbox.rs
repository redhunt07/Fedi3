/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Client side of the store-and-forward mailbox kept by infrastructure peers.
use super::*;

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
    private_key_pem: &str,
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
        let req = allow_mailbox_age(maybe_decrypt(private_key_pem, msg.req));
        let status = handle_relay_http_request(handler, req).await.status;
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

/// The request was signed when it was sent, possibly days ago. Like for the
/// relay spool, the time it could spend waiting extends the accepted age.
fn allow_mailbox_age(mut req: RelayHttpRequest) -> RelayHttpRequest {
    let header = crate::ap::SPOOL_SKEW_HEADER;
    req.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(header));
    req.headers
        .push((header.to_string(), MAX_MAILBOX_AGE_SECS.to_string()));
    req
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
                // A sender cannot choose the accepted age on its own.
                headers: vec![("X-Fedi3-Spooled-Skew-Secs".into(), "1".into())],
                body_b64: String::new(),
            },
        }
    }

    #[tokio::test]
    async fn a_message_that_waited_for_days_is_delivered_once() {
        let dir = crate::test_support::TempDir::new("mailbox-age");
        let social = SocialDb::open(dir.path().join("social.db")).unwrap();
        let mut router = Router::new().route(
            "/inbox",
            post(|headers: http::HeaderMap| async move {
                let ages: Vec<_> = headers
                    .get_all(crate::ap::SPOOL_SKEW_HEADER)
                    .iter()
                    .collect();
                if ages == ["604800"] {
                    StatusCode::ACCEPTED
                } else {
                    StatusCode::UNAUTHORIZED
                }
            }),
        );
        let batch = deliver(vec![message("a", "/inbox")], &mut router, &social, "").await;
        assert_eq!(batch.done, ["a"]);
        // Seen before: acknowledged again without reaching the handler.
        let batch = deliver(vec![message("a", "/missing")], &mut router, &social, "").await;
        assert_eq!(batch.done, ["a"]);
        let batch = deliver(vec![message("b", "/missing")], &mut router, &social, "").await;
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

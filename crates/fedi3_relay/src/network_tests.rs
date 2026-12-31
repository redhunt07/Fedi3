/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Faults of the network between relays, and between a relay and its devices.
use super::*;
use crate::tests::{test_cfg, test_state};
use std::sync::atomic::AtomicBool;

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// Address of a server that is not running.
async fn closed_port() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

async fn state_with_users(users: &[&str]) -> AppState {
    let (state, _dir) = test_state(test_cfg()).await;
    for user in users {
        state
            .db
            .create_user(user, "network-test-token")
            .await
            .unwrap();
    }
    state
}

async fn post(state: &AppState, path: &str, body: Bytes) -> StatusCode {
    forward_to_user(
        state.clone(),
        "alice".into(),
        Method::POST,
        path,
        String::new(),
        HeaderMap::new(),
        body,
    )
    .await
    .status()
}

async fn spooled(state: &AppState, user: &str) -> usize {
    state.db.list_spool(user, 10).await.unwrap().len()
}

fn note(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id": format!("https://peer.example/notes/{id}"),
        "type": "Note",
        "attributedTo": "https://peer.example/users/bob",
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "content": id,
    })
}

#[tokio::test]
async fn a_queued_activity_is_accepted_and_other_requests_still_fail() {
    let state = state_with_users(&["alice"]).await;
    let body = Bytes::from_static(b"{}");
    for path in ["/inbox", "/users/alice/inbox"] {
        assert_eq!(
            post(&state, path, body.clone()).await,
            StatusCode::ACCEPTED,
            "{path}"
        );
    }
    for path in ["/users/alice/outbox", "/users/bob/inbox", "/_fedi3/note"] {
        assert_eq!(
            post(&state, path, body.clone()).await,
            StatusCode::SERVICE_UNAVAILABLE,
            "{path}"
        );
    }
}

#[tokio::test]
async fn a_full_spool_is_reported_to_the_sender() {
    let (mut state, _dir) = test_state(test_cfg()).await;
    state.cfg.spool_max_rows_per_user = 1;
    state
        .db
        .create_user("alice", "network-test-token")
        .await
        .unwrap();
    let body = Bytes::from_static(b"{}");
    assert_eq!(
        post(&state, "/inbox", body.clone()).await,
        StatusCode::ACCEPTED
    );
    assert_eq!(
        post(&state, "/inbox", body).await,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn a_body_too_long_for_a_frame_is_neither_sent_nor_stored() {
    let state = state_with_users(&["alice"]).await;
    let (tx, mut rx) = mpsc::channel(4);
    install_tunnel(
        &state,
        "alice".into(),
        TunnelHandle {
            tx,
            conn_id: 1,
            inflight: Default::default(),
        },
    )
    .await;
    let body = Bytes::from(vec![0u8; fedi3_protocol::MAX_TUNNEL_BODY_BYTES + 1]);
    assert_eq!(
        post(&state, "/inbox", body).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(spooled(&state, "alice").await, 0);
}

#[test]
fn the_largest_stored_body_fits_in_one_frame_when_replayed() {
    // The replay wraps the encrypted body, in base64, in a JSON envelope.
    let ciphertext = fedi3_protocol::MAX_SPOOLED_BODY_BYTES + 16;
    let envelope = ciphertext.div_ceil(3) * 4 + 64 * 1024;
    assert!(envelope <= fedi3_protocol::MAX_TUNNEL_BODY_BYTES);
}

#[tokio::test]
async fn a_peer_relay_that_is_down_does_not_make_its_users_unknown() {
    let state = state_with_users(&[]).await;
    let request = |state: AppState| async move {
        forward_user_rest(
            State(state),
            ConnectInfo("127.0.0.1:1".parse().unwrap()),
            Path(("bob".into(), "inbox".into())),
            RawQuery(None),
            Method::POST,
            HeaderMap::new(),
            Bytes::from_static(b"{}"),
        )
        .await
        .into_response()
        .status()
    };
    assert_eq!(request(state.clone()).await, StatusCode::NOT_FOUND);
    state
        .db
        .upsert_remote_user("bob", &closed_port().await)
        .await
        .unwrap();
    assert_eq!(request(state).await, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn users_of_a_peer_survive_its_restart() {
    let state = state_with_users(&[]).await;
    let peer = closed_port().await;
    state.db.upsert_peer(&peer).await.unwrap();
    state.db.upsert_remote_user("bob", &peer).await.unwrap();
    sync_peer_users(&state).await;
    assert_eq!(
        state.db.get_remote_user_relay("bob").await.unwrap(),
        Some(peer)
    );
}

#[tokio::test]
async fn a_relay_named_by_others_is_not_marked_as_alive() {
    let state = state_with_users(&[]).await;
    let last_seen = |state: AppState, url: &'static str| async move {
        state
            .db
            .list_relays(10)
            .await
            .unwrap()
            .into_iter()
            .find(|relay| relay.0 == url)
            .map(|relay| relay.2)
    };
    let dead = "https://dead.example";
    state.db.add_relay_if_unknown(dead).await.unwrap();
    let first = last_seen(state.clone(), dead).await.unwrap();
    tokio::time::sleep(Duration::from_millis(5)).await;
    state.db.add_relay_if_unknown(dead).await.unwrap();
    assert_eq!(last_seen(state.clone(), dead).await, Some(first));

    state
        .db
        .upsert_relay("https://alive.example", None, Some("{}".into()), None)
        .await
        .unwrap();
    let telemetry = build_self_telemetry(&state).await.unwrap();
    assert_eq!(telemetry.relays, ["https://alive.example"]);
}

#[tokio::test]
async fn an_interrupted_relay_sync_loses_no_post() {
    // Posts at 1..=5 ms, two per page, newest first. The second page fails once.
    let broken = Arc::new(AtomicBool::new(true));
    let fail = broken.clone();
    let url = serve(Router::new().route(
        "/_fedi3/relay/sync/notes",
        get(move |Query(q): Query<RelaySyncNotesQuery>| {
            let fail = fail.clone();
            async move {
                if q.cursor.is_some() && fail.swap(false, Ordering::SeqCst) {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                let before = q.cursor.unwrap_or(i64::MAX);
                let after = if q.cursor.is_some() {
                    0
                } else {
                    q.since.unwrap_or(0)
                };
                let items: Vec<_> = (1..=5i64)
                    .rev()
                    .filter(|at| *at < before && *at > after)
                    .take(2)
                    .map(|at| RelaySyncNoteItem {
                        note: note(&at.to_string()),
                        created_at_ms: at,
                    })
                    .collect();
                let next = (items.len() == 2).then(|| items[1].created_at_ms.to_string());
                axum::Json(RelaySyncNotesResponse {
                    items,
                    next,
                    deleted: Vec::new(),
                })
                .into_response()
            }
        }),
    ))
    .await;
    let state = state_with_users(&[]).await;
    let mark = format!("relay_sync_last_ms:{url}");
    state.db.relay_meta_set(&mark, "1").await.unwrap();

    assert!(sync_relay_notes(&state, &url).await.is_err());
    assert_eq!(
        state.db.relay_meta_get(&mark).await.unwrap().as_deref(),
        Some("1")
    );
    sync_relay_notes(&state, &url).await.unwrap();
    assert_eq!(
        state.db.relay_meta_get(&mark).await.unwrap().as_deref(),
        Some("5")
    );
    let stored = state
        .db
        .list_relay_notes_sync(50, None, None)
        .await
        .unwrap()
        .items;
    // The post at 1 ms was already known before the interruption.
    assert_eq!(stored.len(), 4);
}

#[tokio::test]
async fn relay_sync_asks_for_smaller_pages_when_the_posts_are_long() {
    let url = serve(Router::new().route(
        "/_fedi3/relay/sync/notes",
        get(|Query(q): Query<RelaySyncNotesQuery>| async move {
            let items = (0..q.limit.unwrap())
                .map(|n| {
                    let mut note = note(&n.to_string());
                    note["content"] = "x".repeat(40 * 1024).into();
                    RelaySyncNoteItem {
                        note,
                        created_at_ms: i64::from(n) + 1,
                    }
                })
                .collect();
            axum::Json(RelaySyncNotesResponse {
                items,
                next: None,
                deleted: Vec::new(),
            })
        }),
    ))
    .await;
    let state = state_with_users(&[]).await;
    sync_relay_notes(&state, &url).await.unwrap();
    assert!(state
        .db
        .relay_meta_get(&format!("relay_sync_last_ms:{url}"))
        .await
        .unwrap()
        .is_some());
}

#[tokio::test]
async fn the_posts_of_who_is_offline_are_indexed_from_the_cached_outbox() {
    let state = state_with_users(&["alice"]).await;
    let author = format!("{}/users/alice", user_base_url(&state.cfg, "alice"));
    let create = |id: &str| {
        let mut note = note(id);
        note["id"] = format!("{author}/objects/{id}").into();
        note["attributedTo"] = author.clone().into();
        serde_json::json!({"type": "Create", "actor": author, "object": note})
    };
    let outbox = serde_json::json!({
        "type": "OrderedCollectionPage", "orderedItems": [create("kept"), create("deleted")]
    });
    state
        .db
        .upsert_collection_cache("alice", "outbox", &outbox.to_string())
        .await
        .unwrap();
    let peer = note_to_index(&note("peer")).unwrap();
    state.db.upsert_relay_note(&peer, false).await.unwrap();
    let deleted = note_to_index(&create("deleted")["object"]).unwrap();
    state.db.upsert_relay_note(&deleted, true).await.unwrap();
    let delete = serde_json::json!({"type": "Delete", "object": deleted.note_id}).to_string();
    note_visibility::apply_signed_delete(&state, &author, &Bytes::from(delete))
        .await
        .unwrap();

    outbox_index::index_user(&state, "alice").await.unwrap();

    let read = |home: Option<bool>| {
        let state = state.clone();
        async move {
            let query = RelaySyncNotesQuery {
                limit: None,
                since: None,
                cursor: None,
                home,
            };
            let peer = ConnectInfo("127.0.0.1:1".parse().unwrap());
            let answer = relay_sync_notes(State(state), peer, HeaderMap::new(), Query(query))
                .await
                .into_response();
            let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
                .await
                .unwrap();
            let page: RelaySyncNotesResponse = serde_json::from_slice(&body).unwrap();
            let mut texts: Vec<String> = page
                .items
                .iter()
                .map(|item| item.note["content"].as_str().unwrap().to_string())
                .collect();
            texts.sort();
            texts
        }
    };
    assert_eq!(read(None).await, ["kept", "peer"]);
    assert_eq!(read(Some(true)).await, ["kept"]);
}

#[tokio::test]
async fn the_public_posts_of_who_is_offline_are_still_answered() {
    let state = state_with_users(&["alice", "mallory"]).await;
    let author = format!("{}/users/alice", user_base_url(&state.cfg, "alice"));
    let create = |id: &str, to: &str, content: &str| {
        serde_json::json!({"type": "Create", "actor": author, "object": {
            "id": format!("{author}/objects/{id}"),
            "type": "Note",
            "attributedTo": author,
            "to": [to],
            "content": content,
        }})
    };
    let public = "https://www.w3.org/ns/activitystreams#Public";
    let followers = format!("{author}/followers");
    // Somebody else writes a post under the address of alice: it must never be shown there.
    let forged = serde_json::json!({"type": "OrderedCollectionPage", "orderedItems": [create("forged", public, "false")]});
    note_visibility::OutboxScan::default()
        .index_page(&state, "mallory", &forged)
        .await;
    let page = serde_json::json!({"type": "OrderedCollectionPage", "orderedItems": [
        create("open", public, "hello"),
        create("closed", &followers, "secret"),
        create("deleted", public, "gone"),
    ]});
    note_visibility::OutboxScan::default()
        .index_page(&state, "alice", &page)
        .await;
    let delete = serde_json::json!({
        "type": "Delete", "object": format!("{author}/objects/deleted")
    });
    note_visibility::apply_signed_delete(&state, &author, &Bytes::from(delete.to_string()))
        .await
        .unwrap();

    let get = |path: &str| {
        let (state, path) = (state.clone(), format!("/users/alice/{path}"));
        async move {
            let answer = forward_to_user(
                state,
                "alice".into(),
                Method::GET,
                &path,
                String::new(),
                HeaderMap::new(),
                Bytes::new(),
            )
            .await;
            let status = answer.status().as_u16();
            let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
                .await
                .unwrap();
            let body = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
            (status, body)
        }
    };
    let check = || async {
        let (status, post) = get("objects/open").await;
        assert_eq!((status, &post["content"]), (200, &"hello".into()));
        assert!(post["@context"].is_array());
        for hidden in ["closed", "deleted", "forged", "unknown"] {
            let (status, _) = get(&format!("objects/{hidden}")).await;
            assert!(status >= 500, "{hidden}: {status}");
        }
    };
    check().await;
    let (status, featured) = get("collections/featured").await;
    assert_eq!((status, &featured["totalItems"]), (200, &0.into()));

    // A suspended phone keeps its tunnel for a while, and does not answer.
    let (tx, _rx) = mpsc::channel(8);
    let tunnel = TunnelHandle {
        tx,
        conn_id: 1,
        inflight: Default::default(),
    };
    install_tunnel(&state, "alice".into(), tunnel).await;
    check().await;
}

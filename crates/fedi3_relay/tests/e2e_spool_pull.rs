//! Real relay socket: no queued POST before the authenticated client's explicit request.
mod common;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use common::TestRelay;
use futures_util::{SinkExt, StreamExt};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};

#[tokio::test]
async fn queue_is_idle_until_the_owning_connection_requests_delivery() {
    let relay = TestRelay::start().await;
    let token = "request-owned-spool-token-0123456";
    relay.register("alice", token).await;
    let body = B64.encode(b"unchanged queue fixture");
    relay.db().execute("INSERT INTO inbox_spool(username,created_at_ms,method,path,query,headers_json,body_b64,body_len) VALUES('alice',0,'POST','/inbox','','[]',?1,23)",[&body]).unwrap();
    let mut request = relay.ws_url("/tunnel/alice").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    request
        .headers_mut()
        .insert("x-fedi3-spool-envelope", "2".parse().unwrap());
    let nonce = request.headers()["sec-websocket-key"]
        .to_str()
        .unwrap()
        .to_owned();
    let (ws, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let (mut writer, mut reader) = ws.split();
    let posts = Arc::new(AtomicUsize::new(0));
    let seen = posts.clone();
    let expected = body.clone();
    let responder = tokio::spawn(async move {
        while let Some(Ok(message)) = reader.next().await {
            let Message::Text(text) = message else {
                continue;
            };
            let request: fedi3_protocol::RelayHttpRequest = serde_json::from_str(&text).unwrap();
            let status = if request.method == "POST" {
                assert_eq!(request.path, "/inbox");
                assert_eq!(request.body_b64, expected);
                seen.fetch_add(1, Ordering::SeqCst);
                202
            } else {
                404
            };
            let response = fedi3_protocol::RelayHttpResponse {
                id: request.id,
                status,
                headers: vec![],
                body_b64: String::new(),
            };
            writer
                .send(Message::Text(
                    serde_json::to_string(&response).unwrap().into(),
                ))
                .await
                .unwrap();
        }
    });
    // Opening the authenticated socket and serving metadata probes grants no queue credit.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(posts.load(Ordering::SeqCst), 0);
    let endpoint = format!("{}/_fedi3/spool/pull", relay.base_url());
    let wrong = relay
        .client
        .post(&endpoint)
        .bearer_auth(token)
        .json(&serde_json::json!({"user":"alice","tunnel_nonce":"wrong"}))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 409);
    assert_eq!(posts.load(Ordering::SeqCst), 0);
    let response = relay
        .client
        .post(&endpoint)
        .bearer_auth(token)
        .json(&serde_json::json!({"user":"alice","tunnel_nonce":nonce}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    for _ in 0..100 {
        let completed: i64 = relay
            .db()
            .query_row(
                "SELECT COUNT(*) FROM inbox_spool_delivery WHERE delivered_at_ms IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if completed == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(posts.load(Ordering::SeqCst), 1);
    let (retained,completed):(i64,i64)=relay.db().query_row("SELECT COUNT(*),COUNT(d.delivered_at_ms) FROM inbox_spool s JOIN inbox_spool_delivery d ON d.id=s.id",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!((retained, completed), (1, 1));
    let original: String = relay
        .db()
        .query_row("SELECT body_b64 FROM inbox_spool_ledger", [], |r| r.get(0))
        .unwrap();
    assert_eq!(original, body);
    responder.abort();
}

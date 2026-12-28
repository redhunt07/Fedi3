//! Real disposable core: replay preserves inbox validation and dispatches chat correctly.
mod common;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use common::spool_envelope as wrap;
use common::TestCore;
use serde_json::{json, Value};

async fn send(core: &TestCore, envelope: Value) -> reqwest::Response {
    TestCore::client()
        .post(core.url("/_fedi3/spool/envelope"))
        .json(&envelope)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn spool_chat_and_nested_chat_reach_chat_validator_instead_of_activitypub_401() {
    let core = TestCore::new().unwrap();
    assert!(core.get("/readyz").await.status().is_success());
    let envelope = wrap(&core, "/_fedi3/chat/inbox", b"{}", vec![]);
    let response = send(&core, envelope.clone()).await;
    assert_eq!(response.status(), 400);
    assert_eq!(response.text().await.unwrap(), "invalid envelope");
    let nested = wrap(
        &core,
        "/_fedi3/spool/envelope",
        &serde_json::to_vec(&envelope).unwrap(),
        vec![],
    );
    let response = send(&core, nested).await;
    assert_eq!(response.status(), 400);
    assert_eq!(response.text().await.unwrap(), "invalid envelope");
    // Routing is not an authentication grant: an unsigned AP activity still fails.
    let response = send(&core, wrap(&core, "/users/alice/inbox", b"{}", vec![])).await;
    assert_eq!(response.status(), 401);
    assert!(response
        .text()
        .await
        .unwrap()
        .starts_with("digest invalid:"));
}

#[tokio::test]
async fn spool_never_grants_internal_access_or_acknowledges_unreadable_payloads() {
    let core = TestCore::new().unwrap();
    assert!(core.get("/readyz").await.status().is_success());
    let response = send(
        &core,
        wrap(
            &core,
            "/_fedi3/chat/send",
            b"{}",
            vec![("X-Fedi3-Internal".into(), common::INTERNAL_TOKEN.into())],
        ),
    )
    .await;
    assert_eq!(response.status(), 403);
    let mut envelope = wrap(&core, "/_fedi3/chat/inbox", b"{}", vec![]);
    envelope["body_b64"] = json!(B64.encode(b"invalid authenticated ciphertext"));
    let response = send(&core, envelope).await;
    assert_eq!(response.status(), 422);
    assert_eq!(response.text().await.unwrap(), "undecryptable");
    let mut envelope = wrap(&core, "/_fedi3/chat/inbox", b"{}", vec![]);
    envelope["method"] = json!("DELETE");
    assert_eq!(send(&core, envelope).await.status(), 400);
}

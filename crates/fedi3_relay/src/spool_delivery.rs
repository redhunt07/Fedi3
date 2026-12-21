//! Bounded, non-destructive replay through the existing authenticated tunnel.
use super::*;

pub(super) fn retry_delay_ms(attempts: i64, status: u16) -> i64 {
    let base: i64 = if (400..500).contains(&status) && status != 429 {
        300_000
    } else {
        15_000
    };
    base.saturating_mul(1_i64 << attempts.clamp(0, 8))
        .min(3_600_000)
}

#[cfg(test)]
pub(super) async fn flush(state: AppState, user: String) {
    let target = state.tunnels.read().await.get(&user).cloned();
    if let Some(target) = target {
        flush_selected(state, user, target, 2).await;
    }
}

pub(super) async fn flush_selected(
    state: AppState,
    user: String,
    target: TunnelHandle,
    envelope_version: u8,
) {
    if !is_valid_username(&user) || state.shutdown.is_cancelled() {
        return;
    }
    let Ok(_worker) = state.spool_worker_limit.clone().try_acquire_owned() else {
        return;
    };
    let lock = {
        let mut locks = state.spool_flush_locks.lock().await;
        locks.retain(|_, weak| weak.strong_count() > 0);
        let lock = locks
            .get(&user)
            .and_then(std::sync::Weak::upgrade)
            .unwrap_or_else(|| Arc::new(Semaphore::new(1)));
        locks.insert(user.clone(), Arc::downgrade(&lock));
        lock
    };
    let Ok(_user_permit) = lock.try_acquire_owned() else {
        return;
    };
    if !state.db.is_user_enabled(&user).await.unwrap_or(false) {
        return;
    }
    let items = match state
        .db
        .list_spool(&user, state.cfg.spool_flush_batch.clamp(1, 10))
        .await
    {
        Ok(items) => items,
        Err(_) => {
            error!("spool retry listing failed");
            return;
        }
    };
    let batch_deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    for item in items {
        if tokio::time::Instant::now() >= batch_deadline {
            break;
        }
        if state.shutdown.is_cancelled() || target.tx.is_closed() {
            return;
        }
        if envelope_version < 2
            && matches!(
                item.path.as_str(),
                "/_fedi3/chat/inbox" | "/_fedi3/spool/envelope"
            )
            && item.headers_json.contains(SPOOL_ENC_HEADER)
        {
            let id = item.id;
            let _ = state.db.run(move |db| db.defer_spool_dispatch(id)).await;
            continue;
        }
        let response = replay(&state, &user, &item, &target).await;
        let (status, error, delivered, retry_status) = match response {
            Ok(response) => {
                let status = response.status();
                // Older cores use 200 for a decryption failure. This is not delivery.
                let body =
                    axum::body::to_bytes(response.into_body(), state.cfg.max_body_bytes).await;
                match body {
                    Ok(body)
                        if status.is_success()
                            && body.as_ref().trim_ascii() == b"undecryptable" =>
                    {
                        (
                            status.as_u16(),
                            Some("recipient could not decrypt; original retained"),
                            false,
                            400,
                        )
                    }
                    Ok(body) => (
                        status.as_u16(),
                        if status.is_success() {
                            None
                        } else {
                            Some(rejection_reason(status.as_u16(), &body))
                        },
                        status.is_success(),
                        status.as_u16(),
                    ),
                    Err(_) => (
                        502,
                        Some("invalid recipient response; original retained"),
                        false,
                        502,
                    ),
                }
            }
            Err(()) => (
                400,
                Some("invalid stored request; original retained"),
                false,
                400,
            ),
        };
        let next = now_ms().saturating_add(retry_delay_ms(item.attempts, retry_status));
        if state
            .db
            .record_spool_attempt(item.id, Some(i64::from(status)), error, next, delivered)
            .await
            .is_err()
        {
            // Never consider a delivery committed when its bookkeeping failed.
            error!("spool attempt could not be persisted; original retained");
            return;
        }
    }
}

async fn replay(
    state: &AppState,
    user: &str,
    item: &SpoolItem,
    target: &TunnelHandle,
) -> std::result::Result<Response, ()> {
    let headers_vec: Vec<(String, String)> =
        serde_json::from_str(&item.headers_json).map_err(|_| ())?;
    let method = item.method.parse::<Method>().map_err(|_| ())?;
    // Validate without replacing malformed opaque bytes with an empty message.
    let body_bytes = B64.decode(item.body_b64.as_bytes()).map_err(|_| ())?;
    let encrypted = headers_vec
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case(SPOOL_ENC_HEADER) && v == SPOOL_ENC_ALG);
    let (method, path, query, headers, body) = if encrypted {
        let value_of = |name: &str| -> std::result::Result<String, ()> {
            headers_vec
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
                .filter(|v| !v.is_empty())
                .ok_or(())
        };
        let original_headers: Vec<_> = headers_vec
            .iter()
            .filter(|(k, _)| !k.to_ascii_lowercase().starts_with("x-fedi3-spool-"))
            .cloned()
            .collect();
        let envelope = serde_json::json!({
            "method": item.method, "path": item.path, "query": item.query,
            "headers": original_headers, "body_b64": item.body_b64,
            "key_b64": value_of(SPOOL_ENC_KEY)?, "nonce_b64": value_of(SPOOL_ENC_NONCE)?,
            "spooled_at_ms": item.created_at_ms,
        });
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        (
            Method::POST,
            "/_fedi3/spool/envelope",
            String::new(),
            headers,
            Bytes::from(envelope.to_string()),
        )
    } else {
        // Unlike the legacy helper, reject corrupt headers instead of silently dropping them.
        let mut headers = HeaderMap::new();
        for (key, value) in &headers_vec {
            headers.append(
                header::HeaderName::from_bytes(key.as_bytes()).map_err(|_| ())?,
                HeaderValue::from_str(value).map_err(|_| ())?,
            );
        }
        (
            method,
            item.path.as_str(),
            item.query.clone(),
            headers,
            Bytes::from(body_bytes),
        )
    };
    // Internal policy, never a caller-controlled header: replay cannot re-enqueue itself.
    Ok(receipts::forward(
        state.clone(),
        user.to_owned(),
        method,
        path,
        query,
        headers,
        body,
        false,
        Some(target.clone()),
    )
    .await)
}

fn rejection_reason(status: u16, body: &[u8]) -> &'static str {
    if status == 401 {
        if body.starts_with(b"digest invalid:") {
            return "recipient_401_digest_invalid";
        }
        if body.starts_with(b"date invalid:") {
            return "recipient_401_date_invalid";
        }
        if body.starts_with(b"missing Signature") {
            return "recipient_401_signature_missing";
        }
        if body.starts_with(b"bad Signature") {
            return "recipient_401_signature_malformed";
        }
        return "recipient_401_authentication_rejected";
    }
    "recipient rejected or unavailable"
}

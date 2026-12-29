//! Bounded, non-destructive replay through the existing authenticated tunnel.
use super::*;

/// Devices whose queue is replayed at the same time.
pub(super) const MAX_WORKERS: usize = 32;
/// How long a device waits for its turn. It asks again by itself after 15 seconds.
const WORKER_WAIT: Duration = Duration::from_secs(10);
/// How long one replay lasts at most.
const REPLAY_LIMIT: Duration = Duration::from_secs(30);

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
    // After a restart every device comes back at once: they take turns.
    let worker = state.spool_worker_limit.clone().acquire_owned();
    let Ok(Ok(_worker)) = tokio::time::timeout(WORKER_WAIT, worker).await else {
        return;
    };
    if !state.db.is_user_enabled(&user).await.unwrap_or(false) {
        return;
    }
    // Page after page until the queue is empty: a device that was away for days must not
    // need hours to catch up. Every item read is delivered or put off, so none comes twice.
    let deadline = tokio::time::Instant::now() + REPLAY_LIMIT;
    while tokio::time::Instant::now() < deadline {
        let page = state
            .db
            .list_spool(&user, state.cfg.spool_flush_batch.clamp(1, 10))
            .await;
        match page {
            Ok(items) if items.is_empty() => return,
            Ok(items) => {
                if !replay_page(&state, &user, &target, envelope_version, items, deadline).await {
                    return;
                }
            }
            Err(e) => {
                error!(%user, "spool retry listing failed: {e:#}");
                return;
            }
        }
    }
}

/// Replays the items in order. False when the replay must stop.
async fn replay_page(
    state: &AppState,
    user: &str,
    target: &TunnelHandle,
    envelope_version: u8,
    items: Vec<SpoolItem>,
    deadline: tokio::time::Instant,
) -> bool {
    for item in items {
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        if state.shutdown.is_cancelled() || target.tx.is_closed() {
            return false;
        }
        if envelope_version < 2
            && matches!(
                item.path.as_str(),
                "/_fedi3/chat/inbox" | "/_fedi3/spool/envelope"
            )
            && item.headers_json.contains(SPOOL_ENC_HEADER)
        {
            let id = item.id;
            let deferred = state.db.run(move |db| db.defer_spool_dispatch(id)).await;
            if deferred.is_err() {
                return false;
            }
            continue;
        }
        let response = replay(state, user, &item, target, envelope_version).await;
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
            return false;
        }
        if delivered {
            SPOOL_DELIVERED.fetch_add(1, Ordering::Relaxed);
        } else if retry_status == 429 {
            // The device is busy with new requests.
            return false;
        }
    }
    true
}

async fn replay(
    state: &AppState,
    user: &str,
    item: &SpoolItem,
    target: &TunnelHandle,
    envelope_version: u8,
) -> std::result::Result<Response, ()> {
    let headers_vec: Vec<(String, String)> =
        serde_json::from_str(&item.headers_json).map_err(|_| ())?;
    let method = item.method.parse::<Method>().map_err(|_| ())?;
    // Validate without replacing malformed opaque bytes with an empty message.
    let body_bytes = B64.decode(item.body_b64.as_bytes()).map_err(|_| ())?;
    let stored_alg = headers_vec
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(SPOOL_ENC_HEADER))
        .map(|(_, v)| v.as_str())
        .filter(|alg| [SPOOL_ENC_ALG, SPOOL_ENC_ALG_RSA].contains(alg));
    // The spool envelope carries `spooled_at_ms`, which lets the receiving core widen its
    // signature-date tolerance by the time the item waited. Without it, a request signed
    // hours ago is rejected with "date invalid" however correct both clocks are. Items
    // stored encrypted already travel this way; an item stored in the clear (because the
    // recipient's key was unknown when it was queued) is encrypted now with the key we
    // hold today and sent the same way, so stale-but-valid messages still reach the user
    // instead of looping on a 401 that time can only make worse. When no key is available
    // we fall back to forwarding the stored request verbatim, exactly as before.
    let value_of = |name: &str| -> Option<String> {
        headers_vec
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .filter(|v| !v.is_empty())
    };
    let envelope_wrap: Option<(&str, String, String, String)> = if let Some(alg) = stored_alg {
        // A stored-encrypted item without its key/nonce is corrupt: reject so it is retried,
        // never silently downgraded to an unencrypted forward.
        match (value_of(SPOOL_ENC_KEY), value_of(SPOOL_ENC_NONCE)) {
            (Some(key_b64), Some(nonce_b64)) => {
                Some((alg, key_b64, nonce_b64, item.body_b64.clone()))
            }
            _ => return Err(()),
        }
    } else if envelope_version >= 2 {
        // Only re-wrap for a device that understands the spool envelope. An older device is
        // still sent the stored request verbatim, as before.
        recipient_spool_key(state, user)
            .await
            .and_then(|key| encrypt_spool_body(&key, &body_bytes))
            .map(|sealed| {
                (
                    sealed.alg,
                    sealed.key_b64,
                    sealed.nonce_b64,
                    B64.encode(sealed.ciphertext),
                )
            })
    } else {
        None
    };
    let (method, path, query, headers, body) =
        if let Some((alg, key_b64, nonce_b64, body_b64)) = envelope_wrap {
            // Drop any spool-control header the stored request may carry, so only the relay ever
            // vouches for the wait time inside the envelope.
            let original_headers: Vec<_> = headers_vec
                .iter()
                .filter(|(k, _)| !k.to_ascii_lowercase().starts_with("x-fedi3-spool-"))
                .cloned()
                .collect();
            let envelope = serde_json::json!({
                "method": item.method, "path": item.path, "query": item.query,
                "headers": original_headers, "body_b64": body_b64,
                "key_b64": key_b64, "nonce_b64": nonce_b64,
                "alg": alg,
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

/// The recipient's public key, for encrypting a cleartext spool item before replay so the
/// envelope can carry the wait time. Prefers the hybrid key of the cached actor, then the
/// key the device uploaded during account sync (`account_keys`). `None` means encrypt-on-replay is skipped
/// and the item is forwarded verbatim.
async fn recipient_spool_key(state: &AppState, user: &str) -> Option<SpoolKey> {
    let actor = state.db.get_actor_cache(user).await.ok().flatten();
    if let Some(key @ SpoolKey::Hybrid(_)) = actor.as_deref().and_then(SpoolKey::of_actor) {
        return Some(key);
    }
    if let Ok(Some((_actor, pem))) = state.db.account_key(user).await {
        let pem = pem.trim();
        if !pem.is_empty() {
            return Some(SpoolKey::Rsa(pem.to_string()));
        }
    }
    actor
        .as_deref()
        .and_then(user_public_key_pem)
        .map(SpoolKey::Rsa)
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
        if body.starts_with(b"key resolve failed") {
            return "recipient_401_sender_key_unavailable";
        }
        if body.starts_with(b"signature invalid") {
            return "recipient_401_signature_invalid";
        }
        if body.starts_with(b"actor binding mismatch") {
            return "recipient_401_actor_mismatch";
        }
        return "recipient_401_authentication_rejected";
    }
    "recipient rejected or unavailable"
}

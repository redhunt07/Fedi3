/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! The inbox: checks and effects of received activities.
use super::*;

pub(super) async fn inbox(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 2 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    if let Some(ip) = client_ip_from_request(&parts) {
        if let Err(resp) =
            inbox_rate_limit(state, &format!("ip:{ip}"), body_bytes.len() as u64).await
        {
            state.net.rate_limit_hit();
            let _ = state.social.insert_audit_event(
                "rate_limit",
                None,
                None,
                None,
                false,
                Some("429"),
                Some("inbox ip"),
            );
            return resp;
        }
    }

    let receipt_activity_id =
        crate::delivery_queue::activity_id_from_bytes(&body_bytes).unwrap_or_default();

    // POSTs must carry a valid Digest and sign it: otherwise a MITM can rewrite the body/path.
    if let Err(e) = verify_digest(&parts.headers, &body_bytes, true) {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("digest invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("digest invalid: {e}"));
    }
    if let Err(e) = verify_date(&parts.headers, effective_max_date_skew(state, &parts)) {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("date invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("date invalid: {e}"));
    }

    let sig_header = parts
        .headers
        .get("Signature")
        .or_else(|| parts.headers.get("signature"))
        .and_then(|v| v.to_str().ok());

    let Some(sig_header) = sig_header else {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("missing Signature"),
        );
        return simple(StatusCode::UNAUTHORIZED, "missing Signature header");
    };

    let sig = match parse_signature_header(sig_header) {
        Ok(v) => v,
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                None,
                None,
                None,
                false,
                Some("401"),
                Some("bad Signature"),
            );
            return simple(StatusCode::UNAUTHORIZED, &format!("bad Signature: {e}"));
        }
    };
    if let Err(e) = require_min_signed_headers(&sig.headers) {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            None,
            None,
            false,
            Some("401"),
            Some("signed headers incomplete"),
        );
        return simple(
            StatusCode::UNAUTHORIZED,
            &format!("bad signed headers: {e}"),
        );
    }

    // Temp blocks (best-effort anti-abuse) on keyId, before expensive key resolution.
    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_key_id(&sig.key_id))
    {
        let _ = state.social.insert_audit_event(
            "inbox",
            None,
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked keyId"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    // Basic per-sender rate limiting keyed by Signature.keyId (best-effort).
    if let Err(resp) = inbox_rate_limit(state, &sig.key_id, body_bytes.len() as u64).await {
        return resp;
    }

    let signing_string =
        match build_signing_string(&parts.method, &parts.uri, &parts.headers, &sig.headers) {
            Ok(s) => s,
            Err(e) => {
                return simple(
                    StatusCode::UNAUTHORIZED,
                    &format!("bad signed headers: {e}"),
                )
            }
        };

    let mut summary = match state
        .key_resolver
        .resolve_actor_summary_for_key_id(&sig.key_id)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            // Servers tell everybody when an account is deleted, and by then its key is
            // gone. That its own server has no account any more is the proof.
            if let Some(gone) = deleted_account(&body_bytes, &sig.key_id) {
                if crate::delivery::remote_failure_status(&e) == Some(410) {
                    forget_account(state, &gone);
                }
                if crate::delivery::permanent_failure(&e) {
                    return simple(StatusCode::ACCEPTED, "accepted");
                }
            }
            let _ = state
                .social
                .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
            let _ = state.social.insert_audit_event(
                "inbox",
                None,
                Some(&sig.key_id),
                None,
                false,
                Some("401"),
                Some("key resolve failed"),
            );
            return simple(
                StatusCode::UNAUTHORIZED,
                &format!("key resolve failed: {e}"),
            );
        }
    };
    let mut verified =
        verify_signature_rsa_sha256(&summary.public_key_pem, &signing_string, &sig.signature);
    if verified.is_err() && state.key_resolver.forget_stale(&sig.key_id).await {
        if let Ok(fresh) = state
            .key_resolver
            .resolve_actor_summary_for_key_id(&sig.key_id)
            .await
        {
            verified =
                verify_signature_rsa_sha256(&fresh.public_key_pem, &signing_string, &sig.signature);
            summary = fresh;
        }
    }
    if let Err(e) = verified {
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_key_id(&sig.key_id), 1);
        let _ = state
            .social
            .abuse_record_strike(&abuse_key_for_actor(&summary.actor_url), 1);
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("401"),
            Some("signature invalid"),
        );
        return simple(StatusCode::UNAUTHORIZED, &format!("signature invalid: {e}"));
    }

    // Post-auth temp block on actor id.
    if let Ok(Some(_until)) = state
        .social
        .abuse_check_blocked(&abuse_key_for_actor(&summary.actor_url))
    {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("temp blocked actor"),
        );
        return simple(StatusCode::TOO_MANY_REQUESTS, "rate limited");
    }

    if is_blocked_actor(state, &summary.actor_url) {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("403"),
            Some("blocked"),
        );
        return simple(StatusCode::FORBIDDEN, "blocked");
    }

    // Secondary rate limiting on resolved actor url (post-auth).
    if let Err(resp) = inbox_rate_limit(
        state,
        &format!("actor:{}", summary.actor_url),
        body_bytes.len() as u64,
    )
    .await
    {
        return resp;
    }

    // Persistent quotas (best-effort) after authentication.
    let bytes = body_bytes.len() as u64;
    let key_quota = format!("day:key:{}", short_hash(&sig.key_id));
    if let Err(resp) = inbox_quota_limit(state, &key_quota, bytes) {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("quota keyId/day"),
        );
        return resp;
    }
    let actor_quota = format!("day:actor:{}", short_hash(&summary.actor_url));
    if let Err(resp) = inbox_quota_limit(state, &actor_quota, bytes) {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("429"),
            Some("quota actor/day"),
        );
        return resp;
    }
    if let Some(host) = host_from_url(&summary.actor_url) {
        let host_quota = format!("day:host:{}", short_hash(&host));
        if let Err(resp) = inbox_quota_limit(state, &host_quota, bytes) {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                None,
                false,
                Some("429"),
                Some("quota host/day"),
            );
            return resp;
        }
    }

    let _ = state
        .social
        .upsert_actor_meta(&summary.actor_url, summary.is_fedi3);

    // Minimal Follow / Accept / Undo processing for compatibility.
    let mut activity: serde_json::Value = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                None,
                false,
                Some("400"),
                Some("invalid json"),
            );
            return simple(StatusCode::BAD_REQUEST, "invalid activity json");
        }
    };
    normalize_activity(&mut activity);
    // SEC-02/P0-07: the activity actor must be the actor whose key signed the request.
    if !actor_binding_matches(&activity, &summary.actor_url) {
        if let Some(outcome) = forwarded_activity(state, &activity, &summary.actor_url).await {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                None,
                true,
                Some("202"),
                Some(outcome),
            );
            return simple(StatusCode::ACCEPTED, "accepted");
        }
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            None,
            false,
            Some("401"),
            Some("actor binding mismatch"),
        );
        return simple(StatusCode::UNAUTHORIZED, "actor binding mismatch");
    }

    let dedup_id = stored_activity_id(state, &activity);
    match state.social.has_inbox_seen(&dedup_id) {
        Ok(true) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&dedup_id),
                true,
                Some("202"),
                Some("duplicate"),
            );
            return simple(StatusCode::ACCEPTED, "duplicate");
        }
        Ok(false) => {}
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&dedup_id),
                false,
                Some("502"),
                Some("db error"),
            );
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
    }

    if let Err(e) = process_inbox_activity(state, &activity).await {
        let _ = state.social.insert_audit_event(
            "inbox",
            Some(&summary.actor_url),
            Some(&sig.key_id),
            Some(&dedup_id),
            false,
            Some("502"),
            Some("processing error"),
        );
        return simple(StatusCode::BAD_GATEWAY, &format!("processing error: {e}"));
    }

    // H-37: register the dedup marker only after successful processing so retries work.
    match state.social.mark_inbox_seen(&dedup_id) {
        Ok(true) | Ok(false) => {}
        Err(e) => {
            let _ = state.social.insert_audit_event(
                "inbox",
                Some(&summary.actor_url),
                Some(&sig.key_id),
                Some(&dedup_id),
                false,
                Some("502"),
                Some("dedup error"),
            );
            return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
        }
    }

    // Best-effort delivery receipt for Fedi3 peers: helps the sender's queue handle long offline periods.
    if summary.is_fedi3 && !receipt_activity_id.is_empty() {
        let _ = send_delivery_receipt_best_effort(
            state,
            &summary.actor_url,
            &summary.public_key_pem,
            &receipt_activity_id,
        )
        .await;
    }

    let _ = state.social.insert_audit_event(
        "inbox",
        Some(&summary.actor_url),
        Some(&sig.key_id),
        Some(&dedup_id),
        true,
        Some("202"),
        None,
    );
    simple(StatusCode::ACCEPTED, "accepted")
}

/// What was done with an activity that one account signed and another one wrote, or `None`
/// when it is not such an activity.
///
/// Mastodon passes the replies to a post on to the followers of its author, and signs them
/// as that author: the signature says who passed the reply on, not who wrote it. Nothing in
/// the body is believed. A new reply is read again from the server of its writer, which
/// alone can say what is in it, and is then taken in as if that server had sent it. An edit
/// or a deletion only makes a post that is already here be read again. Answering 401 made
/// the relay offer the same activity again for ever.
async fn forwarded_activity(
    state: &ApState,
    activity: &Value,
    signer: &str,
) -> Option<&'static str> {
    const IGNORED: &str = "forwarded: ignored";
    let author = activity_actor(activity)?;
    if same_actor(author, signer) {
        return None;
    }
    let Some(object_id) = extract_object_id(activity) else {
        return Some(IGNORED);
    };
    let known = |id: &str| state.social.get_object_json(id).ok().flatten();
    match activity.get("type").and_then(Value::as_str) {
        Some("Create") => {}
        Some("Update" | "Delete") if known(&object_id).is_some() => {
            let _ = fetch_and_store_object(state, &object_id).await;
            return Some("forwarded: refreshed");
        }
        _ => return Some(IGNORED),
    }
    if !object_origin_matches(author, &object_id) {
        return Some(IGNORED);
    }
    if known(&object_id).is_some() {
        return Some("forwarded: known");
    }
    if let Err(e) = fetch_and_store_object(state, &object_id).await {
        debug!(object = %object_id, "forwarded reply not fetched: {e:#}");
        return Some("forwarded: not fetched");
    }
    // Not there yet: the fetch is tried again later by itself.
    let Some(object) = known(&object_id).and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return Some("forwarded: fetch queued");
    };
    let confirmed = state.social.get_object_actor(&object_id).ok().flatten();
    if !confirmed.is_some_and(|actor| same_actor(&actor, author)) {
        return Some(IGNORED);
    }
    let mut create = serde_json::json!({ "type": "Create", "actor": author });
    if let Some(id) = activity.get("id").and_then(Value::as_str) {
        if object_origin_matches(author, id) {
            create["id"] = id.into();
        }
    }
    for field in ["to", "cc", "published"] {
        if let Some(value) = object.get(field) {
            create[field] = value.clone();
        }
    }
    create["object"] = object;
    let dedup_id = stored_activity_id(state, &create);
    if state.social.has_inbox_seen(&dedup_id).unwrap_or(false) {
        return Some("forwarded: known");
    }
    if let Err(e) = process_inbox_activity(state, &create).await {
        debug!(object = %object_id, "forwarded reply not processed: {e:#}");
        return Some("forwarded: not processed");
    }
    let _ = state.social.mark_inbox_seen(&dedup_id);
    Some("forwarded: fetched")
}

/// The account that a `Delete` says is gone, when it is the one that signed it.
fn deleted_account(body: &[u8], key_id: &str) -> Option<String> {
    let mut activity: Value = serde_json::from_slice(body).ok()?;
    normalize_activity(&mut activity);
    let actor = activity_actor(&activity)?;
    let key = key_id.split('#').next().unwrap_or("");
    let own = same_actor(key, actor) || key.trim_end_matches("/main-key") == actor;
    (activity["type"] == "Delete" && own && same_actor(&extract_object_id(&activity)?, actor))
        .then(|| actor.to_string())
}

fn forget_account(state: &ApState, actor: &str) {
    for actor in [actor, actor.trim_end_matches('/')] {
        let _ = state.social.remove_follower(actor);
    }
    let _ = state.social.remove_following(actor);
    let _ = state.social.remove_follow_request(actor);
}

/// Extract the declared actor from an activity, accepting both a string and an object with `id`.
pub(crate) fn activity_actor(activity: &serde_json::Value) -> Option<&str> {
    match activity.get("actor") {
        Some(serde_json::Value::String(v)) => Some(v.as_str()),
        Some(serde_json::Value::Object(o)) => o.get("id").and_then(|v| v.as_str()),
        _ => None,
    }
}

pub(crate) fn same_origin(a: &str, b: &str) -> bool {
    match (Uri::try_from(a), Uri::try_from(b)) {
        (Ok(ua), Ok(ub)) => {
            ua.scheme_str() == ub.scheme_str()
                && ua.host().map(|h| h.to_ascii_lowercase())
                    == ub.host().map(|h| h.to_ascii_lowercase())
                && ua.port() == ub.port()
        }
        _ => false,
    }
}

/// SEC-02/P0-07: `activity.actor` must equal the actor whose key signed the request.
/// If `attributedTo` is present it must also match.
pub(super) fn actor_binding_matches(activity: &serde_json::Value, signed_actor: &str) -> bool {
    let Some(actor) = activity_actor(activity) else {
        return false;
    };
    if !same_origin(actor, signed_actor)
        || actor.trim_end_matches('/') != signed_actor.trim_end_matches('/')
    {
        // Exact actor URL match is required (same server, different user is not enough).
        return false;
    }
    if let Some(attributed) = activity.get("attributedTo").and_then(|v| v.as_str()) {
        if attributed.trim_end_matches('/') != actor.trim_end_matches('/') {
            return false;
        }
    }
    true
}

pub(crate) async fn p2p_activity_allowed(
    state: &ApState,
    activity: &serde_json::Value,
    actor: &str,
) -> bool {
    !is_blocked_actor(state, actor)
        && p2p_activity_identity_allowed(activity, actor)
        && writes_own_objects(state, activity, actor).await
}

pub(super) fn p2p_activity_identity_allowed(activity: &serde_json::Value, actor: &str) -> bool {
    if !actor_binding_matches(activity, actor) {
        return false;
    }
    if let Some(id) = activity.get("id").and_then(|v| v.as_str()) {
        if !object_origin_matches(actor, id) {
            return false;
        }
    }
    if matches!(
        activity.get("type").and_then(|v| v.as_str()),
        Some("Create" | "Update" | "Delete")
    ) {
        for (id, author) in written_objects(activity) {
            let claimed = match author.as_deref() {
                Some(author) => same_actor(author, actor),
                None => object_origin_matches(actor, &id),
            };
            if !claimed {
                return false;
            }
        }
    }
    true
}

pub(crate) fn same_actor(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// Every object a Create, Update or Delete writes, with the author it names. The
/// `Create{object:{object:Note}}` wrapper form counts twice.
fn written_objects(activity: &serde_json::Value) -> Vec<(String, Option<String>)> {
    let author = |object: &serde_json::Value| {
        object
            .get("attributedTo")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
    };
    let mut objects = Vec::new();
    if let Some(id) = extract_object_id(activity) {
        objects.push((id, author(&activity["object"])));
    }
    if let Some((id, json)) = extract_object_deep(activity) {
        let object = serde_json::from_slice(&json).unwrap_or_default();
        objects.push((id, author(&object)));
    }
    objects.dedup();
    objects
}

/// Whether `actor` is the author of everything the activity writes.
///
/// The author named in the activity proves nothing: anyone can put their own name on
/// the address of somebody else's post.
pub(super) async fn writes_own_objects(
    state: &ApState,
    activity: &serde_json::Value,
    actor: &str,
) -> bool {
    if !matches!(
        activity.get("type").and_then(|v| v.as_str()),
        Some("Create" | "Update" | "Delete")
    ) {
        return true;
    }
    for (id, author) in written_objects(activity) {
        if author.is_some_and(|author| !same_actor(&author, actor))
            || !is_object_author(state, actor, id.trim()).await
        {
            return false;
        }
    }
    true
}

async fn is_object_author(state: &ApState, actor: &str, object_id: &str) -> bool {
    let known = || state.social.get_object_actor(object_id).ok().flatten();
    match known() {
        Some(author) if same_actor(&author, actor) => return true,
        None if object_origin_matches(actor, object_id) => return true,
        _ => {}
    }
    // The post lives on another host than its author (an identity on a static site, or an
    // account that moved): only the host of the post can say who wrote it.
    if let Err(e) = fetch_remote_object(state, object_id).await {
        debug!(object = %object_id, "author not confirmed: {e:#}");
    }
    known().is_some_and(|author| same_actor(&author, actor))
}

/// The object id must belong to the actor's origin and, when the address names an account
/// (`/users/<name>/...`), to that account: neighbours on a server are different people.
pub(super) fn object_origin_matches(actor: &str, object_id: &str) -> bool {
    fn account(url: &str) -> Option<(&str, &str)> {
        let (prefix, rest) = url.split_once("/users/")?;
        Some((prefix, rest.split(['/', '?', '#']).next().unwrap_or("")))
    }
    if !same_origin(actor, object_id) {
        return false;
    }
    match (account(actor), account(object_id)) {
        (Some((actor_prefix, name)), Some((prefix, owner))) => {
            actor_prefix != prefix || name == owner
        }
        _ => true,
    }
}

pub(crate) fn activity_dedup_id(activity: &serde_json::Value) -> String {
    if let Some(id) = activity.get("id").and_then(|v| v.as_str()) {
        let id = id.trim();
        if !id.is_empty() {
            return id.to_string();
        }
    }
    let bytes = canonical_json_bytes(activity);
    let mut hasher = sha2::Sha256::new();
    use sha2::Digest as _;
    hasher.update(&bytes);
    format!("urn:fedi3:inbox:{}", hex::encode(hasher.finalize()))
}

/// The id under which an activity is stored and recognized as a duplicate.
///
/// Anybody can write any id. One that does not belong to its actor by address (the actor may
/// just have its identity on another host) counts only together with that actor, so it cannot
/// take the place of somebody else's activity.
pub(crate) fn stored_activity_id(state: &ApState, activity: &serde_json::Value) -> String {
    let id = activity_dedup_id(activity);
    let actor = activity_actor(activity).unwrap_or("").trim_end_matches('/');
    if !id.starts_with("http") || actor.is_empty() || object_origin_matches(actor, &id) {
        return id;
    }
    // Versions before 0.12.13 stored it as it was.
    match state.social.get_inbox_actor(&id) {
        Ok(Some(known)) if same_actor(&known, actor) => id,
        _ => {
            use sha2::Digest as _;
            let hash = sha2::Sha256::digest(format!("{actor}\n{id}").as_bytes());
            format!("urn:fedi3:inbox:{}", hex::encode(hash))
        }
    }
}

pub(super) fn canonical_json_bytes(v: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&canonicalize_json(v)).unwrap_or_else(|_| b"null".to_vec())
}

pub(super) fn canonicalize_json(v: &serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(map) => {
            let mut keys = map.keys().cloned().collect::<Vec<_>>();
            keys.sort();
            let mut out = serde_json::Map::new();
            for k in keys {
                if let Some(val) = map.get(&k) {
                    out.insert(k, canonicalize_json(val));
                }
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(canonicalize_json).collect())
        }
        _ => v.clone(),
    }
}

pub(crate) async fn process_inbox_activity(
    state: &ApState,
    activity: &serde_json::Value,
) -> anyhow::Result<()> {
    let mut activity = activity.clone();
    normalize_activity(&mut activity);
    let activity = &activity;
    // A community of Lemmy boosts whole activities. Of those only a post or a comment is
    // something to show; for an edit or a deletion its own server is asked again.
    let relayed = relayed_activity(activity).cloned();
    if let Some(relayed) = &relayed {
        match relayed.get("type").and_then(Value::as_str) {
            Some("Create") => {}
            Some("Update" | "Delete") => {
                if let Some(id) = extract_object_id(relayed) {
                    if state.social.get_object_json(&id)?.is_some() {
                        let _ = fetch_and_store_object(state, &id).await;
                    }
                }
                return Ok(());
            }
            _ => return Ok(()),
        }
    }
    let activity = &without_boosted_content(activity);
    if already_boosted(state, activity) {
        return Ok(());
    }
    process_inbox_activity_inner(state, activity).await?;
    // Comments are listed under their post, after a check with what their server says.
    if let Some(parent) = relayed
        .as_ref()
        .and_then(|create| create.pointer("/object/inReplyTo"))
        .and_then(Value::as_str)
    {
        let _ =
            state
                .social
                .upsert_note_reply(parent, &stored_activity_id(state, activity), now_ms());
    }
    let me = canonical_actor_url(&state.cfg);
    let handle = format!("@{}@{}", state.cfg.username, state.cfg.domain);
    let stored: Option<Vec<u8>> = state
        .social
        .connect()?
        .query_row(
            "SELECT activity_json FROM inbox_items WHERE activity_id=?1",
            [stored_activity_id(state, activity)],
            |r| r.get(0),
        )
        .optional()?;
    let accepted_bytes = canonical_json_bytes(activity);
    if stored.as_deref() == Some(accepted_bytes.as_slice())
        && is_notification(state, activity, &me, &handle)
        && crate::notifications::record(state, activity, false)?
    {
        let _ = state.ui_events.send(UiEvent::new(
            "notification",
            activity
                .get("type")
                .and_then(Value::as_str)
                .map(str::to_owned),
            activity
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned),
        ));
    }
    Ok(())
}

/// The activity inside a boost, as in the `Announce{Create{Page}}` of Lemmy.
fn relayed_activity(activity: &Value) -> Option<&Value> {
    let object = activity.get("object")?;
    (activity.get("type").and_then(Value::as_str) == Some("Announce")
        && object.get("actor").is_some()
        && object.get("object").is_some())
    .then_some(object)
}

/// Whether the same account already boosted the same post with another activity. Lemmy sends
/// each post in two forms, and gives new ids to its outbox every time it is read.
fn already_boosted(state: &ApState, activity: &Value) -> bool {
    if activity.get("type").and_then(Value::as_str) != Some("Announce") {
        return false;
    }
    let id = activity.get("id").and_then(Value::as_str).unwrap_or("");
    let (Some(actor), Some(object)) = (activity_actor(activity), extract_object_id(activity))
    else {
        return false;
    };
    state
        .social
        .list_reactions_for_actor_object(actor, &object, 100)
        .unwrap_or_default()
        .iter()
        .any(|(known, ty, _)| ty == "Announce" && known != id)
}

/// Keeps only the address of a boosted post: its content comes from its own server, not
/// from the account that boosts it.
pub(crate) fn without_boosted_content(activity: &serde_json::Value) -> serde_json::Value {
    let mut activity = activity.clone();
    if activity.get("type").and_then(|v| v.as_str()) == Some("Announce")
        && activity.get("object").is_some_and(|v| v.is_object())
    {
        let relayed = relayed_activity(&activity)
            .filter(|v| v.get("type").and_then(Value::as_str) == Some("Create"))
            .and_then(extract_object_id);
        if let Some(id) = relayed.or_else(|| extract_object_id(&activity)) {
            activity["object"] = id.into();
        }
    }
    activity
}

pub(super) async fn process_inbox_activity_inner(
    state: &ApState,
    activity: &serde_json::Value,
) -> anyhow::Result<()> {
    let ty = activity.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let me = canonical_actor_url(&state.cfg);

    match ty {
        "Create" | "Update" | "Delete" | "Announce" | "Like" | "EmojiReact" => {
            // SEC-02/H-02/H-07: validate that the actor really owns what it claims to write.
            let declared_actor = activity_actor(activity).unwrap_or("");
            if declared_actor.is_empty() {
                return Ok(());
            }
            if matches!(ty, "Create" | "Update" | "Delete")
                && (extract_object_id(activity).is_none()
                    || !writes_own_objects(state, activity, declared_actor).await)
            {
                return Ok(());
            }

            // A vote in a poll is counted, never kept as a reply.
            if receive_vote(state, activity)? {
                return Ok(());
            }
            // A reply that the author of the post did not let in is not taken in.
            if ty == "Create" && reply_refused(state, activity, declared_actor) {
                return Ok(());
            }

            store_generic_activity(state, activity)?;

            // Index replies (Create Note with inReplyTo) so UI can show replies under posts.
            if ty == "Create" {
                if let Some((_, obj_json)) = extract_object_deep(activity) {
                    if let Ok(obj_v) = serde_json::from_slice::<serde_json::Value>(&obj_json) {
                        if obj_v["type"].as_str().is_some_and(is_post_type) {
                            interaction::index_quote(
                                state,
                                &obj_v,
                                &stored_activity_id(state, activity),
                            );
                            if let Some(in_reply_to) =
                                obj_v.get("inReplyTo").and_then(|v| v.as_str())
                            {
                                let in_reply_to = in_reply_to.trim();
                                if !in_reply_to.is_empty() {
                                    let act_store_id = stored_activity_id(state, activity);
                                    let _ = state.social.upsert_note_reply(
                                        in_reply_to,
                                        &act_store_id,
                                        now_ms(),
                                    );
                                }
                            }
                        }
                    }
                }
            }

            // Apply Create/Update/Delete semantics to the object store, the feeds and
            // the outbox. This is what keeps edits and deletions visible after a refresh.
            apply_activity_object_semantics(state, activity).await?;
            if ty == "Delete"
                && extract_object_id(activity).is_some_and(|id| same_actor(&id, declared_actor))
            {
                forget_account(state, declared_actor);
            }

            // Basic reaction storage to support interactions.
            let actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            if ty == "Announce" || ty == "Like" || ty == "EmojiReact" {
                if !actor.is_empty() {
                    if let Some(obj_id) = extract_object_id(activity) {
                        let act_id = activity.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        if !act_id.is_empty() {
                            let content = activity
                                .get("content")
                                .and_then(|v| v.as_str())
                                .map(str::trim)
                                .filter(|s| !s.is_empty());
                            let _ = state
                                .social
                                .upsert_reaction_with_content(act_id, ty, actor, &obj_id, content);
                        }
                        // Ensure we have the object locally.
                        let _ = fetch_and_store_object(state, &obj_id).await;
                    }
                }
            }

            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let handle = format!("@{}@{}", state.cfg.username, state.cfg.domain);
            let event_kind = if is_notification(state, activity, &me, &handle) {
                "notification"
            } else {
                "inbox"
            };
            let _ = state
                .ui_events
                .send(UiEvent::new(event_kind, Some(ty.to_string()), act_id));
            Ok(())
        }
        "Follow" => {
            let actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let object = activity
                .get("object")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if actor.is_empty() || !(same_actor(object, &me) || object == local_actor(state)) {
                return Ok(());
            }
            // Persist the Follow as an inbox record so /_fedi3/notifications
            // lists it (the UI event alone is transient).
            let _ = store_generic_activity(state, activity);
            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let _ = state.ui_events.send(UiEvent::new(
                "notification",
                Some("Follow".to_string()),
                act_id,
            ));
            if let Some(fid) = activity.get("id").and_then(|v| v.as_str()) {
                let _ = state.social.remember_inbox_follow(fid, actor);
            }

            // H-44: a locked account keeps the Follow pending until the owner approves it. No
            // Accept is sent yet and the actor is not added to followers.
            // Who already follows asks again when its server lost the first answer.
            if state.cfg.manually_approves_followers && !state.social.is_follower(actor)? {
                let activity_bytes = serde_json::to_vec(activity).ok();
                state
                    .social
                    .upsert_follow_request(actor, activity_bytes.as_deref())?;
                let _ = state.ui_events.send(UiEvent::new(
                    "notification",
                    Some("FollowRequest".to_string()),
                    Some(actor.to_string()),
                ));
                return Ok(());
            }

            state.social.add_follower(actor)?;

            // Invia Accept al follower.
            let accept_id = state.social.new_activity_id(&me);
            let accept = serde_json::json!({
              "@context": "https://www.w3.org/ns/activitystreams",
              "id": accept_id,
              "type": "Accept",
              "actor": me,
              "object": activity,
              "to": [actor]
            });
            let bytes = serde_json::to_vec(&accept)?;
            let id = accept.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if !id.is_empty() {
                let _ = state.social.store_outbox(id, bytes.clone());
            }
            state
                .queue
                .enqueue_activity(bytes, vec![actor.to_string()])
                .await?;
            let _ = state.ui_events.send(UiEvent::new(
                "timeline",
                Some("Accept".to_string()),
                Some(accept_id.clone()),
            ));
            Ok(())
        }
        "QuoteRequest" => quote_requested(state, activity).await,
        "Accept" => {
            // The answer to a request to quote a post is not about a follow.
            if quote_answered(state, activity).await? {
                return Ok(());
            }
            // Mark the outgoing follow as accepted when its recipient accepts it.
            let accept_actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let obj = activity.get("object");
            let Some(obj) = obj else { return Ok(()) };

            // Some servers send object as the Follow activity id (string). Best-effort fetch.
            let follow_obj: serde_json::Value = match obj {
                serde_json::Value::String(id_or_url) => resolve_activity_ref(state, id_or_url)
                    .await
                    .unwrap_or(serde_json::Value::Null),
                _ => obj.clone(),
            };

            let obj_type = follow_obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if obj_type != "Follow" {
                if !accept_actor.is_empty() {
                    if let Ok(Some(FollowingStatus::Pending)) =
                        state.social.get_following_status(accept_actor)
                    {
                        state
                            .social
                            .set_following(accept_actor, FollowingStatus::Accepted)?;
                        persist_personal_follow_response(state, activity)?;
                        let act_id = activity
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .filter(|s| !s.trim().is_empty());
                        let _ = state.ui_events.send(UiEvent::new(
                            "notification",
                            Some("Accept".to_string()),
                            act_id,
                        ));
                    }
                }
                return Ok(());
            }
            let obj_actor = follow_obj
                .get("actor")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let obj_object = follow_obj
                .get("object")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            // H-45: the embedded Follow must be ours and the Accept must come from its target.
            if obj_actor != me || obj_object.is_empty() {
                return Ok(());
            }
            // Mastodon exposes two actor URLs for the same account
            // (/users/<name> from WebFinger, /ap/users/<id> as canonical id).
            // Treat the canonical alias as the same target, but never accept a
            // different origin.
            if accept_actor.trim_end_matches('/') != obj_object.trim_end_matches('/')
                && !same_origin(accept_actor, obj_object)
            {
                return Ok(());
            }
            state
                .social
                .set_following(obj_object, FollowingStatus::Accepted)?;
            persist_personal_follow_response(state, activity)?;
            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let _ = state.ui_events.send(UiEvent::new(
                "notification",
                Some("Accept".to_string()),
                act_id,
            ));
            Ok(())
        }
        "Reject" => {
            // A refused quote stays as it is: the post is shown without its approval.
            if quote_answered(state, activity).await? {
                return Ok(());
            }
            // Reject of our Follow: remove following entry (best-effort).
            let reject_actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let obj = activity.get("object");
            let Some(obj) = obj else { return Ok(()) };
            let follow_obj: serde_json::Value = match obj {
                serde_json::Value::String(id_or_url) => resolve_activity_ref(state, id_or_url)
                    .await
                    .unwrap_or(serde_json::Value::Null),
                _ => obj.clone(),
            };
            if follow_obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                != "Follow"
            {
                if !reject_actor.is_empty() {
                    if let Ok(Some(FollowingStatus::Pending)) =
                        state.social.get_following_status(reject_actor)
                    {
                        let _ = state.social.remove_following(reject_actor);
                        persist_personal_follow_response(state, activity)?;
                        let act_id = activity
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                            .filter(|s| !s.trim().is_empty());
                        let _ = state.ui_events.send(UiEvent::new(
                            "notification",
                            Some("Reject".to_string()),
                            act_id,
                        ));
                    }
                }
                return Ok(());
            }
            let obj_actor = follow_obj
                .get("actor")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let obj_object = follow_obj
                .get("object")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            // As for an Accept: only the followed account, or another address of it.
            if obj_actor != me
                || obj_object.is_empty()
                || (!same_actor(reject_actor, obj_object) && !same_origin(reject_actor, obj_object))
            {
                return Ok(());
            }
            let _ = state.social.remove_following(obj_object);
            let _ = store_generic_activity(state, activity);
            persist_personal_follow_response(state, activity)?;
            let act_id = activity
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty());
            let _ = state.ui_events.send(UiEvent::new(
                "notification",
                Some("Reject".to_string()),
                act_id,
            ));
            Ok(())
        }
        "Undo" => {
            // Undo Follow/Like/Announce: rimuovi follower o reaction.
            let actor = activity.get("actor").and_then(|v| v.as_str()).unwrap_or("");
            let obj = activity.get("object");
            let Some(obj) = obj else { return Ok(()) };

            // Some servers send object as the original activity id (string). Best-effort fetch.
            let obj_val: serde_json::Value = match obj {
                // What arrived here before needs no request to the other server.
                serde_json::Value::String(id_or_url)
                    if state.social.get_inbox_actor(id_or_url)?.is_none() =>
                {
                    resolve_activity_ref(state, id_or_url)
                        .await
                        .unwrap_or_else(|| serde_json::Value::String(id_or_url.clone()))
                }
                _ => obj.clone(),
            };

            // If we still only have an id string, try to treat it as reaction/follow activity id.
            if let serde_json::Value::String(id) = &obj_val {
                let _ = state.social.remove_reaction_of(id, actor);
                // If this was an Undo(Follow) with object=id only, use our inbox follow index.
                if !actor.is_empty() {
                    if let Ok(Some(follow_actor)) = state.social.get_inbox_follow_actor(id) {
                        if follow_actor == actor {
                            let _ = state.social.remove_follower(&follow_actor);
                            let _ = state.social.forget_inbox_follow(id);
                        }
                    }
                }
                return Ok(());
            }

            let obj_type = obj_val.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match obj_type {
                "Follow" => {
                    let obj_actor = obj_val.get("actor").and_then(|v| v.as_str()).unwrap_or("");
                    let obj_object = obj_val.get("object").and_then(|v| v.as_str()).unwrap_or("");
                    if actor.is_empty()
                        || !same_actor(obj_actor, actor)
                        || !(same_actor(obj_object, &me) || obj_object == local_actor(state))
                    {
                        return Ok(());
                    }
                    let _ = state.social.remove_follow_request(actor);
                    if let Some(fid) = obj_val.get("id").and_then(|v| v.as_str()) {
                        let _ = state.social.forget_inbox_follow(fid);
                    }
                    state.social.remove_follower(actor)?;
                    Ok(())
                }
                "Like" | "Announce" | "EmojiReact" => {
                    // Many servers use object.id for the reaction activity id; fallback to embedded id.
                    let reaction_id = obj_val.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if !reaction_id.is_empty() {
                        let _ = state.social.remove_reaction_of(reaction_id, actor);
                    } else if let Some(object) = extract_object_id(&obj_val) {
                        let content = obj_val.get("content").and_then(Value::as_str);
                        let known = state
                            .social
                            .find_reaction_id(actor, obj_type, &object, content)?;
                        if let Some(id) = known {
                            state.social.remove_reaction_of(&id, actor)?;
                        }
                    }
                    Ok(())
                }
                _ => Ok(()),
            }
        }
        "Move" => follow_moved_account(state, activity).await,
        "Block" => {
            // Mastodon, Misskey and Pleroma tell who is blocked, to stop the follows.
            let actor = activity_actor(activity).unwrap_or("");
            let object = extract_object_id(activity).unwrap_or_default();
            if !actor.is_empty() && (same_actor(&object, &me) || object == local_actor(state)) {
                forget_account(state, actor);
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Follows an account to its new address, as Mastodon does. The new profile must name the
/// old one: otherwise anybody could collect the followers of somebody else.
async fn follow_moved_account(state: &ApState, activity: &Value) -> anyhow::Result<()> {
    let old = activity_actor(activity).unwrap_or("");
    let object = extract_object_id(activity).unwrap_or_default();
    let target = match &activity["target"] {
        Value::String(id) => id.as_str(),
        target => target["id"].as_str().unwrap_or(""),
    };
    let followed = state.social.get_following_status(old)?.is_some();
    if !followed || !same_actor(&object, old) || target.is_empty() || same_actor(target, old) {
        return Ok(());
    }
    let account = fetch_account(state, target).await?;
    let new = account["id"].as_str().unwrap_or(target);
    let names_old = match &account["alsoKnownAs"] {
        Value::Array(names) => names
            .iter()
            .filter_map(Value::as_str)
            .any(|name| same_actor(name, old)),
        name => name.as_str().is_some_and(|name| same_actor(name, old)),
    };
    if !names_old
        || is_blocked_actor(state, new)
        || same_actor(new, &canonical_actor_url(&state.cfg))
    {
        return Ok(());
    }
    if state.social.get_following_status(new)?.is_none() {
        send_follow(state, new).await?;
    }
    send_unfollow(state, old).await?;
    let _ = state.ui_events.send(UiEvent::new(
        "timeline",
        Some("Move".to_string()),
        Some(new.to_string()),
    ));
    Ok(())
}

// Called only after the embedded response has been validated against our follow.
// Some peers omit the recipient or send only a Follow reference; retain its
// personal-notification meaning without re-fetching it on another device.
pub(super) fn persist_personal_follow_response(
    state: &ApState,
    activity: &Value,
) -> anyhow::Result<()> {
    let mut notification = activity.clone();
    let me = canonical_actor_url(&state.cfg);
    if !value_has_actor(notification.get("to"), &me) {
        let mut to = notification
            .get("to")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        to.push(Value::String(me));
        notification["to"] = Value::Array(to);
    }
    store_generic_activity(state, &notification)?;
    crate::notifications::record(state, &notification, false)?;
    Ok(())
}

pub(super) fn store_generic_activity(
    state: &ApState,
    activity: &serde_json::Value,
) -> anyhow::Result<()> {
    // The list of the followed accounts, which Home looks into, has no final slash.
    let actor = extract_actor(activity).map(|actor| actor.trim_end_matches('/').to_string());
    let ty = activity.get("type").and_then(|v| v.as_str());
    let bytes = canonical_json_bytes(activity);
    let id = stored_activity_id(state, activity);

    state
        .social
        .store_inbox_activity(&id, actor.as_deref(), ty, bytes.clone())?;
    // Only Create/Announce are timeline entries. Update/Delete are stored as
    // inbox records and applied to the feeds by `apply_activity_object_semantics`.
    let timeline_item = matches!(ty, Some("Create") | Some("Announce"));
    if timeline_item && is_public_activity(activity) {
        let _ = state.social.remove_network_copy(activity);
        let already_present = if ty == Some("Create") {
            activity_object_ref_id(activity)
                .map(|obj_id| {
                    state
                        .social
                        .feed_has_create_for_object(&obj_id)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        } else {
            false
        };
        if !already_present {
            let _ = state
                .social
                .insert_federated_feed_item(&id, actor.as_deref(), bytes);
        }
    }
    Ok(())
}

#[cfg(test)]
mod p2p_sync_identity_tests {
    use super::*;
    #[test]
    fn sync_rejects_forged_authors_and_objects_but_allows_federated_reactions() {
        let actor = "https://remote.test/users/alice";
        let mut activity = serde_json::json!({"id": "https://remote.test/activities/one", "actor": actor, "type": "Announce", "object": "https://elsewhere.test/notes/one"});
        assert!(p2p_activity_identity_allowed(&activity, actor));
        activity["type"] = serde_json::json!("Like");
        assert!(p2p_activity_identity_allowed(&activity, actor));
        activity["type"] = serde_json::json!("Create");
        assert!(!p2p_activity_identity_allowed(&activity, actor));
        activity["object"] = serde_json::json!({"id": "https://remote.test/notes/one", "attributedTo": "https://remote.test/users/bob"});
        assert!(!p2p_activity_identity_allowed(&activity, actor));
        activity["object"]["attributedTo"] = serde_json::json!(actor);
        assert!(p2p_activity_identity_allowed(&activity, actor));
        activity["actor"] = serde_json::json!("https://remote.test/users/bob");
        assert!(!p2p_activity_identity_allowed(&activity, actor));
    }
}

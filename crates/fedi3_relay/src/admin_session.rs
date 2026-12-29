/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Browser session of the administration panel.
//!
//! The panel exchanges the admin token for a signed cookie, so the token is neither
//! stored in the browser nor readable by a script. The cookie is limited to `/admin`,
//! which is never forwarded to the users' devices, and it counts only together with a
//! header that another site cannot send.
use super::*;
use hmac::Mac;

const COOKIE: &str = "fedi3_admin";
const HEADER: &str = "x-fedi3-admin";
const TTL_SECS: i64 = 12 * 3600;

fn signature(admin_token: &str, payload: &str) -> String {
    let mut mac = <hmac::Hmac<Sha256> as hmac::KeyInit>::new_from_slice(admin_token.as_bytes())
        .expect("HMAC accepts keys of any length");
    mac.update(b"fedi3-admin-session.v1|");
    mac.update(payload.as_bytes());
    let bytes = mac.finalize().into_bytes();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `expiry.nonce.signature`: changing the admin token ends every session.
fn issue(admin_token: &str, now_secs: i64) -> String {
    let nonce = &generate_token()[..32];
    let payload = format!("{}.{nonce}", now_secs + TTL_SECS);
    format!("{payload}.{}", signature(admin_token, &payload))
}

fn is_valid(admin_token: &str, session: &str, now_secs: i64) -> bool {
    let Some((payload, provided)) = session.rsplit_once('.') else {
        return false;
    };
    let in_time = payload
        .split_once('.')
        .and_then(|(expiry, _)| expiry.parse::<i64>().ok())
        .is_some_and(|expiry| expiry > now_secs);
    ct_eq_str(&signature(admin_token, payload), provided) && in_time
}

pub(super) fn is_authorized(admin_token: &str, headers: &HeaderMap) -> bool {
    headers.contains_key(HEADER)
        && headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .any(|(name, value)| name == COOKIE && is_valid(admin_token, value, now_ms() / 1000))
}

fn cookie(value: &str, max_age: i64, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{COOKIE}={value}; Path=/admin; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}")
}

/// A direct connection to the loopback address has no TLS; any other one follows the
/// public address of the relay.
fn needs_secure(cfg: &RelayConfig, headers: &HeaderMap) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let loopback =
        host.starts_with("127.0.0.1") || host.starts_with("localhost") || host.starts_with("[::1]");
    !loopback && origin_for_links_with_cfg(cfg, headers).0 == "https"
}

/// `POST /admin/session`, with the admin token as bearer.
pub(super) async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let audit = match admin_guard(&state, &peer, &headers, "admin_login", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    // A session cannot renew itself for ever.
    let Some(token) = state
        .cfg
        .admin_token
        .as_deref()
        .filter(|_| bearer_token(&headers).is_some())
    else {
        return (StatusCode::UNAUTHORIZED, "admin token required").into_response();
    };
    audit.done(&state, "admin_login", None, None).await;
    let session = cookie(
        &issue(token, now_ms() / 1000),
        TTL_SECS,
        needs_secure(&state.cfg, &headers),
    );
    (
        [(header::SET_COOKIE, session)],
        axum::Json(serde_json::json!({ "expires_in_secs": TTL_SECS })),
    )
        .into_response()
}

/// `DELETE /admin/session`
pub(super) async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let expired = cookie("", 0, needs_secure(&state.cfg, &headers));
    ([(header::SET_COOKIE, expired)], "ok").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_session_ends_and_cannot_be_forged() {
        let session = issue(TOKEN, 1000);
        assert!(is_valid(TOKEN, &session, 1001));
        assert!(!is_valid(TOKEN, &session, 1000 + TTL_SECS));
        assert!(!is_valid("another token", &session, 1001));
        let (_, rest) = session.split_once('.').unwrap();
        assert!(!is_valid(TOKEN, &format!("99999999999.{rest}"), 1001));
        for broken in ["", ".", "..", "1.2", "9999999999.x."] {
            assert!(!is_valid(TOKEN, broken, 1), "{broken}");
        }
    }

    #[test]
    fn the_cookie_needs_the_header_of_the_panel() {
        let value = format!("other=1; {COOKIE}={}", issue(TOKEN, now_ms() / 1000));
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, value.parse().unwrap());
        assert!(!is_authorized(TOKEN, &headers));
        headers.insert(HEADER, HeaderValue::from_static("1"));
        assert!(is_authorized(TOKEN, &headers));
        assert!(!is_authorized("another token", &headers));
    }
}

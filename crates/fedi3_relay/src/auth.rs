/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Tokens and administrator access.
use super::*;

#[derive(Clone, Debug, Default)]
pub(super) struct AuditMeta {
    pub(super) request_id: Option<String>,
    pub(super) correlation_id: Option<String>,
    pub(super) user_agent: Option<String>,
}

pub(super) fn audit_meta_from_headers(headers: &HeaderMap) -> AuditMeta {
    AuditMeta {
        request_id: headers
            .get("x-request-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string()),
        correlation_id: headers
            .get("x-correlation-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string()),
        user_agent: headers
            .get("user-agent")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string()),
    }
}

pub(super) fn is_authorized_admin(cfg: &RelayConfig, headers: &HeaderMap) -> bool {
    let Some(expected) = cfg.admin_token.as_deref() else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }
    token_matches(expected, bearer_token(headers).as_deref())
        || admin_session::is_authorized(expected, headers)
}

pub(super) fn is_valid_username(user: &str) -> bool {
    if user.is_empty() || user.len() > 64 {
        return false;
    }
    user.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

pub(super) fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let v = headers
        .get("Authorization")?
        .to_str()
        .ok()?
        .trim()
        .to_string();
    let v = v
        .strip_prefix("Bearer ")
        .or_else(|| v.strip_prefix("bearer "))?;
    let v = v.trim();
    if v.is_empty() {
        None
    } else {
        Some(v.to_string())
    }
}

/// Constant-time comparison for credentials. Length differences are not
/// secret; the byte comparison itself must not short-circuit (H-14 / B5).
pub(super) fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.ct_eq(b).into()
}

pub(super) fn ct_eq_str(a: &str, b: &str) -> bool {
    ct_eq_bytes(a.as_bytes(), b.as_bytes())
}

pub(super) fn token_matches(expected: &str, provided: Option<&str>) -> bool {
    match provided {
        Some(p) if !p.is_empty() => ct_eq_str(expected, p),
        _ => false,
    }
}

pub(super) fn generate_token() -> String {
    // 24 random bytes -> 48 hex chars
    let mut b = [0u8; 24];
    use rand::Rng as _;
    rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut b);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

pub(super) fn token_hash_hex(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    let bytes = hasher.finalize();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Access of remote clients: tokens, sessions and allowed origins.
use super::*;

/// Request extension set when a valid client token authenticated the request.
#[derive(Clone, Debug)]
pub(crate) struct ClientSession(pub crate::client_auth::TokenInfo);

pub(super) const CORS_ALLOW_METHODS: &str = "GET, HEAD, POST, OPTIONS";

// Deliberately excludes `X-Fedi3-Internal`: a web page must never use the internal token.
pub(super) const CORS_ALLOW_HEADERS: &str = "Authorization, Content-Type, Accept, Last-Event-ID";

pub(super) const CORS_EXPOSE_HEADERS: &str = "WWW-Authenticate, Retry-After, X-Request-Id";

pub(super) fn add_cors_headers(mut resp: Response<Body>, origin: &str) -> Response<Body> {
    let Ok(origin) = HeaderValue::from_str(origin) else {
        return resp;
    };
    let h = resp.headers_mut();
    h.insert(http::header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    h.append(http::header::VARY, HeaderValue::from_static("Origin"));
    h.insert(
        http::header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static(CORS_EXPOSE_HEADERS),
    );
    resp
}

/// Answer a CORS preflight on the client API. Returns `None` when the request is not a
/// preflight (no `Origin` or no `Access-Control-Request-Method`), so it is routed normally.
pub(super) fn client_api_preflight(
    state: &ApState,
    req: &Request<Body>,
    allowed_origin: Option<&str>,
) -> Option<Response<Body>> {
    req.headers().get(http::header::ORIGIN)?;
    let requested = req
        .headers()
        .get(http::header::ACCESS_CONTROL_REQUEST_METHOD)?
        .to_str()
        .ok()
        .and_then(|m| Method::from_bytes(m.trim().as_bytes()).ok());
    let route_ok = requested.as_ref().is_some_and(|m| {
        crate::client_auth::client_route(m, req.uri().path(), &state.cfg.username).is_some()
    });
    // A header list that is not valid UTF-8 is refused, not ignored.
    let headers_ok = req
        .headers()
        .get(http::header::ACCESS_CONTROL_REQUEST_HEADERS)
        .is_none_or(|v| {
            v.to_str().is_ok_and(|v| {
                v.split(',')
                    .map(str::trim)
                    .filter(|h| !h.is_empty())
                    .all(|h| {
                        CORS_ALLOW_HEADERS
                            .split(", ")
                            .any(|a| a.eq_ignore_ascii_case(h))
                    })
            })
        });
    let Some(origin) = allowed_origin.filter(|_| route_ok && headers_ok) else {
        return Some(simple(StatusCode::FORBIDDEN, "CORS preflight refused"));
    };
    let mut resp = Response::new(Body::empty());
    *resp.status_mut() = StatusCode::NO_CONTENT;
    let h = resp.headers_mut();
    h.insert(
        http::header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static(CORS_ALLOW_METHODS),
    );
    h.insert(
        http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(CORS_ALLOW_HEADERS),
    );
    h.insert(
        http::header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("600"),
    );
    h.append(
        http::header::VARY,
        HeaderValue::from_static("Access-Control-Request-Method, Access-Control-Request-Headers"),
    );
    Some(add_cors_headers(resp, origin))
}

pub(super) fn bearer_error(status: StatusCode, error: &str, description: &str) -> Response<Body> {
    let mut resp = axum::Json(serde_json::json!({
        "error": error,
        "error_description": description,
    }))
    .into_response();
    *resp.status_mut() = status;
    let challenge =
        format!("Bearer realm=\"fedi3\", error=\"{error}\", error_description=\"{description}\"");
    if let Ok(v) = HeaderValue::from_str(&challenge) {
        resp.headers_mut().insert(http::header::WWW_AUTHENTICATE, v);
    }
    resp
}

/// A client token travels in clear text unless the hop to the core is protected. Accept it
/// from loopback, through the relay tunnel (TLS to the relay), over P2P transports (no TCP
/// peer address: encrypted by the transport) or behind a TLS proxy that sets
/// `X-Forwarded-Proto: https`. This guards against misconfiguration, not against an attacker.
pub(super) fn client_token_transport_ok(req: &Request<Body>) -> bool {
    if req
        .extensions()
        .get::<AuthenticatedRelayForward>()
        .is_some()
    {
        return true;
    }
    let Some(axum::extract::ConnectInfo(peer)) = req
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
    else {
        return true;
    };
    if peer.ip().is_loopback() {
        return true;
    }
    req.headers()
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .next_back()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("https")
        })
}

/// Authenticate `Authorization: Bearer f3c_…` client tokens and map them onto the internal
/// authorization used by the handlers, restricted to the client API allowlist and the
/// token's scopes. Requests without a client token pass through unchanged.
pub(super) fn client_token_gate(
    state: &ApState,
    req: &mut Request<Body>,
) -> std::result::Result<(), Response<Body>> {
    use crate::client_auth::{self, ClientRoute};
    let Some(token) = client_auth::bearer_client_token(req.headers()).map(str::to_owned) else {
        return Ok(());
    };
    let path = req.uri().path().to_string();
    let route = client_auth::client_route(req.method(), &path, &state.cfg.username);
    let audit = |ok: bool, status: &str, detail: &str| {
        let _ = state.social.insert_audit_event(
            "client_auth",
            None,
            None,
            None,
            ok,
            Some(status),
            Some(detail),
        );
    };
    if !client_token_transport_ok(req) {
        audit(false, "403", "client token over plain HTTP");
        return Err(bearer_error(
            StatusCode::FORBIDDEN,
            "invalid_request",
            "client tokens require HTTPS",
        ));
    }
    let info = match client_auth::authenticate(&state.social, &token) {
        Ok(Ok(info)) => info,
        Ok(Err(e)) => {
            state.net.auth_failure();
            audit(false, "401", e.description());
            return Err(bearer_error(
                StatusCode::UNAUTHORIZED,
                "invalid_token",
                e.description(),
            ));
        }
        Err(e) => {
            warn!("client token lookup failed: {e:#}");
            return Err(simple(
                StatusCode::SERVICE_UNAVAILABLE,
                "token store unavailable",
            ));
        }
    };
    match route {
        None if path.starts_with("/_fedi3/") => {
            audit(
                false,
                "403",
                &format!("internal-only endpoint, token {}", info.id),
            );
            return Err(bearer_error(
                StatusCode::FORBIDDEN,
                "insufficient_scope",
                "endpoint not available to client tokens",
            ));
        }
        // Public routes: the token grants nothing there, serve them as anonymous.
        None => {
            req.headers_mut().remove(http::header::AUTHORIZATION);
            req.headers_mut().remove("X-Fedi3-Internal");
            return Ok(());
        }
        Some(ClientRoute::Scoped(scope)) if !info.has_scope(scope) => {
            return Err(bearer_error(
                StatusCode::FORBIDDEN,
                "insufficient_scope",
                "token lacks the write scope",
            ));
        }
        Some(ClientRoute::Scoped(_)) => {
            let Ok(v) = HeaderValue::from_str(&state.internal_token) else {
                return Err(simple(StatusCode::INTERNAL_SERVER_ERROR, "internal token"));
            };
            req.headers_mut().insert("X-Fedi3-Internal", v);
        }
        Some(ClientRoute::AnyToken) => {
            req.headers_mut().remove("X-Fedi3-Internal");
        }
    }
    req.headers_mut().remove(http::header::AUTHORIZATION);
    req.extensions_mut().insert(ClientSession(info));
    Ok(())
}

pub(super) fn no_store(mut resp: Response<Body>) -> Response<Body> {
    resp.headers_mut().insert(
        http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    resp
}

pub(super) fn json_error(status: StatusCode, msg: &str) -> Response<Body> {
    let mut resp = axum::Json(serde_json::json!({ "error": msg })).into_response();
    *resp.status_mut() = status;
    resp
}

pub(super) fn client_session_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    let actor = canonical_actor_url(&state.cfg);
    if let Some(ClientSession(info)) = req.extensions().get::<ClientSession>() {
        return no_store(
            axum::Json(serde_json::json!({
                "auth": "client_token",
                "actor": actor,
                "username": state.cfg.username,
                "token": info,
            }))
            .into_response(),
        );
    }
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    no_store(
        axum::Json(serde_json::json!({
            "auth": "internal",
            "actor": actor,
            "username": state.cfg.username,
            "token": null,
        }))
        .into_response(),
    )
}

/// Logout: a client revokes the token it is using.
pub(super) fn client_session_revoke(state: &ApState, req: Request<Body>) -> Response<Body> {
    let Some(ClientSession(info)) = req.extensions().get::<ClientSession>() else {
        return bearer_error(
            StatusCode::UNAUTHORIZED,
            "invalid_token",
            "client token required",
        );
    };
    match crate::client_auth::revoke_token(&state.social, &info.id) {
        Ok(Some(info)) => {
            let _ = state.social.insert_audit_event(
                "client_token",
                None,
                None,
                None,
                true,
                Some("revoked"),
                Some(&format!("self-revoke {}", info.id)),
            );
            no_store(axum::Json(info).into_response())
        }
        Ok(None) => json_error(StatusCode::NOT_FOUND, "token not found"),
        Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
    }
}

pub(super) fn client_tokens_list(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match crate::client_auth::list_tokens(&state.social) {
        Ok(items) => no_store(axum::Json(serde_json::json!({ "items": items })).into_response()),
        Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
    }
}

pub(super) async fn client_tokens_create(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Ok(bytes) = axum::body::to_bytes(body, 4096).await else {
        return json_error(StatusCode::BAD_REQUEST, "invalid body");
    };
    let request: crate::client_auth::CreateTokenRequest = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => return json_error(StatusCode::BAD_REQUEST, &format!("invalid json: {e}")),
    };
    match crate::client_auth::create_token(&state.social, request) {
        Ok(issued) => {
            let _ = state.social.insert_audit_event(
                "client_token",
                None,
                None,
                None,
                true,
                Some("created"),
                Some(&format!("{} ({})", issued.info.id, issued.info.name)),
            );
            let mut resp = no_store(axum::Json(issued).into_response());
            *resp.status_mut() = StatusCode::CREATED;
            resp
        }
        Err(e) => json_error(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

/// `POST /_fedi3/client/tokens/{id}/revoke` and `POST /_fedi3/client/tokens/{id}/rotate`.
pub(super) fn client_token_action(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    let rest = req
        .uri()
        .path()
        .trim_start_matches("/_fedi3/client/tokens/")
        .to_string();
    let Some((id, action)) = rest.split_once('/') else {
        return simple(StatusCode::NOT_FOUND, "not found");
    };
    let audit = |status: &str| {
        let _ = state.social.insert_audit_event(
            "client_token",
            None,
            None,
            None,
            true,
            Some(status),
            Some(id),
        );
    };
    match action {
        "revoke" => match crate::client_auth::revoke_token(&state.social, id) {
            Ok(Some(info)) => {
                audit("revoked");
                no_store(axum::Json(info).into_response())
            }
            Ok(None) => json_error(StatusCode::NOT_FOUND, "token not found"),
            Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
        },
        "rotate" => match crate::client_auth::rotate_token(&state.social, id) {
            Ok(Some(issued)) => {
                audit("rotated");
                no_store(axum::Json(issued).into_response())
            }
            Ok(None) => json_error(StatusCode::NOT_FOUND, "token not found"),
            Err(e) => json_error(StatusCode::CONFLICT, &e.to_string()),
        },
        _ => simple(StatusCode::NOT_FOUND, "not found"),
    }
}

pub(super) fn client_cors_get(state: &ApState, req: Request<Body>) -> Response<Body> {
    if let Err(resp) = require_internal(state, req.headers()) {
        return resp;
    }
    match crate::client_auth::cors_origins(&state.social) {
        Ok(origins) => axum::Json(serde_json::json!({ "origins": origins })).into_response(),
        Err(e) => json_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
    }
}

pub(super) async fn client_cors_post(state: &ApState, req: Request<Body>) -> Response<Body> {
    #[derive(serde::Deserialize)]
    struct Body_ {
        origins: Vec<String>,
    }
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }
    let Ok(bytes) = axum::body::to_bytes(body, 16 * 1024).await else {
        return json_error(StatusCode::BAD_REQUEST, "invalid body");
    };
    let parsed: Body_ = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => return json_error(StatusCode::BAD_REQUEST, &format!("invalid json: {e}")),
    };
    match crate::client_auth::set_cors_origins(&state.social, &parsed.origins) {
        Ok(origins) => axum::Json(serde_json::json!({ "origins": origins })).into_response(),
        Err(e) => json_error(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

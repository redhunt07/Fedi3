/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Public landing page served at the relay root.
//!
//! Before this module existed, `GET /` fell through to the wildcard forwarder
//! and answered 404 on every relay, so anyone following a link from the
//! fediverse landed on an empty page. The page is embedded in the binary on
//! purpose: it must work on Caddy, YunoHost and bare deployments alike, with
//! no extra volume or static-file mount.
//!
//! The page is HTML and CSS; the live mesh view adds one same-origin script
//! (`/assets/landing/live.js`) that polls `/_fedi3/relay/live`. That keeps the
//! page working under the CSP documented in `.env.example`, because
//! `script-src` falls back to `default-src 'self'`. Without JavaScript the page
//! still renders and links the raw JSON snapshot.
//! Screenshots are reused from `docs/assets` instead of being duplicated.

use std::net::SocketAddr;
use std::sync::OnceLock;

use axum::{
    body::Bytes,
    extract::{ConnectInfo, Path, RawQuery, State},
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Redirect, Response},
};

use super::{
    client_ip, forward_to_user, is_valid_username, maybe_redirect_canonical,
    origin_for_links_with_cfg, user_from_host, AppState,
};

const PAGE_EN: &str = include_str!("landing/index_en.html");
const PAGE_IT: &str = include_str!("landing/index_it.html");
const PAGE_INVITE: &str = include_str!("landing/invite.html");
const STYLE: &str = include_str!("landing/style.css");
const LIVE_JS: &str = include_str!("landing/live.js");
const BANNER: &[u8] = include_bytes!("../../../docs/assets/header.svg");
const FAVICON: &[u8] = include_bytes!("../../../app/web/favicon.png");
const SHOT_TIMELINE: &[u8] =
    include_bytes!("../../../docs/assets/screenshots/desktop-timeline.png");
const SHOT_CHAT: &[u8] = include_bytes!("../../../docs/assets/screenshots/desktop-chat.png");
const SHOT_PROFILE: &[u8] = include_bytes!("../../../docs/assets/screenshots/desktop-profile.png");
const SHOT_RELAYS: &[u8] = include_bytes!("../../../docs/assets/screenshots/desktop-relays.png");

#[derive(Clone, Copy)]
enum Lang {
    En,
    It,
}

/// `GET /` — English landing page, or the forwarded root of a user subdomain.
pub(super) async fn root(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    body: Bytes,
) -> Response {
    serve(
        RootRequest {
            state,
            peer,
            method,
            headers,
            raw_query,
            body,
        },
        Lang::En,
        "/",
    )
    .await
}

/// `GET /it` — Italian landing page.
pub(super) async fn root_it(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    method: Method,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
    body: Bytes,
) -> Response {
    serve(
        RootRequest {
            state,
            peer,
            method,
            headers,
            raw_query,
            body,
        },
        Lang::It,
        "/it",
    )
    .await
}

/// `GET /en` — stable alias for the English page.
pub(super) async fn root_en() -> Response {
    Redirect::permanent("/").into_response()
}

/// `GET /invite/:user` — invitation page of an account of this relay: how to
/// install the app and the `fedi3://invite` link that opens it. It shows only
/// the username, which WebFinger already publishes.
pub(super) async fn invite(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(user): Path<String>,
    headers: HeaderMap,
) -> Response {
    let user = user.to_ascii_lowercase();
    if let Some(resp) = maybe_redirect_canonical(
        &state.cfg,
        &headers,
        &Method::GET,
        &format!("/invite/{user}"),
        None,
    ) {
        return resp;
    }
    if !state
        .limiter
        .check(
            client_ip(&state.cfg, &peer, &headers),
            "forward",
            state.cfg.rate_limit_forward_per_min,
        )
        .await
    {
        return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
    }
    if !is_valid_username(&user) || !state.db.is_user_enabled(&user).await.unwrap_or(false) {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let lang = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .map(preferred_lang)
        .unwrap_or(Lang::En);
    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=0, must-revalidate"),
            (header::VARY, "Accept-Language"),
        ],
        render_invite(lang, &format!("{scheme}://{host}"), &user),
    )
        .into_response()
}

/// Browsers list languages in order of preference: the first one we have wins.
fn preferred_lang(accept: &str) -> Lang {
    for item in accept.split(',') {
        let tag = item.trim().to_ascii_lowercase();
        if tag.starts_with("it") {
            return Lang::It;
        }
        if tag.starts_with("en") {
            return Lang::En;
        }
    }
    Lang::En
}

fn render_invite(lang: Lang, origin: &str, user: &str) -> String {
    let app_link = format!(
        "fedi3://invite?relay={}&user={user}",
        urlencoding::encode(origin)
    );
    let texts: [(&str, &str); 11] = match lang {
        Lang::En => [
            ("{{lang}}", "en"),
            ("{{home}}", "/"),
            ("{{title}}", "@{{user}} invited you to Fedi3"),
            ("{{lead}}", "A social network where your account and keys stay on your device, with encrypted chat, stories and the whole fediverse."),
            ("{{step_install}}", "Install the app."),
            ("{{android}}", "Download for Android"),
            ("{{other}}", "Windows, Linux and older phones"),
            ("{{step_open}}", "Come back to this page and open the invitation."),
            ("{{open}}", "Open in Fedi3"),
            ("{{desktop}}", "On a computer, choose “I have an invitation” in the app and paste this link:"),
            ("{{about}}", "What is Fedi3?"),
        ],
        Lang::It => [
            ("{{lang}}", "it"),
            ("{{home}}", "/it"),
            ("{{title}}", "@{{user}} ti ha invitato su Fedi3"),
            ("{{lead}}", "Un social in cui account e chiavi restano sul tuo dispositivo, con chat cifrata, storie e tutto il fediverso."),
            ("{{step_install}}", "Installa l’app."),
            ("{{android}}", "Scarica per Android"),
            ("{{other}}", "Windows, Linux e telefoni meno recenti"),
            ("{{step_open}}", "Torna su questa pagina e apri l’invito."),
            ("{{open}}", "Apri in Fedi3"),
            ("{{desktop}}", "Sul computer scegli «Ho un invito» nell’app e incolla questo link:"),
            ("{{about}}", "Che cos’è Fedi3?"),
        ],
    };
    let mut html = PAGE_INVITE.to_string();
    for (key, value) in texts {
        html = html.replace(key, value);
    }
    html.replace("{{asset_tag}}", asset_tag())
        .replace("{{app_link}}", &escape_html(&app_link))
        .replace("{{user}}", &escape_html(user))
        .replace("{{origin}}", &escape_html(origin))
}

/// `GET /assets/landing/:name` — page assets embedded in the binary.
pub(super) async fn asset(Path(name): Path<String>) -> Response {
    let (body, content_type): (&[u8], &'static str) = match name.as_str() {
        "style.css" => (STYLE.as_bytes(), "text/css; charset=utf-8"),
        "live.js" => (LIVE_JS.as_bytes(), "text/javascript; charset=utf-8"),
        "banner.svg" => (BANNER, "image/svg+xml"),
        "favicon.png" => (FAVICON, "image/png"),
        "timeline.png" => (SHOT_TIMELINE, "image/png"),
        "chat.png" => (SHOT_CHAT, "image/png"),
        "profile.png" => (SHOT_PROFILE, "image/png"),
        "relays.png" => (SHOT_RELAYS, "image/png"),
        _ => return (StatusCode::NOT_FOUND, "not found").into_response(),
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        body.to_vec(),
    )
        .into_response()
}

/// Everything a root request carries. Grouped in a struct so the shared
/// handler stays within clippy's argument limit.
struct RootRequest {
    state: AppState,
    peer: SocketAddr,
    method: Method,
    headers: HeaderMap,
    raw_query: Option<String>,
    body: Bytes,
}

async fn serve(req: RootRequest, lang: Lang, path: &'static str) -> Response {
    let RootRequest {
        state,
        peer,
        method,
        headers,
        raw_query,
        body,
    } = req;
    if let Some(resp) =
        maybe_redirect_canonical(&state.cfg, &headers, &method, path, raw_query.as_deref())
    {
        return resp;
    }

    // In base-domain mode a user subdomain owns its root and every other path:
    // keep forwarding there instead of serving the landing page.
    if let Some(user) = user_from_host(&state.cfg, &headers) {
        if !state
            .limiter
            .check(
                client_ip(&state.cfg, &peer, &headers),
                "forward",
                state.cfg.rate_limit_forward_per_min,
            )
            .await
        {
            return (StatusCode::TOO_MANY_REQUESTS, "rate limited").into_response();
        }
        let query = raw_query.map(|q| format!("?{q}")).unwrap_or_default();
        return forward_to_user(state, user, method, path, query, headers, body).await;
    }

    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }

    let (scheme, host) = origin_for_links_with_cfg(&state.cfg, &headers);
    // The Host header is client controlled; escape before interpolating it
    // into attributes so a crafted authority cannot inject markup.
    let origin = escape_html(&format!("{scheme}://{host}"));
    let users = state.db.count_users().await.unwrap_or(0);
    let html = render(lang, &origin, users);
    // The page embeds the user count and carries content-hashed asset URLs, so
    // it must be revalidated on every visit: a cached copy would keep pointing
    // at the previous stylesheet after a relay upgrade.
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=0, must-revalidate"),
        ],
        html,
    )
        .into_response()
}

/// Content hash of the embedded landing assets: cache busting must follow the
/// bytes, not the release version, or a relay upgraded without a version bump
/// keeps serving the previous stylesheet, script and screenshots for a day.
fn asset_tag() -> &'static str {
    static TAG: OnceLock<String> = OnceLock::new();
    TAG.get_or_init(|| {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for asset in [
            STYLE.as_bytes(),
            LIVE_JS.as_bytes(),
            SHOT_TIMELINE,
            SHOT_CHAT,
            SHOT_PROFILE,
            SHOT_RELAYS,
        ] {
            for byte in asset {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        format!("{hash:012x}")
    })
}

fn render(lang: Lang, origin: &str, users: u64) -> String {
    let template = match lang {
        Lang::En => PAGE_EN,
        Lang::It => PAGE_IT,
    };
    template
        .replace("{{origin}}", origin)
        .replace("{{version}}", env!("CARGO_PKG_VERSION"))
        .replace("{{asset_tag}}", asset_tag())
        .replace("{{users}}", &users.to_string())
}

fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_both_languages_with_placeholders_replaced() {
        for lang in [Lang::En, Lang::It] {
            let html = render(lang, "https://relay.example", 7);
            assert!(html.contains("https://relay.example/"));
            assert!(!html.contains("{origin}"));
            assert!(html.contains("hreflang=\"it\" href=\"https://relay.example/it\""));
            assert!(html.contains("hreflang=\"en\" href=\"https://relay.example/\""));
            assert!(html.contains(
                "property=\"og:image\" content=\"https://relay.example/assets/landing/timeline.png\""
            ));
            assert!(!html.contains("{{version}}"));
            assert!(!html.contains("{{asset_tag}}"));
            assert!(html.contains("style.css?v="));
            assert!(!html.contains("{{users}}"));
            assert!(html.contains(": 7"));
        }
    }

    #[test]
    fn invitation_links_to_the_app_and_escapes_the_host() {
        for (accept, text) in [
            ("it-IT,it;q=0.9,en;q=0.8", "ti ha invitato"),
            ("de,en;q=0.5,it;q=0.3", "invited you"),
            ("fr", "invited you"),
        ] {
            let html = render_invite(preferred_lang(accept), "https://relay.example", "alice");
            assert!(html.contains(text), "{accept}");
            assert!(html.contains(
                "href=\"fedi3://invite?relay=https%3A%2F%2Frelay.example&amp;user=alice\""
            ));
            assert!(!html.contains("{{"));
        }
        let html = render_invite(Lang::En, "https://relay.example\"><script>", "alice");
        assert!(!html.contains("<script>"));
    }

    #[test]
    fn escapes_host_injection() {
        assert_eq!(
            escape_html("https://relay.example\"><script>"),
            "https://relay.example&quot;&gt;&lt;script&gt;"
        );
    }

    #[test]
    fn assets_are_embedded_and_non_empty() {
        assert!(!STYLE.is_empty());
        assert!(!LIVE_JS.is_empty());
        assert!(!BANNER.is_empty());
        assert!(!SHOT_TIMELINE.is_empty());
        assert!(!SHOT_RELAYS.is_empty());
    }

    #[tokio::test]
    async fn every_image_on_the_page_is_served() {
        for template in [PAGE_EN, PAGE_IT] {
            for part in template.split("src=\"/assets/landing/").skip(1) {
                let name = part.split(['"', '?']).next().unwrap_or_default();
                let response = asset(Path(name.to_string())).await;
                assert_eq!(response.status(), StatusCode::OK, "{name}");
            }
        }
    }
}

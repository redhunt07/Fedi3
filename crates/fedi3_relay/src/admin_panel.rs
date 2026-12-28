/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Web administration, embedded in the binary like the landing page.
//!
//! The page is public and holds no data: everything it shows comes from `/admin/*`, after
//! the login of `admin_session.rs`.
use super::*;

const PAGE: &str = include_str!("admin_panel/index.html");
const STYLE: &str = include_str!("admin_panel/style.css");
const APP: &str = include_str!("admin_panel/app.js");
const CHARTS: &str = include_str!("admin_panel/charts.js");
const TEXTS: &str = include_str!("admin_panel/texts.js");
const ICON: &[u8] = include_bytes!("../../../app/web/favicon.png");

/// Only files of this relay, no inline code, no frames: names and posts written by
/// strangers are shown here.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
                   connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'";

fn file(body: &'static [u8], content_type: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            // An updated relay must not run with the files of the previous one.
            (header::CACHE_CONTROL, "no-cache"),
            (header::CONTENT_SECURITY_POLICY, CSP),
        ],
        body,
    )
        .into_response()
}

/// `GET /admin`
pub(super) async fn page() -> Response {
    let mut resp = file(PAGE.as_bytes(), "text/html; charset=utf-8");
    resp.headers_mut().insert(
        HeaderName::from_static("x-robots-tag"),
        HeaderValue::from_static("noindex"),
    );
    resp
}

/// `GET /admin/assets/:name`
pub(super) async fn asset(Path(name): Path<String>) -> Response {
    const JS: &str = "text/javascript; charset=utf-8";
    match name.as_str() {
        "style.css" => file(STYLE.as_bytes(), "text/css; charset=utf-8"),
        "app.js" => file(APP.as_bytes(), JS),
        "charts.js" => file(CHARTS.as_bytes(), JS),
        "texts.js" => file(TEXTS.as_bytes(), JS),
        "icon.png" => file(ICON, "image/png"),
        _ => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

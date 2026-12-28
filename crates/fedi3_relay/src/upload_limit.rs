/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Memory that large request bodies may take together. Bodies are held whole, and without
//! a common limit a few dozen uploads would end the process.
use super::*;

const MIB: usize = 1024 * 1024;
/// Smaller bodies, such as every federated activity, are never held back.
const SMALL_BODY: usize = MIB;
/// How long an upload waits for the others to end.
const TURN_WAIT: Duration = Duration::from_secs(10);
/// A sender that stops half way must not keep its share.
const IDLE_LIMIT: Duration = Duration::from_secs(30);

/// MiB to set aside, or none for a small body. An undeclared length may reach the maximum.
fn share(cfg: &RelayConfig, method: &Method, headers: &HeaderMap) -> Option<u32> {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return None;
    }
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok());
    let chunked = headers.contains_key(header::TRANSFER_ENCODING);
    let length = declared.unwrap_or(if chunked { cfg.max_body_bytes } else { 0 });
    // A declared length above the maximum is refused before it is read.
    (length > SMALL_BODY).then(|| {
        length
            .min(cfg.max_body_bytes)
            .div_ceil(MIB)
            .min(cfg.upload_memory_mb) as u32
    })
}

pub(super) async fn limit_uploads(
    State(state): State<AppState>,
    req: axum::http::Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(share) = share(&state.cfg, req.method(), req.headers()) else {
        return next.run(req).await;
    };
    let turn = state.upload_memory.acquire_many(share);
    let Ok(Ok(_share)) = tokio::time::timeout(TURN_WAIT, turn).await else {
        UPLOADS_REFUSED.fetch_add(1, Ordering::Relaxed);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "10")],
            "too many uploads in progress",
        )
            .into_response();
    };
    let req = req.map(|body| {
        let chunks = futures_util::stream::unfold(body.into_data_stream(), |mut body| async {
            match tokio::time::timeout(IDLE_LIMIT, body.next()).await {
                Ok(chunk) => chunk.map(|chunk| (chunk, body)),
                Err(e) => Some((Err(axum::Error::new(e)), body)),
            }
        });
        axum::body::Body::from_stream(chunks)
    });
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_cfg;

    #[test]
    fn only_large_bodies_take_a_share() {
        let mut cfg = test_cfg();
        cfg.max_body_bytes = 64 * MIB;
        cfg.upload_memory_mb = 256;
        let with = |name: &str, value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
            headers
        };
        let post = |headers: &HeaderMap| share(&cfg, &Method::POST, headers);
        assert_eq!(post(&with("content-length", "4096")), None);
        assert_eq!(post(&HeaderMap::new()), None);
        assert_eq!(post(&with("content-length", "3000000")), Some(3));
        assert_eq!(post(&with("content-length", "999999999999")), Some(64));
        assert_eq!(post(&with("transfer-encoding", "chunked")), Some(64));
        let get = share(&cfg, &Method::GET, &with("content-length", "3000000"));
        assert_eq!(get, None);
        // A single upload must always fit.
        cfg.upload_memory_mb = 16;
        assert_eq!(
            share(&cfg, &Method::PUT, &with("content-length", "60000000")),
            Some(16)
        );
    }
}

//! Authenticated client demand starts a bounded batch; idle relays do not scan queues.
use super::*;

pub(super) struct Session {
    user: String,
    nonce: String,
    envelope_version: u8,
    next_batch_ms: i64,
    first_pull: bool,
}

pub(super) async fn register(state: &AppState, user: &str, conn_id: u64, headers: &HeaderMap) {
    let version = if headers
        .get("x-fedi3-spool-envelope")
        .and_then(|v| v.to_str().ok())
        == Some("2")
    {
        2
    } else {
        1
    };
    let nonce = headers
        .get("sec-websocket-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    state.spool_sessions.lock().await.insert(
        conn_id,
        Session {
            user: user.to_owned(),
            nonce,
            envelope_version: version,
            next_batch_ms: 0,
            first_pull: true,
        },
    );
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PullRequest {
    user: String,
    tunnel_nonce: String,
}

pub(super) async fn handle(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(request): axum::Json<PullRequest>,
) -> Response {
    if !operations::authorized(&state, &request.user, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if request.tunnel_nonce.is_empty() || request.tunnel_nonce.len() > 256 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if !state
        .limiter
        .check(client_ip(&state.cfg, &peer, &headers), "spool_pull", 120)
        .await
    {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let id = state
        .spool_sessions
        .lock()
        .await
        .iter()
        .find(|(_, s)| {
            s.user == request.user && s.nonce == request.tunnel_nonce && s.envelope_version == 2
        })
        .map(|(id, _)| *id);
    let Some(id) = id else {
        return (StatusCode::CONFLICT, "authenticated tunnel not ready").into_response();
    };
    start_batch(&state, &request.user, id).await;
    match state.db.spool_stats(&request.user).await {
        Ok((pending,_))=>(StatusCode::ACCEPTED,axum::Json(serde_json::json!({"pending":pending,"retry_after_secs":if pending==0 {60} else {15}}))).into_response(),
        Err(_)=>StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// Older clients already request their authenticated chat spool immediately at startup.
pub(super) async fn legacy_request(state: &AppState, user: &str) {
    let id = state.tunnels.read().await.get(user).map(|t| t.conn_id);
    if let Some(id) = id {
        let legacy = state
            .spool_sessions
            .lock()
            .await
            .get(&id)
            .is_some_and(|s| s.user == user && s.envelope_version < 2);
        if legacy {
            start_batch(state, user, id).await;
        }
    }
}

async fn start_batch(state: &AppState, user: &str, id: u64) {
    let target = state
        .tunnel_connections
        .read()
        .await
        .get(&id)
        .filter(|t| t.user == user && !t.closed.is_cancelled())
        .map(|t| t.handle.clone());
    let Some(target) = target else {
        return;
    };
    let (version, rearm) = {
        let mut sessions = state.spool_sessions.lock().await;
        let Some(session) = sessions.get_mut(&id) else {
            return;
        };
        if session.user != user || session.next_batch_ms > now_ms() {
            return;
        }
        session.next_batch_ms = now_ms().saturating_add(15_000);
        let rearm = session.first_pull && session.envelope_version >= 2;
        session.first_pull = false;
        (session.envelope_version, rearm)
    };
    let state = state.clone();
    let user = user.to_owned();
    tokio::spawn(async move {
        if rearm {
            let owner = user.clone();
            if state
                .db
                .run(move |db| db.rearm_spool_dispatch(&owner))
                .await
                .is_err()
            {
                return;
            }
        }
        spool_delivery::flush_selected(state, user, target, version).await;
    });
}

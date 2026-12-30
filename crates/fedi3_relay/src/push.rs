/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Wakeups for the phones whose app is closed.
//!
//! The relay itself speaks to the push service of the phone, Google's or the
//! one of a UnifiedPush app, over Web Push. The key it signs with is its own and
//! is created at the first use, so no relay needs an account or a shared secret.
//! A wakeup says only that there is something to read.
use super::*;
use axum::Json;
use fedi3_protocol::webpush::{self, VapidKey, WebPushKeys};

/// Two wakeups closer than this become one at the end of the pause, so that a
/// call right after a message still rings.
const PAUSE: Duration = Duration::from_secs(5);
/// The app renews its registration often; this only forgets phones that are gone
/// without the push service saying so.
const REGISTRATION_TTL_MS: i64 = 180 * 24 * 3600 * 1000;
/// A push service that does not answer is asked again: a call cannot wait for
/// the next message.
const RETRIES: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];
const VAPID_KEY: &str = "push_vapid_private_key";

pub(super) struct Push {
    tasks: Semaphore,
    vapid: tokio::sync::OnceCell<VapidKey>,
    /// Per account, when the last wakeup left or the one that is waiting will.
    pace: std::sync::Mutex<HashMap<String, Instant>>,
}

impl Default for Push {
    fn default() -> Self {
        Self {
            tasks: Semaphore::new(32),
            vapid: Default::default(),
            pace: Default::default(),
        }
    }
}

impl Push {
    /// How long the wakeup of `user` has to wait, or `None` when one that is
    /// already waiting covers it.
    fn turn(&self, user: &str, now: Instant) -> Option<Duration> {
        let mut pace = self.pace.lock().unwrap_or_else(|e| e.into_inner());
        if pace.len() > 4096 {
            pace.retain(|_, last| *last + PAUSE > now);
        }
        let at = match pace.get(user) {
            Some(last) if *last > now => return None,
            Some(last) => (*last + PAUSE).max(now),
            None => now,
        };
        pace.insert(user.to_string(), at);
        Some(at - now)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PushRegistration {
    provider: String,
    token: String,
    #[serde(default)]
    installation_id: Option<String>,
    #[serde(default)]
    expires_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    webpush_keys: Option<WebPushKeys>,
}

/// The gateway of the operator, for the services the relay does not speak to
/// itself (Apple).
pub(super) fn gateway_config() -> Option<(String, String)> {
    let url = std::env::var("FEDI3_RELAY_PUSH_GATEWAY_URL").ok()?;
    let url = reqwest::Url::parse(&url).ok()?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let token = std::env::var("FEDI3_RELAY_PUSH_GATEWAY_TOKEN").ok()?;
    if token.len() < 32 {
        return None;
    }
    Some((url.to_string(), token))
}

/// Empty when the operator turned push off.
pub(super) fn providers() -> Vec<String> {
    enabled_providers(
        std::env::var("FEDI3_RELAY_PUSH_PROVIDERS").ok().as_deref(),
        gateway_config().is_some(),
    )
}

fn enabled_providers(setting: Option<&str>, gateway: bool) -> Vec<String> {
    setting
        .unwrap_or("unifiedpush,apns")
        .split(',')
        .map(str::trim)
        .filter(|name| *name == "unifiedpush" || *name == "apns" && gateway)
        .map(str::to_owned)
        .collect()
}

async fn vapid(state: &AppState) -> Result<&VapidKey> {
    state
        .push
        .vapid
        .get_or_try_init(|| async {
            let new = VapidKey::generate();
            let stored = state
                .db
                .run(move |db| db.relay_meta_init(VAPID_KEY, new.private_b64()))
                .await?;
            VapidKey::from_private_b64(&stored)
        })
        .await
}

pub(super) async fn push_config(State(state): State<AppState>) -> Response {
    let providers = providers();
    let vapid = match vapid(&state).await {
        Ok(key) => key.public_b64(),
        Err(error) => {
            warn!("push key unavailable: {error:#}");
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    };
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({
            "enabled": !providers.is_empty(),
            "providers": providers,
            "vapid_public_key": vapid,
        })),
    )
        .into_response()
}

pub(super) async fn push_status(
    State(state): State<AppState>,
    Path(user): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !operations::authorized(&state, &user, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match state.db.spool_stats(&user).await {
        Ok((items, _)) => (
            [(header::CACHE_CONTROL, "no-store")],
            Json(serde_json::json!({"pending_items":items})),
        )
            .into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

fn installation_id(value: Option<&str>) -> Option<&str> {
    let value = value.unwrap_or("legacy");
    ((value == "legacy" || (16..=128).contains(&value.len()))
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(value)
}

pub(super) async fn push_register(
    State(state): State<AppState>,
    Path(user): Path<String>,
    headers: HeaderMap,
    Json(mut registration): Json<PushRegistration>,
) -> Response {
    if !operations::authorized(&state, &user, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !matches!(registration.provider.as_str(), "unifiedpush" | "apns")
        || registration.token.is_empty()
        || registration.token.len() > 2048
        || registration.token.chars().any(char::is_control)
    {
        return (StatusCode::BAD_REQUEST, "invalid registration").into_response();
    }
    if !providers().contains(&registration.provider) {
        return (StatusCode::SERVICE_UNAVAILABLE, "provider disabled").into_response();
    }
    if registration.provider == "unifiedpush" {
        if ensure_fetch_target_allowed(&registration.token, false)
            .await
            .is_err()
            || webpush::validate_endpoint(&registration.token).is_err()
        {
            return (StatusCode::BAD_REQUEST, "invalid push endpoint").into_response();
        }
        // Topic-style distributors (some ntfy versions) take the plain wakeup and
        // return no keys.
        if let Some(keys) = registration.webpush_keys.as_ref() {
            if webpush::validate_keys(keys).is_err() {
                return (StatusCode::BAD_REQUEST, "invalid webpush encryption keys")
                    .into_response();
            }
        }
    } else if registration.token.len() < 32
        || registration.token.len() > 512
        || registration.token.len() % 2 != 0
        || !registration.token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return (StatusCode::BAD_REQUEST, "invalid APNs token").into_response();
    }
    let Some(installation) = installation_id(registration.installation_id.as_deref()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let installation = installation.to_owned();
    // Atomic update of this installation only; other devices remain registered.
    registration.expires_at_ms = now_ms().saturating_add(REGISTRATION_TTL_MS);
    let raw = serde_json::to_string(&registration).expect("registration JSON");
    if state
        .db
        .update_push_registration(&user, &installation, Some(raw))
        .await
        .is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let expires_at_ms = registration.expires_at_ms;
    confirm(&state, user, registration).await;
    (
        StatusCode::OK,
        Json(serde_json::json!({"expires_at_ms": expires_at_ms})),
    )
        .into_response()
}

/// Shows the phone that wakeups reach it: until one does, the app goes on asking
/// the relay by itself.
async fn confirm(state: &AppState, user: String, registration: PushRegistration) {
    if registration.provider != "unifiedpush"
        || !state.limiter.check(user.clone(), "push_confirm", 10).await
    {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = state.shutdown.cancelled() => {},
            _ = wake_device(&state, &user, registration) => {},
        }
    });
}

pub(super) async fn push_unregister(
    State(state): State<AppState>,
    Path(user): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !operations::authorized(&state, &user, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let supplied = headers.get("X-Fedi3-Push-Installation");
    let Some(installation) = installation_id(match supplied {
        Some(v) => match v.to_str() {
            Ok(v) => Some(v),
            Err(_) => return StatusCode::BAD_REQUEST.into_response(),
        },
        None => None,
    }) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match state
        .db
        .update_push_registration(&user, installation, None)
        .await
    {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

/// Something the user wants to hear of now: a message, a call, a notification.
pub(super) fn notify_user(state: &AppState, user: &str) {
    if providers().is_empty() {
        return;
    }
    let Some(wait) = state.push.turn(user, Instant::now()) else {
        return;
    };
    let state = state.clone();
    let user = user.to_string();
    tokio::spawn(async move {
        let work = async {
            tokio::time::sleep(wait).await;
            let Ok(_permit) = state.push.tasks.acquire().await else {
                return;
            };
            wake_devices(&state, &user).await;
        };
        tokio::select! {
            _ = state.shutdown.cancelled() => {},
            _ = tokio::time::timeout(Duration::from_secs(100), work) => {},
        }
    });
}

/// A post for the timeline is waiting. An Android phone reads it when the app is
/// opened, so only the phones behind the gateway of the operator hear of it.
pub(super) fn notify_spooled(state: &AppState, user: &str) {
    if gateway_config().is_none() {
        return;
    }
    let state = state.clone();
    let user = user.to_string();
    tokio::spawn(async move {
        tokio::select! {
            _ = state.shutdown.cancelled() => {},
            _ = wake_behind_gateway(&state, &user) => {},
        }
    });
}

pub(super) async fn retry_push_worker(state: AppState) {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut cursor = String::new();
    loop {
        tokio::select! { _=state.shutdown.cancelled()=>break, _=tick.tick()=>{} }
        if gateway_config().is_none() {
            continue;
        }
        let cutoff =
            now_ms().saturating_sub(state.cfg.spool_ttl_secs.min(30 * 86400) as i64 * 1000);
        let users = match state.db.pending_push_users(cursor.clone(), cutoff).await {
            Ok(users) => users,
            Err(_) => continue,
        };
        if users.is_empty() {
            cursor.clear();
            continue;
        }
        cursor = users.last().cloned().unwrap_or_default();
        let jobs = futures_util::stream::iter(users)
            .map(|user| {
                let state = state.clone();
                async move {
                    if !state.tunnels.read().await.contains_key(&user) {
                        wake_behind_gateway(&state, &user).await;
                    }
                }
            })
            .buffer_unordered(8)
            .collect::<Vec<_>>();
        tokio::select! {_=state.shutdown.cancelled()=>break,_=jobs=>{}}
    }
}

/// The registrations still valid, of the devices behind the gateway or of the others.
async fn registrations(state: &AppState, user: &str, gateway: bool) -> Vec<PushRegistration> {
    let enabled = providers();
    let stored = state
        .db
        .push_registrations(user)
        .await
        .unwrap_or_else(|error| {
            warn!(%user, "push registrations unavailable: {error:#}");
            Vec::new()
        });
    stored
        .iter()
        .filter_map(|raw| serde_json::from_str::<PushRegistration>(raw).ok())
        .filter(|r| {
            r.expires_at_ms > now_ms()
                && enabled.contains(&r.provider)
                && (r.provider == "apns") == gateway
        })
        .collect()
}

async fn wake_devices(state: &AppState, user: &str) {
    let own = registrations(state, user, false).await;
    // Side by side: a slow service must not hold back the other phones.
    futures_util::future::join(
        futures_util::future::join_all(own.into_iter().map(|r| wake_device(state, user, r))),
        async {
            if gateway_config().is_some() {
                wake_behind_gateway(state, user).await;
            }
        },
    )
    .await;
}

async fn wake_device(state: &AppState, user: &str, registration: PushRegistration) {
    let mut pauses = RETRIES.iter();
    loop {
        let failure = match send(state, &registration).await {
            Ok(status) if status.is_success() => return,
            Ok(status) if matches!(status.as_u16(), 404 | 410) => {
                forget(state, user, &registration).await;
                return;
            }
            Ok(status) if status.is_server_error() || status.as_u16() == 429 => {
                format!("status {status}")
            }
            Ok(status) => {
                warn!(%user, %status, "push service refused the wakeup");
                return;
            }
            Err(error) => format!("{error:#}"),
        };
        let Some(pause) = pauses.next() else {
            warn!(%user, "push service not reached: {failure}");
            return;
        };
        tokio::time::sleep(*pause).await;
    }
}

async fn send(state: &AppState, registration: &PushRegistration) -> Result<StatusCode> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    let client = CLIENT.get_or_init(|| {
        fedi3_protocol::net::guard_client(reqwest::Client::builder(), false)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .expect("valid HTTP client configuration")
    });
    let endpoint = webpush::validate_endpoint(&registration.token)?;
    let ttl = state.cfg.spool_ttl_secs;
    let Some(keys) = registration.webpush_keys.as_ref() else {
        return webpush::send_plain(client, &endpoint, ttl).await;
    };
    let target = webpush::target(endpoint, keys)?;
    let message = webpush::encrypt(&target, webpush::WAKE_PAYLOAD)?;
    // Push services ask who to write to about a sender that misbehaves.
    let subject = state
        .cfg
        .public_url
        .as_deref()
        .filter(|url| url.starts_with("https://"))
        .unwrap_or("mailto:admin@localhost");
    webpush::send_webpush(client, &target, &message, vapid(state).await?, subject, ttl).await
}

/// The app was removed or asked for a new address, which it registers itself.
async fn forget(state: &AppState, user: &str, registration: &PushRegistration) {
    let current = registrations(state, user, false).await;
    if !current
        .iter()
        .any(|r| r.token == registration.token && r.installation_id == registration.installation_id)
    {
        return;
    }
    let installation = registration.installation_id.as_deref().unwrap_or("legacy");
    if let Err(error) = state
        .db
        .update_push_registration(user, installation, None)
        .await
    {
        warn!(%user, "old push registration not removed: {error:#}");
    }
}

async fn wake_behind_gateway(state: &AppState, user: &str) {
    let Some((url, token)) = gateway_config() else {
        return;
    };
    let registrations = registrations(state, user, true).await;
    if registrations.is_empty()
        || !state
            .limiter
            .check(user.to_string(), "push_wakeup", 1)
            .await
    {
        return;
    }
    let Ok(_permit) = state.push.tasks.try_acquire() else {
        return;
    };
    for registration in registrations {
        // One slow provider must not starve the other installations.
        let _ = tokio::time::timeout(
            Duration::from_secs(3),
            send_to_gateway(state, &url, &token, registration),
        )
        .await;
    }
}

async fn send_to_gateway(state: &AppState, url: &str, token: &str, registration: PushRegistration) {
    let client = fedi3_protocol::net::guard_client(reqwest::Client::builder(), false)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4))
        .build();
    let Ok(client) = client else {
        return;
    };
    if ensure_fetch_target_allowed(url, false).await.is_err() {
        return;
    }
    // The gateway owns provider credentials, endpoint allowlisting and coalescing.
    let result = client
        .post(url)
        .bearer_auth(token)
        .json(&serde_json::json!({
            "provider": registration.provider, "token": registration.token,
            "event": "sync", "ttl_secs": state.cfg.spool_ttl_secs.min(86400),
            "webpush_keys": registration.webpush_keys
        }))
        .send()
        .await;
    if !matches!(result, Ok(ref r) if r.status().is_success()) {
        warn!("mobile wakeup gateway unavailable; spool retained");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_wakeups_become_one_and_none_is_lost() {
        let push = Push::default();
        let start = Instant::now();
        assert_eq!(push.turn("alice", start), Some(Duration::ZERO));
        assert_eq!(push.turn("bob", start), Some(Duration::ZERO));
        // A call one second after a message leaves at the end of the pause.
        let second = start + Duration::from_secs(1);
        assert_eq!(push.turn("alice", second), Some(Duration::from_secs(4)));
        assert_eq!(push.turn("alice", start + Duration::from_secs(2)), None);
        // It has left: the next one waits for its own pause.
        let left = start + Duration::from_secs(6);
        assert_eq!(push.turn("alice", left), Some(Duration::from_secs(4)));
        let quiet = start + Duration::from_secs(60);
        assert_eq!(push.turn("alice", quiet), Some(Duration::ZERO));
    }

    #[test]
    fn android_needs_no_gateway_and_can_be_turned_off() {
        assert_eq!(enabled_providers(None, false), ["unifiedpush"]);
        assert_eq!(enabled_providers(None, true), ["unifiedpush", "apns"]);
        assert_eq!(enabled_providers(Some("apns"), false), [""; 0]);
        assert_eq!(enabled_providers(Some(""), true), [""; 0]);
    }

    #[tokio::test]
    async fn the_key_is_created_once_and_kept() {
        let (state, _dir) = crate::tests::test_state(crate::tests::test_cfg()).await;
        let first = vapid(&state).await.unwrap().public_b64().to_string();
        let restarted = AppState {
            push: Default::default(),
            ..state
        };
        assert_eq!(vapid(&restarted).await.unwrap().public_b64(), first);
    }
}

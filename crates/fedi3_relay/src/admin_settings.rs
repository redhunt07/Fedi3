/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Settings of the relay: what the environment set, and what an administrator can change
//! without a restart.
use super::*;

const REGISTER_KEY: &str = "admin:allow_self_register";

/// A switch shared by every copy of the configuration.
#[derive(Clone)]
pub(super) struct Switch {
    configured: bool,
    current: Arc<std::sync::atomic::AtomicBool>,
}

impl Switch {
    pub(super) fn new(configured: bool) -> Self {
        Self {
            configured,
            current: Arc::new(configured.into()),
        }
    }

    pub(super) fn get(&self) -> bool {
        self.current.load(Ordering::Relaxed)
    }

    /// `None` goes back to the environment.
    fn set(&self, value: Option<bool>) {
        self.current
            .store(value.unwrap_or(self.configured), Ordering::Relaxed);
    }
}

/// Reads the changes again: another relay process may share the database.
pub(super) async fn load(state: &AppState) {
    match state.db.relay_meta_get(REGISTER_KEY).await {
        Ok(value) => state
            .cfg
            .allow_self_register
            .set(value.and_then(|v| v.parse().ok())),
        Err(e) => warn!("administration settings not read: {e:#}"),
    }
}

/// `GET /admin/settings`. Secrets are only said to be set or not.
pub(super) async fn get_settings(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(resp) = admin_guard(&state, &peer, &headers, "admin_get_settings", None).await {
        return resp;
    }
    let cfg = &state.cfg;
    axum::Json(serde_json::json!({
        "allow_self_register": {
            "value": cfg.allow_self_register.get(),
            "configured": cfg.allow_self_register.configured,
        },
        "environment": {
            "general": {
                "FEDI3_RELAY_PUBLIC_URL": cfg.public_url,
                "FEDI3_RELAY_BASE_DOMAIN": cfg.base_domain,
                "FEDI3_RELAY_BIND": cfg.bind.to_string(),
                "FEDI3_RELAY_TRUST_PROXY_HEADERS": cfg.trust_proxy_headers,
                "FEDI3_RELAY_MAX_BODY_BYTES": cfg.max_body_bytes,
                "FEDI3_RELAY_HSTS_MAX_AGE_SECS": cfg.hsts_max_age_secs,
            },
            "storage": {
                "FEDI3_RELAY_DB_DRIVER": driver_name(cfg.db_driver),
                "FEDI3_RELAY_MEDIA_BACKEND": cfg.media_backend,
                "FEDI3_RELAY_MEDIA_MAX_BYTES_PER_USER": cfg.media_max_bytes_per_user,
                "FEDI3_RELAY_SPOOL_MAX_ROWS_PER_USER": cfg.spool_max_rows_per_user,
                "FEDI3_RELAY_SPOOL_MAX_BYTES_PER_USER": cfg.spool_max_bytes_per_user,
                "FEDI3_RELAY_SPOOL_DELIVERED_KEEP_DAYS": cfg.spool_delivered_keep_days,
                "FEDI3_RELAY_NOTES_TTL_SECS": cfg.relay_notes_ttl_secs,
                "FEDI3_RELAY_ADMIN_AUDIT_TTL_SECS": cfg.admin_audit_ttl_secs,
            },
            "limits": {
                "FEDI3_RELAY_RL_REGISTER_PER_MIN": cfg.rate_limit_register_per_min,
                "FEDI3_RELAY_RL_TUNNEL_PER_MIN": cfg.rate_limit_tunnel_per_min,
                "FEDI3_RELAY_RL_INBOX_PER_MIN": cfg.rate_limit_inbox_per_min,
                "FEDI3_RELAY_RL_FORWARD_PER_MIN": cfg.rate_limit_forward_per_min,
                "FEDI3_RELAY_RL_ADMIN_PER_MIN": cfg.rate_limit_admin_per_min,
                "FEDI3_RELAY_MAX_INBOX_FANOUT": cfg.max_inbox_fanout,
                "FEDI3_RELAY_MAX_INFLIGHT_PER_USER": cfg.max_inflight_per_user,
                "FEDI3_RELAY_TUNNEL_TIMEOUT_SECS": cfg.tunnel_timeout_secs,
            },
            "network": {
                "FEDI3_RELAY_SEED_RELAYS": cfg.seed_relays,
                "FEDI3_RELAY_PEER_SYNC_SECS": cfg.peer_sync_secs,
                "FEDI3_RELAY_PEER_MAX_HOPS": cfg.peer_max_hops,
                "FEDI3_RELAY_SEARCH_BACKEND": cfg.search_backend,
                "FEDI3_RELAY_REDIS_URL": cfg.redis_url.is_some(),
                "FEDI3_RELAY_TELEMETRY_TOKEN": cfg.telemetry_token.is_some(),
                "FEDI3_RELAY_PUSH_GATEWAY_URL": operations::gateway_config().is_some(),
                "FEDI3_P2P_INFRA_PEER_ID": cfg.p2p_infra_peer_id,
            },
        },
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(super) struct SettingsReq {
    /// `null` goes back to the environment.
    allow_self_register: Option<bool>,
}

/// `PUT /admin/settings`
pub(super) async fn put_settings(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<SettingsReq>,
) -> Response {
    let audit = match admin_guard(&state, &peer, &headers, "admin_set_registrations", None).await {
        Ok(audit) => audit,
        Err(resp) => return resp,
    };
    let value = req
        .allow_self_register
        .map(|v| v.to_string())
        .unwrap_or_default();
    if let Err(e) = state.db.relay_meta_set(REGISTER_KEY, &value).await {
        return db_unavailable(&e);
    }
    state.cfg.allow_self_register.set(req.allow_self_register);
    let detail = if state.cfg.allow_self_register.get() {
        "open"
    } else {
        "closed"
    };
    audit
        .done(&state, "admin_set_registrations", None, Some(detail))
        .await;
    (StatusCode::OK, "ok").into_response()
}

pub(super) fn driver_name(driver: DbDriver) -> &'static str {
    match driver {
        DbDriver::Sqlite => "sqlite",
        DbDriver::Postgres => "postgres",
    }
}

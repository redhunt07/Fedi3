/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Move to a new relay and the old addresses.
use super::*;

#[derive(Debug, serde::Serialize)]
pub(super) struct MigrationStatusResp {
    pub(super) actor: String,
    pub(super) key_id: String,
    pub(super) did: Option<String>,
    pub(super) domain: String,
    pub(super) public_base_url: String,
    pub(super) followers_count: u64,
    pub(super) legacy_followers_count: u64,
    pub(super) also_known_as: Vec<String>,
    pub(super) legacy_aliases: Vec<String>,
    pub(super) relay_migration: RelayMigrationStatus,
    pub(super) legacy_guides: serde_json::Value,
}

#[derive(Debug, serde::Serialize)]
pub(super) struct RelayMigrationStatus {
    pub(super) has_previous_actor_alias: bool,
    pub(super) note: String,
}

pub(super) async fn migration_status(state: &ApState, req: Request<Body>) -> Response<Body> {
    let (parts, _body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let base = state.cfg.public_base_url.trim_end_matches('/').to_string();
    let actor = format!("{base}/users/{}", state.cfg.username);
    let key_id = format!("{actor}#main-key");
    let did = fedi3_did(state);
    let followers_count = state.social.count_followers().unwrap_or(0);
    let legacy_followers_count = state
        .social
        .count_legacy_followers()
        .unwrap_or(followers_count);

    let also_known_as = state.cfg.also_known_as.clone();
    let legacy_aliases = also_known_as
        .iter()
        .filter(|v| v.starts_with("http://") || v.starts_with("https://"))
        .filter(|v| !v.contains(&base))
        .cloned()
        .collect::<Vec<_>>();

    let has_previous_actor_alias = also_known_as
        .iter()
        .any(|v| v.contains("/users/") && v != &actor);
    let relay_note = if legacy_followers_count > 0 && !has_previous_actor_alias {
        "Hai follower legacy: per cambiare relay usa migrazione (Move + alsoKnownAs) e mantieni il vecchio relay attivo per un po' (movedTo/redirect).".to_string()
    } else {
        "Ok".to_string()
    };

    // Generic, UI-friendly guides for common legacy implementations.
    // We cannot force a uniform UX across servers, so we provide the canonical data and steps.
    let legacy_guides = serde_json::json!({
      "common": {
        "new_account_actor": actor,
        "new_account_acct": format!("acct:{}@{}", state.cfg.username, state.cfg.domain),
        "alias_on_new": "Assicurati che il nuovo account Fedi3 esponga l'account legacy in alsoKnownAs (config `legacy_aliases`).",
        "move_on_old": "Sul vecchio account legacy avvia la procedura di 'spostamento/migrazione' verso il nuovo account (se supportata) o pubblica un post fissato con link al nuovo account."
      },
      "mastodon": {
        "notes": [
          "Mastodon usa l'ActivityPub Move per trasferire follower (quando l'istanza lo consente).",
          "Se l'istanza ha 'authorized fetch', potrebbe richiedere che il nuovo actor sia raggiungibile e firmi i fetch."
        ],
        "inputs": {
          "new_actor_url": actor,
          "new_handle": format!("{}@{}", state.cfg.username, state.cfg.domain)
        }
      },
      "pleroma_akkoma": {
        "notes": [
          "Pleroma/Akkoma supportano migrazione in modo simile (Move + aliases), ma UI e policy variano per istanza.",
          "Se non supportato, usa redirect/alias e annuncio pubblico."
        ],
        "inputs": {
          "new_actor_url": actor,
          "new_handle": format!("{}@{}", state.cfg.username, state.cfg.domain)
        }
      },
      "misskey": {
        "notes": [
          "Misskey e fork non sono uniformi sulla migrazione follower; in molte installazioni il flusso è diverso da Mastodon.",
          "Fedi3 resta compatibile ActivityPub: in assenza di migrazione follower automatica, usa alias + annuncio + (opzionale) follow-back automation."
        ],
        "inputs": {
          "new_actor_url": actor,
          "new_handle": format!("{}@{}", state.cfg.username, state.cfg.domain)
        }
      }
    });

    axum::Json(MigrationStatusResp {
        actor,
        key_id,
        did,
        domain: state.cfg.domain.clone(),
        public_base_url: base,
        followers_count,
        legacy_followers_count,
        also_known_as,
        legacy_aliases,
        relay_migration: RelayMigrationStatus {
            has_previous_actor_alias,
            note: relay_note,
        },
        legacy_guides,
    })
    .into_response()
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct LegacyAliasesSetReq {
    pub(super) aliases: Vec<String>,
}

pub(super) async fn migration_legacy_aliases_set(
    state: &ApState,
    req: Request<Body>,
) -> Response<Body> {
    let (parts, body) = req.into_parts();
    if let Err(resp) = require_internal(state, &parts.headers) {
        return resp;
    }

    let body_bytes = match axum::body::to_bytes(body, 64 * 1024).await {
        Ok(b) => b,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid body"),
    };
    let mut input: LegacyAliasesSetReq = match serde_json::from_slice(&body_bytes) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "invalid json"),
    };

    // Normalize + validate.
    input.aliases.retain(|s| {
        let s = s.trim();
        !s.is_empty() && (s.starts_with("http://") || s.starts_with("https://"))
    });
    input.aliases = input
        .aliases
        .into_iter()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| s.len() <= 2048)
        .collect();
    input.aliases.sort();
    input.aliases.dedup();
    if input.aliases.len() > 10 {
        input.aliases.truncate(10);
    }

    let json = match serde_json::to_string(&input.aliases) {
        Ok(v) => v,
        Err(_) => return simple(StatusCode::BAD_REQUEST, "encode failed"),
    };
    if let Err(e) = state.social.set_local_meta("legacy_aliases_json", &json) {
        return simple(StatusCode::BAD_GATEWAY, &format!("db error: {e}"));
    }

    // Note: the embedded server config is immutable at runtime; restart is required to affect actor JSON.
    axum::Json(serde_json::json!({
      "ok": true,
      "aliases": input.aliases,
      "restart_required": true
    }))
    .into_response()
}

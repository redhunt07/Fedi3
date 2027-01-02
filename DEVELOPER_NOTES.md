# Fedi3 - Developer notes

## Index
- [Overview](#overview)
- [Key paths](#key-paths)
- [Common commands](#common-commands)
- [Docs map](#docs-map)
- [Testing](#testing)
- [Development practices](#development-practices)
- [Workflows](#workflows)
- [Module inventory (summary)](#module-inventory-summary)
- [Entry points](#entry-points)
- [Configs](#configs)
- [HTTP endpoints (quick map)](#http-endpoints-quick-map)
- [Glossary](#glossary)
- [Debugging tips](#debugging-tips)
- [Quick setup checklist](#quick-setup-checklist)
- [Troubleshooting quick hits](#troubleshooting-quick-hits)
- [Dependency map (high level)](#dependency-map-high-level)
- [Relay env key notes](#relay-env-key-notes)
- [Core and app config notes](#core-and-app-config-notes)

## Overview
Fedi3 is a federated social app with a local Rust core (AP + P2P + cache),
a public relay for compatibility, and a Flutter UI client. The repo is a Rust
workspace plus a Flutter app and deployment assets.

## Key paths
- `app/`: Flutter client (UI, state, services, platform runners).
- `app/tool/screenshots/`: renders the documentation screenshots with demonstration accounts.
- `crates/fedi3_core/`: local Rust core (FFI to app).
- `crates/fedi3_relay/`: public relay service (includes the `/admin` web panel
  under `src/admin_panel/` and the admin API modules `admin_*.rs`).
- `crates/fedi3_relayctl/`: `relayctl`, the relay admin/debug CLI (ships in the
  relay Docker image). See `docs/relay_admin.md`.
- `crates/fedi3_protocol/`: shared protocol types.
- `crates/fedi3_media/`: shared media codec/compression, previews and call media policy.
- `crates/fedi3_p2p_infra/`: P2P infra mailbox/peer services.
- `deploy/`: Dockerfiles, compose, entrypoints, infra assets.
- `relays/`: shared relay directory (`relays.json`) and contribution guide.
- `starter-packs/`: accounts suggested to new users (`starter_packs.json`, copied to `app/assets/`).
- `scripts/`: build and ops scripts (core build, relay smoke test, backups).
- `site/`: generated public website (GitHub Pages) with its content modules, renderer and assets; see `docs/website.md`.
- `dist/`, `target/`: build outputs. Avoid editing.
- `.env.example`: relay config template (used by docker compose).

## Common commands
### Relay (Docker)
```
cp .env.example .env
docker compose up -d --build
```

Smoke test:
```
scripts/relay_smoke_test.sh https://relay.example.com <ADMIN_TOKEN>
```

### Core (local Rust)
```
scripts/build_core.ps1   # Windows
scripts/build_core.sh    # Linux
```

The app loads the core binary via FFI at runtime.

### App (Flutter)
```
cd app
flutter pub get
flutter run
```

## Docs map
- `docs/getting_started.md`: quick start (relay + app).
- `docs/deploy_server.md`: automated server install (Debian/Arch, mode choice).
- `docs/deploy_yunohost.md`: YunoHost install with external nginx TLS.
- `docs/deploy_relay.md`: full relay config, TLS, monitoring.
- `docs/deploy_core.md`: local core runtime and health endpoints.
- `docs/app_guide.md`: app usage and Linux build steps.
- `docs/feed_ranking.md`: order of Home and Reels (Highlights), its formula and what it never uses;
  also "What I missed" (`catchup.rs`) and the boosts of one post shown once.
- `docs/post_quantum.md`: hybrid encryption and signatures, what they cover and what they do not.
- `docs/multi_device_sync.md`: multi-device identity, QR pairing and chat spool contract.
- `docs/ops_backup_restore.md`: backup/restore guidance.
- `docs/troubleshooting.md`: common issues.
- `docs/it/`: Italian counterparts of every document.
- `docs/audit/`: historical audit reports and remediation plans.
- `docs/openapi.yaml`: OpenAPI 3.1 specification for core and relay; client-token
  operations carry `x-fedi3-client-scope` (checked by `scripts/check_openapi_client_scopes.py`).
- `docs/remote_access.md`: client tokens, scopes, revocation/rotation and CORS for remote clients.
- `docs/media_codec.md`: media codec/compression policy, previews and call profiles.
- `docs/design/p2p_reference_review.md`: P2P call/chat/screen-sharing architecture
  review and adoption options against a reference open-source P2P suite.
- `docs/design/p2p_implementation_plan.md`: phased implementation plan (TURN per user,
  Android screen sharing, direct signalling, conference, handover, revocation).
- `docs/relay_directory.md`: shared relay directory, latency ranking and discovery.
- `docs/promotion.md`: launch kit for directories, fediverse presence and post templates.
- `docs/website.md`: generated public site, screenshots, build, deploy and checks.
- `docs/audit/README.md`: index of verification reports; `docs/releases/`: release notes.
- `docs/distribution.md`: packages, F-Droid, AUR and Debian notes.

## Testing
- Repeatable source release gates: `bash scripts/verify_release.sh`; see
  `docs/it/release_checklist.md` and `docs/release_checklist.md`.
- Flutter: `app/test/` (run via `flutter test` in `app/`).
- Rust: standard `cargo test` from repo root (workspace).

## Development practices
- Prefer editing source under `app/` and `crates/`; avoid touching `dist/` and
  `target/` (generated artifacts).
- Relay settings are driven by `.env` and `docker-compose.yml`.
- Health endpoints for core and relay are documented in `docs/deploy_core.md`
  and `docs/deploy_relay.md`.

## Workflows
### Debug core (local)
- Build core: `scripts/build_core.ps1` or `scripts/build_core.sh`
- Run the app and watch the core logs from the app console.
- Health checks (local): `/healthz`, `/readyz`, `/_fedi3/health`

### Develop relay (Docker)
- Configure `.env` then `docker compose up -d --build`
- Logs: `docker compose logs --tail=200 relay` (service name in compose)
- Smoke test: `scripts/relay_smoke_test.sh https://relay.example.com <TOKEN>`

### Release notes (high level)
- Windows build scripts in `scripts/release_build_windows.ps1`
- Linux build scripts in `scripts/release_build_linux.sh` and AppImage helpers
  in `scripts/build_appimage.sh` and `build_appimage.sh`

## Module inventory (summary)
### Rust
- `crates/fedi3_core/`: local core (AP, P2P, storage, HTTP, FFI bridge).
- `crates/fedi3_relay/`: relay service, media storage, relay mesh.
- `crates/fedi3_protocol/`: protocol types and shared models.
- `crates/fedi3_media/`: media codec/compression shared by core and relay.
- `crates/fedi3_p2p_infra/`: P2P mailbox and infra services.
- `crates/fedi3_push_gateway/`: reference push gateway for older relays (no APNs). The relay speaks Web Push itself (`fedi3_relay/src/push.rs`).
- `crates/fedi3_relayctl/`: relay admin and debug CLI.

### Flutter
- `app/lib/core/`: FFI and core API bindings.
- `app/lib/services/`: app services (telemetry, encryption, backup, relay admin).
- `app/lib/state/`: state stores.
- `app/lib/ui/`: UI root, screens, widgets, theme, and utils.

## Entry points
### Rust
- `crates/fedi3_relay/src/main.rs`: relay service main.
- `crates/fedi3_p2p_infra/src/main.rs`: P2P infra main.
- `crates/fedi3_core/src/lib.rs`: core library entry used by FFI.
- `crates/fedi3_core/src/bin/`: dev tools (client, post note, resolve actor).

### Flutter
- `app/lib/main.dart`: Flutter app entry.
- `app/lib/ui/app_root.dart`: UI root widget wiring.
- `app/lib/ui/shell.dart`: app shell and layout composition.

## Configs
- `.env.example` -> `.env`: relay configuration template.
- `docker-compose.yml`: relay + infra orchestration with Compose profiles
  (`relay`, `p2p`, `caddy`, `turn`, `search`); `COMPOSE_PROFILES` in `.env`
  selects the installation mode.
- `app/lib/model/core_config.dart`: app-side core config model.
- `app/l10n.yaml`: Flutter localization configuration.

## HTTP endpoints (quick map)
### Core (local)
- `GET /healthz`
- `GET /readyz`
- `GET /_fedi3/health` (requires `X-Fedi3-Internal`)
- `GET /_fedi3/net/metrics` or `/_fedi3/net/metrics.prom` (requires `X-Fedi3-Internal`)
- `GET /_fedi3/resilience` (internal): current relay, backup relay and own-domain
  identity; `GET /_fedi3/anchor[?base=]` and `GET /_fedi3/anchor/verify[?base=]`
  prepare and check the identity files (`relay_standby.rs`, `ap/anchor.rs`).
- `GET /_fedi3/feeds`, `POST /_fedi3/feeds/tags|lists|lists/members` and
  `GET /_fedi3/timeline/tag|list`: followed hashtags and lists of accounts
  (`ap/followed.rs`, `social_db/followed.rs`); tabs in `app/lib/ui/widgets/feed_tabs_bar.dart`.
- `GET /_fedi3/news`, `GET /_fedi3/news/items|item|export` and
  `POST /_fedi3/news/feeds|feeds/add|folders|marks|read|refresh|import` (internal only):
  the news reader (`news.rs` downloads, `news/parse.rs` reads RSS/Atom/JSON Feed/OPML,
  `social_db/news.rs`, `ap/news.rs`). `news_feeds` and `news_marks` replicate across
  devices; `news_items` are a local cache each device fills from the sites, and only
  when the app asks. UI in `app/lib/ui/widgets/news/` and `app/lib/ui/screens/news_*`;
  article HTML is cleaned by `app/lib/utils/news_html.dart` before it is shown.
- `/_fedi3/client/tokens`, `/_fedi3/client/cors` (owner, `X-Fedi3-Internal`) and
  `/_fedi3/client/session` (remote clients, `Authorization: Bearer f3c_…`); the allowlist
  of client-token routes is `client_route` in `crates/fedi3_core/src/client_auth.rs`.

### Relay
- `GET /healthz` (public liveness probe)
- `GET /readyz` (public readiness probe, generic message)
- `GET /_fedi3/relay/metrics.prom` (requires `Authorization: Bearer <ADMIN_TOKEN>`)
- `GET /_fedi3/relay/stats` (relay mesh visibility)
- `GET /admin` web panel; `GET /admin/assets/:name` its embedded files
- `/admin/*` admin API (requires the admin token as `Authorization: Bearer`, or
  the `fedi3_admin` session cookie from `POST /admin/session` plus header
  `X-Fedi3-Admin: 1`): `overview`, `analytics`, `diagnostics`, `settings`,
  `logs` (+`logs/level`), `queues`, `federation`, `media`, `notes`, `users`,
  `reports`, `blocks`, `peers`, `audit`, `reindex`. Hourly history is in
  `relay_stats_hourly`. Pending queue messages are never deleted.

## Glossary
- Core: local Rust runtime used by the app (AP + P2P + cache).
- Relay: public service for federation compatibility and routing.
- P2P: peer-to-peer layer for direct sync.
- Relay mesh: server-side HTTP peering and synchronization among relays.
- Mailbox: P2P infra component for message routing.

## Debugging tips
- Relay logs: `docker compose logs --tail=200 relay` (service name in compose).
- Caddy logs: `docker compose logs --tail=200 caddy`.
- Core health: use endpoints in "HTTP endpoints" with the internal header.
- Check relay mesh: `/_fedi3/relay/stats` includes `peer_id` from `/_fedi3/relay/p2p_infra`.

## Quick setup checklist
### Windows
- Install Flutter SDK and required Windows build tools.
- `cd app && flutter pub get && flutter run`
- Build core: `scripts/build_core.ps1`

### Linux
- Install Flutter and desktop deps (see `docs/app_guide.md`).
- `cd app && flutter pub get && flutter run`
- Build core: `scripts/build_core.sh`

## Troubleshooting quick hits
- Relay not reachable: confirm DNS, ports 80/443, and `FEDI3_DOMAIN`.
- Compose starts nothing: set `COMPOSE_PROFILES=relay,p2p,caddy` (or
  `relay,caddy`/`p2p`; behind YunoHost use `relay,p2p`) in `.env` or pass the
  matching `--profile` flags.
- ACME/TLS errors: check `docker compose logs --tail=200 caddy`.
- Core not responding: verify core build ran and check `/healthz`.
- Media issues: validate media backend config in `.env`.
- Relay mesh not syncing: check `/_fedi3/relay/stats` and relay logs.

## Dependency map (high level)
- Flutter app -> FFI -> `fedi3_core` (local runtime).
- Core -> relay (ActivityPub compatibility + routing).
- Relay -> DB + media backend + optional mesh + TURN.

## Relay env key notes
- `FEDI3_DOMAIN`: public relay domain used by Caddy and public URLs.
- `FEDI3_RELAY_ADMIN_TOKEN`: admin auth for health/metrics and admin ops.
- `FEDI3_RELAY_TELEMETRY_TOKEN`: optional token for telemetry endpoints.
- `FEDI3_RELAY_DB_DRIVER`: database driver (typically `postgres`).
- `FEDI3_RELAY_DB_URL`: optional full connection override. Leave empty in Compose;
  the relay derives its PostgreSQL URL from `FEDI3_RELAY_PG_USER`,
  `FEDI3_RELAY_PG_PASSWORD`, and `FEDI3_RELAY_PG_DB`, escaping credentials.
- Media backend keys: S3/WebDAV/local settings (see `.env.example`).
- Relay peering uses HTTP: `FEDI3_RELAY_SEED_RELAYS`, `FEDI3_RELAY_PEER_SYNC_SECS`,
  `FEDI3_RELAY_PEER_MAX_HOPS` and `/admin/peers`. There is no relay libp2p mesh runtime.

## Core and app config notes
- `internal_token`: core internal auth token used for protected endpoints.
- `public_base_url`: core public base URL used for links.
- `relay_ws`: relay websocket URL used by the core.
- Core start payload fields (app -> core) in `app/lib/model/core_config.dart`:
  `username`, `domain`, `public_base_url`, `relay_ws`, `relay_token`, `bind`,
  `internal_token`, plus optional `display_name`, `summary`, `icon_url`,
  `icon_media_type`, `image_url`, `image_media_type`, `background_url`,
  `background_media_type`, `profile_style`, `profile_fields`,
  `manually_approves_followers`, `blocked_domains`, `blocked_actors`,
  `ap_relays`, `bootstrap_follow_actors`, `previous_public_base_url`,
  `previous_relay_token`, `anchor_actor_url`, `backup_relay`
  (`public_base_url`, `relay_ws`, `relay_token`), `identity_private_key_pem`,
  `chat_identity_public_b64`, `chat_identity_secret_b64` (multi-device
  identity transfer).
- `storage_key_b64` (never persisted with the config): the app reads it from the
  system credential store (`app/lib/state/device_key.dart`) at every start; with
  it the core keeps `identity_private_key.enc` / `p2p_keypair.enc` instead of
  the clear `.pem` / `.pb` files and migrates existing ones (`keys.rs`). On
  Android the key comes from `DeviceKey.kt` (Android Keystore) and also
  encrypts `background_config.json`.
- App settings: surfaced in UI and stored via state stores under `app/lib/state/`.
### Defaults and constraints
- If `public_base_url` is empty, core infers it from `relay_ws`.
- `relay_ws` must include a scheme; core accepts `ws://`, `wss://`, `http://`,
  `https://` for base inference (tunnel expects websocket in practice).
- Defaults when creating a local profile: `http://127.0.0.1:8787` and
  `ws://127.0.0.1:8787`.
- If `internal_token` is empty, core generates a random token.
- `relay_token` is required for a relay tunnel and must be at least 16 chars
  (core runtime check); a P2P-only core may omit it.
- UI validation enforces relay token length >= 16 on onboarding/edit.
- Relay switch guard: core may require `previous_public_base_url` unless
  `allow_relay_switch_without_migration=true`.
  This flag is not exposed in the app UI (core-only config).
### UI mapping
- Onboarding (public base, relay ws): `app/lib/ui/screens/onboarding_screen.dart`.
  Both tokens are generated and never shown; an invite-only relay asks for its
  invite code, which becomes the relay token. The recovery key shown to the user
  is `<identity recovery key>.<relay token>` (`IdentitySync.recoveryCode`).
- Edit relay/config (public base, relay ws, relay token):
  `app/lib/ui/screens/edit_config_screen.dart`
- Security (internal token): `app/lib/ui/screens/security_settings_screen.dart`
- Moderation (blocked domains/actors, muted words): `app/lib/ui/screens/moderation_settings_screen.dart`.
  Muted words are matched by the core (`crates/fedi3_core/src/muted_words.rs`) and, for what is
  already on screen, by `app/lib/utils/muted_words.dart`: keep the two and their tests in step.
  They sync as rows of `muted_actors` under the prefix `fedi3:word:`, because relays and
  devices not yet updated refuse an account batch with a record family they do not know.
- Profile fields (display name, summary, fields, icons):
  `app/lib/ui/screens/profile_edit_screen.dart`
- Networking view (read-only summary): `app/lib/ui/screens/networking_settings_screen.dart`

### Advanced core options (core-only)
- `p2p`: P2P config block (mailbox/cache options).
- `media`: media backend config (relay/local/S3/WebDAV).
- `storage`: storage GC and cache limits.
- `data_dir`: override default data directory.
- `max_date_skew_secs`: HTTP signature clock skew tolerance.
- `http_timeout_secs`: outbound request timeout.
- `max_body_bytes`: inbound request size cap.
- `post_delivery_mode`: `p2p_only` or `p2p_relay`.
- `p2p_relay_fallback_secs`: delay before relay fallback.
- `p2p_cache_ttl_secs`: mailbox cache TTL.
- `global_ingest_max_items_per_actor_per_min` and
  `global_ingest_max_bytes_per_actor_per_min`: rate limits.
- `legacy_aliases`: list of legacy actor URLs for migration.

## Config examples
### Core start payload (minimal)
```json
{
  "username": "alice",
  "domain": "example.invalid",
  "public_base_url": "http://127.0.0.1:8787",
  "relay_ws": "ws://127.0.0.1:8787",
  "relay_token": "example-token-16chars",
  "bind": "127.0.0.1:8788",
  "internal_token": "example-internal-token"
}
```

### Relay .env (minimal)
```
FEDI3_DOMAIN=relay.example.com
FEDI3_RELAY_ADMIN_TOKEN=change_me_admin_token
FEDI3_RELAY_DB_DRIVER=postgres
FEDI3_RELAY_DB_URL=
FEDI3_RELAY_PG_USER=fedi3
FEDI3_RELAY_PG_PASSWORD=change_me
FEDI3_RELAY_PG_DB=fedi3_relay
```

### Core start payload (full example)
```json
{
  "username": "alice",
  "domain": "example.invalid",
  "public_base_url": "https://relay.example.com",
  "previous_public_base_url": "https://old-relay.example.com",
  "previous_relay_token": "old-relay-token-16chars",
  "relay_ws": "wss://relay.example.com",
  "relay_token": "new-relay-token-16chars",
  "bind": "127.0.0.1:8788",
  "internal_token": "example-internal-token",
  "display_name": "Alice",
  "summary": "<p>hello world</p>",
  "icon_url": "https://relay.example.com/media/avatar.png",
  "icon_media_type": "image/png",
  "image_url": "https://relay.example.com/media/banner.png",
  "image_media_type": "image/png",
  "profile_fields": [
    {"name": "site", "value": "<p>https://example.com</p>"}
  ],
  "manually_approves_followers": true,
  "blocked_domains": ["spam.example"],
  "blocked_actors": ["https://bad.example/users/evil"],
  "ap_relays": ["https://relay.misskey.io/actor"],
  "bootstrap_follow_actors": ["@announce@relay.example.com"],
  "http_timeout_secs": 30,
  "max_body_bytes": 20971520,
  "post_delivery_mode": "p2p_relay",
  "p2p_relay_fallback_secs": 10,
  "p2p_cache_ttl_secs": 3600,
  "legacy_aliases": ["https://mastodon.example/@alice"],
  "p2p": {
    "enable": true,
    "mailbox_cache_ttl_secs": 3600
  },
  "media": {
    "backend": "relay",
    "relay_base_url": "https://relay.example.com",
    "relay_token": "new-relay-token-16chars"
  },
  "storage": {
    "media_max_local_cache_bytes": 2147483648
  },
  "data_dir": "C:/Users/alice/AppData/Local/Fedi3/app/alice"
}
```

### Relay .env (with media + HTTP peering)
```
FEDI3_DOMAIN=relay.example.com
FEDI3_RELAY_ADMIN_TOKEN=change_me_admin_token
FEDI3_RELAY_TELEMETRY_TOKEN=change_me_telemetry_token
FEDI3_RELAY_DB_DRIVER=postgres
FEDI3_RELAY_DB_URL=
FEDI3_RELAY_PG_USER=fedi3
FEDI3_RELAY_PG_PASSWORD=change_me
FEDI3_RELAY_PG_DB=fedi3_relay
FEDI3_RELAY_MEDIA_BACKEND=local
```

### Current networking and secrets
- Core P2P is implemented by `p2p.rs`/`p2p/`: identify, private/public DHT,
  relay reservation, DCUtR, AutoNAT, mDNS, gossip, known-peer persistence and PEX.
- Relay-to-relay peering and note sync use HTTP. Removed unused libp2p mesh
  prototypes must not be documented as a running subsystem.
- Core tokens in Flutter configuration live in the OS keyring. Linux builds
  require libsecret/jsoncpp development packages and a running Secret Service.
  Locked credentials show recovery UI; never overwrite the existing profile.
- `relay_token` is required when using a relay tunnel; a P2P-only core can omit
  `relay_ws`/`relay_token`. Empty internal tokens generate random authentication.
- No core `upnp_*` config exists. NAT mapping is handled by the active P2P stack.

# Fedi3 0.12.9 release candidate — 2026-12-21

**Status: not approved for production.** The release candidate is intended for
the non-publishing `codex/verify-release/v0.12.9` CI branch. Do not publish the
stable tag or replace production relay containers until all release gates and
device/deployment checks have passed.

Scope: Flutter 0.12.9+6044 and all six Rust crates 0.12.9, mobile-only visual
publication, desktop consumption, expiry, pagination, relay cached search and
outbox filtering. There is no new database schema or separate InstaPub server.
Stories are public ephemeral feed items, not a promise of global media erasure.

## Local gate evidence

- Workspace Rust check, Rust Clippy of the visual changes, whole-app Dart
  analysis and formatting passed; deployment/OpenAPI, release contract,
  platform configuration, backup script, relay directory, documentation and
  ShellCheck gates passed.
- Offline `cargo audit --no-fetch` returned success using the local advisory
  cache (six allowed warnings and an index-lock warning). The CI online audit
  remains required.
- The preceding local core test suite returned 102 passed, 14 failed with
  `Operation not permitted` while opening sockets, and three ignored. This is
  not a passing final workspace run.
- Flutter runner reached test loading after staging a writable temporary SDK
  cache, but could not bind a localhost socket. Widget and real signed inbox
  tests are required in CI, not reported as passed locally.
- SSH to the documented VPS fails with `socket: Operation not permitted`;
  HTTPS health checks and Git transport are unavailable in the local sandbox.
  No production containers, databases, identity keys or relay configuration
  have been changed.

## Remaining production gates

1. Require success of the complete verification CI graph, including Rust,
   Flutter, online audit, Android/Windows/Linux packages and Linux startup.
2. Use disposable accounts to verify phone publication and desktop reception,
   video/image media bytes, story expiration and deletion, reconnect and P2P
   and relay fallback. Verify Android package signature continuity.
3. For both documented production relays, create and restore-test fresh
   database, media and configuration/identity backups; deploy the verified
   commit to relay, p2p infrastructure and push gateway, preserving local
   settings. Check readiness, NodeInfo version, WSS, push health, authenticated
   metrics, peer ID continuity and real media/visual-post federation. Roll back
   on any failing gate.
4. Only after these checks, align main with the verified revision, request the
   stable release via the documented CI workflow, verify checksums and package
   startup/update, then update public announcements/site and pinned packaging
   metadata. Keep the previous stable release available for rollback.

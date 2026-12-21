# Fedi3 0.12.10 release verification — 2026-12-21

## Source

Release candidate: `main` after pull requests #102 (version bump), #103 (lives,
busy mode, read state, media ranges, screen lives) #105 (Android screen
sharing, navigation bar, story/reel/post editor), #109 (lives recorded by the
core, live crash and overlay fixes, camera-first composer) and #108 (Reels tab, Create
menu, richer stories, lives saved to the story). Flutter version
0.12.10+6045; Android arm64 code 8045, x86_64 code 10045. Publication details
and package checksums are added below once the release pipeline finishes.

## Automated checks

- CI on every merged head: Rust fmt, clippy (`-D warnings`) and tests, Flutter
  analyze and tests, PostgreSQL quota, backup scripts and platform
  configuration all passed. A full verify-release run (all packages, AppImage
  startup on Ubuntu 22.04 and 24.04) passed on the #103 head.
- Network integration tests of the core: P2P chat, relay tunnel, multi-device
  replication, chat acceptance, network policy and media fetch policy; relay
  crate tests (over 150 tests in all) passed.
- New tests: seen receipts cover earlier messages, an abandoned live no longer
  blocks the next one, live layouts are clamped and shared with viewers, HTTP
  byte ranges for media, busy activity tracking, pip SDP marking.

## Device checks

PC (Flatpak from the CI Debian bundle, `--device=all`) and Android phone were
upgraded in place: same identity (DID and peer), same signing certificate
(`8c5edc19…471b`), 6 following, 7 followers and 5 posts as before the upgrade.
A pre-upgrade backup and the previous Flatpak commit were kept for rollback.

- Voice notes seek and play on desktop (`206 Partial Content`).
- The webcam is visible inside the Flatpak sandbox; the camera bubble of a
  screen live renders on the PC.
- A camera live from the phone ends with "End" and its announcement leaves the
  tray; a stale live left by an earlier build was removed.
- The go-live sheet and the other bottom sheets stay above the navigation bar.
- The relay `fedi3.redhunt07.ovh` answered healthz, readyz, WebFinger and
  actor requests in about 0.2–0.3 s.

## Known limits

- The Reels tab, the Create menu, story likes and replies and lives saved to
  the story and the camera-first composer (#108, #109) passed CI but have not yet been
  checked end to end on a phone. A live replay keeps the first 30 minutes and
  records a screen live without the camera bubble.

- On Linux Wayland sessions the screen capture of a live is black: the
  flutter_webrtc Linux build captures through X11. The camera bubble works.
- PC system audio is not sent in a screen live.
- Lives are not end-to-end encrypted: the SFU host can access the media.
- Android APKs keep the existing channel's debug certificate.

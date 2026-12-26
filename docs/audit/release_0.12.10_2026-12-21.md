# Fedi3 0.12.10 release verification — 2026-12-21

## Source

Release candidate: `main` after pull requests #102 (version bump), #103 (lives,
busy mode, read state, media ranges, screen lives) #105 (Android screen
sharing, navigation bar, story/reel/post editor), #109 (lives recorded by the
core, live crash and overlay fixes, camera-first composer) and #108 (Reels tab, Create
menu, richer stories, lives saved to the story), followed by #110-#112 (replay
crash, multi-device sync, live viewer connection), #114 (full review), #115 and
#116 (hybrid post-quantum encryption and safe account migration), #117 (one home
feed, stories and reels tray), #119 (notifications) and the release notes.
Flutter version 0.12.10+6045; Android arm64 code 8045, x86_64 code 10045.

## Publication

[v0.12.10](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.10) was
published at 2026-12-22T02:32:11Z from `25c8ae5ab236bba516a5deacc69af83f57157343`
(release run 50949505172, all 15 jobs passed, including AppImage startup on
Ubuntu 22.04 and 24.04 and the Android 9 startup gate). An earlier run on
`bed4973` was cancelled because `main` moved before publication. All assets were
downloaded and match `checksums.txt`:

```
00a621ffbb601293142c229a85babc37311c845f70c00f7ad5f13127c2c7bc0b  Fedi3-linux-x86_64.AppImage
012602b3b739cff7b9e40f1b4f3eb33e061b72e2b8008465475155a14843b8fd  Fedi3-windows-x64.zip
9d1c6c6e907e180d202d3425db671d4c32fdc525669d6be8df83978921d0e0b0  app-armeabi-v7a-release.apk
66fe66ff947fae12eb9ea947cebef8edb30c177b22c922d3b7bfaa66b693c257  app-arm64-v8a-release.apk
db78db9cf9c79b55205216a580dcc8a1890c461dbbc25535a58caf304fd83802  app-x86_64-release.apk
99f6bce26e1a2cec8d450e98d30c291bf4e3d57bf12d762d8787b399d55db0d4  fedi3_0.12.10-1_amd64.deb
```

## Relays and devices

Before the release both relays were backed up (PostgreSQL dump, media,
configuration, P2P identity and mailbox, all archives verified with `gzip -t`)
and the new relay was started once against a restored copy of the main relay
database in an isolated PostgreSQL. The main relay was updated at 01:41 UTC and
the Palermo relay at 01:45 UTC, recreating only the relay container. On both,
health and readiness checks passed, nodeinfo reports 0.12.10, the P2P peer is
unchanged and stored identity packages are intact. The PC and the phone kept the
same DID, peer and actor key, the same follows and followers, and readable chats.
Relays must not be rolled back to 0.12.9 after accounts switch to the new state
format, because account sync would pause.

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

# Fedi3 0.12.12 release verification — 2026-12-22

## Source

Release source: `main` at `f6c8328debf8c24f30c979007a29988fb985ceba`, after pull
requests #130 and #132 to #136 (lighter media, metadata removal, video conversion on
Android and PC, chat files) and #138 (version bump and the fixes found while testing).
Flutter version 0.12.12+6047; Android arm64 code 8047.

## Publication

[v0.12.12](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.12) was published at
2026-12-22T22:31:47Z (release run 51179786568, second attempt, all jobs passed). The
first attempt was cancelled by hand before it published anything, because a message
about the phone test was misread as a crash report. All assets were downloaded and
match `checksums.txt`:

```
2cb3d3a91b1b1cf0096cb43159e31810f11e8b2498ab08d04edd851ac5699dfe  Fedi3-linux-x86_64.AppImage
9ee019e27408fc669bd6a771cbb861ddcbe089513aaa5607a4016130c1c143c8  Fedi3-windows-x64.zip
1a5cba72269df1903ce82086b2fcfba9c18881a40550addccebbf538ed3d8b88  app-armeabi-v7a-release.apk
769b1335f87f7ab1ff12f773691517e93ab605db936cc08bc867cb7e616faf0c  app-arm64-v8a-release.apk
4b4a493e1cc1ca0932e24d1443308fc013b033d7ecca94e99ddc67ef5c97aa8d  app-x86_64-release.apk
e58ba7e6ac110231d3036f02cfc6fcb6cd9090b4fb5254efa96d276790aecada  fedi3_0.12.12-1_amd64.deb
```

## Relays

Both relays were backed up and then updated before the client release, with an image
built from `e0dbff7`. The later commits do not change the relay code. After publication
both answer healthz and report 0.12.12 in nodeinfo.

## Devices

The phone runs the published arm64 APK, installed in place after checking SHA-256 and
signature. The PC runs a Flatpak built from `15cb589`, whose source tree is identical to
the release; it is not byte-identical to the published packages. Both keep the same
account, with 6 following, 7 followers and 8 posts, and logged no crash.

## Found while testing

- Portrait videos closed the desktop app without video acceleration: the software
  renderer of libmpv crops rotated pictures with swapped sizes. Reproduced outside the
  app and fixed.
- Two linked devices kept sending each other the same posts, because the time of the last
  read was replicated as an edit. In 45 seconds there were 159 rewrites, 102 from the PC
  and 57 from the phone; with both devices updated there were none.
- Also fixed: dark band over reels and stories, black window after closing a story, blank
  tiles for photos that had not arrived.

## Automated checks

Rust fmt, clippy (`-D warnings`) and tests, Flutter analyze and 436 tests, PostgreSQL
quota, backup scripts, Windows video conversion, platform configuration and release
packages passed on the released source.

## Known limits

- The Android crash after leaving and reopening the app was fixed from its crash report
  and never reproduced. The user reports that the reopening test works; the device logs
  show no crash, but do not show that test on the final build either.
- The absence of rewrites was measured with the app on the phone locked by its PIN.
- The blank photos reported in the timeline were not reproduced: the media answered
  correctly. The fix covers the wait for a slow server.
- Files published before this version keep their metadata.
- The limits listed in the [release notes](../releases/v0.12.12.md) apply. Android APKs
  keep the existing channel's debug certificate.

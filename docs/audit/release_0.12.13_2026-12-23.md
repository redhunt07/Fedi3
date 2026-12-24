# Fedi3 0.12.13 release verification — 2026-12-23

## Source

Release source: `main` at `ccca0d2314426cfbc56925dd3f134de8d3a2b9a6`, with pull requests
#137, #139 and #141 to #163 (new look of the app, calls, delivery, search, security) and the
version bump #162. Flutter version 0.12.13+6048; Android arm64 code 8048. Pull requests #164
and #165 are for the following version.

## Publication

[v0.12.13](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.13) was published at
2026-12-23 11:38:41 UTC (run 51316088020, all jobs passed). Before that, verification run
51309029040 had built the same source (`a1b3d73`) without publishing it. Every downloaded
package matches `checksums.txt`:

```
648745fa69444f0631ad03906c31fae40b88093d5d48a01d60c8b07e2b30ae7c  Fedi3-linux-x86_64.AppImage
9b2194c5e515fde5ae650db138b65ab44a19a91713a7143fed2c3c926a7fee95  Fedi3-windows-x64.zip
08c6772891b6110cae3e9368a1a51eeaa20a9a651fcafaa40655e839061fbde3  app-armeabi-v7a-release.apk
5d42344deb659e2b2db80e458d5c28b8b0a752972b0267598df8a60528efeb1e  app-arm64-v8a-release.apk
de0a247f5469ac778cfbb3ae845cdb6f69195b0ce1be22a9232001ec9d612d7b  app-x86_64-release.apk
56e2a20a68e5484cf5872ea7331684b6a7c92f64ff76d3a415aef33b0360b6ab  fedi3_0.12.13-1_amd64.deb
```

## Relays

Both relays and the TURN server of the VPS were updated before the client release, with an
image built from `a1b3d73`. After publication both relays answer healthz and report 0.12.13
in nodeinfo.

## Devices

The phone (Android 15) runs the published arm64 APK, installed in place after checking its
SHA-256 and signature. The computer runs a Flatpak built from `a1b3d73`, whose source is
identical to the release; it is not byte-identical to the published packages. Both keep the
same account, with 6 following, 7 followers and 8 posts, connect to the relay and show no
crash in the logs.

## Automated checks

Rust fmt, clippy (`-D warnings`) and tests, Flutter analyze and tests, PostgreSQL quota,
backup scripts, video conversion on Windows, platform configuration, release packages and
AppImage startup on Ubuntu 22.04 and 24.04 passed on the published source.

## Known limits

- **The new screens were not tried by hand** on real devices: the app on the phone is locked
  with a PIN. Only automated tests and rendered screenshots cover them.
- Not tried on real devices: calls, including between two phones with the screen off and
  incoming full-screen ones, a video message from Windows, the "away" status in the
  background, chat notifications in the background.
- Documents in chat are still sent uncompressed, although #137 had turned compression on:
  0.12.12, the first version that opens compressed files, was one day old. Reading stays on;
  sending has to be turned on again in a later version.
- At every start the phone logs `FlutterSecureStorage: Could not decrypt key`, as with
  0.12.12. The profile opens anyway; the cause was not examined.
- The limits listed in the [release notes](../releases/v0.12.13.md) apply. Android APKs
  retain the debug certificate of the existing channel.

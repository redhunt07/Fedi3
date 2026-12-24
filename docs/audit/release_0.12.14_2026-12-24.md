# Fedi3 0.12.14 release verification — 2026-12-24

## Source

Release source: `main` at `0069871d0a87d0728e9797680e1bed7fe67b7a38`, with the pull requests
listed in the [changelog](../../CHANGELOG.md) up to #186. Flutter version 0.12.14+6049;
Android arm64 code 8049.

## Publication

CI run 51578065175 built the packages and a draft (all jobs passed).
[v0.12.14](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.14) became public at
2026-12-24 12:19:51 UTC. It was not published with `scripts/sign_release.py`, so for some
time it had no signature. The public files were then compared with the checksums kept by the
CI run, found identical, and `checksums.txt.sig` was added from the maintainer's computer.
Clients up to 0.12.13 do not read the signature; 0.12.14 requires it for the versions after it.

```
23ac7cce6a80dac53ab2303eb8a53a206915dd8b1536912b25ec4f714dc5101b  Fedi3-linux-x86_64.AppImage
fd9d33887bc7b6c7c3eda397359dc610e78d5b831179b30c35d7bb9c7c1ed75b  Fedi3-windows-x64.zip
0b2b91deb1028bdb5762f2eb17f2304c68b0338437aea37b4a2dc0940a34ae63  app-arm64-v8a-release.apk
7ef1e2ce865d81fcc14a419579d73e6abb56da9d1b27b5a2a13e3cfe95968471  app-armeabi-v7a-release.apk
25aef900251b928536b99e3c2baa944400f7ea6906a33a8727240d7d2bb47110  app-x86_64-release.apk
a498b70a240387f0193c1771a4e8a60aa592b2d02a07a1fe283b09f48a766956  fedi3_0.12.14-1_amd64.deb
```

## Relays

The relays `fedi3.redhunt07.ovh` and `fedi3.palermo.nohost.me` were updated after the client
release, with images built from `cd2038f`, whose files are identical to the release source.
Both report 0.12.14 in nodeinfo. The TURN server of the VPS was not restarted.

## Devices

Two phones (Xiaomi 2201123G, OPPO CPH2859) and the computer run builds of `cd2038f`,
installed in place with their data. They are not byte-identical to the published packages.
On the Xiaomi the system removes the full-screen permission a few seconds after each
update; the first page of the app asks for it again.

Tried on devices with earlier builds of this version: calls answered, refused and missed on
a locked phone, video calls, video messages, editing a post, the permissions page, and
linking a phone with a QR code.

An empty, separate copy of `cd2038f` on the computer signed in by showing its QR code to a
phone. It received the same six chats and 244 messages as the computer already linked, in the
same order.

## Automated checks

Rust fmt, clippy (`-D warnings`) and tests, Flutter analyze and tests, PostgreSQL quota,
backup scripts, video conversion on Windows, platform configuration, release packages and
AppImage startup on Ubuntu 22.04 and 24.04 passed on the published source.

## Known limits

- No separate report of a device test exists for: signing in from a backup file, missed call notices, the faster connection with updated
  relays, and the same chat order on phones and computer. Automated tests cover them.
- Calls to a locked Xiaomi and the "away" status in the background were not tried.
- The limits listed in the [release notes](../releases/v0.12.14.md) apply. Android APKs
  retain the debug certificate of the existing channel.

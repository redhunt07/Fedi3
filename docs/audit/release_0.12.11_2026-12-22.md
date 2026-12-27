# Fedi3 0.12.11 release verification — 2026-12-22

## Source

Release source: `main` at `08640b3c562c7613b705040f776777223cb2c4ec`, after pull
requests #124 (invitations and first start), #125 (watched stories), #126 (platform
badge), #127 (encrypted chat files, contact verification, app lock), #128 (merge of
the three and version bump) and #129 (Windows build). Flutter version 0.12.11+6046;
Android arm64 code 8046, x86_64 code 10046.

## Publication

[v0.12.11](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.11) was published at
2026-12-22T13:39:21Z (release run 51066718034, all 14 jobs passed, including AppImage
startup on Ubuntu 22.04 and 24.04 and the Android 9 startup gate). A first run on
`26ce1af` published nothing: the Windows package did not build, because
`local_auth_windows` uses `/await` and MSVC 14.52 rejects it (STL1011). #129
acknowledges that deprecation for the plugin only. All assets were downloaded and
match `checksums.txt`:

```
95c0053c9c54da7b3221f787922e00bd29e9afdeed85bd9cb225e0a3f5244972  Fedi3-linux-x86_64.AppImage
2098337edd5d48aa564574f70e359c782f79176f3922fd26429b7476ade4814a  Fedi3-windows-x64.zip
c375e17ce9ec29278770a8131026cdb6d55f285062ab2b7089ab60f0d0fc724f  app-armeabi-v7a-release.apk
dd5e8986d3b208a8509af8c12d4d563c8fae6c00795bf3ba0c69e5f7878ddbe0  app-arm64-v8a-release.apk
baeea9633e5861930c71f1449e18c47fc27814bab1fb21664fa131e2888d4450  app-x86_64-release.apk
181399db43c918a55d009e18d55e0fb67597f843f71445a82510880b9aea7a15  fedi3_0.12.11-1_amd64.deb
```

## Relays

Both relays were backed up first (PostgreSQL dump, media, configuration, P2P identity
and mailbox; archives verified with `gzip -t`). The new image started without errors on
a restored copy of the main relay database in an isolated PostgreSQL; the Palermo dump
was not restored. The main relay and then the Palermo relay were updated before the
client release, recreating only the relay container. The image was built from
`f372151`, whose relay sources are identical to the released ones. On both: healthz,
readyz and the landing pages answer 200, nodeinfo reports 0.12.11, the invitation page
is served for local users, and the P2P peer, relay signing key, user DIDs and public
keys are unchanged.

## Devices

The PC (Flatpak) and an Android phone were upgraded in place with the packages of the
first run (`26ce1af`): the only later source change is the Windows CMake file. They are
not byte-identical to the published packages. Both keep the same account, DID, peer,
device and key, with 6 following, 7 followers and 7 outbox items; no crash in the logs.
The phone APK has the same signing certificate as 0.12.10.

## Automated checks

Rust fmt, clippy (`-D warnings`) and tests, Flutter analyze and 421 tests, PostgreSQL
quota, backup scripts, platform configuration, documentation and release contracts
passed on the merged source.

## Known limits

- Not checked on a real phone at publication: fingerprint unlock, scanning the
  verification QR code, opening an invitation link and exchanging encrypted chat files
  between two updated accounts. Windows Hello was compiled but not tried.
- People without 0.12.11 cannot open new chat files.
- The app lock covers the interface; it is not encryption at rest.
- The limits of live broadcasts listed for 0.12.10 still apply. Android APKs keep the
  existing channel's debug certificate.

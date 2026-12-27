# Fedi3 0.12.7 security update — 20 December 2026

Source: `fecc85167c5522b54bc48cb6a0b8973eefc205c5`.
This is the narrow security patch on top of the published 0.12.6 source.
Unreleased media/call work is preserved and is not included in this commit.

## Dependency correction

The new audit of 0.12.6 found seven vulnerability findings after its November
publication. The old candidate was not redeployed. The patch removes the relay's
Ed25519 2.x dependency, uses Ed25519 3.x consistently and updates:

| Dependency | Patched version |
| --- | --- |
| curve25519-dalek | 5.1.0; vulnerable 4.x is removed |
| serde_json | 1.0.157 |
| snow | 0.10.2 |
| url | 2.5.9 |

These address [RustSec's curve advisory](https://rustsec.org/advisories/RUSTSEC-2026-0620),
[JSON advisories](https://rustsec.org/advisories/RUSTSEC-2026-0649),
[Noise advisory](https://rustsec.org/advisories/RUSTSEC-2026-0626) and
[URL advisory](https://rustsec.org/advisories/RUSTSEC-2026-0592).
Existing 32-byte signing seeds and public-key encodings remain readable;
new keys still use the OS CSPRNG. No identities or credentials are rotated.

The fresh audit passes with **zero vulnerability findings** and eleven allowed
maintenance/yanked-version warnings. No advisory was ignored to make it pass.

## Verification

All source jobs in [candidate CI](https://github.com/redhunt07/Fedi3/actions/runs/50659900603)
passed: format, Clippy with warnings denied, workspace build/tests, legacy
RSA/WebRTC interoperability, blocking dependency audit, Python/shell/documentation
contracts, Flutter analysis/tests and isolated PostgreSQL quota tests.
The Rust results include 373 cases with legacy interoperability, plus one isolated
PostgreSQL case and one explicit public IPFS bootstrap case (375 executions);
Flutter passed 285 tests. The local relay unit suite additionally passed 74 tests.
The local aggregate source gate was interrupted before completion; the CI results,
not that interrupted invocation, establish complete source-gate coverage.

Windows, Linux AppImage/DEB and AppImage startup on Ubuntu 22.04/24.04 pass.
The Android retry also passed, producing both supported APK architectures.
All required candidate jobs are green. No 0.12.7 GitHub Release is published.

The first Android package attempt failed on a Maven Central HTTP 429 while
resolving a Kotlin POM, after both native cores compiled. Only failed jobs were
rerun on the same commit. Verification branches do not publish GitHub Releases.
The inherited Android signing key is a debug certificate; production-channel
signing migration remains separate and was not silently performed.

## Panormus deployment

PostgreSQL, media, P2P data, Compose/nginx configuration and prior image IDs were
backed up under `/home/panormus/fedi3-backups/20261220-before-release0126`.
The database dump was restored into isolated PostgreSQL: 33 tables and one
account. A network-isolated 0.12.7 candidate then loaded that restored database,
passed readiness and retained the exact original public signing key.

Relay, P2P infrastructure and push gateway were upgraded from immutable images
built from the source above, using the established Debian runtime layout and
existing mounted volumes.
After deployment: readiness, authenticated metrics and push health pass;
nodeinfo reports **0.12.7**; account count, signing public key, P2P peer ID and
private P2P key file are unchanged. HTTPS certificate validation and WebSocket
upgrade return 101. Two disposable nodes with direct listening disabled exchanged
a fixed GET response in both directions through Panormus WSS/443, both 200 with
exact bytes. Initial requests before reservation establishment failed; after the
reservation became available the bidirectional transfer succeeded.

The SSH reverse tunnel remains active. A fresh login from YunoHost to the VPS
succeeded using `/home/panormus/.ssh/fedi3_vps`. Password authentication on the VPS
stays disabled; no SSH authentication exception or certificate bypass was added.

## Work preserved and client status

The primary VPS has additional uncommitted codec/deployment edits and a runtime
binary different from the older stable image. Its deployment guard stopped
before image replacement or service restart. Its archives are verified, but it
was **not** replaced with the narrower Panormus build.

The security commit was integrated into local main while preserving development
edits: 100 unrelated working files are byte-identical to their pre-merge state.
Only overlapping version/changelog entries required explicit merge handling;
the media/call changes remain unstaged. Cargo metadata resolves with --locked.

The desktop Flatpak was rebuilt from `fecc851` (core and UI together), installed
as **0.12.7** and restarted. SQLite integrity is OK; both identity files are byte-identical
to the backup, actor/DID/peer ID are unchanged, and “Ciao mondo!” is present in
the local public outbox. The image and voice fixtures match their previous hashes
and the relay bytes. The source Flatpak manifest now pins the same security commit.

The physical Android device already has development build **8041 / 0.12.6**.
Its actor is unchanged and “Ciao mondo!” remains in its local outbox. No older
public APK or feature-reducing candidate was installed over it. The security
candidate uses build 6042 (split APK codes 8042/10042) for a future update.
No new human messages, posts or follows were sent for these checks.

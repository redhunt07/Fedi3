# Fedi3 0.12.6 — release verification completed 20 December 2026

Published on **16 November 2026 at 20:13:11 UTC** from
`da4e9df4615923938b6cf339104cccdf6f00445c`. Client `0.12.6+6024`;
ARM64/x86_64 APK version codes **8024/10024**.

## Published source and packages

All 14 jobs in [release CI](https://github.com/redhunt07/Fedi3/actions/runs/43942983284)
passed, including source checks, Linux/Windows/Android packages and AppImage
startup on Ubuntu 22.04 and 24.04. The historical local source gate passed
**371 ordinary Rust tests**, two separately executed legacy compatibility cases,
the isolated PostgreSQL quota case and **285 Flutter tests**. Public IPFS
bootstrap additionally passed on the preceding 0.12.6 candidate; its P2P source
is unchanged in the final release. These are November results, not tests newly
executed against the December development checkout.

All five assets of [v0.12.6](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.6)
were downloaded again on 20 December. SHA256 matches both `checksums.txt` and
GitHub asset digests. APK signatures verify and preserve the previous channel
certificate. **That inherited certificate is Android Debug**, not a production
signing identity. A production signing migration remains separate; no key was
silently rotated and no published asset was replaced.

## Fixes and live evidence

- Profile history/outbox pagination, posts, replies and media recover persisted
  content; accepted/pending follows are excluded from account suggestions.
- Combined search accepts available results while relay coverage catches up.
- Discover combines the public P2P and federation caches, deduplicates before
  pagination and uses a timestamp plus activity ID cursor. Private inbox/outbox
  history is excluded; an integration test covers privacy and timestamp ties.
- Missing same-account attachment metadata can be restored from the relay for
  local clients. MIME, size and filename are persisted. Relay/P2P forwarding
  cannot enter the recovery path; P2P-only mode does not fetch a relay copy.
- WSS/443 transport preserves TLS host validation. Android initializes its native
  application context before native DNS is needed.

On 20 December the installed desktop Flatpak identifies source `da4e9df`; both
its core and Flutter library hashes match the final Flatpak build. Core version
is 0.12.6, the original actor/peer identity persists, SQLite integrity_check is
OK and the public discovery caches contain **327 unique candidates** (the
original P2P-only view had two). A live WSS circuit returned “Ciao mondo!” and
its image with status 200 and the same bytes as HTTPS. The image and voice
attachment also match their relay copies through the local HTTP cache:

| Fixture | Bytes | SHA256 |
| --- | ---: | --- |
| Image | 65681 | `cc047ad9882f55abc2af7c0e5f6c598d57c515433198eb0c3fdae1491a9a0b23` |
| Voice | 108820 | `b47f067acd627fd542b58018640dd358aa30d70323f39d8967d17badb46b253c` |

November physical-phone checks showed “Ciao mondo!”, peppenamir's posts/replies
and Panormus's posts/replies/media; missing media recovered and survived restart,
and a WSS circuit served the recovered image. In December the connected phone
already has a **newer development build 8041**, with unrelated media/call work.
The public 8024 APK was not installed over it. Development work and account data
remain preserved. No new human messages, posts or follows were sent for testing.

## December operational follow-up

Both relays initially reported 0.12.6, passed readiness and advertised WSS.
Panormus's SSH reverse tunnel was active and a fresh public-key login succeeded;
VPS password authentication remained disabled. No password exception was needed.
A fresh December dependency audit found seven vulnerability findings published
after the November release. Re-deployment of the old candidate was stopped.
The corrective server work is tracked on
[`codex/security-release-0127`](https://github.com/redhunt07/Fedi3/tree/codex/security-release-0127).
See the [December security-update report](security_0.12.7_2026-12-20.md)
for deployment results.

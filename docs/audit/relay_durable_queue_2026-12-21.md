# Durable relay queue correction — 2026-12-21

Scope: relay-side queued inbox delivery only; no administrative access to real
recipient clients. Existing authenticated delivery tunnels were used normally.
No message deletion, decryption, signature rewriting or validation bypass.

## Findings and correction

Replay stopped at the first rejection, ran only on reconnect, could spool its own
failed forwarding envelope, and removed requests on TTL/quota or after success.
The correction separates immutable original retention from delivery bookkeeping,
replays bounded batches periodically with per-item backoff and per-user exclusion,
and prevents recursive enqueue during replay. Full quotas reject new admissions
instead of evicting accepted requests. Recipient 2xx is required for completion;
completed originals remain retained. Explicit account erasure still works.

The auxiliary SQLite/PostgreSQL ledger and attempt tables keep schema version 2
compatible. Preservation triggers also protect rows removed by an old binary;
an upgraded startup restores missing originals without overwriting existing bytes.
Acknowledgments unknown to an old binary cannot be reconstructed: retries remain
at least once and recipient deduplication uses stable original message/activity IDs.

## Preparation and evidence

- Fresh database, media, identity/configuration and previous image backups on both
  servers; database dumps restored into isolated PostgreSQL 16 instances.
- Both restored real queues: idempotent additive SQL, full original-row equality
  against ledger, and deletion/restoration compatibility tests passed.
- Additive live preservation guard: transaction locks covered snapshot and guard
  installation. SQL set comparison found zero missing or changed original rows on
  both servers. No production queue rows were deleted by the operation.
- Regressions cover old-message retention/delivery, rejection skipping, transient
  failure without duplicate envelopes, exact opaque payload retention, concurrent
  replay exclusion, corrupt-original isolation, retry worker without reconnect,
  atomic quota admission, persistent attempts and explicit owner erasure.
- Relay suite: 135 PASS; both explicit PostgreSQL fixtures: PASS; Clippy with
  warnings denied, Rust format, diff check and OpenAPI YAML parse: PASS.

Full payloads, recipient-specific queue details, keys and credentials are excluded
from this report. Historical messages deleted before a backup or guard cannot be
recovered by this correction. Unavailable or rejecting recipients keep pending
requests; success is never fabricated to empty a queue. Retained originals require
database disk monitoring and backup capacity; no automatic archive deletion exists.

## Deployment and final checks

Both relays run `0.12.10` from commit `cd2b8d78dd1b66726e89404c3c7f86260821a9bb`.
The identical deployed binary SHA-256 is
`6f67974b89fe5498a830e83eaa00c2970a61a8d39e1589ece7ad3d7bcd1fd5e2`.
Image builds use immutable Git archives. Unrelated concurrent main-branch changes
were merged without overwriting them; no client installation was performed.

Every original from both initial restored backups and the later live pre-upgrade
manifests was compared against retained server rows. Four originals removed by
the legacy queue before guard installation were recovered exactly from the fresh
Palermo backup, preserving IDs and opaque payloads without overwriting current
rows. Legacy acknowledgments are unknown, so recovered requests follow the same
at-least-once delivery contract. An earlier client implementation can return HTTP
200 with `undecryptable`; the relay now keeps that explicit result pending. The
one-time check found no ambiguous completed HTTP-200 queue rows to revalidate.

Signing identity, P2P identity and authentication were preserved. Infra and push
containers were not recreated. Palermo's pending row quota was increased from
500 to 5,000 after checking free disk capacity; the 64 MiB pending byte limit is
unchanged. Replay batches were reduced from 50 to 10 on both servers in response
to observed recipient 429 throttling; per-item retry backoff remains active.

Public and cross-server HTTPS readiness passed, both relays saw their HTTP peer
online, and the Palermo reverse SSH service remained active. Two disposable P2P
nodes exchanged exact fixture bytes over WSS in both directions through each
infrastructure. Palermo needed a fresh reservation retry after one startup probe
reported no destination reservation; this is not evidence that every real peer
is reachable. Exact final relay binary hashes matched on both servers.

The live queue progressed past rejected originals: recipient acceptance was
observed on Palermo. Original rows remained retained after those completions.
Other requests still receive 401 or transient 429/502, and offline recipients
remain pending. No bypass or fabricated success was used to clear these queues.
No relay replay database errors or panics were found in the inspected logs.
No claim is made that every queued request has reached its destination.

# Durable relay queue correction — 2026-12-21

Scope: relay-side queued inbox delivery only; no access to real recipient clients.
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
- Relay suite, PostgreSQL fixture and Clippy outcomes are recorded in the private
  operation logs; final deployment evidence will be appended after verification.

Full payloads, recipient-specific queue details, keys and credentials are excluded
from this report. Historical messages deleted before a backup or guard cannot be
recovered by this correction. Unavailable or rejecting recipients keep pending
requests; success is never fabricated to empty a queue. Retained originals require
database disk monitoring and backup capacity; no automatic archive deletion exists.

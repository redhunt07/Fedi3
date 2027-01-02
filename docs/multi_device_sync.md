# Multi-device chat sync, QR login and call ownership

This document describes the multi-device model implemented by Fedi3: one
account (one actor identity) can be used from several clients, chat history is
replicated to every linked client, and a call is owned by the client that
answers it. It is also the implementation contract for the core, the relay and
the Flutter client.

## Goals

- Link a second client to an existing account without losing the actor
  identity, followers, posts or encryption keys.
- Synchronize direct and group chat messages, edits, deletions, reactions,
  receipts and call signalling to every linked client of the account.
- Deliver chat envelopes to a client that was offline when they were sent.
- Let every linked client ring for an incoming call, but let exactly one
  client own the call: when one client answers, the other clients stop
  ringing and cannot join the same call twice.
- Keep the relay unable to read chat content or the account private key.

## Account identity

An account is identified by its ActivityPub actor URL and its RSA signing key.
Every client of the same account must use the same RSA private key, otherwise
remote servers reject signatures from the other clients. The chat identity
must also be shared, because chat envelopes are encrypted once for
the account and delivered to every client of the account.

The identity package transferred to a new client contains:

- `identity_private_key_pem`: the RSA private key of the actor;
- `chat_identity_public_b64` and `chat_identity_secret_b64`: the chat identity,
  from which the hybrid encryption and ML-DSA-65 signing keys derive;
- the account configuration (username, domain, public base URL, relay
  WebSocket URL and relay token);
- the account profile and moderation settings (display name, summary, avatar
  and banner, profile fields, manually-approved followers, blocked domains and
  actors, AP relays, post delivery mode), so the linked client looks and
  behaves like the original one;
- `chat_snapshot` (QR pairing only): the current chat state of the source
  client, so the new client starts with the same threads, messages, reactions,
  receipts, pins and call signals instead of an empty history.

The keys of the [post-quantum formats](post_quantum.md) are derived from the shared chat
identity and are not transferred separately.

Per-device values (P2P peer id, local bind address, internal token, local data
directory) are not transferred. Each client keeps its own values.

### Sealed identity envelope

Identity packages are always sealed before leaving the device. The envelope is
JSON:

```json
{
  "v": 2,
  "alg": "aes-256-gcm",
  "kdf": "hkdf-sha256",
  "salt_b64": "...",
  "nonce_b64": "...",
  "ciphertext_b64": "...",
  "mac_b64": "..."
}
```

The AES-256 key is derived with HKDF-SHA256 from an independent recovery key
for an account blob, or the random QR secret for pairing, plus the random salt
and `fedi3-identity-v1` info. The recovery key is SHA-256 of
`fedi3-identity-recovery/v2:` followed by the private PEM with whitespace removed,
encoded as unpadded base64url. The app shows it joined to the relay token as
`<recovery key>.<relay token>`, one value to keep, when the account is created
and under Security settings. Manual login needs that value, or the two parts
saved separately by a version before 0.12.17, or a QR/backup from an existing
client. Failed identity recovery never generates a
replacement identity silently.

Version 3 packages differ only in the recovery key, which is SHA-256 of
`fedi3-identity-recovery/v3:`, the version 2 key, `:` and `chat_identity_secret_b64`. New
accounts use it; existing ones switch when the user creates a new key. The relay answers
`409` to a version older than the stored one.

The QR secret stays on the two clients. The relay URL contains only the
unpadded base64url SHA-256 of `fedi3-pair-id/v2:` followed by that secret.
Knowing this locator, the bearer token, and the encrypted package does not
provide its decryption key. Version 1 uploads are rejected; old stored packages
are retained for migration but not served. An updated existing client rewrites
its legacy account blob using its existing local identity. This does not rotate
keys or undo any historical exposure of an old package.

## Relay endpoints

All endpoints below are served by the relay. `Authorization: Bearer <token>`
uses the account relay token; the relay stores only its SHA-256 hash, so the
token is never readable at rest.

### Account identity blob

- `PUT /_fedi3/users/:user/identity`: store or replace the sealed identity
  envelope of the account. Body: the envelope above. Response: `204`.
- `GET /_fedi3/users/:user/identity`: return the sealed envelope or `404`.

A client uploads the envelope only when the relay has none, so the first
client of an account establishes the canonical identity. A new client
downloads it during manual login and starts the core with the transferred
keys.

### QR pairing session

- `PUT /_fedi3/pair/:code?user=:user`: store a sealed pairing package for a
  short-lived code. Response: `204`. The package is the identity envelope with
  the account configuration inside the ciphertext. Sessions expire after ten
  minutes.
- `GET /_fedi3/pair/:code`: return the sealed package without authentication
  (the locator is a hash, not the decryption secret) or `404`/`410` when missing/expired.
- `GET /_fedi3/pair/:code/status`: `{"scanned": true}` once another device has
  read the package. The device that shows the QR uses it to confirm the scan.

The already logged-in client displays a QR code containing
`fedi3://pair?relay=<relay-base>&code=<code>`. Before showing it, that client
exports its identity package (identity keys, account configuration and a chat
snapshot), seals it with the QR secret and uploads it under the hashed locator to the relay. The device that
is not logged in yet scans the QR, fetches the sealed package, decrypts it and
starts its core with the transferred identity and chat snapshot.

A new computer needs no camera. It shows `fedi3://link?code=<code>` with its own
random 128-bit secret and asks the relays of the directory, plus one typed by the
user, for `GET /_fedi3/pair/<hash of the code>` every three seconds. The logged-in
phone scans that QR, asks for confirmation, seals its package with the code and
uploads it to the relay of the account, as above. The relays only see the hash, and a
package that does not open with the code is ignored. The logged-in client can also
copy its `fedi3://pair` code, to paste on the computer.

### Chat delivery spool

- `POST /users/:user/_fedi3/chat/inbox` (the existing chat envelope endpoint):
  the relay appends the envelope to the recipient's spool before forwarding it
  to an online client. The response is `202` even when no client is connected.
  Presence (`thread_id` starting with `presence:`) is only forwarded, never stored.
- `GET /_fedi3/chat/spool?user=:user&after=:id&limit=:n`: return the envelopes
  stored for the account after the given spool id, oldest first, as
  `{"items":[{"id":1,"envelope":{...}}],"latest_id":1}`. With `wait=:seconds` (at most
  55) the relay holds the request until an envelope arrives. With `account=:cursor` it
  also answers when the account state is newer than that cursor. `pq=:keyid` names the
  hybrid keys of the client. The answer adds `account_cursor` and `pq.ready`.

Envelopes are pruned after 90 days and capped per account so a spool cannot
grow without bound. The spool stores ciphertext only.

From Fedi3 0.12.16 the encrypted chat payload can also carry the custom emoji
used in the message, each as a name and an image URL. The field is optional and
additive, so it changes neither the envelope nor the encryption; the recipient
renders the sender's emoji from it and falls back to its own emoji cache for
messages sent by older clients, which do not attach it.

### Presence of an account with several devices

Every device says only its own status, and contacts combine the devices of an account:
busy on any device wins, then online, away and offline. A device repeats its status
every minute and stops counting after 150 seconds.

With **Online** chosen, a device is busy during calls, lives, stories and reels; away when
the app is in the background or after 5 minutes without touches, mouse movements or
keys, unless a video or audio is playing; online otherwise. A status chosen by hand
(busy, away, offline) is never changed automatically, and applies to that device.

An Android app in the background stops its core. Its keep-alive service adds
`presence=away` (or `busy`) to the spool poll while the interface is still open. When
no client of the account is connected, the relay answers a presence envelope with
`X-Fedi3-Recipient-Presence: away`, so the phone is not woken. A closed app stops
saying it and becomes offline within a few minutes.

## First synchronization

A device that was just linked, with the QR or with a manual login into an account whose
identity is on the relay, shows the progress of the copy instead of the home.
`POST /_fedi3/sync/initial` starts it and `GET` follows it: `percent`, and for `account`,
`chat` and `history` whether they are `done` and how many `items` arrived. The account
state and the chat spool must be complete. The history of the other devices is awaited
for 20 seconds at most when none of them answers, because they may be off. After 15
seconds, or without the relay, the user can open the app anyway: the copy goes on.

What happened before the device was linked is history. Messages older than that, and
those written by the account itself, reach the app as `chat` events of type `sync`, which
refresh the open screens without an alert. A mention found in the older posts of a
followed account takes the date of the post and does not alert.

The pairing package carries `chats_read`, until when each conversation was read on the
source device. Without it everything that is already there counts as read.

## Core endpoints

- `GET /_fedi3/identity/export` (internal token): return
  `{"public_key_pem","private_key_pem","chat_identity_public_b64","chat_identity_secret_b64"}`.
- `GET /_fedi3/chat/snapshot` (internal token): return the chat state used by
  the QR pairing package: `{"v":1,"threads":[],"members":[],"messages":[],
  "statuses":[],"reactions":[],"pins":[],"call_signals":[],"truncated":false,
  "stories_seen":[]}`.
  Messages are capped at the newest 10,000 entries (or about 8 MB of JSON);
  `truncated` reports when older messages were left out.
- `POST /_fedi3/chat/snapshot` (internal token): import such a snapshot
  idempotently. Threads, members, messages, statuses, reactions, pins and call
  signals are merged into the local database; duplicates are ignored.
- Core start configuration accepts `identity_private_key_pem`,
  `chat_identity_public_b64` and `chat_identity_secret_b64`. When the private
  key is provided it becomes the local identity; when the chat keys are
  provided and the local database has none, they become the local chat
  identity.
- The chat bundle advertises no prekeys. Envelopes are encrypted to the
  account chat identity key, so every linked client can decrypt them. Prekeys
  remain supported for decrypting envelopes produced by older clients.

## Chat replication

Every client keeps one request open on the relay chat spool with the account relay token and
applies new envelopes locally:

1. fetch envelopes after the stored cursor;
2. verify and decrypt each envelope;
3. store the payload through the same inbound path used by live delivery;
4. emit a `chat` UI event so open screens refresh;
5. advance the cursor.

An envelope whose sender key cannot be fetched is stored and tried again, less and less
often, for seven days.

Each client also logs the messages it stored or changed. The others read that log over
P2P (`/.fedi3/device/chat?after=:seq`) every 30 seconds while both are online, encrypted
with the shared key. This carries the full history to a new client, and whatever the
spool no longer holds. A deleted conversation does not come back from another client.

The cursor is persisted per client. A newly linked client starts from the
oldest envelope still in the spool, which gives it recent history even when
the other clients are offline.

Chat payloads originated by a client are also delivered to the account's own
spool (self-sync copy), so messages sent from one client appear on every other
client of the account. This applies to messages, edits, deletions, reactions,
receipts and call signalling.

## Calls

Call invites are delivered to every linked client of the callee through the
spool. Every client rings. When one client answers, it sends an `accept`
signal; the core copies it to the account's own spool, so the other clients of
the callee see the accept and close their ringing dialog. A client that is
already in a call does not ring again. The caller keeps the first accepted
client as the call peer and ignores later accepts.

A call is therefore owned by exactly one client, while every client has a
chance to answer it.

Every signal that settles a call (`accept`, `decline`, `reject`, `leave`) is
kept on the other clients, also when it names the other party; SDP and ICE are
not. A ringing dialog closes when the caller leaves or when this account
answers or declines on another client.

## Activity of the other clients

A client that broadcasts a live or is in a call sends a `device_activity`
payload to the account's own spool when it starts, every 60 seconds and when it
ends. It is ephemeral: nothing is stored in a conversation. The others accept it
only from their own account and from another device, ignore it when older than
150 seconds and forget it after 150 seconds without news, so a client that
crashes does not look busy for long. `GET /_fedi3/devices/activity` lists the
activities; the app reports its calls with `POST`, the core follows its lives.

The core owns the announcement of a live. It deletes it when the live ends, when
the app stops polling for 60 seconds and, after a crash, at the next start. The
announcement of a live that is not running on that client is refused with `409`.
`GET /_fedi3/timeline/lives` shows the account's own live only while a client
reports it, with `fedi3LiveHere` true on the client that broadcasts.

The account can watch its own live from another client. Join requests reach all
clients: only the broadcaster answers, and `to_device` in its signals names the
client they are for.

## Watched stories

The core stores which stories and reels the account has watched (`stories_seen` in
the local database, kept for 30 days) and sends new ones, a few seconds after they are
watched, in a `stories_seen` payload to the account's own spool. It is encrypted like a
chat message and never becomes part of a conversation. The others accept it only from
their own account; what could not be sent is retried, also after a restart. Clients
older than this version ignore it. `GET /_fedi3/stories/seen` lists the watched notes,
`POST` adds some, and the `stories_seen` UI event says that another client added some.
A new device receives the whole list with the chat snapshot of the QR, and again with the
first page of the history that it reads from another device.

The device that watched them also tells their authors, with a signed ActivityPub `View`
addressed to the author alone, whose `object` is the list of the notes. The author's devices
count each person once and share the views with each other (`object_views`, an extended
family of the account state). For a reel only a digest of the viewer is stored, and the
number is published as `views` in its Note. `GET /_fedi3/views?object=` gives the number
and, for the account's own stories, the viewers; the `post_views` UI event says that a post
has a new one.

## Media of the other clients

The app asks its local core for the account's media. When the file or its
preview is missing, the core asks the relay first and then the other clients
over P2P. In P2P-only mode the relay is not used.

## Limitations

- History older than the relay spool retention is available on a new client
  through the QR pairing package, which carries a chat snapshot, or from another
  client that is online and reachable over P2P.
- Accounts without a relay (P2P-only mode) keep the existing direct delivery
  and do not use the spool; multi-device history is best effort.
- For an account created before multi-device support, the first client to start
  publishes its identity. If a brand-new client starts before the original
  client has published, use the QR pairing flow: it transfers the original
  identity and avoids a mismatched account key.

### Queue and installation isolation (2026-11-14)

Chat envelopes are schema-checked and their sender RSA signature is verified before
durable insertion. Row and byte capacity checks run in the same transaction as
insertion; a full queue rejects new requests without evicting accepted messages.
Account deletion removes identity packages, pairing sessions, chat spool and all
push registrations, with account locks preventing late writes from recreating them.

Push registrations carry `installation_id` (16–128 ASCII letters, digits, `_`, `-`).
DELETE uses the `X-Fedi3-Push-Installation` header to revoke that device only.
Legacy requests without an ID own only the legacy slot; other installations are
unchanged. Up to 32 active new installations are supported per account.

Desktop cores remain running when hidden. Android delegates to its background
service when no call holds the core. Failed background starts leave the wake
cursor unchanged so the next poll retries.

Own publications are durable data. The core records current and historical owned
actor aliases in `local_meta` and excludes them from object cache TTL, count and
byte eviction, including old records whose `actor_id` is absent. This is separate
from UI pinning and does not change the pinned state of a post.


## Account identity and social state

An account is its complete actor URL and RSA key. The same username on two relays
is two accounts. Peer IDs identify devices; the peer directory groups devices by
actor URL. Creating a second identity with an existing relay username does not
replace that account: tunnel connection and state uploads require the pinned RSA
key. A relay token alone is insufficient. Pair devices or import the existing
identity instead of creating another identity with the same username.

The core binds its data directory to the actor and public key. Existing compatible
username directories remain in place; new accounts use actor-qualified paths.
A mismatching imported key, a directory belonging to another actor, or a missing
key in an established account stops startup without replacing identity files.

Paired devices replicate profile fields, followers, following, follow requests,
owned posts and outbox entries, reactions and attachment metadata. AES-256-GCM
records are encrypted with a key derived from the chat identity shared by the linked
devices (see [post_quantum.md](post_quantum.md)) and signed with RSA. The relay stores opaque records and exposes authenticated
GET/PUT `/_fedi3/account/{user}/state`; same-account peers also exchange records
through signed `/.fedi3/device/account` requests. Media bytes remain at their
configured storage backend; this protocol does not copy arbitrary local media
files or replace a full backup.

From Fedi3 0.20.0 followed hashtags and lists of people are replicated too, and
more record families can be added without breaking devices that do not know them.
A relay stores a record of any well-formed family (lowercase letters and `_`, at
most 64 characters) without knowing it, under the same signature check and quota.
It hands such records only to a client that asks with `ext=1`, and a client skips
the families it does not know; it reads them again from the first one skipped once
an update teaches it more. The same `ext=1` applies between peers. Devices on
0.12.x never ask, so they keep working and do not get these records. A relay on
0.12.x refuses them: the device then sends the rest as usual and tries these again
every 6 hours.

The news reader uses the same path for two families: `news_feeds` (the followed
feeds, with their name, folder and the time before which everything counts as
read) and `news_marks` (the articles read one by one or saved, with what is needed
to show a saved one where its feed is gone). The articles are not replicated: each
device downloads them from the sites, so neither the relay nor the other devices
carry them. Marks of read articles older than 45 days are dropped on every device.

Profile fields added from now on travel as rows of `profile_extras`, the first being the
picture behind the page (`background_url`, `background_media_type`), then the
pinned posts (`pinned`) and the look of the page (`style:accent`, `style:frame`, ...). A device that was
not updated stops at a field of the `profile` family that it does not know, while it
skips a whole family.

Records merge individually; profile fields merge independently. Offline removals
are retained as tombstones, and deleted posts cannot be resurrected by a stale
edit. A local write racing a download is captured before applying that download.
Acknowledgements clear only the exact uploaded revision. Relay cursors are scoped
to the relay URL; changing relays republishes all retained records. Failed sync
retains local state and exposes its last success/error in network settings.

Account records and tombstones have no time-based expiry. The relay rejects
writes atomically when the per-account limits are reached (default 1,000,000 rows
and 1 GiB), rather than evicting social data. Configure
`FEDI3_RELAY_ACCOUNT_MAX_ROWS` (1,000–2,000,000) and
`FEDI3_RELAY_ACCOUNT_MAX_BYTES` (1 MiB–16 GiB). Deleting an account removes its
replica and pinned key. Chat spool retention is a separate policy.

Old clients with signed forward receipts can prove the existing pinned identity
through a fresh tunnel challenge. `FEDI3_RELAY_ALLOW_LEGACY_TUNNELS=true` disables
this protection for legacy compatibility; leave it unset in normal deployments.


Relay device liveness is per authenticated connection and peer ID, never inherited
from another device with the same username. Heartbeats expire after 150 seconds;
disconnects remove the active session immediately. Historical directory contacts
remain discoverable as offline entries. Multiple paired sockets remain open while
the relay chooses a current public forwarding target.

Chat send responses acknowledge an atomic local message/delivery-queue commit.
Fast delivery counts can be returned within a two-second budget; slow/offline peers
remain queued. The optional `client_message_id` must be reused for an ambiguous
retry; reuse with different content is rejected. Retry workers and self-sync use
the durable queue. UI presence keys use complete actor URLs, and missing presence
is not treated as evidence that a classic ActivityPub account is online.

## Personal notifications (0.12.2)

Only activities classified as personal notifications are replicated in encrypted `personal_notifications` account records. Normal timeline activity is excluded. Each device mirrors these activities into its own inbox without re-running federation side effects. Existing history is restored silently.

Alert claims are stored only in the local device database. `POST /_fedi3/notifications/claim` atomically claims pending alerts for the UI or headless worker and does not mark the notification feed read. Replays and restarts cannot claim the same activity twice.

The authenticated relay chat-spool response also includes an opaque `notifications_cursor`. Android's existing keep-alive poller wakes the core when that cursor changes, requests an immediate account refresh, and acknowledges the cursor only after it has been applied. External push providers remain optional/configurable; OS restrictions on long suspension still apply.

New relay and peer requests opt in with `notifications=1`; older clients continue receiving their supported account records. On upgrade, the account cursor is reset once to retrieve notification history previously skipped by an older client. Local identity, posts, relationships and chat data are retained. Update the relay before installing 0.12.2 clients.

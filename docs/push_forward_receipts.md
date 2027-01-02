# Native push and verifiable forwards

Fedi3 supports native push notifications on Android and iOS, and a
relay operator. This page covers the mobile connectors, the relay/gateway
contract, the receipt formats and the verification tools. For the relay-side
retention and transparency policy, see
[network_resilience.md](network_resilience.md).

## Mobile connectors

A push wakes the app when it is closed. It says only that there is something to
read: no sender, conversation or message text is in it. The app then fetches the
content from its relay and shows the real chat, call or activity notification.

### Android

It works without any setup. The app picks how to be woken in this order:

1. **Google**, the default. The app registers with the Google services of the
   phone over Web Push (`embedded-fcm-distributor`). There is no Firebase project,
   no `google-services.json` and no Google account of the relay: the registration
   is bound to the public VAPID key of the relay, so every relay can wake its own
   users.
2. **UnifiedPush**, for who prefers it. In **Settings → Security → Background
   notifications**, **How news arrives** lists the UnifiedPush apps on the phone
   (for example ntfy). Choosing one removes the registration at Google.
3. **Direct connection**, the permanent service described
   [below](#integrated-push-only-mode-no-third-party-app). It is used when it is
   chosen, when the phone has no Google services, and when the relay does not
   offer push. An account without a relay always uses it, and keeps the core running,
   because nobody could send the wakeup.

The permanent service is given up only when push has been seen to work: the relay
has accepted the address and a wakeup has really arrived. The relay sends one right
after each registration for this. From then on a wakeup starts the service, which
stops by itself after 30 seconds with nothing to do. If the address is refused or
revoked, the permanent service comes back.

The wakeup is encrypted for the phone (RFC 8291). Google or the UnifiedPush app
sees that a phone is woken and when, not by whom or for what. Android may delay
wakeups that often end without a visible notification.

### iOS

Push is opt-in in **Settings → Security → Push notifications** and needs a relay
with a configured gateway.

On iOS, APNs device registration/rotation, registration failure and background
notification callbacks are implemented in `AppDelegate.swift`. Native callbacks
queue until Dart is ready. At most eight callbacks can be pending; each completes
once, with a 25-second native fallback. Dart coalesces wakeups and uses a bounded
sync window, releasing a core it started in background. OS delivery/execution is
still discretionary. Missing/locked credentials defer sync without replacing a
profile. Push credentials use the device-only, after-first-unlock Keychain class;
enabling push re-saves existing iOS relay credentials into that class.

Endpoint renewal is retried when the UI resumes. Local disable blocks callbacks
immediately and requests relay revocation and native unregistration. Account and
relay changes invalidate the registration scope. Relay revocation can fail while
offline: the local connector remains disabled, and the server registration expires
after 180 days, or as soon as the push service says that the address is gone. Each installation has an independent `installation_id` persisted in the OS
keyring. Up to 32 active registrations are retained per account. DELETE carries
`X-Fedi3-Push-Installation` and revokes only that device. Requests without an ID
modify the legacy slot only.

## Relay configuration and protocol

For Android there is nothing to configure. The relay creates its own VAPID key at
the first use, keeps it in its database and speaks to the push services itself. It
needs outbound HTTPS to them (`fcm.googleapis.com` for Google). A backup of the
database includes the key; if the key is lost, the apps register again by themselves.

- `FEDI3_RELAY_PUSH_PROVIDERS`: `unifiedpush,apns` by default. `unifiedpush` covers
  Google and the UnifiedPush apps. `apns` counts only with a gateway. An empty value
  turns push off, and the Android apps use the direct connection.

Apple needs the credentials of an Apple team, so it goes through a gateway that the
operator provides (the one in this repository does not speak to Apple):

- `FEDI3_RELAY_PUSH_GATEWAY_URL`: public HTTPS endpoint implementing the contract below.
- `FEDI3_RELAY_PUSH_GATEWAY_TOKEN`: at least 32 random characters, shared with that gateway.

`FEDI3_RELAY_PUSH_VAPID_PUBLIC_KEY` is no longer read.

`GET /_fedi3/relay/push-config` exposes only enabled/provider/public-VAPID settings.
`PUT /_fedi3/relay/push/{username}` requires the account's Bearer token and accepts:

```json
{"provider":"unifiedpush","token":"https://push.example/opaque-endpoint","webpush_keys":{"pub_key":"BASE64URL_P256","auth":"BASE64URL_AUTH"}}
```

`webpush_keys` may be omitted for topic-style distributors such as ntfy; the
endpoint is then a public topic URL.

For APNs use `{"provider":"apns","token":"HEX_DEVICE_TOKEN"}` without Web Push
keys. Registration requires an enabled account, validates provider/token/key
shape and rejects private HTTP push destinations. The registration lasts
180 days. `DELETE` revokes it; authenticated `GET` returns only `pending_items`.
Tokens and encryption metadata are never returned by public discovery APIs.

The first wakeup leaves right after a registration, so that the app knows whether
push works (at most ten per account per minute). Later ones leave at once; two for
the same account within five seconds become one at the end of the pause, so a call
right after a message still rings. Each is asked again after one and four seconds if
the push service does not answer. An answer 404 or 410 removes the registration.
Failures do not delete the spool.

For APNs the gateway receives an authenticated HTTPS POST with:

```json
{"provider":"apns","token":"HEX_DEVICE_TOKEN","event":"sync","ttl_secs":86400}
```

It must use the appropriate team/key/topic and sandbox or production endpoint, with
payload `{"aps":{"content-available":1},"fedi3":{"event":"sync"}}`,
`apns-push-type: background`, priority 5 and a coalescing identifier. The gateway
must authenticate the caller, coalesce retries and respect TTL; it learns the device
destination, not chat contents or account credentials.

## Self-hosted ntfy

A relay can also offer an ntfy server to the people who choose UnifiedPush. The
`push` Compose profile starts `ntfy` and `push_gateway`; set `FEDI3_NTFY_BASE_URL`
in that relay's private `.env`. `deploy/push_gateway/Caddyfile.example` shows two
layouts:

- A dedicated subdomain (DNS record required): `ntfy.example.org`.
- Same domain as the relay, for relays without DNS subdomains: ntfy under `/ntfy`.

Apps that return no encryption keys receive the plain `{"event":"sync"}`.
`push_gateway` (`crates/fedi3_push_gateway`) speaks to the same services and is
still there for relays older than this change, which do not wake phones by themselves.

## Integrated push-only mode (no third-party app)

Android also has a mode that needs neither Google nor another app: the app's own
foreground service runs in push-only mode. Instead of keeping the local core and
the P2P swarm alive, the service keeps one request open at the relay chat spool
over authenticated HTTPS (`GET /_fedi3/chat/spool?wait=90` with the account's
Bearer token) and remembers the last seen id in `relay_spool.json`. The relay
answers as soon as something arrives, which wakes the phone also when the screen
is off and Android has stopped the timers of the app. A relay that does not hold
requests is asked every 15 seconds. Where a request of 90 seconds does not survive,
behind a proxy that gives up after 60, the next ones last 50. After a failure the
pause doubles each time, from 15 seconds to five minutes. Copies of what the user
wrote on another device do not start the core. With the notifications of Fedi3
turned off in Android the service does not wait: it ends by itself. The request is renewed when the phone changes
network. When it returns new items the service keeps the processor on for up to
30 seconds, then starts the core on demand, adopts it, drains the
spool, shows chat, call and timeline notifications, and stops the core again
after a 30-second quiet period. While idle there is no core, no relay tunnel and
no P2P swarm; on a Xiaomi 2201123G (Android 15) the service's idle CPU is about
0.1 % of a core.

Calls are protected: the call screen holds the core while a call is active, so a
call started from a notification is not torn down by the quiet timer. Returning
to the UI restarts the core normally. P2P-only accounts (no relay tunnel) keep
the core running, because there is no relay spool to poll.

Android can still delay the service to save battery, and since Android 14 it can
keep an incoming call from turning the screen on. When one of these limits is in
place, **Settings → Security**, below **Background notifications**, shows it with a
link to the system page that lifts it.

## Building mobile clients

On Linux with Flutter, a complete JDK 17, Android SDK 36 and NDK 28.2.13676358:

```sh
scripts/build_android.sh debug
```

This compiles and packages the Rust ARM64 core, not just the Flutter shell.
Minimum Android API is 24. `release` requires `app/android/key.properties` and the
operator's signing keystore. Generated native libraries/APKs are ignored by Git.
Mobile Rust HTTPS/WSS clients include Mozilla trust roots because mobile sandboxes
do not expose desktop OpenSSL CA directories. Certificate verification stays on.

For iOS, use macOS/Xcode. A Runner build phase invokes `scripts/build_ios_core.sh`,
producing a static Rust archive for device/simulator architectures and retaining
FFI process symbols through the xcconfig linker settings. This Linux release
cannot execute or validate the Apple SDK build. Configure the
Apple team, bundle identifier and provisioning profile with Push Notifications
and Background Modes → Remote notifications. `Runner.entitlements` uses
`FEDI3_APNS_ENVIRONMENT`: Debug defaults to `development`, Release/Profile to
`production`. Match the gateway's APNs environment/topic. Linux cannot compile,
sign or exercise the UIKit/APNs target; a provisioned device test remains required.

## Receipt meanings

The relay records non-GET forwards and successful spool insertions in an additive,
transactional journal. Each private receipt is Ed25519-signed by the existing relay
key and binds sequence, previous link, relay identity, timestamp, an opaque nonce,
HTTP status and a request digest. That digest binds method, path, query, nonce and
body bytes; it does not attest every incoming HTTP header.

The core signs an independent RSA-SHA256 acknowledgment after its HTTP handler
returns. It binds actor, the same request digest, status, response-body digest and
time. A fresh 256-bit nonce prevents reuse for a different attempt. The relay
verifies the acknowledgment against the cached actor key before assigning:

- `spooled`: queued on the relay; no core-delivery claim.
- `core_acknowledged`: verified core response with a 2xx status.
- `core_rejected`: verified core response with a non-2xx status.
- `unverified_forward_response`: no verified core acknowledgment, including older
  clients or transport failures. Status is recorded without upgrading the claim.

A successful core handler response is not a human read receipt, nor a proof that
another remote fediverse instance processed an outbound activity. The receipt for
a replayed encrypted spool envelope binds that envelope's transport bytes.

When the relay replays a queued envelope through its authenticated tunnel it
vouches for how long the message waited, so a message delivered late is still
accepted if it was valid when the relay first received it. A queued message that
has waited more than 7 days is refused as too old, so the offline queue cannot be
used to replay very old signed activities (from Fedi3 0.12.16; before it, nested
spool envelopes were rejected as `date invalid` even inside this window).

If journaling fails, the relay reports `X-Fedi3-Receipt-Status: unavailable` and
logs the failure; it does not fabricate a signature or roll back an HTTP operation
already processed by the core. Receipt issuance does not guarantee that a malicious
operator logged every event.

## Fetching and independent verification

Forwards return the signed envelope as base64 JSON in
`X-Fedi3-Forward-Receipt`. Enabled account owners can also fetch
`GET /_fedi3/relay/receipts/{username}?after=0&limit=10` using their relay Bearer token.
Public `GET /_fedi3/relay/forward-log?after=0&limit=100` returns commitments only,
plus a checkpoint for that exact head, signed with Ed25519 and ML-DSA-65
(`pq_public_key_b64`, `pq_signature_b64`, on the same bytes). `/transparency` links these
APIs; its signed policy snapshot also includes the journal head and retention.

A public entry has sequence, previous_hash, commitment and hash. Its commitment is
SHA256 of the private signed payload. Its link hash is SHA256 of the compact UTF-8
JSON array `["fedi3-forward-log-link/v1", sequence, previous_hash, commitment]`.
For a complete public page/log document, use
`python3 scripts/verify_forward_receipt.py public-log.json --public-log --relay-key PINNED_KEY`.
If pagination is necessary, collect entries through the checkpoint's signed head;
the verifier rejects incomplete, reordered or altered chains.
Anyone can verify the link sequence against the signed head without seeing private
account/actor data. Payloads include random nonces, preventing straightforward
content guessing from public commitments.

To verify a retained receipt offline (requires Python `cryptography`):

```sh
python3 scripts/verify_forward_receipt.py receipt.json \
  --relay-key PINNED_ED25519_PUBLIC_KEY_BASE64 \
  --core-key independently_verified_actor_public_key.pem
```

Pin the relay key and actor key independently; blindly trusting keys included by
the operator proves only self-consistency. The verifier refuses a claimed core
acknowledgment without the independently supplied core key. Retain signed
checkpoints/receipts externally to detect inconsistent histories. Independent
witnesses and automatic cross-relay checkpoint comparison are not implemented.

Journal insertions and key initialization are serialized transactionally (SQLite
IMMEDIATE / PostgreSQL row locks). Defaults: `FEDI3_RELAY_RECEIPT_TTL_SECS=2592000`
(30 days) and `FEDI3_RELAY_RECEIPT_MAX_ROWS=100000`. Limits are 60 seconds–365 days
and 1000–1000000 rows. Prefix pruning preserves a signed-head anchor and continues
sequence numbering. Periodic cleanup applies TTL even when no new events arrive.
Account deletion clears its private envelopes/usernames while retaining opaque
commitments until normal prefix pruning. Older relay binaries ignore the additive
journal tables; deployment rollback does not require dropping them.

References: [UnifiedPush Android](https://unifiedpush.org/developers/spec/android/),
[Web Push](https://www.rfc-editor.org/rfc/rfc8030),
[Apple APNs registration](https://developer.apple.com/documentation/usernotifications/registering-your-app-with-apns).

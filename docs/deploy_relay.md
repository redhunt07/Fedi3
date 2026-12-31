# Deploy relay (plug & play)

> For an automated install on Debian/Ubuntu or Arch derivatives, see
> [server installation](deploy_server.md). This guide describes the manual
> relay configuration.

## 1) Config

```bash
cp .env.example .env
```

The template sets `COMPOSE_PROFILES=relay,p2p,caddy` (full stack). For a
relay-only install remove `p2p`; behind YunoHost remove `caddy` as well; add
`turn` and/or `search` only if you need coturn or Meilisearch. `scripts/install_server.sh` writes this value automatically.

Fill in the essential fields:

- `FEDI3_DOMAIN=relay.example.org` — the real domain of the relay.
- `FEDI3_RELAY_ADMIN_TOKEN=<token>` — at least 32 characters (`openssl rand -hex 32`). The relay refuses to start if it is shorter.
- `FEDI3_RELAY_TELEMETRY_TOKEN=<token>` — optional; it authenticates relay-to-relay telemetry exchanges (`X-Fedi3-Telemetry-Token`). It is sent only to the relays in `FEDI3_RELAY_SEED_RELAYS`. It does not replace the admin token for metrics.
- `FEDI3_RELAY_PG_PASSWORD=<password>` — mandatory, the compose stops if it is missing.
- `FEDI3_RELAY_DB_DRIVER=postgres`; leave `FEDI3_RELAY_DB_URL` empty for the Compose service.
  The URL is composed from `FEDI3_RELAY_PG_USER`, `FEDI3_RELAY_PG_PASSWORD` and
  `FEDI3_RELAY_PG_DB`, with escaping of special characters. A full URL is an
  advanced override for external databases; do not duplicate the password in the template.
- Media backend (S3/WebDAV or local).
- Relay mesh (optional): `FEDI3_RELAY_SEED_RELAYS`, `FEDI3_RELAY_PEER_SYNC_SECS` and
  `FEDI3_RELAY_PEER_MAX_HOPS`; peers can also be managed through `/admin/peers`.
- `TURN_REALM`, `TURN_PASS`, `TURN_EXTERNAL_IP` (public IP) — needed by coturn. TURN starts only when `turn` is added to `COMPOSE_PROFILES`.
  When the `turn` profile is enabled, the relay publishes ICE servers to
  authenticated clients (`GET /_fedi3/relay/turn/{username}`), deriving the URLs
  from `FEDI3_DOMAIN` and `TURN_PORT`. Two credential modes exist:
  - time-limited (recommended): set the same value in `TURN_SECRET` (coturn)
    and `FEDI3_RELAY_TURN_SECRET` (relay). The relay returns
    `username="<expiry>:<user>"` plus an HMAC-SHA1 credential that expires after
    `FEDI3_RELAY_TURN_TTL_SECS` (default 3600, clamped to 60..86400). coturn runs
    with `--use-auth-secret`, so its static `--user` accounts are ignored.
  - static (legacy): leave both secrets empty; the relay publishes
    `FEDI3_RELAY_TURN_USERNAME`/`FEDI3_RELAY_TURN_CREDENTIAL` to every user.
  Override URLs with `FEDI3_RELAY_TURN_URLS`/`FEDI3_RELAY_TURN_PORT`, or mount a
  multi-operator pool with `FEDI3_RELAY_TURN_POOL_FILE` (a mounted pool bypasses
  automatic credentials). When the relay hostname sits behind a proxy that does
  not forward UDP (for example Cloudflare's orange cloud), set
  `FEDI3_RELAY_TURN_URLS` to the origin IP; otherwise clients resolve the
  proxy address and every TURN allocation fails while STUN still works.
  Without TURN, calls fail whenever both peers sit behind symmetric NAT or a
  VPN.
  `TURN_EXTERNAL_IP` is passed to coturn as `public/private` with the same
  address on both sides. Binding the relay sockets to `0.0.0.0` without that
  mapping makes coturn reject peers that live on the relay's public IP, which
  breaks TURN whenever two allocations share the same server.
  Behind a home router set `TURN_PRIVATE_IP` to the address of the server in the
  local network, and forward `TURN_PORT` (UDP and TCP) and the UDP range
  `TURN_MIN_PORT`-`TURN_MAX_PORT` to it. If the public address changes over
  time, set `TURN_EXTERNAL_HOST` to a dynamic DNS name, not proxied by a CDN:
  it is used in place of `TURN_EXTERNAL_IP`, and coturn restarts by itself
  within a few minutes of a change. A name that leads to a private address is
  refused: if the DNS of the server answers with one for its own name, give the
  `turn` service public DNS servers (`dns:`) in `docker-compose.override.yml`.
  The TURN container receives its own settings (realm, external IP, port
  range, static account) through its environment block, because the shell
  entrypoint reads them at runtime; the shared secret is the only value both
  sides need.
  STUN healthcheck and memory limit are also present in the standalone compose.

## 2) Start

```bash
docker compose up -d --build
docker compose ps
```

The `relay` service has a healthcheck: Caddy starts only when the relay responds on `/healthz`. If the relay does not become healthy, `docker compose ps` shows the status and `docker compose logs relay` the cause.

## 3) TLS / ACME

Caddy requires a real domain (not `relay.example.com`).
If ACME fails, check:

- DNS A/AAAA
- ports 80/443
- correct `FEDI3_DOMAIN`

Logs: `docker compose logs --tail=200 caddy`

## 4) Smoke test

```bash
scripts/relay_smoke_test.sh https://relay.example.org <ADMIN_TOKEN>
```

## 5) Monitoring

- `GET /healthz` — public, no authentication, no DB access. Use it for the liveness probe.
- `GET /readyz` — public; responds 503 if the database is unreachable. Use it for the readiness probe.
- `GET /_fedi3/relay/metrics.prom` — requires `Authorization: Bearer <FEDI3_RELAY_ADMIN_TOKEN>`.
- `GET /_fedi3/relay/stats` — public relay mesh statistics.
- `POST /_fedi3/relay/telemetry` — relay-to-relay telemetry; when `FEDI3_RELAY_TELEMETRY_TOKEN` is set, the sender must include `X-Fedi3-Telemetry-Token`.

The health endpoints do not write audit rows: they are meant to be queried every few seconds.

## 6) Diagnostics

```bash
scripts/relay_diagnose.sh
```

The script does not assume that the relay image has `curl` or `wget`: it uses the container healthcheck status and, if an HTTP client is available on the host, queries `127.0.0.1:8787` (the port is published only on loopback).

## 7) Notes

In production:

- `FEDI3_RELAY_ALLOW_SELF_REGISTER=false`
- `FEDI3_RELAY_HSTS_MAX_AGE_SECS` greater than zero (the compose default is one year)
- admin token stored in a vault, never in git
- do not publish port 8787 on `0.0.0.0`: the compose exposes it only on `127.0.0.1` for local diagnostics
- run the relay behind Caddy and leave `FEDI3_RELAY_TRUST_PROXY_HEADERS=true` only because the proxy overwrites `X-Forwarded-For`
- behind Cloudflare or another CDN, tell Caddy whom to believe about the address of a
  visitor. Otherwise the relay sees only the addresses of the CDN, and its limits per
  address stop unrelated servers together. In `.env`, with the ranges published at
  <https://www.cloudflare.com/ips/>:

  ```text
  FEDI3_TRUSTED_PROXIES=173.245.48.0/20 103.21.244.0/22 103.22.200.0/22 103.31.4.0/22 141.101.64.0/18 108.162.192.0/18 190.93.240.0/20 188.114.96.0/20 197.234.240.0/22 198.41.128.0/17 162.158.0.0/15 104.16.0.0/13 104.24.0.0/14 172.64.0.0/13 131.0.72.0/22 2400:cb00::/32 2606:4700::/32 2803:f800::/32 2405:b500::/32 2405:8100::/32 2a06:98c0::/29 2c0f:f248::/32
  FEDI3_CLIENT_IP_HEADERS=CF-Connecting-IP
  ```

  Who reaches the server without the CDN cannot use the header: it counts only for
  connections from those ranges
- keep `.env` and `relay-secrets.txt` at mode 600 and outside git

### Public landing page and nodeinfo

The relay binary serves its own landing page, so a link posted in the fediverse
does not end on a 404:

- `GET /` — English page;
- `GET /it` — Italian page;
- `GET /en` — permanent redirect to `/`;
- `GET /invite/<user>` — invitation page with the downloads and the button that
  opens the app, in the language of the browser. It does not say whether the
  account exists. Update the relay before users share invitations;
- `GET /assets/landing/*` — stylesheet, banner, favicon and screenshots embedded
  in the binary (no volume or static mount needed);
- `GET /nodeinfo/2.0` — reports `software.name = fedi3`, the release version and
  `metadata.repository`, so directories such as FediDB and fediverse.observer
  can classify the relay as Fedi3 instead of an unknown product.
- `GET /_fedi3/relay/live` — aggregate snapshot for the live view: online users,
  peers, relay reachability and process-wide traffic counters. No usernames or
  peer ids are included; responses are `Cache-Control: no-store` and rate-limited
  per client IP.

In base-domain mode (`FEDI3_RELAY_BASE_DOMAIN`), requests to `<user>.<domain>`
keep being forwarded to the user core, including `/`. Nothing needs to change
in Caddy: it already proxies the site to the relay. The page loads no external
fonts; the live mesh view uses one same-origin script (`/assets/landing/live.js`)
and falls back to the raw `/_fedi3/relay/live` JSON when JavaScript is disabled.
The CSP documented in `.env.example` allows it because `script-src` falls back to
`default-src 'self'`; a stricter policy that blocks same-origin scripts only
disables the animation, not the page.

Host hardening checklist (verified on the reference VPS, see
[deploy_vps.md](deploy_vps.md#security) and
[deploy_yunohost.md](deploy_yunohost.md#security)):

- SSH key-only (`PasswordAuthentication no`, `PermitRootLogin no`,
  `MaxAuthTries 3`) with the hardening drop-in kept alphabetically first;
- no SSH IP bans when the operator IP is dynamic and SSH already rejects
  passwords; keep fail2ban for the other exposed services;
- firewall allows only 80/443, 4001, TURN and the support-agent port;
- automatic security updates enabled; verify with
  `dnf needs-restarting -r` / `apt-get -s upgrade` and reboot only in a chosen
  window;
- backups scheduled **and** executable (`chmod +x scripts/*.sh`), with a check
  that the newest archive is from today or yesterday;
- TLS 1.2+ only at the proxy; verify the deployed tree matches the release
  commit before rebuilding.

## 8) Related documentation

- [server installation](deploy_server.md) — automated Debian/Arch installer
- [VPS deployment](deploy_vps.md) — reference deployment on `fedi3.redhunt07.ovh`
- [backup and restore](ops_backup_restore.md) — PostgreSQL and media backups
- [promotion and launch kit](promotion.md) — directory submissions and fediverse presence
- [relay administration](relay_admin.md) — the web panel at `/admin` and the `relayctl` tool

### P2P through HTTPS (v0.12.5)

The Compose infrastructure also listens on an internal WebSocket port 4002.
Caddy forwards `/_fedi3/p2p` to that listener over the private Compose network.
Set `FEDI3_P2P_INFRA_WSS_ENABLE=true` to advertise the certificate-verified WSS
multiaddress on public port 443; clients prefer it to raw port 4001. The peer ID
and data volume remain unchanged. Port 4002 must not be published to the host.

With external TLS termination (including YunoHost), add the equivalent
WebSocket forwarding rule and then enable advertisement. Leave the flag false
until the route is operational. Raw TCP/QUIC 4001 remains available for existing
clients and installations that do not enable WSS.

## Post-quantum chat

Update the relay before the clients. `FEDI3_RELAY_PQ_GRACE_SECS` (default 120) is the time
after a restart in which the relay learns which clients an account has. Clients hold a
request for up to 55 seconds: a proxy in front of the relay must allow 60 seconds
without data. See [post_quantum.md](post_quantum.md).

## Durable inbox delivery

The relay retains accepted `inbox_spool` requests, including their opaque encrypted
payloads, across TTL cleanup, quota pressure, restart and delivery attempts. The
row/byte limits apply to **pending admissions**: a full queue rejects new requests
with a retryable failure instead of evicting accepted messages. Existing queues
above the configured limit are retained. `FEDI3_RELAY_SPOOL_TTL_SECS` remains a
legacy configuration key; it does not expire accepted inbox messages.

Replay starts on authenticated client demand; the relay does not scan all queues.
New cores advertise `X-Fedi3-Spool-Envelope: 2` during authenticated tunnel setup
and immediately POST `/_fedi3/spool/pull` with their user and tunnel nonce.
Replies contain pending counts only; delivery uses that exact tunnel, including
when another paired device connected later. At most ten originals per batch,
one batch per connection every 15 seconds; empty queues request a 60-second pause.
Older clients use their existing authenticated chat-spool GET as a compatibility
trigger. Merely opening a socket does not start inbox replay.
A rejection defers that item with exponential backoff (15 seconds for transient
failures, 5 minutes for other 4xx responses, up to 1 hour) while subsequent items
can proceed. Replay never enqueues another copy of itself. Stored bytes, original
signatures and timestamps are preserved; the relay does not decrypt old envelopes
or bypass recipient validation. Only a recipient 2xx marks delivery completed.
Unavailable or rejecting recipients keep their pending messages.

The additive `inbox_spool_ledger` retains original requests and
`inbox_spool_delivery` stores attempts, status, next retry and completion time.
Completed requests remain stored too, unless `FEDI3_RELAY_SPOOL_DELIVERED_KEEP_DAYS`
(default 0, keep forever) sets after how many days from delivery they are deleted for
good, with their ledger copy. Pending requests are never deleted, whatever their age.
The database reuses the freed space; the file itself does not shrink without a manual
`VACUUM`. Monitor database disk usage and back it up. Explicit account erasure still removes
that account's copies. Admin `GET /admin/users/{user}` reports pending `spool.count`
and `spool.bytes`, plus `spool.delivery.{retained,pending,delivered,due}` counts.

Schema version remains compatible with the previous binary. Preservation triggers
retain rows deleted by a rolled-back binary, and a later upgraded startup restores
missing originals. A rollback cannot reconstruct acknowledgments that the old
binary did not record: delivery is **at least once**, with stable activity/message
IDs for recipient deduplication. Never restore an old database over the live queue
to roll back a binary. This mechanism cannot recover messages deleted before a
backup or the preservation guard existed.

Legacy core responses with HTTP 200 and body `undecryptable` are retained as
pending failures, never counted as completed deliveries.

The updated core dispatches decrypted transport envelopes to the original public
AP inbox, chat inbox or bounded nested spool handler. AP signatures, digests and
date checks and chat signature/AEAD checks remain mandatory. No internal endpoint
is reachable through spool dispatch. Old cores route encrypted chat to AP and may
return 401: these incompatible requests are parked, not dropped, until a core
advertises dispatch v2 and explicitly requests recovery. Genuine authentication
failures remain failures; the relay never rewrites dates or signatures to clear them.
Safe error categories distinguish digest, date and signature-related 401 without
storing raw response bodies. This protocol needs the corrected core for encrypted
chat recovery; a relay update cannot change software already installed on devices.

Subsequent client pulls use the existing power-aware wait: at least 60 seconds
in background and 120 seconds in doze, while the initial request stays immediate.

### Load and resilience

Replay empties a queue completely in one authenticated pull (30 s per batch, bounded by
`FEDI3_RELAY_SPOOL_FLUSH_BATCH`), so a device offline for days catches up at once; up to
32 devices replay in parallel and the others wait their turn. Pending counts are read from
`inbox_spool_delivery` alone, so delivered history never slows a queue down.

When PostgreSQL is unreachable the relay answers 503 at once instead of hanging:
`statement_timeout` (60 s) and a connect timeout bound every statement, and `/healthz`
stays 200 while `/readyz` turns 503. When Redis is unreachable, request limits fall back to
memory for a few seconds between retries instead of adding latency to every request.
`FEDI3_RELAY_UPLOAD_MEMORY_MB` caps the memory that large uploads take together; past it new
uploads get 503 with `Retry-After` while small requests pass. The Prometheus metrics add
`fedi3_relay_spool_queued_total`, `_spool_refused_total`, `_spool_delivered_total`,
`_db_busy_total`, `_uploads_refused_total`, `_redis_failures_total` and
`_forward_requests_total`.

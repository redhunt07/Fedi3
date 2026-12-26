# Relay administration

Every relay ships two administration tools that talk to the same HTTP API under
`/admin`: a **web panel** at `/admin`, and **`relayctl`**, a command-line tool for
management and debugging. Both authenticate with the relay's admin token
(`FEDI3_RELAY_ADMIN_TOKEN`, at least 32 characters). Nothing here is reachable
without it, and the panel marks itself `noindex`.

## Web panel

Open `https://<your-relay>/admin` and sign in with the admin token. The token is
exchanged for a signed, `HttpOnly` cookie limited to `/admin` and valid for 12
hours; the browser never stores the token itself, and a request counts only when
it also carries the panel's own header, so another site cannot ride on the cookie.
Changing the admin token ends every open session at once.

The panel is available in English and Italian, in a light and a dark theme, and
works on a phone. It reads everything through `/admin/*` and holds no data of its
own. Its pages:

- **Overview** — accounts online, open reports, waiting messages, request rate,
  errors, media and indexed posts, plus a day of history and the server facts.
- **Analytics** — the recorded history (requests, activities, errors and rate
  limiting, response time, device traffic, waiting messages, accounts, posts,
  media and memory) over 24 hours to one year. Values are hourly up to a week,
  then daily, and are kept for 400 days. Every chart has a table view.
- **Reports** — moderation reports from the accounts, with the reported account
  and posts; resolve one when it is handled.
- **Accounts** — search, filter (online, offline, disabled) and sort; create an
  account (its token is shown once), disable or enable it, disconnect its devices,
  rotate its token, or delete it. The detail view shows media, connection and the
  reasons recent deliveries failed.
- **Posts** — the public posts in the search index; remove one from search and
  timelines (a signed tombstone is left so the removal federates).
- **Media** — uploaded files by account and size; delete a file.
- **Blocks** — the servers and accounts that cannot write to the relay; add or
  remove one, with an optional reason and expiry.
- **Moderation log** — what administrators changed and which attempts were refused.
- **Federation** — the other relays this one knows, their accounts and when each
  was last seen.
- **Delivery queues** — the messages waiting for accounts whose device is offline,
  the fill level of each queue, and why deliveries fail. Pending messages are never
  deleted; you can only ask the relay to try them again now.
- **Diagnosis** — automatic checks of database, media, disk, search, push, TURN,
  P2P, public address, registrations, queues and recent errors.
- **Logs** — the recent relay log, filtered by level and text; you can raise the
  log level to debug or trace for a few minutes without a restart.
- **Settings** — turn self-registration on or off at runtime, and read the
  environment the relay runs with (secrets are shown only as set or not set).

### A note on the rate limit

Administration shares the relay's rate limit, and on a busy relay exceeding it can
briefly block the client's IP for the whole site. The panel refreshes slowly on
purpose; if you script against `/admin`, poll gently.

## `relayctl`

`relayctl` performs the same operations from a terminal, with English output. It
ships inside the relay Docker image, so on the server the shortest path is:

```
docker compose exec relay relayctl status
docker compose exec relay relayctl doctor
```

Inside the container it finds the relay through the container's own environment
(`FEDI3_RELAY_ADMIN_TOKEN` and `FEDI3_RELAY_BIND`), so it needs no arguments.

From your own machine, save a relay once and then use it by name:

```
relayctl login home https://relay.example.org    # asks for the admin token, hidden
relayctl status
relayctl --relay home users list
```

Saved relays live in a `0600` config file (`$XDG_CONFIG_HOME/fedi3/relayctl.json`).
The admin token is never accepted as a command-line argument — it is read from the
prompt, from `--token-file`, or from `RELAYCTL_TOKEN` — and `relayctl` refuses to
send it over plain HTTP to anything but loopback unless you pass `--allow-http`.
`RELAYCTL_URL` and `RELAYCTL_TOKEN` work for one-off calls.

### Commands

`--json` prints the raw answer for scripting; `--yes` skips confirmations.

| Command | What it does |
| --- | --- |
| `status` | What the relay is doing now |
| `doctor` | Client-side checks (reachability, clock skew) plus the relay's own diagnosis; a non-zero exit means a failed check |
| `stats [--period 24h\|7d\|30d\|90d\|1y]` | History as sparklines |
| `users list\|show\|create\|disable\|enable\|disconnect\|new-token\|delete` | Manage accounts |
| `queues list`, `queues retry <user>` | Waiting messages; deliver again now |
| `reports list [--handled]`, `reports resolve <id>` | Moderation reports |
| `blocks list\|add\|remove` | Block a domain or an account |
| `posts list`, `posts remove <id>` | Indexed posts |
| `media list`, `media delete <user> <id>` | Uploaded files |
| `relays list\|add\|remove` | Peer relays |
| `servers` | Fediverse servers writing most to this relay |
| `audit` | Administrative changes and refused attempts |
| `settings`, `registrations open\|closed\|default` | Settings and self-registration |
| `logs [--follow --level --search]`, `log-level <level> [--minutes]` | Live log and its level |
| `reindex` | Rebuild the search index |
| `login`, `logout`, `saved` | Manage saved relays |

The recorded history (`stats`, the panel's Analytics) starts the first time the
relay runs this version; earlier periods are empty until the relay has been up long
enough to fill them.

## Related documentation

- [Relay deployment](deploy_relay.md) — configuration, TLS and monitoring
- [OpenAPI specification](openapi.yaml) — the `/admin` endpoints in full

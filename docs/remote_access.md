# Remote access to the client API

The app talks to its local core with the **internal token** (`X-Fedi3-Internal`). That
token is full authority over the core, including identity export, so it never leaves the
device. Remote clients (a web client, a second device, a script) use **client tokens**
instead. The endpoints are described in [`openapi.yaml`](openapi.yaml): operations a
client token can call carry `x-fedi3-client-scope`.

## Client tokens

- Format: `Authorization: Bearer f3c_<id>_<secret>`.
- Scopes: `read` (GET and HEAD) or `read` + `write` (every other method). `write` always
  includes `read`. `GET /_fedi3/conference/poll` needs `write` because it sends signals.
- Optional expiry (`expires_in_secs`, at most one year). At most 32 active tokens.
- The core stores only the SHA-256 of the secret. The full token is returned once, at
  creation or rotation, with `Cache-Control: no-store`.
- Allowlist: timelines, search, notes, reactions, notifications, follow requests, follows,
  blocks, chat, presence, conferences, the SSE stream, publishing (`POST
  /users/{username}/outbox`) and media upload. Everything else under `/_fedi3/` answers
  `403 insufficient_scope` to a client token: identity export, chat snapshots, token
  and CORS management, relay configuration, migration, power, metrics, health and audit.
  A leaked client token therefore cannot mint new tokens or read the identity key.
- On public routes (actor, WebFinger, outbox GET) the token is ignored.
- Errors follow RFC 6750: `401 invalid_token` for an unknown, revoked or expired token
  and `403 insufficient_scope`, with a `WWW-Authenticate: Bearer` header and a JSON body
  `{ "error", "error_description" }`.
- Uses and refusals are written to the core audit log (`client_auth`, `client_token`).

## Managing tokens (owner, internal token)

```sh
CORE=http://127.0.0.1:8788
H="X-Fedi3-Internal: $INTERNAL_TOKEN"
# Create a read-only token valid for 30 days
curl -s -H "$H" -H 'Content-Type: application/json' \
  -d '{"name":"web","scopes":["read"],"expires_in_secs":2592000}' $CORE/_fedi3/client/tokens
# List (never returns secrets)
curl -s -H "$H" $CORE/_fedi3/client/tokens
# Rotate: same id, scopes and expiry; the old secret stops working immediately
curl -s -X POST -H "$H" $CORE/_fedi3/client/tokens/<id>/rotate
# Revoke: immediate, idempotent
curl -s -X POST -H "$H" $CORE/_fedi3/client/tokens/<id>/revoke
```

A client can check its own session with `GET /_fedi3/client/session` and log out with
`POST /_fedi3/client/session/revoke`.

## Reaching the core

- **Through the relay** (recommended): `https://<relay>/users/<username>/_fedi3/...`. The
  relay forwards the request through the core's tunnel and rewrites the path to
  `/_fedi3/...`; TLS ends at the relay. The relay operator can see tokens in transit, so
  prefer short-lived `read` tokens for clients you do not fully control.
- **Directly**, behind a TLS reverse proxy that sets `X-Forwarded-Proto: https`.
- A client token is refused (`403 invalid_request`) when it arrives over plain HTTP from a
  non-loopback address without that header. This catches misconfigured deployments; it is
  not a defence against an attacker who controls the network.

## Browsers and CORS

Browsers can call the API only from origins on the allowlist:

```sh
curl -s -H "$H" -H 'Content-Type: application/json' \
  -d '{"origins":["https://web.example"]}' $CORE/_fedi3/client/cors
```

- Exact origins only: `https://host[:port]`; `http` only for `localhost`, `127.0.0.1` and
  `[::1]`. Wildcards, paths and `null` are rejected. An empty list turns browser access off.
- Only operations on the client allowlist get CORS headers. Preflight allows
  `Authorization`, `Content-Type`, `Accept` and `Last-Event-ID`; `X-Fedi3-Internal` is
  never allowed, so a web page cannot use the internal token.
- No cookies are involved, so `Access-Control-Allow-Credentials` is never sent.
- `EventSource` cannot send an `Authorization` header: read `/_fedi3/stream` with `fetch()`
  and a streaming body reader.

## Not yet covered

- The app has no screen to create, list and revoke client tokens yet; use the endpoints
  above.
- Tokens are per core (single user); there are no per-token origin restrictions.

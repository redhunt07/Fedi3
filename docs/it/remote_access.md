# Accesso remoto all'API client

L'app parla con il proprio core locale usando il **token interno** (`X-Fedi3-Internal`).
Quel token è un'autorità completa sul core, compresa l'esportazione dell'identità, quindi
non lascia mai il dispositivo. I client remoti (un client web, un secondo dispositivo, uno
script) usano invece i **token client**. Gli endpoint sono descritti in
[`openapi.yaml`](../openapi.yaml): le operazioni accessibili con un token client riportano
`x-fedi3-client-scope`.

## Token client

- Formato: `Authorization: Bearer f3c_<id>_<segreto>`.
- Scope: `read` (GET e HEAD) oppure `read` + `write` (tutti gli altri metodi). `write`
  include sempre `read`. `GET /_fedi3/conference/poll` richiede `write` perché invia segnali.
- Scadenza facoltativa (`expires_in_secs`, al massimo un anno). Al massimo 32 token attivi.
- Il core conserva solo lo SHA-256 del segreto. Il token completo viene restituito una sola
  volta, alla creazione o alla rotazione, con `Cache-Control: no-store`.
- Allowlist: timeline, ricerca, note, reazioni, notifiche, richieste di follow, follow,
  blocchi, chat, presenza, conferenze, stream SSE, pubblicazione (`POST
  /users/{username}/outbox`) e caricamento media. Tutto il resto sotto `/_fedi3/` risponde
  `403 insufficient_scope` a un token client: esportazione dell'identità, snapshot della
  chat, gestione di token e CORS, configurazione dei relay, migrazione, power, metriche,
  health e audit. Un token client trafugato non può quindi creare nuovi token né leggere
  la chiave d'identità.
- Sulle route pubbliche (attore, WebFinger, outbox GET) il token viene ignorato.
- Gli errori seguono RFC 6750: `401 invalid_token` per un token sconosciuto, revocato o
  scaduto e `403 insufficient_scope`, con header `WWW-Authenticate: Bearer` e corpo JSON
  `{ "error", "error_description" }`.
- Usi e rifiuti finiscono nel registro di audit del core (`client_auth`, `client_token`).

## Gestione dei token (proprietario, token interno)

```sh
CORE=http://127.0.0.1:8788
H="X-Fedi3-Internal: $INTERNAL_TOKEN"
# Crea un token in sola lettura valido 30 giorni
curl -s -H "$H" -H 'Content-Type: application/json' \
  -d '{"name":"web","scopes":["read"],"expires_in_secs":2592000}' $CORE/_fedi3/client/tokens
# Elenco (non restituisce mai i segreti)
curl -s -H "$H" $CORE/_fedi3/client/tokens
# Rotazione: stesso id, scope e scadenza; il vecchio segreto smette subito di funzionare
curl -s -X POST -H "$H" $CORE/_fedi3/client/tokens/<id>/rotate
# Revoca: immediata e idempotente
curl -s -X POST -H "$H" $CORE/_fedi3/client/tokens/<id>/revoke
```

Un client può verificare la propria sessione con `GET /_fedi3/client/session` e fare
logout con `POST /_fedi3/client/session/revoke`.

## Raggiungere il core

- **Attraverso il relay** (consigliato): `https://<relay>/users/<username>/_fedi3/...`. Il
  relay inoltra la richiesta nel tunnel del core e riscrive il percorso in `/_fedi3/...`;
  la TLS termina sul relay. L'operatore del relay può vedere i token in transito, quindi
  per i client che non controlli del tutto preferisci token `read` a breve scadenza.
- **Direttamente**, dietro un reverse proxy TLS che imposta `X-Forwarded-Proto: https`.
- Un token client viene rifiutato (`403 invalid_request`) se arriva in HTTP in chiaro da
  un indirizzo non loopback senza quell'header. Serve a intercettare configurazioni
  sbagliate, non a difendersi da chi controlla la rete.

## Browser e CORS

I browser possono chiamare l'API solo dalle origini in allowlist:

```sh
curl -s -H "$H" -H 'Content-Type: application/json' \
  -d '{"origins":["https://web.example"]}' $CORE/_fedi3/client/cors
```

- Solo origini esatte: `https://host[:porta]`; `http` solo per `localhost`, `127.0.0.1` e
  `[::1]`. Caratteri jolly, percorsi e `null` sono rifiutati. Una lista vuota disattiva
  l'accesso dai browser.
- Solo le operazioni in allowlist ricevono header CORS. Il preflight ammette
  `Authorization`, `Content-Type`, `Accept` e `Last-Event-ID`; `X-Fedi3-Internal` non è mai
  ammesso, quindi una pagina web non può usare il token interno.
- Non ci sono cookie, quindi `Access-Control-Allow-Credentials` non viene mai inviato.
- `EventSource` non può inviare l'header `Authorization`: leggi `/_fedi3/stream` con
  `fetch()` e un lettore del corpo in streaming.

## Non ancora coperto

- L'app non ha ancora una schermata per creare, elencare e revocare i token client; usa
  gli endpoint qui sopra.
- I token valgono per core (utente singolo); non ci sono restrizioni di origine per token.

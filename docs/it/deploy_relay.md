# Deploy del relay (plug & play)

> Per un'installazione automatica su Debian/Ubuntu o derivate Arch, vedi
> [installazione del server](deploy_server.md). Questa guida descrive la
> configurazione manuale del relay.

## 1) Configurazione

```bash
cp .env.example .env
```

Il template imposta `COMPOSE_PROFILES=relay,p2p,caddy` (stack completo). Per una
installazione solo relay rimuovi `p2p`; su YunoHost rimuovi anche `caddy`;
aggiungi `turn` e/o `search` solo se servono coturn o Meilisearch. `scripts/install_server.sh` scrive questo valore
automaticamente.

Compila i campi essenziali:

- `FEDI3_DOMAIN=relay.example.org` — il dominio reale del relay.
- `FEDI3_RELAY_ADMIN_TOKEN=<token>` — almeno 32 caratteri (`openssl rand -hex 32`). Il relay rifiuta di partire se è più corto.
- `FEDI3_RELAY_TELEMETRY_TOKEN=<token>` — opzionale; autentica gli scambi di telemetria tra relay (`X-Fedi3-Telemetry-Token`). È inviato solo ai relay in `FEDI3_RELAY_SEED_RELAYS`. Non sostituisce il token admin per le metriche.
- `FEDI3_RELAY_PG_PASSWORD=<password>` — obbligatoria, il compose si ferma se manca.
- `FEDI3_RELAY_DB_DRIVER=postgres`; lasciare `FEDI3_RELAY_DB_URL` vuoto per il servizio Compose.
  L’URL viene composto da `FEDI3_RELAY_PG_USER`, `FEDI3_RELAY_PG_PASSWORD` e
  `FEDI3_RELAY_PG_DB`, con escaping dei caratteri speciali. Un URL completo è
  un override avanzato per database esterni; non duplicare la password nel template.
- Media backend (S3/WebDAV o local).
- Mesh dei relay (opzionale): `FEDI3_RELAY_SEED_RELAYS`, `FEDI3_RELAY_PEER_SYNC_SECS` e
  `FEDI3_RELAY_PEER_MAX_HOPS`; i peer si possono gestire anche da `/admin/peers`.
- `TURN_REALM`, `TURN_PASS`, `TURN_EXTERNAL_IP` (IP pubblico) — necessarie per coturn. TURN parte solo quando `turn` è aggiunto a `COMPOSE_PROFILES`.
  Con il profilo `turn` attivo, il relay pubblica i server ICE agli utenti
  autenticati (`GET /_fedi3/relay/turn/{username}`), ricavando gli URL da
  `FEDI3_DOMAIN` e `TURN_PORT`. Esistono due modalità di credenziali:
  - a scadenza (consigliata): impostare lo stesso valore in `TURN_SECRET`
    (coturn) e `FEDI3_RELAY_TURN_SECRET` (relay). Il relay restituisce
    `username="<scadenza>:<utente>"` e una credenziale HMAC-SHA1 che scade dopo
    `FEDI3_RELAY_TURN_TTL_SECS` (default 3600, limitato a 60..86400). coturn gira
    con `--use-auth-secret`, quindi i suoi account statici `--user` sono ignorati.
  - statica (legacy): lasciare vuoti entrambi i segreti; il relay pubblica
    `FEDI3_RELAY_TURN_USERNAME`/`FEDI3_RELAY_TURN_CREDENTIAL` a tutti gli utenti.
  Gli URL si sovrascrivono con `FEDI3_RELAY_TURN_URLS`/`FEDI3_RELAY_TURN_PORT`,
  oppure si monta un pool multi-operatore con `FEDI3_RELAY_TURN_POOL_FILE` (un
  pool montato esclude le credenziali automatiche). Se il dominio del relay è
  dietro un proxy che non inoltra UDP (per esempio il cloud arancione di
  Cloudflare), impostare `FEDI3_RELAY_TURN_URLS` sull'IP di origine: altrimenti
  i client risolvono l'indirizzo del proxy, lo STUN continua a funzionare ma
  ogni allocazione TURN fallisce. Senza TURN le chiamate
  falliscono quando entrambi gli interlocutori sono dietro NAT simmetrico o VPN.
  Dietro il router di casa impostare `TURN_PRIVATE_IP` sull'indirizzo del server
  nella rete locale, e inoltrargli `TURN_PORT` (UDP e TCP) e l'intervallo UDP
  `TURN_MIN_PORT`-`TURN_MAX_PORT`. Se l'indirizzo pubblico cambia nel tempo,
  impostare `TURN_EXTERNAL_HOST` su un nome DNS dinamico, non dietro un CDN:
  viene usato al posto di `TURN_EXTERNAL_IP`, e coturn si riavvia da solo entro
  pochi minuti dal cambio. Un nome che porta a un indirizzo privato viene
  rifiutato: se il DNS del server risponde così per il proprio nome, dare al
  servizio `turn` dei DNS pubblici (`dns:`) in `docker-compose.override.yml`.
  Il container TURN riceve solo le proprie impostazioni; il segreto condiviso è
  l’unico valore necessario a entrambe le parti.
  Healthcheck STUN e limite memoria sono presenti anche nel compose standalone.

## 2) Avvio

```bash
docker compose up -d --build
docker compose ps
```

Il servizio `relay` ha un healthcheck: Caddy parte solo quando il relay risponde su `/healthz`. Se il relay non diventa healthy, `docker compose ps` mostra lo stato e `docker compose logs relay` la causa.

## 3) TLS / ACME

Caddy richiede un dominio reale (no `relay.example.com`).
Se ACME fallisce, controlla:

- DNS A/AAAA
- porte 80/443
- `FEDI3_DOMAIN` corretto

Log: `docker compose logs --tail=200 caddy`

## 4) Test rapido

```bash
scripts/relay_smoke_test.sh https://relay.example.org <ADMIN_TOKEN>
```

## 5) Monitoraggio

- `GET /healthz` — pubblico, nessuna autenticazione, nessun accesso al DB. Usalo per il probe di liveness.
- `GET /readyz` — pubblico; risponde 503 se il database non è raggiungibile. Usalo per il probe di readiness.
- `GET /_fedi3/relay/metrics.prom` — richiede `Authorization: Bearer <FEDI3_RELAY_ADMIN_TOKEN>`.
- `GET /_fedi3/relay/stats` — statistiche pubbliche della mesh dei relay.
- `POST /_fedi3/relay/telemetry` — telemetria tra relay; quando `FEDI3_RELAY_TELEMETRY_TOKEN` è impostato, il mittente deve includere `X-Fedi3-Telemetry-Token`.

Gli endpoint di salute non scrivono righe di audit: sono pensati per essere interrogati ogni pochi secondi.

## 6) Diagnosi

```bash
scripts/relay_diagnose.sh
```

Lo script non assume che l'immagine del relay abbia `curl` o `wget`: usa lo stato di healthcheck del container e, se sul host è disponibile un client HTTP, interroga `127.0.0.1:8787` (la porta è pubblicata solo su loopback).

## 7) Note

In produzione:

- `FEDI3_RELAY_ALLOW_SELF_REGISTER=false`
- `FEDI3_RELAY_HSTS_MAX_AGE_SECS` maggiore di zero (il default del compose è un anno)
- token admin conservato in un vault, mai in git
- non pubblicare la porta 8787 su `0.0.0.0`: il compose la espone solo su `127.0.0.1` per la diagnosi locale
- fai girare il relay dietro Caddy e lascia `FEDI3_RELAY_TRUST_PROXY_HEADERS=true` solo perché il proxy sovrascrive `X-Forwarded-For`
- dietro Cloudflare o un'altra CDN, indica a Caddy a chi credere sull'indirizzo di un
  visitatore. Altrimenti il relay vede solo gli indirizzi della CDN, e i limiti per
  indirizzo fermano insieme server che non c'entrano fra loro. In `.env`, con gli
  intervalli pubblicati su <https://www.cloudflare.com/ips/>:

  ```text
  FEDI3_TRUSTED_PROXIES=173.245.48.0/20 103.21.244.0/22 103.22.200.0/22 103.31.4.0/22 141.101.64.0/18 108.162.192.0/18 190.93.240.0/20 188.114.96.0/20 197.234.240.0/22 198.41.128.0/17 162.158.0.0/15 104.16.0.0/13 104.24.0.0/14 172.64.0.0/13 131.0.72.0/22 2400:cb00::/32 2606:4700::/32 2803:f800::/32 2405:b500::/32 2405:8100::/32 2a06:98c0::/29 2c0f:f248::/32
  FEDI3_CLIENT_IP_HEADERS=CF-Connecting-IP
  ```

  Chi raggiunge il server senza passare dalla CDN non può usare l'header: vale solo per
  le connessioni da quegli intervalli
- tieni `.env` e `relay-secrets.txt` a mode 600 e fuori da git

### Pagina pubblica e nodeinfo

Il binario del relay serve una propria pagina pubblica, così un link pubblicato
nel fediverso non finisce su un 404:

- `GET /` — pagina in inglese;
- `GET /it` — pagina in italiano;
- `GET /en` — redirect permanente a `/`;
- `GET /invite/<utente>` — pagina di invito con i download e il pulsante che apre
  l'app, nella lingua del browser. Non dice se l'account esiste. Aggiorna il
  relay prima che gli utenti condividano inviti;
- `GET /assets/landing/*` — foglio di stile, banner, favicon e screenshot
  incorporati nel binario (nessun volume o mount statico necessario);
- `GET /nodeinfo/2.0` — riporta `software.name = fedi3`, la versione della
  release e `metadata.repository`, così directory come FediDB e
  fediverse.observer classificano il relay come Fedi3 invece che come prodotto
  sconosciuto.
- `GET /_fedi3/relay/live` — istantanea aggregata per la vista live: utenti
  online, peer, raggiungibilità dei relay e contatori di traffico a livello di
  processo. Non contiene username né peer id; le risposte sono
  `Cache-Control: no-store` e hanno un limite per IP.

In modalità base domain (`FEDI3_RELAY_BASE_DOMAIN`) le richieste a
`<utente>.<dominio>` continuano a essere inoltrate al core dell'utente, incluso
`/`. Non serve cambiare Caddy: il sito è già in proxy verso il relay. La pagina
non carica font esterni; la vista live usa un solo script same-origin
(`/assets/landing/live.js`) e ripiega sul JSON grezzo di
`/_fedi3/relay/live` quando JavaScript è disabilitato. La CSP documentata in
`.env.example` lo consente perché `script-src` ricade su `default-src 'self'`;
una policy più restrittiva che blocca gli script same-origin disattiva solo
l'animazione, non la pagina.

Checklist di hardening dell'host (verificata sul VPS di riferimento, vedi
[deploy_vps.md](deploy_vps.md#sicurezza) e
[deploy_yunohost.md](deploy_yunohost.md#sicurezza)):

- SSH solo chiave (`PasswordAuthentication no`, `PermitRootLogin no`,
  `MaxAuthTries 3`) con il drop-in di hardening tenuto alfabeticamente primo;
- nessun ban IP su SSH quando l'IP dell'operatore è dinamico e SSH rifiuta già
  le password; mantieni fail2ban per gli altri servizi esposti;
- il firewall consente solo 80/443, 4001, TURN e la porta dell'agente di
  supporto;
- aggiornamenti di sicurezza automatici attivi; verifica con
  `dnf needs-restarting -r` / `apt-get -s upgrade` e riavvia solo in una
  finestra scelta;
- backup pianificati **ed** eseguibili (`chmod +x scripts/*.sh`), con un
  controllo che l'archivio più recente sia di oggi o ieri;
- TLS solo 1.2+ al proxy; verifica che l'albero deployato corrisponda al
  commit di release prima di ricompilare.

## 8) Documentazione correlata

- [installazione del server](deploy_server.md) — installer automatico per Debian/Arch
- [deploy su VPS](deploy_vps.md) — deployment di riferimento su `fedi3.redhunt07.ovh`
- [backup e ripristino](ops_backup_restore.md) — backup di PostgreSQL e media
- [promozione e kit di lancio](promotion.md) — invio alle directory e presenza nel fediverso
- [amministrazione del relay](relay_admin.md) — il pannello web su `/admin` e lo strumento `relayctl`

### P2P tramite HTTPS (v0.12.5)

L'infrastruttura Compose ascolta anche sulla porta WebSocket interna 4002.
Caddy inoltra `/_fedi3/p2p` a questo listener nella rete privata Compose.
Impostare `FEDI3_P2P_INFRA_WSS_ENABLE=true` per annunciare il multiaddress WSS
con verifica del certificato sulla porta pubblica 443: i client lo preferiscono
alla porta 4001. Peer ID e volume dati restano invariati. Non pubblicare la
porta 4002 sull'host.

Con TLS terminato da un proxy esterno, incluso YunoHost, aggiungere prima la
regola equivalente per WebSocket e poi abilitare l'annuncio. Lasciare il flag
false finché l'inoltro non funziona. TCP/QUIC 4001 rimane disponibile per i
client esistenti e per le installazioni senza WSS.

## Chat post-quantum

Aggiornare il relay prima dei client. `FEDI3_RELAY_PQ_GRACE_SECS` (predefinito 120) è il
tempo dopo un riavvio in cui il relay scopre quali client ha un account. I client tengono
aperta una richiesta fino a 55 secondi: un proxy davanti al relay deve consentire 60
secondi senza dati. Vedere [post_quantum.md](post_quantum.md).

## Consegna persistente delle inbox

Il relay conserva le richieste accettate in `inbox_spool`, inclusi i contenuti
cifrati opachi, durante pulizia TTL, pressione sulle quote, riavvio e tentativi di
consegna. I limiti di righe e byte valgono per le **nuove ammissioni in attesa**:
una coda piena rifiuta nuove richieste con un errore ripetibile, senza eliminare
quelle già accettate. Le code già oltre quota restano conservate.
`FEDI3_RELAY_SPOOL_TTL_SECS` resta compatibile come opzione storica e non provoca
la scadenza dei messaggi accettati nelle inbox.

Il recupero parte da una richiesta autenticata del client, senza scansione
periodica di tutte le code. Il core aggiornato dichiara `X-Fedi3-Spool-Envelope: 2`
nel tunnel autenticato e invia subito `POST /_fedi3/spool/pull` con utente e nonce
della connessione. La risposta HTTP contiene solo conteggi; i contenuti viaggiano
sul tunnel richiedente, anche se un altro dispositivo associato si è collegato dopo.
Massimo dieci originali per lotto e un lotto per connessione ogni 15 secondi;
le code vuote suggeriscono una pausa di 60 secondi. I client precedenti usano la
loro richiesta autenticata alla chat spool come segnale compatibile di recupero.
La sola apertura del socket non avvia il recupero della inbox.
Un rifiuto rinvia solo quell'elemento con attesa esponenziale (15 secondi per
errori transitori, 5 minuti per altri 4xx, fino a un'ora), permettendo di proseguire
con i successivi. Un tentativo non accoda copie di se stesso. Byte, firme e date
originali restano conservati: il relay non decifra vecchie buste e non aggira la
validazione del destinatario. Solo una risposta 2xx del destinatario completa la
consegna. I destinatari assenti o che rifiutano mantengono i messaggi in attesa.

La tabella aggiuntiva `inbox_spool_ledger` conserva gli originali;
`inbox_spool_delivery` registra tentativi, stato, prossimo tentativo e completamento.
Anche le richieste completate restano archiviate, a meno che
`FEDI3_RELAY_SPOOL_DELIVERED_KEEP_DAYS` (predefinito 0, conserva per sempre) indichi
dopo quanti giorni dalla consegna eliminarle definitivamente, insieme alla copia nel
ledger. Le richieste in attesa non vengono mai eliminate, qualunque sia la loro età.
Il database riusa lo spazio liberato, ma il file non si riduce senza un `VACUUM`
manuale. Monitorare lo spazio del database e includerlo nei backup.
La cancellazione esplicita di un account continua a rimuovere le sue copie.
`GET /admin/users/{user}` espone `spool.count` e `spool.bytes` dei soli elementi
in attesa, più i conteggi `spool.delivery.{retained,pending,delivered,due}`.

La versione dello schema resta compatibile con il binario precedente. I trigger
conservano anche le righe eliminate durante un rollback e un successivo avvio
aggiornato ripristina gli originali mancanti. Non è possibile ricostruire gli
esiti che il vecchio binario non registrava: la consegna avviene **almeno una volta**,
con ID stabili per la deduplicazione del destinatario. Per tornare al vecchio binario
non sovrascrivere la coda corrente con un vecchio database. Non vengono recuperati
messaggi eliminati prima dell'esistenza di un backup o della protezione.

Le risposte dei vecchi core con HTTP 200 e corpo `undecryptable` restano errori
in attesa e non vengono conteggiate come consegne completate.

Il core corretto smista le buste di trasporto decifrate alla inbox pubblica
ActivityPub, alla inbox chat o al gestore di buste annidate con profondità limitata.
Restano obbligatori firme, digest e date ActivityPub e controlli di firma/AEAD
delle chat. La spool non permette accesso agli endpoint interni. I vecchi core
smistano le chat cifrate ad ActivityPub e possono rispondere 401: quelle richieste
restano conservate in attesa di un core con dispatch v2 che chieda il recupero.
I veri errori di autenticazione restano tali: il relay non riscrive firme o date.
Categorie sicure distinguono i 401 relativi a digest, date e firme senza registrare
il corpo delle risposte. Per recuperare le chat cifrate serve il core corretto:
aggiornare il relay non cambia il software già installato sui dispositivi.

Le richieste successive del client usano l’attesa già sensibile al risparmio
energetico: almeno 60 secondi in background e 120 in doze; la prima resta immediata.

### Carico e resistenza ai guasti

Una richiesta autenticata svuota del tutto una coda (30 s a lotto, limite
`FEDI3_RELAY_SPOOL_FLUSH_BATCH`), così un dispositivo rimasto spento per giorni recupera
subito; fino a 32 dispositivi insieme, gli altri in attesa del turno. I conteggi in sospeso
si leggono dalla sola `inbox_spool_delivery`, quindi lo storico dei consegnati non rallenta
più la coda.

Se PostgreSQL non risponde il relay risponde 503 subito invece di restare appeso:
`statement_timeout` (60 s) e un timeout di connessione limitano ogni istruzione, e `/healthz`
resta 200 mentre `/readyz` diventa 503. Se Redis non risponde, i limiti di richiesta tornano
in memoria per qualche secondo tra un tentativo e l'altro, senza aggiungere ritardo a ogni
richiesta. `FEDI3_RELAY_UPLOAD_MEMORY_MB` limita la memoria che gli upload grandi occupano
insieme; oltre quella soglia i nuovi upload ricevono 503 con `Retry-After`, mentre le
richieste piccole passano. Le metriche Prometheus aggiungono
`fedi3_relay_spool_queued_total`, `_spool_refused_total`, `_spool_delivered_total`,
`_db_busy_total`, `_uploads_refused_total`, `_redis_failures_total` e
`_forward_requests_total`.

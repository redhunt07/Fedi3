# Diagnostica

Questa pagina copre i guasti più comuni di relay, core, app e P2P. Per i passaggi
di deploy vedi [deploy_relay.md](deploy_relay.md) e
[deploy_server.md](deploy_server.md).

## Caddy: errore ACME

- Dominio non valido o DNS non propagato.
- Porte 80/443 chiuse.
- `FEDI3_DOMAIN` errato.
- Il servizio `relay` non è healthy: Caddy non parte finché `/healthz` non risponde. Controlla `docker compose ps` e `docker compose logs relay`.

## Relay non parte

- Verifica `.env`: il relay rifiuta di partire se `FEDI3_RELAY_ADMIN_TOKEN` è più corto di 32 caratteri o se `FEDI3_RELAY_DB_DRIVER` non è `sqlite`/`postgres`.
- Il compose si ferma se mancano `FEDI3_RELAY_PG_PASSWORD`, `TURN_REALM` o `TURN_PASS`. Caddy richiede `FEDI3_DOMAIN`; l'installer lo valida per le modalità relay.
- `docker compose logs relay`
- `docker compose logs postgres`
- Se il database è raggiungibile ma lo schema è più nuovo del binario, il relay esce con un errore esplicito: non fare downgrade senza migrazione.

## Richieste federate rifiutate (401)

La verifica delle firme HTTP è obbligatoria. Cause tipiche:

- l'istanza remota non firma la richiesta, oppure firma solo `(request-target)` e `host` senza `date`/`digest`;
- il `Digest` non corrisponde al body (proxy che riscrive il body, compressione non dichiarata);
- `Date` fuori dalla finestra consentita (±300 s): controlla l'orologio del server;
- l'attività è firmata da un attore diverso da quello dichiarato in `actor`;
- la chiave pubblica non è raggiungibile o `keyId` punta a un IP privato (SSRF guard).

Diagnosi:

```bash
docker compose logs relay | grep -iE 'signature|digest'
```

## Tunnel: disconnessioni ripetute

Il core riconnette da solo con backoff esponenziale. Se vedi riconnessioni continue:

- token del relay revocato o errato (il relay chiude con 401): l’app mostra **Il relay non riconosce questo dispositivo**. Su un dispositivo dove l’account funziona apri **Impostazioni → Avanzate → Server e connessione**, copia il **Token dell’account sul relay** senza salvare, poi incollalo nella stessa pagina del dispositivo rifiutato e salva;
- il relay non risponde entro il timeout di connessione;
- nessun `pong` entro 30 s: rete instabile o proxy che interrompe le connessioni idle.

Controlla `docker compose logs relay | grep -E 'tunnel (connected|disconnected)'`.

## Utente offline: attività in spool

Se un utente non è connesso, le attività vengono messe in spool e consegnate alla riconnessione. Il mittente riceve 202 appena l'attività è salvata. Quando lo spool è pieno (`FEDI3_RELAY_SPOOL_MAX_ROWS_PER_USER`) le nuove attività vengono rifiutate e quelle già in attesa restano. Se il mittente riceve 503, significa che nessun destinatario è stato consegnato né accodato: riprova più tardi.

Il corpo di una richiesta può essere al massimo di 11,25 MiB per passare dal tunnel e di circa 7,6 MiB per essere accodato a un utente offline; oltre, la risposta è 413.

## Dragonfly crash (memoria)

Riduci thread o memory:

- `--proactor_threads=2`
- `--maxmemory=512mb`

## Meilisearch non healthy

- Controlla `MEILI_MASTER_KEY`.
- Controlla salute: `http://meilisearch:7700/health`.
- Con `FEDI3_RELAY_SEARCH_BACKEND=db` Meilisearch non è necessario: il relay usa il database.

## Media non serviti

- Verifica `FEDI3_RELAY_MEDIA_BACKEND` e, per S3/WebDAV, credenziali e endpoint.
- `docker compose exec relay du -sh /data/media`
- Un 415 su upload significa MIME non in allowlist; un 413 quota superata.

## App: network error

- Verifica relay e token.
- Controlla `GET /_fedi3/health` sul core locale: se non risponde, il core è morto e il watchdog lo riavvia.
- Se la timeline resta vuota dopo un cambio di configurazione, verifica che il riavvio del core sia andato a buon fine: la schermata di configurazione riporta l'errore e ripristina i valori precedenti.

## App: il core non parte

- Porta già in uso: cambia il bind o chiudi l'altra istanza.
- Username non valido: solo `[A-Za-z0-9_]`, 1–64 caratteri.
- Directory dati non scrivibile: controlla i permessi (la directory deve essere `0700` e le chiavi `0600`).
- Senza relay il core parte comunque: se non parte, il problema non è il relay.

## App: configurazione corrotta

L'app scrive la configurazione in modo atomico e conserva un `.bak`. Se il file principale è corrotto, l'app recupera il backup; se anche quello è corrotto, mostra un avviso invece di sovrascrivere. In quel caso reimposta la configurazione dalla schermata di setup.

## Diagnosi rapida del relay

```bash
scripts/relay_diagnose.sh
```

Mostra stato dei container, healthcheck, log di tunnel e rifiuti di firma. Non richiede `curl` o `wget` nell'immagine del relay.

## P2P: chat, presenza e chiamate

Per bootstrap indipendenti, memoria dei peer, scambio di contatti firmati e
discovery IPFS vedere [Rete Fedi3 e infrastrutture pubbliche](p2p_network.md).

- `connected_peers` conta connessioni libp2p, inclusi i nodi infrastrutturali:
  non è il numero degli utenti online. La presenza dei contatti arriva dalla
  directory relay e dai messaggi di presenza P2P; le due fonti sono indipendenti.
- Il profilo ActivityPub deve pubblicare `endpoints.fedi3PeerId` e
  `endpoints.fedi3PeerAddrs`. Per un peer dietro NAT, gli indirizzi devono
  includere `<relay>/p2p/<relay-id>/p2p-circuit/p2p/<peer-id>`.
- Il server circuit relay deve annunciare un indirizzo raggiungibile tramite
  `FEDI3_P2P_EXTERNAL_ADDR`. Una prenotazione senza indirizzi viene rifiutata
  dal client anche se il server registra la richiesta come accettata.
- Il client riprova le prenotazioni chiuse dopo almeno 10 secondi, con controllo
  ogni 5 secondi. Cercare `relay reservation closed`, `ReservationReqAccepted`
  e `p2p listening` nei log.
- `queued` significa conservato nella mailbox, non ricevuto dal destinatario.
  La conferma `delivered` identifica il messaggio ricevuto; `seen` indica lettura.
- Il test di signaling verifica inviti/SDP/ICE trasportati e memorizzati; audio,
  video e attraversamento TURN richiedono anche una prova con dispositivi reali.

Test locali con profili temporanei, senza credenziali di produzione:

```bash
cargo test -p fedi3_core --lib connectivity_tests
cargo test -p fedi3_core --test p2p_chat --test semantics
cd app
flutter test test/unit/peer_presence_store_test.dart test/widget/incoming_calls_test.dart
```

Le correzioni richiedono di ricompilare sia il core Rust sia l'app Flutter:
una vecchia AppImage continua a contenere il codice precedente.

### Circuiti rifiutati o chiusi durante chat e chiamate

`Remote reported resource limit exceeded` indica un rifiuto del circuit relay,
non necessariamente un client offline. I limiti libp2p predefiniti (128 KiB,
120 secondi, riaperture limitate) non sono adatti ai frame Fedi3 e alle
riconnessioni prolungate. Il servizio infrastrutturale usa ora 64 circuiti
complessivi, 8 per peer, 16 MiB e 900 secondi per circuito. Gli operatori possono
modificarli con `FEDI3_P2P_RELAY_MAX_CIRCUITS`,
`FEDI3_P2P_RELAY_MAX_CIRCUITS_PER_PEER`,
`FEDI3_P2P_RELAY_MAX_CIRCUIT_BYTES` e `FEDI3_P2P_RELAY_MAX_CIRCUIT_SECS`.
I valori non validi impediscono l'avvio; restano attivi limiti per peer e IP.

Le prenotazioni sono un budget separato: `relay reservation denied` nel log
dell'infrastruttura significa che il client ha esaurito gli slot di prenotazione
o ha colpito il rate limiter delle prenotazioni, non che il circuito sia troppo
piccolo. Mantieni `FEDI3_P2P_RELAY_MAX_RESERVATIONS_PER_PEER` a 8 o più (massimo
128) e non sostituire il rate limiter delle prenotazioni con quello predefinito
di libp2p, che ricarica un solo token ogni due minuti. Il core chiede una sola
prenotazione per relay e applica un backoff esponenziale quando viene chiusa,
quindi un riavvio del relay non produce più un ciclo di rifiuti.

Su Android il core replica l'output di tracing su logcat con il tag
`fedi3-core` (`adb logcat -s fedi3-core`), perché il file di log nativo si
trova nella directory privata dell'app. La piattaforma non ha
`/etc/resolv.conf` e il resolver hickory va in panico quando il contesto NDK
non è inizializzato; il core intercetta il panico e continua con indirizzi IP.
Se un telefono non pubblica alcun indirizzo relayed, controlla in logcat
`p2p task starting` e `p2p listening` prima di dare la colpa al relay.

La chiamata deve mostrare connessione effettiva, non soltanto l'accettazione
dell'invito. Nei log `Fedi3 call media` riporta i byte RTP inviati e ricevuti:
i contatori devono aumentare sui due dispositivi. Non viene registrato il
contenuto audio/video. Il chiamante genera l'offerta SDP dopo l'accettazione;
i candidati ICE arrivati prima dell'offerta vengono conservati e applicati
dopo la descrizione remota.

Se il signaling si conclude ma i `candidate_pairs` restano `in-progress` con
`responses_received: 0`, gli interlocutori non riescono a raggiungersi
direttamente: c’è una VPN, un NAT simmetrico o una rete che blocca UDP, quindi
serve TURN. Controlla `local_candidates` nella stessa riga di log: deve
comparire un candidato `relay`. Il client ricava gli endpoint coturn dall’host
del relay quando sono impostate le credenziali ICE, e il relay può pubblicare il
proprio pool (`FEDI3_RELAY_TURN_*`). Senza un candidato relay vengono scambiati
solo indirizzi STUN. Su desktop **Impostazioni > Audio** mostra microfono e
uscita realmente usati dalla chiamata; una registrazione di prova con
l’indicatore fermo a zero indica l’ingresso sbagliato.

## AppImage Linux 0.10.0 si chiude prima di aprire la finestra

`libmount.so.1: version MOUNT_2_40 not found` o
`libsystemd.so.0: version LIBSYSTEMD_251 not found` indica un conflitto del
pacchetto, non un profilo corrotto o permessi di esecuzione mancanti. La 0.10.0
includeva vecchie dipendenze usate dalla GLib di sistema. La correzione è pubblicata
nella [0.10.1](https://github.com/redhunt07/Fedi3/releases/tag/v0.10.1) ed è
inclusa in tutti i pacchetti successivi. Installa la 0.10.1 o una versione
successiva, oppure ricompila con `scripts/build_appimage.sh` corretto. Conserva
dati e credenziali nel portachiavi. Il controllo SHA256 non rileva questo
conflitto ABI. Vedi [aggiornamenti del client](updates.md) per la procedura di
aggiornamento.

## I nuovi messaggi di chat non si aprono su un dispositivo

Il formato delle chat della 1.0 non è leggibile da un'app ferma alla 0.20 o precedente.
Aggiorna Fedi3 su tutti i dispositivi dell'account, e chiedi al contatto di aggiornare
se i messaggi non si aprono dal suo lato. Vedi
[aggiornare alla 1.0](post_quantum.md#aggiornare-alla-10).

## Il collegamento QR apre il generatore invece della fotocamera

Impostazioni → Collega un nuovo dispositivo esporta l’account già connesso su quel dispositivo. Mostrare il QR sul PC esistente; sul nuovo telefono usare Login → Accedi con QR. Per un nuovo computer si fa il contrario: aprire lì Login → Accedi con QR e sul telefono scegliere **Scansiona il codice di un computer**. Non creare un secondo account con lo stesso nome per collegare un dispositivo.

Dalla 1.0.0 lo scanner legge l’intera immagine e dice quale codice serve. Fino alla 0.20.1 legge solo il centro dell’immagine: se la fotocamera si apre ma non succede nulla, allontanare il telefono finché il codice occupa meno di metà della larghezza dello schermo e tenerlo al centro.

`pairing upload failed: 401 invalid token` indica che il relay ha rifiutato il token del dispositivo che sta esportando l’account. Non è un errore dei permessi della fotocamera. Generare il QR da un dispositivo funzionante e conservare l’eventuale profilo locale prima di recuperare un telefono configurato con credenziali diverse. Non resettare i token del relay né cancellare i dati dell’app come tentativo di risoluzione.

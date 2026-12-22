# Piano di implementazione — evoluzione dello stack P2P

**Riferimento:** `docs/it/design/p2p_reference_review.md` (revisione architetturale).
**Stato:** piano approvato il 17 novembre 2026. F1 completata nel codice: 3.1,
3.2 e 3.3 implementati con test (79 test relay e 302 test app verdi). La
verifica su dispositivi reali è completa per TURN, condivisione schermo e
segnalazione event-driven; le credenziali TURN con scadenza sono attive in
produzione e verificate (allocazione, chiamata reale, rifiuto dopo la scadenza).
F2 è completata nel codice (18 novembre 2026): la segnalazione delle chiamate
riusa l'envelope firmato della chat e il percorso di consegna diretto con
fallback sul relay, i record di presenza sono firmati con TTL breve e le rotte di
consegna sono contate nell'endpoint metriche. La sezione 4.3 riporta la verifica
e il protocollo realmente implementato.
**Obiettivo:** chiudere i gap di chiamate, videochiamate, condivisione schermo e
chat senza sostituire il core, senza perdere la federazione ActivityPub e senza
introdurre il nome della suite di riferimento in codice, documenti o commit.

## 0. Sintesi esecutiva

Il piano è organizzato in sei fasi. Le prime due sono a basso rischio e
verificabili in poche settimane; le altre chiudono i gap strutturali.

| Fase | Contenuto | Durata | Dipendenze | Rischio |
| --- | --- | --- | --- | --- |
| F0 | Baseline, metriche, feature flag, harness di test | 1 settimana | — | basso |
| F1 | Quick win: TURN per utente, screen share Android, segnalazione event-driven, metriche chiamata | 2 settimane | F0 | basso |
| F2 | Segnalazione diretta su libp2p + presenza, rimozione dipendenza relay dal setup | 5 settimane | F1 | medio |
| F3 | Conference scalabile (SFU) con decisione esplicita su E2E | 8 settimane | F2 | alto |
| F4 | Continuità della chiamata al cambio rete (handover) | 2 settimane | F2 | medio |
| F5 | Revoca device e sicurezza multi-dispositivo | 3 settimane | F2 | basso |
| F6 | Gate di decisione sull'adozione del sidecar | 2 settimane (spike) | F3, F4 | alto |

Stato al 18 novembre 2026: F1.1, F1.2 e F1.3 implementati con test automatici;
verifica su dispositivi reali completata per TURN, screen sharing e
segnalazione event-driven. Le credenziali TURN a scadenza sono attive in
produzione e verificate (allocazione, chiamata reale, rifiuto dopo la
scadenza).

Totale indicativo: **4-5 mesi** per una persona a tempo pieno. Con due persone
in parallelo F1+F2 e F4+F5 possono sovrapporsi e il totale scende a circa 3
mesi. Le stime sono stime, non impegni: vanno riviste dopo F0 con i numeri
reali.

Ordine di valore: F1 elimina due problemi concreti (TURN condiviso, screen
share assente su Android); F2 toglie la dipendenza dal relay nel setup delle
chiamate; F3 è il guadagno funzionale più grande ma anche l'unico che tocca
la policy E2E; F4 e F5 sono sicurezza e continuità.

## 1. Principi e vincoli

1. **Nessuna regressione**: chiamate 1:1, chat, federazione e relay restano
   funzionanti a ogni fase; ogni fase è rilasciabile da sola.
2. **Feature flag**: tutto ciò che cambia comportamento passa da configurazione
   core (`p2p.*`) o variabili relay, con default conservativo.
3. **Compatibilità**: un client vecchio deve continuare a funzionare con core e
   relay nuovi. I nuovi segnali di chiamata sono additivi e ignorabili.
4. **Anonimato**: nessun nome della suite di riferimento in codice, commenti,
   doc, commit, changelog. Nei documenti si dice "suite di riferimento".
5. **E2E esplicito**: se il media passa da un mixer o da un SFU, non è più
   end-to-end. Va dichiarato nell'interfaccia e nella documentazione, non
   nascosto.
6. **Verifica reale**: nessuna fase è "done" senza test su dispositivi e reti
   reali (vedi §6), non solo unit test.
7. **Nessuna dipendenza nuova non necessaria**: il crate `webrtc` è già nel
   core; per l'SFU non serve GStreamer né un media server esterno.

## 2. Fase 0 — Baseline e strumentazione (1 settimana)

Prima di cambiare qualcosa servono numeri di partenza, altrimenti non si può
dimostrare un miglioramento.

Attività:

- misurare il setup di chiamata (p50/p95) su rete locale, NAT domestico,
  CGNAT mobile, VPN e UDP bloccato, con e senza TURN;
- classificare il path ICE effettivo (host, srflx, relay) e la percentuale di
  chiamate che passa dal relay;
- misurare i wake-up del client durante una chiamata (timer 400 ms e polling
  spool 3 s) e il consumo batteria su Android in chiamata di 10 minuti;
- registrare la baseline di group call a 3, 5 e 8 partecipanti (upload,
  encoder, frame drop) su desktop e mobile;
- creare l'harness: script che avvia due core, un relay locale e un coturn
  locale, esegue una chiamata e raccoglie i log.

File:

- `crates/fedi3_core/src/net_metrics.rs`: aggiungere contatori chiamata
  (`call_setup_ms`, `ice_path`, `relayed_calls`, `failed_calls`,
  `group_size`);
- `crates/fedi3_core/src/ap.rs`: esporre i nuovi campi in
  `/_fedi3/net/metrics`;
- `scripts/` (nuovo `scripts/call_baseline.sh`): harness locale;
- `docs/it/test_plan.md` e `docs/test_plan.md`: sezione chiamate con la
  matrice di §6.

Criteri di accettazione: esistono numeri di baseline versionati in
`docs/it/audit/` (nuovo rapporto) e ripetibili con lo script.

## 3. Fase 1 — Quick win (2 settimane)

### 3.1 TURN per utente con credenziali a scadenza (P0)

**Problema:** oggi il relay pubblica un solo `IceServer` con username e
credenziale statici condivisi (`crates/fedi3_relay/src/operations.rs:420-480`).
Chiunque abbia un token relay valido può usare il TURN; la revoca è impossibile
e il consumo è attribuibile solo per IP.

**Design:**

- nuovo env `FEDI3_RELAY_TURN_SECRET` (segreto condiviso con coturn,
  `static-auth-secret` + `use-auth-secret`);
- nuovo env `FEDI3_RELAY_TURN_TTL_SECS` (default 3600);
- l'endpoint `/_fedi3/relay/turn/:user` genera:
  `username = "<expiry_unix>:<user>"`,
  `credential = base64(HMAC-SHA1(secret, username))`;
- se `FEDI3_RELAY_TURN_SECRET` è assente, si continua a usare
  `FEDI3_RELAY_TURN_USERNAME/CREDENTIAL` (retrocompatibilità);
- rate limit dedicato `turn` per IP e per utente;
- header `Cache-Control: no-store` già presente, da mantenere;
- il client rinnova il pool all'inizio di ogni chiamata e non lo cachea oltre
  la scadenza.

**File:**

- `crates/fedi3_relay/src/operations.rs`: `build_turn_pool`,
  `turn_pool_from_env`, `turn_pool`;
- `crates/fedi3_relay/src/main.rs`: route, env, limiter;
- `.env.example`: nuove chiavi (`TURN_SECRET`, `FEDI3_RELAY_TURN_SECRET`,
  `FEDI3_RELAY_TURN_TTL_SECS`) e commento su coturn;
- `deploy/turn/docker-compose.yml`: quando `TURN_SECRET` è impostato il
  compose passa a `--use-auth-secret`/`--static-auth-secret`; altrimenti resta
  su `--lt-cred-mech --user`. coturn accetta un solo meccanismo alla volta,
  quindi gli account statici sono ignorati quando il segreto è attivo;
- `docs/deploy_relay.md` + `docs/it/deploy_relay.md`;
- `app/lib/services/relay_capabilities.dart`: parsing e refresh;
- `app/test/unit/call_ice_config_test.dart`: casi con credenziali temporanee;
- `scripts/relay_smoke_test.sh`: verifica della forma delle credenziali.

**Test:** unit Rust su HMAC e scadenza; integrazione con coturn reale; chiamata
forzata su TURN (UDP diretto bloccato) con verifica delle allocazioni nei log
coturn; credenziale scaduta rifiutata.

**Criteri di accettazione:** nessuna credenziale statica nei deployment nuovi;
una chiamata passa dal TURN con credenziale temporanea; il vecchio deployment
continua a funzionare senza modifiche.

**Stato (17 novembre 2026):** implementato nel relay e nel compose, test
unitari verdi; verifica con coturn reale eseguita (allocazioni e inoltro dati
funzionanti). Il test ha fatto emergere un difetto di coturn: con i socket di
relay legati a `0.0.0.0` e senza mappatura `external-ip` pubblico/privato il
server rifiuta i peer che stanno sul proprio IP pubblico, quindi due
allocazioni sullo stesso TURN non si parlano. Corretto nel compose e sul VPS.
Il client ora riprova il fetch del pool TURN (3 tentativi su errori transitori
e 5xx/429) e riusa un pool valido per 5 minuti. La chiamata reale PC↔Android
su reti diverse (fibra domestica e 4G) è passata dal TURN con allocazioni su
entrambi i lati e flusso RTP bidirezionale. In produzione relay e coturn sono
ora configurati con lo stesso segreto: il pool restituisce
`<scadenza>:<utente>` con HMAC-SHA1, coturn accetta solo queste credenziali e
una credenziale scaduta viene rifiutata ("Cannot complete Allocation"). Il
vecchio account statico è ignorato finché il segreto resta impostato.

**Ordine di rilascio:** coturn e relay passano insieme al meccanismo a
scadenza, perché coturn accetta un solo meccanismo. I client che leggono il
pool dal relay ricevono subito le credenziali temporanee; i client con un TURN
configurato a mano (`TURN_USER`/`TURN_PASS`) vanno aggiornati nello stesso
rilascio. Se non si può aggiornare tutto insieme, lasciare vuoto il segreto e
restare in modalità statica.

**Rischio e rollback:** configurazione coturn errata → il client ricade sulle
credenziali statiche esistenti; env rimovibili senza migrazione.

### 3.2 Screen sharing su Android (P0)

**Stato reale:** l'infrastruttura esiste già — `ScreenShareService.kt`,
`MainActivity.kt` (`startScreenShare`/`stopScreenShare`), manifest con
`FOREGROUND_SERVICE_MEDIA_PROJECTION` e servizio `mediaProjection`. Manca solo
l'esposizione del pulsante: oggi è nascosto su Android
(`app/lib/ui/screens/call_screen.dart:1151-1158`).

**Design:**

- mostrare il pulsante anche su Android;
- gestire l'annullamento della finestra di sistema (`getDisplayMedia` può
  restituire un errore): nessun crash, messaggio chiaro;
- mantenere l'audio di sistema come traccia separata se il plugin lo espone
  (AudioPlaybackCapture, API 29+, solo app che lo consentono); altrimenti il
  microfono resta l'unica sorgente e il limite va documentato;
- nessuna modifica al core.

**File:**

- `app/lib/ui/screens/call_screen.dart`: rimozione del gate di piattaforma;
- `app/lib/services/screen_share_service.dart`: gestione errori;
- `app/android/app/src/main/kotlin/org/fedi3/client/ScreenShareService.kt`:
  solo se emergono problemi di lifecycle;
- `app/test/widget/call_screen_test.dart`: pulsante visibile su Android;
- `docs/it/app_guide.md` e `docs/app_guide.md`: nota su screen share mobile.

**Stato (18 novembre 2026):** pulsante abilitato, servizio foreground fermato
a fine chiamata e alla dispose, test widget verdi; verifica su Xiaomi 2201123G
(Android 12/HyperOS) completata. Il primo test ha fatto emergere un crash:
su Android 14+ il servizio `mediaProjection` veniva avviato prima del consenso
e `startForeground` lanciava `SecurityException`. Correzione: fallback al tipo
`dataSync` finché l'app-op non esiste, retry verso `mediaProjection` e
dichiarazione di `CAPTURE_VIDEO_OUTPUT` (che su MIUI è `signature` e da sola
non basta). Con la correzione la condivisione parte, il peer riceve il video
dello schermo e il servizio viene fermato a fine chiamata.

**Test:** dispositivo reale Android 12, 13 e 14; chiamata 1:1 con video e
schermo; stop/start ripetuti; rotazione; chiamata interrotta mentre si
condivide.

**Criteri di accettazione:** condivisione avviabile e arrestabile da Android
senza crash; il peer riceve video dello schermo e audio del microfono; il
servizio foreground è visibile e si chiude a fine condivisione.

### 3.3 Segnalazione event-driven invece di polling 400 ms (P1 anticipato)

**Problema:** il client interroga i segnali ogni 400 ms
(`call_screen.dart:254`); il core emette già eventi SSE (`/_fedi3/stream`) per
la chat, quindi il polling è ridondante. Inoltre lo spool relay viene
interrogato ogni 3 s (`crates/fedi3_core/src/chat.rs:740`), che è il vero
pavimento di latenza per le chiamate via relay.

**Design:**

- la schermata chiamata si aggiorna sull'evento SSE `call` (già emesso da
  `chat.rs:874`) e su un fallback di 2 s solo durante squillo/setup;
- a chiamata connessa il fallback sale a 5 s;
- nessun cambiamento al protocollo.

**File:** `app/lib/ui/screens/call_screen.dart`,
`app/lib/services/incoming_call_notifications.dart` (verifica che l'evento
scatti subito), `app/test/widget/call_screen_test.dart`.

**Stato (18 novembre 2026):** il polling da 400 ms è sostituito dallo stream
SSE del core più un fallback di 2 s durante lo squillo e 5 s a chiamata
connessa; test widget dedicato verde. Verificato su PC e Android reali: il
prompt di chiamata in arrivo compare entro circa 2 s dall'invito, la chiamata
si connette e il flusso RTP è bidirezionale.

**Test:** misurare la latenza invito→squillo con relay e con P2P diretto;
verificare che un evento perso non blocchi la chiamata (fallback).

**Criteri di accettazione:** latenza di squillo non peggiore della baseline;
riduzione misurata dei wake-up; nessuna chiamata persa per evento mancato.

## 4. Fase 2 — Segnalazione diretta e presenza (5 settimane)

**Obiettivo:** il setup di una chiamata non dipende più dal relay quando i due
peer sono raggiungibili, e la presenza è risolvibile senza HTTP sull'origine.

**Stato al 18 novembre 2026:** il percorso diretto di invio esiste già
(`send_envelope_to_peer` tenta prima il P2P, con 300 ms di vantaggio, poi il
relay), ma il criterio "relay spento" non è ancora soddisfatto: fermando il
relay la chiamata termina subito e, dopo il riavvio, libp2p registra
`Failed to trigger bootstrap: No known peers`. La scoperta dei peer dipende
ancora dal bootstrap del relay; i record `PeerDiscoveryRecord` e
`DidDiscoveryRecord` con `kad_get_peer`/`kad_get_did` esistono già e ora sono firmati: ogni record
porta `expires_at_ms`, la chiave pubblica dell'account e una firma RSA-SHA256;
le letture rifiutano record manomessi, scaduti o con identità sbagliata (i
record v1 restano accettati come legacy). A bloccare il caso "relay spento"
resta il bootstrap della DHT privata: senza un bootstrap raggiungibile la
lettura non ha peer. I peer conosciuti e persistiti sono ora aggiunti come seed
della DHT, il nodo gira in modalità server Kademlia con i record conservati
localmente e il record personale viene ripubblicato dopo il primo bootstrap
riuscito. Verifica reale: entrambi i record firmati si risolvono dalla DHT
(record peer `v2` con scadenza, chiave pubblica e firma tramite
`/_fedi3/p2p/resolve`; record DID analogo). Il 404 precedente era un test sul
percorso non registrato `/_fedi3/p2p/resolve_peer`, non un bug del codice. Il test end-to-end con relay spento è stato eseguito tra PC e Android su reti
diverse: chat e chiamata **non** raggiungono il peer senza relay. Entrambi i peer
sono dietro NAT (l'Android su CGNAT 4G), l'unico percorso libp2p è il circuit del
relay e gli indirizzi diretti nel peer book sono privati o solo circuit. I
messaggi restano in coda locale e vengono consegnati appena il relay torna. Con
il relay, chat, chiamata audio, videochiamata e condivisione schermo Android
funzionano; l'ICE della chiamata ha selezionato un candidato relay TURN, quindi il
percorso media passa dal TURN e non è diretto. Una chiamata senza relay richiede
un percorso diretto: port forwarding su un lato, stessi peer sulla stessa LAN,
oppure coordinamento DCUtR con un relay disponibile.

### 4.1 Protocollo di segnalazione diretto

**Design:**

- nuovo protocollo libp2p request/response `/fedi3/call/1` nel behaviour
  (`crates/fedi3_core/src/p2p.rs`), messaggi firmati con la chiave chat
  dell'account e cifrati con l'envelope esistente;
- il core tenta prima il diretto, poi il relay (come per la chat), con
  timeout breve e fallback esplicito;
- i segnali restano salvati nella tabella locale, così l'interfaccia non
  cambia contratto;
- il relay non cambia: resta il fallback e lo store-and-forward.

**File:**

- `crates/fedi3_core/src/p2p.rs`: registrazione del protocollo e handler;
- `crates/fedi3_core/src/chat.rs`: route diretta per `op == "call"`;
- `crates/fedi3_core/src/crypto_envelope.rs`: riuso dell'envelope;
- `crates/fedi3_core/src/webrtc_p2p.rs`: valutare se il canale dati è un
  secondo percorso utile o va lasciato com'è (default off);
- test: `crates/fedi3_core/tests/p2p_chat.rs` esteso alle chiamate.

### 4.2 Presenza e record attore→peer

**Design:**

- record firmato `{actor, peer_id, addrs, issued_at, expires_at}` pubblicato
  sulla DHT privata `/fedi3/kad/1`, TTL breve (10 minuti) e ripubblicato;
- lookup all'avvio di una chiamata e alla risoluzione di un contatto;
- il record non contiene dati personali oltre a URL attore, peer ID e
  indirizzi, come i contatti PEX esistenti.

**File:** `crates/fedi3_core/src/p2p/discovery.rs`,
`crates/fedi3_core/src/p2p.rs`, `docs/it/p2p_network.md` e
`docs/p2p_network.md`.

**Criteri di accettazione:** con relay spento e peer online, una chiamata
1:1 parte e arriva a squillo entro il timeout; la percentuale di chiamate che
richiede il relay scende sotto il 10% in condizioni normali (misurata in F0).

**Rischi:** record scaduti o falsificati → firma e TTL verificati; nessuna
fiducia implicita negli indirizzi annunciati.

### 4.3 Stato e verifica (18 novembre 2026)

**Nota di progetto.** Il piano prevedeva un protocollo request/response separato
`/fedi3/call/1`. L'implementazione riusa l'envelope firmato della chat e il suo
percorso di consegna (`crates/fedi3_core/src/chat.rs`): un segnale di chiamata
(`op == "call"`) viene inviato prima come richiesta diretta libp2p, il relay è il
fallback dopo 300 ms di vantaggio e il mailbox store è il fallback di
durabilità. Il contratto con la UI non cambia. Un protocollo separato avrebbe
duplicato firma, cifratura e retry senza aggiungere raggiungibilità.

- consegna diretta: `send_envelope_to_peer` → `p2p_request` sulla connessione
  libp2p del peer;
- fallback relay: POST HTTP all'inbox del relay, invariato;
- presenza: `crates/fedi3_core/src/p2p/discovery.rs` pubblica e verifica un
  record firmato `{actor, peer_id, addrs, issued_at, expires_at}` con TTL breve;
- misura: `/_fedi3/net/metrics` riporta `chat.direct_total`, `chat.relay_total`
  e `chat.queued_total`; `/_fedi3/net/metrics.prom` esporta
  `fedi3_core_chat_direct_total`, `fedi3_core_chat_relay_total` e
  `fedi3_core_chat_queued_total`.

**Criterio di accettazione:** con il relay spento e il peer online, una chiamata
1:1 squilla e si connette entro il timeout, e la quota di envelope che richiede
il relay resta sotto il 10% in condizioni normali. Verifica del 18 novembre 2026,
PC (`e2epc`) ↔ Android (`redhunt07`, Xiaomi 2201123G, dispositivo `faac8ac`):

| Scenario | Esito |
| --- | --- |
| Container relay fermo, peer online sulla stessa LAN, chiamata audio dal PC | PASS: il telefono squilla, accetta e si connette; il PC riporta `RTCPeerConnectionStateConnected` con RTP in entrambe le direzioni; `chat.direct_total` passa da 2 a 31 mentre `chat.relay_total` resta a 1 |
| Container relay fermo, telefono su rete mobile (rete diversa) | limite documentato: senza un percorso libp2p diretto l'invito finisce nel mailbox (`chat.queued_total` cresce) e la chiamata non squilla entro il timeout; il relay resta il fallback per questo caso |
| Relay riavviato, peer di nuovo sulla LAN, seconda chiamata | PASS: squilla e si connette; `chat.direct_total` da 37 a 71 con `chat.relay_total` +1, cioè circa il 97% degli envelope consegnati senza relay |

**Conclusione:** il codice F2 chiude la dipendenza dal relay per il setup della
chiamata quando esiste un percorso libp2p diretto, e la metrica rende visibile
la quota residua invece di stimarla.

## 5. Fase 3 — Conference scalabile (8 settimane)

**Problema:** la mesh (`call_screen.dart:62, 432-530`) moltiplica upload ed
encoder per N-1. A 5 partecipanti sono ~2 Mbps in upload; a 8 circa 3,5 Mbps,
insostenibili su mobile.

**Decisione da prendere prima di iniziare (vedi §11):** il media di gruppo
deve restare E2E o può passare da un nodo di forwarding?

**Design proposto:**

- **Soglia**: mesh E2E fino a 4 partecipanti (default, nessun cambio).
- **Oltre la soglia**: conference con un nodo che fa forwarding RTP senza
  transcodifica (SFU-lite), implementato nel core Rust con il crate `webrtc`
  già presente:
  - una `RTCPeerConnection` per partecipante verso l'host;
  - `TrackRemote` → `TrackLocalStaticRTP` per inoltrare audio e video;
  - riscrittura SSRC/sequence number, gestione PLI/NACK, un solo flusso in
    upload per partecipante e N-1 in download;
  - nessun decode/encode: CPU e qualità migliori di un mixer.
- **Host**: il core del partecipante che avvia la conference, con elezione e
  fallback su un altro partecipante se l'host cade (segnale `conference_host`
  con generazione). In alternativa, host sul relay per conference pubbliche:
  da valutare in F3, non prima.
- **Segnali nuovi** (additivi): `conference_start`, `conference_join`,
  `conference_roster`, `conference_host`, `conference_end`.
- **E2E**: con SFU il media è decifrato e re-incifrato per tratta, quindi non
  è E2E. Va mostrato nell'interfaccia ("media instradato dall'host") e
  documentato. Se in futuro il plugin espone insertable streams/SFrame, si
  può ripristinare l'E2E senza cambiare l'architettura.

**File:**

- nuovo `crates/fedi3_core/src/sfu.rs` (o modulo `sfu/` con forwarding, RTP,
  RTCP);
- `crates/fedi3_core/src/p2p.rs`: segnali conference;
- `app/lib/ui/screens/call_screen.dart`: modalità conference, roster, badge
  E2E/non-E2E;
- `app/lib/services/call_media_policy.dart`: bitrate per singolo flusso in
  conference (non più per peer mesh);
- `app/lib/services/call_ice_config.dart`: ICE per l'host;
- test Rust con 4-8 peer in loopback; test widget per la soglia;
- `docs/it/media_codec.md` e `docs/media_codec.md`: policy conference.

**Criteri di accettazione:** conference a 6 partecipanti con 1 flusso in
upload per peer, frame drop < 5% su desktop, < 10% su mobile; host con CPU
sostenibile; caduta dell'host gestita con rielezione o chiusura pulita.

**Rischi:** complessità RTP/RTCP; per questo la fase è isolata dietro flag
`p2p.conference_enable` e la mesh resta il default.
### 5.1 Esiti dello spike (18 novembre 2026)

Il nucleo di forwarding è implementato in `crates/fedi3_core/src/sfu.rs` e
verificato con conference in loopback prima di qualsiasi lavoro sulla UI:

- una peer connection per partecipante, l'host è l'offerente;
- i pacchetti in arrivo da `TrackRemote` vengono copiati agli altri
  partecipanti tramite `TrackLocalStaticRTP`, ri-taggati per tratta con l'SSRC e
  il payload type negoziati per quella tratta (VP8 = 96, Opus = 111), mai
  decodificati né ricodificati;
- PLI ogni 2 s sulle sorgenti video, così chi entra dopo riceve un keyframe;
- vengono offerti solo VP8 e Opus, così ogni tratta usa un payload type
  controllato dall'host;
- chi entra dopo genera offerte di rinnegoziazione per i peer già nella stanza,
  restituite da `SfuHost::join`.

Misurato con `cargo test -p fedi3_core sfu -- --nocapture` (build debug, cinque
partecipanti in loopback, un flusso video):

| Test | Esito |
| --- | --- |
| `forwards_video_to_every_other_participant` | PASS: 3 partecipanti, 30 pacchetti da un peer, ciascuno degli altri due ne ha ricevuti tutti e 30 |
| `forwards_at_conference_scale` | PASS: 5 partecipanti, 1200 pacchetti inoltrati / 1,14 MiB in 930 ms (600 ms sono il pacing del mittente), CPU del processo 0,36 s, ogni ricevitore ha ricevuto 300 pacchetti, esattamente una copia per ricevitore |

Lo spike dimostra il percorso di forwarding e il suo costo; il lavoro F3 che
resta è l'integrazione: segnali `conference_*`, elezione dell'host, modalità
conference nella schermata chiamata con il badge "media instradati dall'host",
bitrate per flusso e test reale a 6 partecipanti.
### 5.2 Segnalazione conference e macchina a stati dell'host (18 novembre 2026)

`crates/fedi3_core/src/conference.rs` aggiunge il livello di segnalazione che
allo spike mancava:

- le azioni `conference_*` (`start`, `join`, `offer`, `answer`, `candidate`,
  `roster`, `host`, `end`) viaggiano nell'envelope firmato della chat già
  esistente (`op == "call"`), quindi nessun nuovo protocollo e nessun nuovo
  endpoint di polling per il client;
- l'account locale è host (esegue l'`SfuHost`, offre i media a ogni partecipante
  e rinnegozia quando qualcuno entra) oppure guest (inoltra all'host la risposta
  e i candidati del proprio client ed espone alla app l'offerta e i candidati
  dell'host);
- le copie self-sync dei propri segnali vengono ignorate, così un host non
  rielabora le proprie offerte;
- la funzione sta dietro `p2p.conference_enable` (default spento): con il flag
  spento `start` e `join` falliscono in modo pulito e la mesh E2E resta il
  default;
- la app locale pilota il proprio client tramite `GET /_fedi3/conference/state`,
  `GET /_fedi3/conference/poll`, `POST /_fedi3/conference/start`,
  `POST /_fedi3/conference/join`, `POST /_fedi3/conference/answer`,
  `POST /_fedi3/conference/candidate` e `POST /_fedi3/conference/leave` (tutti
  protetti dal token interno).

Verificato con un test in loopback (`cargo test -p fedi3_core conference`):
l'host parte, il guest entra attraverso i segnali reali, lo scambio
offerta/risposta/ICE passa dalla macchina a stati e 20 pacchetti video inviati
dal client dell'host vengono inoltrati al client del guest (PASS). Resta da
fare per F3: la modalità conference nella app Flutter (roster, badge "media
instradati dall'host", bitrate per flusso) e il test reale a 6 partecipanti su
PC e Android.
### 5.3 Integrazione nella app e verifica reale (18 novembre 2026)

Il client Flutter ora pilota la conference attraverso il core:

- `p2p.conference_enable` è esposto come impostazione ("Conferenze scalabili
  (SFU)") e inviato al core; il flag governa l'**hosting**: con il flag spento
  ogni chiamata di gruppo avviata su quel dispositivo resta la mesh E2E, quindi
  la mesh resta il default. L'ingresso in una stanza non è vincolato al flag,
  perché un guest deve solo accettare un invito e collegarsi all'SFU dell'host;
- `CoreApi` ha i metodi della conference (`startConference`, `joinConference`,
  `answerConference`, `addConferenceCandidate`, `pollConference`,
  `conferenceState`, `leaveConference`);
- la schermata chiamata ha una modalità conference: l'host avvia la stanza,
  applica l'offerta del core, risponde tramite il core e fa polling di roster e
  ICE; il guest entra quando la schermata thread mostra l'invito
  `conference_start`, applica l'offerta dell'host e risponde allo stesso modo;
  la griglia etichetta ogni riquadro inoltrato con il partecipante a cui
  appartiene (l'SFU nomina le tracce `<actor>-Video`/`-Audio`) e la barra mostra
  "Media instradati dall'host · non cifrati end-to-end".

Verifica reale sul PC (account `e2epc`, thread di gruppo con `redhunt07`, flag
attivo, build release):

| Controllo | Esito |
| --- | --- |
| Avvio di una videochiamata nel gruppo | PASS: il core riporta `role: host`, stanza attiva e i due partecipanti |
| Client host verso l'SFU | PASS: `connected: ["…/users/e2epc"]`, cioè il client Flutter/libwebrtc ha completato ICE e DTLS con l'SFU Rust |
| UI | PASS: titolo, "2 · 00:00", riquadro del roster per `redhunt07`, badge non-E2E e anteprima locale |
| Fine chiamata | PASS: la stanza diventa inattiva, nessun errore nel log della app |

### 5.4 Scala della conference ed elezione dell'host (18 novembre 2026)

- il test di forwarding a sei partecipanti è ora il caso di scala: 1500
  pacchetti (1,43 MiB) inoltrati a cinque ricevitori in 920 ms con 0,43 s di CPU
  del processo, esattamente una copia per ricevitore e **consegna al 100 %**
  (300/300 pacchetti per ogni ricevitore) in loopback;
- gli host si annunciano con un heartbeat `conference_host` (solo verso i
  partecipanti la cui peer connection è realmente connessa, così una conference
  inattiva non riempie il mailbox);
- un guest che non sente l'host da 15 s si promuove se è il partecipante più
  basso nel roster escluso l'host morto, incrementa la generazione, crea l'SFU e
  offre i media al proprio client; la app rileva il cambio di ruolo nel poll,
  chiude la connessione verso l'host morto e applica la nuova offerta.
  Verificato con un test Rust: il guest si annuncia con generazione 2, lo stato
  passa a `host` e viene prodotta un'offerta per il proprio client.

L'APK Android (`app-arm64-v8a-release.apk`) è ricompilato con questo codice
client ed è pronto da installare; il test reale del guest resta in attesa perché
il dispositivo di test era scollegato dall'USB durante la sessione.
### 5.5 Correzioni al client Android emerse dal test reale (19 novembre 2026)

Il test del percorso guest sul telefono ha fatto emergere due bug del client,
entrambi corretti:

- **Crash alla risposta.** L'SFU Rust serializza i candidati ICE come
  `RTCIceCandidateInit`, il cui modello serde è camelCase (`sdpMid`,
  `sdpMLineIndex`), mentre il client Flutter leggeva `sdp_mid` /
  `sdp_mline_index`. Ogni candidato arrivava quindi a libwebrtc con indice di
  m-line nullo e `nativeAddIceCandidate` abortiva il processo (SIGABRT in
  `libjingle_peerconnection_so.so`). Il client ora legge entrambe le grafie e
  scarta un candidato senza indice, e il core normalizza il JSON del candidato
  verso i nomi camelCase prima di deserializzarlo; un test unitario copre
  entrambe le grafie.
- **Promozione a conference sul chiamato.** Una chiamata di gruppo avviata da
  un dispositivo con il flag spento è una chiamata mesh, ma un chiamato con il
  flag attivo si promuoveva a conference. Ora la modalità conference è decisa
  solo dal chiamante: una chiamata in arrivo segue l'invito e il flag governa
  soltanto le chiamate avviate su quel dispositivo.

Dopo la correzione dei candidati, le successive chiamate accettate non hanno
riprodotto l'abort Android dei candidati. Vedere la verifica sui due dispositivi
qui sotto: questo non dimostra risolti tutti i problemi di risorse native.

### 5.6 Prima conference reale fra due dispositivi (19 novembre 2026)

La conference è stata poi eseguita davvero fra il PC (host) e il telefono
Android (guest) e il percorso media è stato verificato in entrambe le
direzioni: il telefono mostra la webcam del PC e il PC mostra la webcam del
telefono, con il badge "media instradati dall'host" su entrambi i client. Il
test ha fatto emergere altri cinque difetti, tutti corretti:

- **L'host non riceveva il media del nuovo partecipante.** L'SFU crea una
  gamba di forwarding dei track del guest su ogni partecipante esistente,
  incluso il client dell'host, e la segnala come offerta di rinegoziazione. Il
  client dell'host non può ricevere quell'offerta con l'envelope di chat che
  invia a se stesso, quindi l'offerta ora finisce nello stato del poll e il
  client dell'host la applica e risponde. Senza questa correzione l'host
  vedeva il riquadro del guest ma nessun video.
- **Etichette dei riquadri.** Lo stream instradato si chiama
  `conference-<actor>`; il plugin in ricezione può restituire un id di track
  opaco, quindi il client ora ricava il partecipante dallo stream id e i
  riquadri mostrano il nome dell'attore invece di `sfu-<uuid>`.
- **Condivisione schermo in conference.** L'upload della conference è un unico
  sender verso l'host; il track dello schermo ora sostituisce la webcam su quel
  sender e la webcam viene ripristinata alla fine della condivisione, così
  l'SFU dell'host instrada lo schermo come qualsiasi altro media. Prima la
  condivisione agiva solo sui sender della mesh e la conference continuava a
  inviare la webcam.
- **Messaggio di cambio fotocamera.** Il plugin Android restituisce `false`
  anche quando la fotocamera è stata cambiata davvero, quindi il client non
  segnala più un errore per un cambio riuscito; solo un'eccezione è trattata
  come errore.
- **Guest rimasto su una chiamata morta.** Quando l'host chiude la stanza, il
  poll del guest vede la stanza inattiva e ora chiude la schermata di chiamata
  invece di lasciare una chiamata congelata senza media.

Restano due limiti Linux, documentati in `docs/media_codec.md`: il portale può
chiedere due volte la sorgente (il plugin nativo apre due sessioni) e i frame
catturati sono neri su KDE Plasma Wayland (limite preesistente della
percorso di cattura, riprodotto anche con `GDK_BACKEND=x11`: quella variabile
non è una soluzione verificata). L'ispezione dei sorgenti ha identificato due
capturer nativi separati, uno per l'enumerazione e uno per la cattura reale,
non un portale per ogni traccia audio/video. Disabilitare l'audio di sistema
Linux non ha risolto il problema ed è stato annullato. I tocchi ripetuti sono
ora protetti separatamente.

Una sessione PC è inoltre terminata con `FD_SETSIZE` il 19 novembre alle 02:13.
La causa non è accertata: un'altra sessione ha misurato 186 descrittori prima
della chiamata, 222 durante e 186 dopo. Le peer connection conference sono ora
rilasciate in tutti i percorsi di chiusura, anche se close fallisce; è una
correzione di gestione risorse, non la prova di aver risolto l'abort. Il task
PLI periodico dell'SFU è ora gestito insieme al task di forwarding e annullato
all'uscita del partecipante, anche in presenza di callback concorrenti delle
tracce. Una regressione loopback verifica che entrambi siano terminati dopo
l'uscita. F3 resta aperta per la cattura Linux e le chiamate ripetute.

Il seguito nativo deve essere riproducibile: fissare il commit libwebrtc,
versionare patch e ricetta di build, e usare l'artefatto risultante senza
modificare la cache pub condivisa. Il disegno candidato è una lista sorgenti
schermo Wayland che non avvii un capturer di enumerazione, lasciando consenso
e selezione al capturer effettivo. La compatibilità della sorgente segnaposto
va ancora verificata nel backend PipeWire fissato: non è una soluzione già
implementata. L'accettazione richiede un solo dialogo a freddo, frame non neri
sul dispositivo remoto, annullamento/riprova, avvio/arresto ripetuti e una
regressione X11. La restituzione di una traccia video non prova la cattura.

## 6. Fase 4 — Continuità della chiamata (2 settimane)

**Problema:** oggi solo ICE restart, massimo 2 tentativi
(`call_screen.dart:103, 545-564`). Al cambio rete la chiamata cade.

**Design:**

- aggiungere `generation` monotona ai segnali di chiamata;
- al fallimento ICE, il client invia `renegotiate` con generazione superiore;
- il peer accetta solo generazioni più recenti, ignora le obsolete;
- finestra di recupero 20 s, poi chiusura pulita;
- interfaccia: stato "riconnessione" con countdown, non errore immediato.

**File:** `crates/fedi3_core/src/chat.rs` (validazione generazione),
`app/lib/ui/screens/call_screen.dart` (stato e timer),
`app/test/widget/call_screen_test.dart`.

**Test reale:** cambio Wi-Fi↔LTE durante chiamata; cambio IP pubblico; perdita
temporanea di rete di 10 s e ritorno.

**Criteri di accettazione:** chiamata mantenuta in ≥80% dei cambi rete nella
matrice di test; nessuna chiamata "zombie" dopo la finestra di 20 s.

## 7. Fase 5 — Revoca device (3 settimane)

**Problema:** l'identità multi-dispositivo è solida, ma non c'è revoca formale.

**Design:**

- tabella `devices` con certificato del device e stato;
- record di revoca firmato dalla chiave dell'account, distribuito via spool e
  DHT;
- i device rifiutano messaggi firmati da device revocati;
- interfaccia: elenco device, revoca con conferma.

**File:** `crates/fedi3_core/src/social_db.rs`,
`crates/fedi3_core/src/device_sync.rs`,
`crates/fedi3_core/src/chat.rs`, `app/lib/ui/screens/` (sezione sicurezza),
`docs/it/multi_device_sync.md` e `docs/multi_device_sync.md`.

**Criteri di accettazione:** un device revocato non riceve né invia messaggi
né partecipa a chiamate; la revoca è propagata agli altri device entro un
ciclo di sincronizzazione.

## 8. Fase 6 — Gate sul sidecar (2 settimane, solo decisione)

Non si implementa nulla: si decide con i numeri di F0-F4 se serve un motore
media esterno per conference molto grandi (>16 partecipanti) o per
registrazione/multistream. Se i numeri di F3 sono sufficienti, il gate chiude
senza sidecar e il piano termina.

## 9. Compatibilità e rollout

| Componente | Vecchio client | Nuovo client | Note |
| --- | --- | --- | --- |
| Relay senza nuove env | funziona | funziona | TURN statico invariato |
| Relay con `TURN_SECRET` | funziona (credenziali temporanee accettate da coturn) | funziona | coturn passa a `use-auth-secret`: gli account statici `--user` sono ignorati |
| Core con segnalazione diretta | funziona via relay | funziona | il diretto è un'ottimizzazione, non un requisito |
| Conference SFU | mesh, ignora i nuovi segnali | conference | i segnali nuovi sono additivi |
| Handover | ICE restart come oggi | handover | generazione ignorata dai vecchi |

Regole di rilascio: una fase per release, feature flag spenta di default dove
il comportamento cambia (conference, handover), note di rilascio EN/IT e
CHANGELOG. Nessun nome della suite di riferimento nei messaggi di commit.

## 10. Piano di test e verifica reale

### 10.1 Matrice di rete

| Scenario | Atteso |
| --- | --- |
| LAN | chiamata diretta, ICE host |
| NAT domestico | diretta o srflx |
| CGNAT mobile | TURN con credenziali temporanee |
| VPN | TURN TCP |
| UDP bloccato | TURN TCP, nessun crash |
| IPv6-only | diretta IPv6 |
| Cambio Wi-Fi↔LTE | handover entro 20 s |
| Relay spento, peer online | chiamata diretta (F2) |
| Relay spento, peer offline | messaggio in spool, chiamata al ritorno online |

### 10.2 Dispositivi

Android 12/13/14 (screen share, chiamata, conference), iOS (chiamata,
conference), Linux desktop (screen share X11 e Wayland, conference), Windows
(chiamata, screen share), due desktop in LAN.

### 10.3 Comandi e harness

```bash
cargo test -p fedi3_core --lib p2p
cargo test -p fedi3_core --test p2p_chat
cargo test -p fedi3_relay --lib turn
cd app && flutter test test/unit/call_ice_config_test.dart
cd app && flutter test test/widget/call_screen_test.dart
scripts/relay_smoke_test.sh https://relay.example.com "$ADMIN_TOKEN"
scripts/call_baseline.sh   # nuovo harness F0
```

### 10.4 Evidenze richieste per ogni fase

Log del relay e di coturn, metriche `/_fedi3/net/metrics`, screenshot del
client, registrazione di una chiamata reale, tabella PASS/FAIL/NON ESEGUITO.
Nessuna fase si chiude con soli unit test.

## 11. Decisioni

### 11.1 Registrate il 17 novembre 2026

- **E2E di gruppo:** mesh E2E fino a 4 partecipanti; oltre 4 si usa l'SFU con
  avviso esplicito nell'interfaccia che il media è instradato da un nodo.
- **Partenza:** F1, quindi TURN per utente (3.1) e screen sharing Android
  (3.2) prima di tutto il resto.

### 11.2 Ancora aperte prima di F3

1. **E2E di gruppo**: accettare che oltre 4 partecipanti il media passi da un
   nodo di forwarding (non E2E, dichiarato) o limitare la mesh a 4 e rinviare
   la conference?
2. **Host della conference**: partecipante (decentralizzato, nessuna nuova
   infrastruttura) o relay (affidabile, richiede una porta UDP in più)?
3. **TURN**: si può aggiornare coturn con `use-auth-secret` sui server
   esistenti senza interrompere le chiamate in corso?
4. **Screen share Android**: abilitare per tutte le versioni supportate o solo
   API 29+ per l'audio di sistema?
5. **Revoca device**: serve subito o può attendere dopo F4?

Le risposte cambiano solo F3 e l'ordine di F5, non F1 e F2. Le decisioni
registrate sopra chiudono i punti 1 e 2 di questo elenco.

## 12. Definition of Done

Una fase è conclusa quando:

- il comportamento è implementato dietro flag e documentato EN/IT;
- i test unitari e di integrazione passano, senza test disabilitati;
- la verifica reale di §10 è registrata con evidenze;
- nessuna regressione su chiamate 1:1, chat, federazione e relay;
- le metriche di F0 mostrano il miglioramento atteso o lo scostamento è
  spiegato;
- nessuna occorrenza del nome della suite di riferimento in codice, doc,
  commit o changelog;
- il diff è revisionato da una seconda persona e il rollback è documentato.

## 13. Cosa non facciamo in questo piano

- Non sostituiamo il core con il daemon della suite di riferimento.
- Non migriamo la chat a Git: lo spool relay resta.
- Non adottiamo SIP come segnalazione interna.
- Non dipendiamo dal name server o dalla blockchain altrui.
- Non aggiungiamo un media server esterno: l'SFU, se serve, è nel core Rust.

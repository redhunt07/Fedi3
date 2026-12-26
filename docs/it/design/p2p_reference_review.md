# Revisione dello stack P2P: chiamate, videochiamate, condivisione schermo e chat

**Stato:** analisi architetturale, novembre 2026. Nessuna modifica al codice.
**Ambito:** core Rust, relay, client Flutter, infrastruttura TURN; confronto con una
suite P2P open source multi-piattaforma usata come riferimento.

**Aggiornamento 17 novembre 2026:** il piano di implementazione è approvato e la
fase F1 è in corso. Le credenziali TURN statiche condivise sono già sostituite
da credenziali per utente a scadenza e lo screen sharing Android è abilitato;
la verifica su dispositivi reali resta da fare. Il resto del documento resta lo
snapshot dell'analisi.

## 0. Premessa e metodo

La richiesta era capire se conviene adottare un'altra pila per chiamate,
videochiamate, condivisione schermo e chat, e in quali condizioni.

Metodo:

1. lettura del codice Fedi3 (core, relay, client) con riferimenti file:riga;
2. lettura della documentazione tecnica e del codice della suite di riferimento
   (daemon, segnalazione, conference, swarm, naming, client);
3. confronto per sottosistema, non per slogan.

Per non legare il progetto a un nome altrui, nel testo la suite è chiamata
**«suite di riferimento»**; gli URL restano solo nella sezione Fonti, perché
sono l'unico modo per verificare le affermazioni.

Cosa **non** è stato verificato qui: latenza end-to-end reale, consumo batteria
su dispositivi, qualità percepita in reti difficili. Nessuna delle due parti
pubblica benchmark indipendenti; le cifre citate sono dichiarazioni o misure
interne.

## 1. Verdetto in breve

- **Non conviene sostituire il core con la suite di riferimento.** Non è una
  libreria di chiamate: è una piattaforma completa con identità propria,
  chat modellata come repository Git e segnalazione SIP. Adottarla in blocco
  significa perdere la federazione ActivityPub (Mastodon/Misskey), il relay
  come trasporto sostituibile e il modello di identità già distribuito.
- **Conviene adottarne l'architettura** nei punti in cui siamo più deboli:
  conference con mixer invece di mesh, segnalazione diretta su P2P invece di
  polling sul relay, continuità della chiamata al cambio rete, condivisione
  schermo su Android, credenziali TURN per utente.
- **Sul media 1:1 la nostra pila è più solida della loro**, non meno: usiamo
  WebRTC standard (libwebrtc) con codec hardware, echo cancellation e
  interoperabilità browser. La loro è un motore nativo custom sopra FFmpeg e
  pjproject, potente ma più costoso da mantenere.
- **La loro pila è più solida su group call e continuità di rete**, non su
  qualità 1:1 o crittografia dei messaggi: la nostra chat è post-quantum
  (Kyber768), la loro è RSA con PFS solo sul trasporto.
- **"Quando è facile":** è facile se la si tratta come riferimento
  architetturale (settimane, nessun rischio identità). È difficile se la si
  vuole come dipendenza al posto del core (mesi, doppia identità o perdita
  della federazione).

## 2. Stato attuale Fedi3 (con evidenze)

### 2.1 Segnalazione delle chiamate

Le chiamate non hanno un canale di segnalazione dedicato: usano la chat.

- `crates/fedi3_core/src/chat.rs:409-431` tratta `op == "call"` e salva
  inviti, offerte, risposte e candidate ICE nella tabella dei segnali di
  chiamata, con scadenza 60 s per gli inviti e 600 s per il resto.
- La consegna segue `first_chat_route` (`chat.rs:618`): prima P2P diretto
  (`p2p_request`, `chat.rs:578`), poi HTTP verso il relay, con mailbox come
  fallback di durabilità (`chat.rs:608`).
- L'envelope è cifrato e firmato: KEM `kyber768` + AEAD, firma RSA
  dell'attore (`crates/fedi3_relay/src/main.rs:4110`, schema in
  `crates/fedi3_protocol/src/chat.rs:1-20`). Il relay vede thread, mittente,
  timestamp e dimensioni, non il contenuto.
- Il client interroga i segnali ogni **400 ms**
  (`app/lib/ui/screens/call_screen.dart:254`), ritrasmette invito/accept ogni
  3 s fino a 20 volte (`call_screen.dart:271-300`) e usa un watchdog di 25 s
  con al massimo 2 riavvii ICE (`call_screen.dart:103, 545-564`).
- Le notifiche di chiamata in background pollano ogni 5 s
  (`app/lib/services/incoming_call_notifications.dart:30-35`).

Conseguenza: la chiamata dipende dalla raggiungibilità del relay o da una
connessione P2P già aperta; il ritardo di setup include un ciclo di polling.

### 2.2 Media

- Media gestito in Dart con `flutter_webrtc` (`app/pubspec.yaml:26`), quindi
  libwebrtc di piattaforma: DTLS-SRTP, echo cancellation, codec hardware,
  simulcast disponibile ma non sfruttato.
- Policy in `app/lib/services/call_media_policy.dart`: Opus 48 kHz mono con
  FEC, 32 kbps in 1:1, 24 kbps per peer in gruppo; video 720p30 a 1,5 Mbps in
  1:1, 500 kbps e downscale 1,5× per peer in gruppo; screen share 2,5 Mbps.
- ICE: STUN pubblici Cloudflare/Google più TURN derivato dal relay
  (`app/lib/services/call_ice_config.dart:6-20`); il relay pubblica un pool
  TURN con **credenziali statiche condivise** da variabili d'ambiente
  (`crates/fedi3_relay/src/operations.rs:420-480`).
- Il trasporto WebRTC del core (`crates/fedi3_core/src/webrtc_p2p.rs`) è un
  canale dati per richieste HTTP tra core, non per il media delle chiamate;
  è disattivato per default (`crates/fedi3_core/src/p2p.rs:161-162`).

### 2.3 Chiamate di gruppo

- Mesh esplicita: una `RTCPeerConnection` per partecipante
  (`call_screen.dart:62, 432-530`), roster scambiato via segnali
  (`call_screen.dart:370-390`).
- Con N partecipanti ogni client codifica e invia N-1 flussi video e N-1
  flussi audio: a 5 partecipanti sono ~2 Mbps in upload e 4 encoder video; a
  8 partecipanti ~3,5 Mbps in upload e 7 encoder. Su mobile è il limite
  pratico, non la banda del server.
- Non esiste un mixer né un SFU: non c'è un flusso aggregato da ricevere.

### 2.4 Condivisione schermo

- `getDisplayMedia` con video e audio, sostituzione della traccia camera e
  aggiunta di una traccia audio separata per non spegnere il microfono
  (`call_screen.dart:837-900`).
- È desktop-only per scelta: il pulsante è nascosto su Android
  (`call_screen.dart:1151-1158`), anche se il servizio foreground per
  MediaProjection esiste già (`app/lib/services/screen_share_service.dart`).
- iOS/Windows usano il plugin di piattaforma; il cambio audio di sistema è
  gestito dall'app, non dal core.

### 2.5 Chat

- DM e gruppi su SQLite locale, thread con ruoli, pin, modifiche, reazioni.
- Consegna P2P o relay, spool cifrato lato relay, self-sync multi-dispositivo
  (`chat.rs:662-723`), cifratura post-quantum per account.
- È il punto più solido del progetto rispetto alla suite di riferimento:
  modello semplice, cifratura più moderna, relay come deposito per chi è
  offline.

### 2.6 Identità, discovery e P2P

- Identità ActivityPub con chiave RSA, anchor statico opzionale, identità chat
  separata, sincronizzazione multi-dispositivo
  (`docs/decentralization.md`, `docs/multi_device_sync.md`).
- P2P libp2p completo: Noise, Yamux, QUIC/TCP/WebSocket, Kademlia privata
  `/fedi3/kad/1`, provider record sul DHT IPFS pubblico, gossipsub, DCUtR,
  circuit relay v2, AutoNAT, mDNS, PEX con contatti firmati
  (`crates/fedi3_core/src/p2p.rs:20-30, 100-190`,
  `crates/fedi3_core/src/p2p/discovery.rs:1-60`).
- La risoluzione di un account resta HTTP sull'origine o sul relay: il DHT
  serve a incontrarsi, non a risolvere un nome (`docs/p2p_network.md:110-120`).

### 2.7 Limiti strutturali

| Limite | Evidenza | Effetto |
| --- | --- | --- |
| Mesh di gruppo | `call_screen.dart:62, 432-530` | upload ed encoder crescono con N; oltre 5-6 partecipanti diventa fragile su mobile |
| Segnalazione via chat + polling 400 ms | `call_screen.dart:254` | setup dipendente dal relay; ritardo e wake-up frequenti |
| TURN con credenziali statiche condivise | `operations.rs:450-480` | chiunque abbia il token relay può usare il TURN; revoca difficile |
| Screen share assente su Android | `call_screen.dart:1151` | parità funzionale incompleta rispetto ai concorrenti |
| Nessuna continuità di chiamata al cambio rete | solo ICE restart, `call_screen.dart:561-602` | chiamata persa su cambio Wi-Fi↔LTE o IP pubblico |
| Media fuori dal core | `flutter_webrtc` in Dart | meno controllo su simulcast/SVC, mixer, registrazione lato core |

## 3. La suite di riferimento

### 3.1 Architettura

- Daemon C++20 (~188k righe senza dipendenze di terze parti) con libreria
  client, binding D-Bus, JNI per Android e SWIG/N-API per Node. UI separate.
- Segnalazione SIP (RFC 3261) su pjproject, con patch non upstream per ICE su
  TCP; il canale di controllo è un socket ICE incapsulato in TLS 1.3 o DTLS,
  su cui viaggiano INVITE, messaggi e vCard.
- DHT Kademlia pubblica (OpenDHT) per presenza e distribuzione; ogni account
  esegue un nodo. Bootstrap di default gestito dal manutentore.
- Naming: lookup HTTP REST su name server, registrazione su blockchain
  Ethereum; dichiarato **sperimentale**.
- NAT: ICE host/srflx/relay, TCP preferito e UDP fallback, UPnP, NAT-PMP,
  TURN configurabile (default del manutentore). Media **solo UDP**: con UDP
  bloccato o dietro Tor le chiamate non passano.
- Crittografia: catena di certificati CA/account/device, RSA, revoca via CRL,
  TLS 1.3 sul controllo, SRTP con HMAC-SHA1 sul media. PFS dichiarata solo
  sul trasporto, non sull'archivio.

### 3.2 Chiamate, conference, schermo

- Media: motore proprio sopra FFmpeg (H.264/VP8/VP9/Opus/Speex/G.722),
  mixer video e audio, congestion control e jitter buffer interni, encoding
  hardware, AEC via webrtc-audio-processing.
- Conference: **mixing sull'host**, non SFU. Un partecipante mixa audio e
  video, gli altri hanno relazioni 1:1 verso l'host; layout GRID /
  ONE_BIG_WITH_SMALL / ONE_BIG, mute gerarchico, raise hand, moderatori.
  Limite dichiarato: ~25 partecipanti video consigliati, ~2 Mbps per peer.
  L'host è single point of failure e collo di bottiglia.
- Screen sharing: desktop X11/Wayland e Android; window sharing solo X11;
  niente su iOS e web.
- Continuità: handover esplicito con generazioni monotone e probe numerate,
  recupero entro 20 s al cambio di rete; è la funzione che a noi manca.

### 3.3 Chat

- Ogni conversazione è un repository Git replicato: commit firmati,
  `/admins`, `/members`, `/devices`, `/invited`, `/banned`, `/CRLs`; quattro
  modalità (1:1, admin-only, inviti, pubblica).
- Storia sincronizzata tra device via canale P2P dedicato; instradamento dei
  nuovi commit su una routing table dedicata con nodi mobili via push.
- Conseguenze: robustezza offline e non ripudio molto forti, ma **la storia
  non è cancellabile** e chi è offline recupera solo se un altro device o un
  conoscente è online (non c'è store-and-forward centrale).
- Allegati via `data-transfer` con hash, download on-demand da qualunque peer
  che possiede il file.

### 3.4 Client, licenza, maturità

- Desktop Qt/QML molto completo, Android Kotlin/JNI con screen sharing, iOS
  Swift senza screen sharing, web **sperimentale e solo chat** (il core gira
  lato server come addon nativo, il browser è UI su WebSocket).
- Licenza GPLv3+ per daemon e client, AGPL per il pacchetto web. Copyleft
  forte; il branding è sostituibile ma i marchi restano del manutentore.
- Progetto maturo e attivo (oltre 20 anni di storia), code review su Gerrit,
  test, build riproducibili. Debito tecnico dichiarato: RSA al posto di ECC,
  residui SHA-1, nessun ratchet per messaggio, sezioni di documentazione
  marcate incomplete.

## 4. Confronto per sottosistema

| Sottosistema | Fedi3 oggi | Suite di riferimento | Chi è più solido |
| --- | --- | --- | --- |
| Segnalazione 1:1 | envelope chat PQ + P2P/relay | SIP su TLS/DTLS sopra ICE | pari; noi più semplice da integrare, loro più standard e con handover |
| Media 1:1 | libwebrtc, codec hardware, AEC | motore custom FFmpeg/pjproject | **noi** per qualità, hardware e interoperabilità; loro per controllo |
| Chiamate di gruppo | mesh N-1 flussi | mixer sull'host | **loro** per scala e upload; noi per E2E reale e semplicità |
| Continuità chiamata | ICE restart, max 2 tentativi | handover con generazioni, 20 s | **loro** |
| Screen sharing | desktop, audio separato | desktop + Android | **loro** per copertura; noi per semplicità |
| Chat E2E | Kyber768 + AEAD + firma RSA | TLS 1.3 sul trasporto, RSA, no ratchet | **noi** per crittografia |
| Chat offline | relay spool cifrato | serve un altro device online | **noi** per il caso "destinatario offline" |
| Gruppi | SQLite + thread | Git DAG replicato | **loro** per merge offline e non ripudio; noi per cancellazione e semplicità |
| Identità/naming | ActivityPub + anchor + DHT | fingerprint + name server + blockchain | **noi** per federazione; loro per indipendenza dal relay |
| Discovery | libp2p DHT, PEX, mDNS | OpenDHT, DHT proxy | pari; loro più rodati su mobile |
| NAT/TURN | STUN pubblici + TURN relay statiche | ICE TCP/UDP, UPnP/NAT-PMP, TURN proprio | **loro** per copertura NAT; noi per integrazione col relay |
| Multi-dispositivo | identità chat + self-sync | certificati device + CRL | pari; loro hanno revoca formale |
| Piattaforme | Flutter (Android/iOS/desktop) | Qt, Kotlin, Swift, web sperimentale | pari; noi una sola codebase UI |
| Licenza | AGPL-3.0 | GPLv3/AGPL | compatibili |
| Manutenzione | Rust/Flutter moderni | C++20 + Qt + patch pjproject | **noi** per costo di manutenzione |

## 5. Pro e contro dell'adozione

### 5.1 Pro

- Conference che scala senza esplosione di upload: un flusso per peer invece
  di N-1.
- Continuità di chiamata al cambio rete, con semantics esplicite.
- Screen sharing su Android già maturo.
- Motore media nativo con controllo totale su mixer, registrazione,
  multistream, codec e AEC.
- Chat offline-first con merge e non ripudio (Git DAG).
- Revoca device formale (CRL).
- Interoperabilità SIP con Asterisk e provider SIP.
- Branding sostituibile: adatto a un'adozione "anonima".

### 5.2 Contro

- Non è una libreria: è una piattaforma con identità, chat e segnalazione
  propri. Integrarla significa o sostituire il core o tenere due sistemi.
- Nessuna federazione ActivityPub: si perde l'interoperabilità con
  Mastodon/Misskey, che è un obiettivo dichiarato del progetto.
- Chat come Git: potente ma complessa, storia non cancellabile, niente
  store-and-forward centrale.
- Crittografia più datata: RSA, SRTP HMAC-SHA1, nessun ratchet per messaggio.
- Media solo UDP: niente chiamate dietro Tor o reti che bloccano UDP.
- Conference host-centrica: l'host è single point of failure e paga CPU e
  banda; il mixer decifra il media, quindi il group call non è E2E puro.
- Stack C++20/Qt/pjproject con patch non upstream: competenze e manutenzione
  più costose del nostro Rust/Flutter.
- Dipendenza da infrastruttura del manutentore per default (bootstrap, TURN,
  name server, push): sostituibile, non out-of-the-box.
- Client web sperimentale e senza chiamate: non copre il caso browser.
- Licenza GPLv3: compatibile con la nostra AGPL, ma se si copia codice gli
  header di copyright restano e il nome compare nei sorgenti.

### 5.3 Tre opzioni di adozione

**Opzione A — sostituire il core con il daemon della suite.**
Gudagni media, conference, handover, chat swarm. Perdi federazione AP, relay
mesh, identità attuale, cifratura PQ, spool. Costo: riscrivere FFI e binding,
due modelli di identità da mappare, packaging C++ su cinque piattaforme.
Stima: 6-12 mesi. **Sconsigliata ora.**

**Opzione B — sidecar: il daemon solo per le chiamate.**
Tieni core e app, aggiungi il daemon come motore media. Gudagni conference e
screen share Android subito. Costo: due identità (attore AP vs fingerprint),
due stack NAT/ICE, bridge di segnalazione, binario e dipendenze in più,
debug su due processi. Stima: 3-6 mesi. **Ragionevole solo se le chiamate
diventano la priorità di prodotto.**

**Opzione C — adottare l'architettura, non la dipendenza.**
Reimplementiamo i meccanismi che ci mancano sulla nostra pila. Nessun rischio
identità, nessuna perdita di federazione, nessun codice GPL da attribuire.
Stima: 2-4 mesi per il set prioritario. **Raccomandata.**

## 6. Quando è facile implementarlo al posto dell'attuale modello

La domanda "quando è facile" ha tre risposte diverse a seconda di cosa si
intende per "implementarlo".

### 6.1 Facile (giorni) — meccanismi isolati

- **Credenziali TURN per utente e a scadenza** (coturn REST/HMAC) al posto
  delle credenziali statiche condivise: relay + client, 2-4 giorni. Elimina
  l'abuso del TURN e la revoca impossibile.
- **Screen sharing su Android**: il servizio foreground esiste già
  (`screen_share_service.dart`); basta esporre il pulsante e gestire
  MediaProjection, 3-5 giorni più test su device reali.
- **Taratura di ICE/handover**: watchdog, numero di restart, timeout e
  priorità TCP/UDP, 1-2 settimane. Non è il handover completo, ma riduce le
  chiamate perse.
- **Policy media**: simulcast/SVC e adattamento per rete mobile, 1 settimana.

### 6.2 Medio (settimane) — componenti architetturali

- **Conference con mixer** al posto della mesh: un partecipante (o il relay)
  mixa, gli altri ricevono un flusso aggregato. Con SFrame o insertable
  streams si può mantenere l'E2E sul gruppo. 6-8 settimane; è il guadagno
  funzionale più grande.
- **Presenza e segnalazione diretta su libp2p**: stream dedicato tra core,
  niente polling 400 ms, niente dipendenza dal relay per il setup. 3-4
  settimane.
- **Record DHT attore→peer firmato**: prima connessione senza relay.
  2-3 settimane.
- **Semantics di handover** (generazioni, probe, timeout 20 s) sopra il
  nostro ICE restart. 1-2 settimane.
- **Revoca device** in stile CRL sul modello multi-dispositivo attuale.
  2-3 settimane.

### 6.3 Difficile (mesi) — sostituzione o sidecar

Diventa facile solo se si verificano tutte queste condizioni:

1. le chiamate di gruppo e la conference diventano il centro del prodotto,
   non un accessorio;
2. la federazione ActivityPub è considerata secondaria o sacrificabile;
3. il team accetta di mantenere C++20, Qt, pjproject con patch non upstream;
4. si accetta di perdere la cifratura post-quantum della chat e lo spool
   centrale per i destinatari offline;
5. si è disposti a gestire due identità durante la transizione.

Se anche una sola condizione manca, l'Opzione C resta migliore.

## 7. Raccomandazione operativa

Priorità, con impatto e rischio:

| Priorità | Intervento | Impatto | Rischio | Stima |
| --- | --- | --- | --- | --- |
| P0 | TURN per utente con credenziali a scadenza | sicurezza e affidabilità chiamate | basso | 2-4 giorni |
| P0 | Screen sharing Android | parità funzionale | basso | 3-5 giorni |
| P1 | Conference con mixer (+ SFrame per E2E) | scala group call | medio | 6-8 settimane |
| P1 | Presenza e segnalazione su libp2p | latenza e indipendenza relay | medio | 3-4 settimane |
| P1 | Handover di chiamata | continuità su cambio rete | medio | 1-2 settimane |
| P2 | Record DHT attore→peer firmato | prima connessione senza relay | medio | 2-3 settimane |
| P2 | Revoca device | sicurezza multi-dispositivo | basso | 2-3 settimane |
| P3 | Valutare sidecar per conference avanzata | qualità conference | alto | 3-6 mesi |

Cosa **non** fare adesso: sostituire il core, migrare la chat a Git, adottare
SIP come segnalazione interna, dipendere dal name server o dalla blockchain
altrui.

## 8. Rischi e cose da non copiare

- **Non copiare il modello Git per la chat** senza un motivo forte: il nostro
  spool relay risolve il caso "destinatario offline" che loro non risolvono,
  e la cancellazione della storia è un requisito reale.
- **Non adottare SIP come segnalazione interna**: aggiunge uno stack e una
  terminologia che non ci servono, tranne se vogliamo interoperare con
  provider SIP.
- **Non adottare il media solo UDP**: è un limite che noi non abbiamo, perché
  libwebrtc supporta anche TCP e relay.
- **Non vendere la conference come E2E** se si mixa sull'host: il mixer vede
  il media. Va dichiarato, oppure compensato con SFrame.
- **Attenzione all'anonimato e alla licenza**: se copiamo file GPLv3, gli
  header di copyright restano e il nome del progetto compare nei sorgenti.
  Se reimplementiamo i meccanismi (Opzione C), nessun nome compare: è la via
  più coerente con la richiesta di anonimato.
- **Attenzione ai marchi**: la licenza copre il codice, non il nome e il
  logo; vanno rimossi o attribuiti, non ereditati.

## 9. Fonti

Documentazione e codice della suite di riferimento (gli URL contengono il
nome del progetto, il testo no):

- Architettura delle chiamate: `docs.jami.net/developer/jami-concepts/calls.html`
- Conference: `docs.jami.net/developer/jami-concepts/conference-protocol.html`
- Chiamate nei gruppi: `docs.jami.net/developer/jami-concepts/calls-in-swarm.html`
- Swarm (chat): `docs.jami.net/developer/jami-concepts/swarm.html`
- Routing table: `docs.jami.net/developer/jami-concepts/drt.html`
- Naming: `docs.jami.net/developer/jami-concepts/name-server-protocol.html`
- Rete distribuita: `docs.jami.net/user/jami-distributed-network.html`
- Funzionalità per client: `docs.jami.net/user/all-features-by-client.html`
- TURN: `docs.jami.net/developer/going-further/setting-up-your-own-turn-server.html`
- Daemon: `github.com/savoirfairelinux/jami-daemon` (README, BUILD.md)
- Client desktop: `github.com/savoirfairelinux/jami-client-qt`
- Licenza: GPLv3+ (daemon e client), AGPL per il pacchetto web

Codice Fedi3 citato: `crates/fedi3_core/src/chat.rs`,
`crates/fedi3_core/src/p2p.rs`, `crates/fedi3_core/src/webrtc_p2p.rs`,
`crates/fedi3_relay/src/main.rs`, `crates/fedi3_relay/src/operations.rs`,
`app/lib/ui/screens/call_screen.dart`,
`app/lib/services/call_media_policy.dart`,
`app/lib/services/call_ice_config.dart`,
`app/lib/services/incoming_call_notifications.dart`,
`app/lib/services/screen_share_service.dart`, `docs/p2p_network.md`,
`docs/decentralization.md`.

# Verifica release Fedi3 0.12.8 — 2026-12-21

## Pubblicazione e pacchetti

La [0.12.8 stabile/latest](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.8)
è pubblicata dal 21 dicembre 2026, 00:05:10Z, dal commit
`bb55b4964ca0e73d0b4c85df9fb5ca38d18a8e67`.
Versione Flutter 0.12.8+6043, Android arm64 8043 e x86_64 10043.
Tutti i 14 job della [pipeline](https://github.com/redhunt07/Fedi3/actions/runs/50694165866)
sono PASS, compreso avvio AppImage Ubuntu 22.04 e 24.04. Android ha richiesto
un retry per HTTP 429 di Maven Central, poi riuscito. La precedente pipeline
è stata annullata prima della pubblicazione per correggere gli asset nativi.
Scaricati i pacchetti effettivi e verificati tutti e cinque i checksum SHA256.
ZIP Windows completo di UI, core e cnativeapi; core presente nei due APK per
le rispettive architetture. Tag e asset pubblicati non sono stati sovrascritti.

## Ripristino desktop

CMake controllava la presenza degli asset nativi prima che flutter_assemble li
producesse: mancava libcnativeapi.so/cnativeapi.dll. L’installazione è ora
incondizionata, come nel template Flutter, con controllo nel packaging.
Il primo Flatpak locale era incompleto; un successivo pacchetto ha avuto un
crash nella dipendenza media LuaJIT. Alcune compilazioni locali complete si sono
fermate con codice 137, senza causa accertata. Il Flatpak installato è quindi
ricavato dal DEB CI verificato bb55b49, con core, UI, asset nativi e dipendenze
media coerenti (mpv/Lua 5.2). Installato anche il runtime NVIDIA Flatpak
620.85.02 corrispondente al driver. Account e keyring restano org.fedi3.client.
La finestra era fuori dall’area monitor riportata: spostata e portata in primo
piano, con cattura della timeline realmente disegnata e dei media.
Il locale C del lancio da CLI non inizializza la tray: rimane la normale
chiusura della finestra.

Database integro, identità e chiavi private/P2P invariate. Confrontati con il
backup tutti i 6 seguiti e 7 follower. Risultati sui profili reali:

| Profilo | Post | Risposte | Elementi con media |
| --- | ---: | ---: | ---: |
| redhunt07 | 4 | 1 | 3 |
| peppenamir | 1 | 2 | 0 |
| panormus Fedi3 Palermo | 1 | 3 | 1 |
| panormus Sharkey Palermo | 9 | 114 | 36 |

«Ciao mondo» presente. Scopri: tre pagine da 50, 150 ID distinti; suggerimenti
senza sé stesso o persone già seguite. Ricerca combinata HTTP 200; PNG e nota
vocale preesistenti conservano esattamente i byte verificati con SHA256.

## Telefono reale

Aggiornamento ADB in posto da 0.12.6/8041 alla candidata e poi all’APK arm64
pubblicato 0.12.8/8043, senza disinstallazione, reset o rotazione delle chiavi.
SHA256 APK: fcf05f1328f16f39dba326c4fd78854851faa8f4d150e4b675190c86232dbe03.
Certificato uguale al precedente canale:
8c5edc19a0015c1a7eebce7a1565a3e4f28b6d900cdd53c77a281d67b3a8471b.
È un certificato Android Debug, non una firma di produzione.
Attore, DID e peer P2P invariati; core attivo 0.12.8, outbox con «ciao mondo».
Verificata visivamente l’immagine di Panormus nella timeline. L’utente ha aperto
Cerca e digitato s: screenshot e gerarchia UI confermano Tutti selezionato,
risultati presenti e nessun errore 503/rete. I tocchi ADB non cambiavano schermata:
questa azione UI è stata eseguita dall’utente.

PASS richieste P2P WSS forzate sulla porta 443 al telefono: outbox, PNG da
65.681 byte e nota vocale da 108.820 byte, con hash attesi. Una prima prova
immediatamente dopo la perdita Wi-Fi è fallita durante il backoff della
prenotazione; dopo il recupero la stessa prova è riuscita. NON ESEGUITA la prova
cellulare: entrambe le SIM OUT_OF_SERVICE, nessuna rete predefinita senza Wi-Fi.
Ripristinato il Wi-Fi inizialmente attivo. Questa è una prova P2P attraverso
relay, non di connessione diretta o hole punching su rete mobile.

## Relay e backup

Entrambi i relay fedi3.redhunt07.ovh e fedi3.palermo.nohost.me eseguono relay,
infra P2P e push gateway 0.12.8, immagini v0.12.8-61e1f22. I sorgenti Rust sono
identici fra 61e1f22 e bb55b49: i commit successivi cambiano packaging, CI e doc.
Checkout server allineati a bb55b49 preservando configurazioni e personalizzazioni.
Backup preventivi di database, media, configurazioni e chiavi. I due dump
PostgreSQL sono stati ripristinati separatamente in ambiente isolato, 33 tabelle
ciascuno. Candidate sui dati ripristinati: account originali e identità conservati,
upload/anteprima immagini e rifiuto poster non valido PASS.

Readiness, metriche autenticate, push, versione NodeInfo e WSS PASS su entrambi.
Chiavi e peer ID invariati; prove WSS bidirezionali su entrambi e lettura P2P
reale di outbox, immagine e voce dal desktop PASS. Primo rollout VPS annullato
correttamente perché il controllo push interrogava dall’host una porta interna
Docker: controllo corretto nel container, secondo rollout PASS. Tunnel inverso
YunoHost e accesso SSH con chiave funzionanti; password non abilitate e protezioni
non indebolite.

## Test e disponibilità aggiornamento

Rust locale: 405 PASS più quattro test normalmente ignorati eseguiti esplicitamente
(due interoperabilità legacy, uno quota PostgreSQL, uno bootstrap IPFS), tutti PASS.
Flutter 304 PASS; analisi e formattazione PASS. Audit: zero vulnerabilità,
11 avvisi dichiarati per manutenzione/versioni ritirate. Il gate aggregato locale
si è fermato per DNS crates.io nello step legacy; verifiche residue rieseguite
singolarmente, inclusi test legacy offline. Il commit pubblicato supera l’intera CI.

ClientUpdateService contro i metadati GitHub reali propone 0.12.8 a 0.12.6 su Linux,
Windows e Android; Android apre la release e richiede conferma d’installazione.
Annunci EN/IT, sito/download/feed e pin/metainfo Flatpak allineati alla pubblicazione.
Controlli metadati e generazione sito PASS.

## Limiti

Non provate in questa sessione chiamate camera/microfono, conferenze SFU e cattura
schermo fra due dispositivi fisici: test widget, protocollo e loopback non equivalgono
a questa verifica. Media SFU accessibili all’host, non E2EE. Rimane il difetto noto
di cattura nera in alcune configurazioni Linux/Wayland. Firma APK del canale debug
esistente. Test cellulare da completare quando disponibile una rete mobile.
L’aggiornamento è disponibile a tutti tramite stable/latest e annunci; l’installazione
sui dispositivi altrui segue conferme e regole del rispettivo canale.

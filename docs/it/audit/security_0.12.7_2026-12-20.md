# Aggiornamento di sicurezza Fedi3 0.12.7 — 20 dicembre 2026

Sorgente `fecc85167c5522b54bc48cb6a0b8973eefc205c5`, patch circoscritta sulla
0.12.6 pubblicata. Il lavoro non rilasciato su media e chiamate è preservato e
non fa parte di questo commit.

## Dipendenze e verifiche

L'audit aggiornato ha trovato sette segnalazioni successive alla pubblicazione
di novembre; la vecchia candidata non è stata ridistribuita. Rimossa Ed25519 2.x
in favore di 3.x, curve25519-dalek aggiornato a 5.1.0 (4.x rimosso), serde_json
1.0.157, snow 0.10.2 e url 2.5.9. Le chiavi persistenti restano negli stessi
formati; le nuove usano ancora il generatore casuale del sistema operativo.
Nessuna identità o credenziale viene ruotata.

Il nuovo audit passa con **zero vulnerabilità** e undici avvisi consentiti di
manutenzione/versioni ritirate, senza ignorare advisory per ottenere il verde.
Nella [CI della candidata](https://github.com/redhunt07/Fedi3/actions/runs/50659900603)
passano tutti i controlli sorgente: formato, Clippy, build/test workspace,
compatibilità RSA/WebRTC precedente, audit bloccante, contratti Python/shell,
analisi e test Flutter, quota PostgreSQL isolata. Il conteggio è 373 casi Rust con
compatibilità precedente, più quota PostgreSQL e bootstrap IPFS esplicito
(375 esecuzioni), e 285 test Flutter. Passano inoltre localmente i 74 test
unitari relay. Il gate aggregato locale
è stato interrotto prima di terminare: la copertura completa è attestata dalla
CI, non da quella invocazione interrotta.

Passano Windows, Linux AppImage/DEB e avvio AppImage su Ubuntu 22.04/24.04.
Anche il nuovo tentativo Android passa e produce entrambi gli APK supportati.
Tutti i job richiesti della candidata sono verdi. Nessuna release GitHub
0.12.7 viene dichiarata pubblicata.

Il primo tentativo Android è fallito su HTTP 429 di Maven Central durante il
download di un POM Kotlin, dopo la compilazione dei due core nativi. Riavviati
soltanto i job falliti sullo stesso commit. I branch di verifica non pubblicano
release GitHub. La chiave Android ereditata è un certificato debug: la migrazione
di firma di produzione resta separata e non è stata eseguita implicitamente.

## Deploy Panormus

Backup PostgreSQL, media, P2P, Compose/nginx e ID immagini precedenti in
`/home/panormus/fedi3-backups/20261220-before-release0126`. Dump ripristinato su
PostgreSQL isolato: 33 tabelle e un account. La candidata 0.12.7, isolata dalla
rete esterna, carica la copia, passa readiness e conserva esattamente la stessa
chiave pubblica di firma.

Aggiornati relay, infrastruttura P2P e gateway push da immagini del commit
indicato, con layout Debian e volumi esistenti. Dopo il deploy passano readiness,
metriche autenticate e health push; nodeinfo indica **0.12.7**. Numero account,
chiave pubblica, peer ID e file privato P2P invariati. Certificato HTTPS valido
e upgrade WebSocket 101. Due nodi temporanei senza listener diretti scambiano
via WSS/443 una risposta GET di verifica in entrambe le direzioni, 200 e byte
esatti. Le richieste iniziali prima della prenotazione falliscono; dopo la sua
attivazione il trasferimento bidirezionale riesce.

Il tunnel SSH resta attivo; un nuovo login da YunoHost al VPS riesce con
`/home/panormus/.ssh/fedi3_vps`. Le password sul VPS restano disabilitate;
nessuna eccezione di autenticazione o bypass certificati è stato introdotto.

## Lavoro e client preservati

Il VPS principale contiene ulteriori modifiche non committate a codec/deploy e
un binario diverso dalla vecchia build stabile. Il controllo ha fermato il suo
deploy prima di sostituire immagini o riavviare servizi. Backup verificati,
ma **non** sostituito con la build più circoscritta usata per Panormus.

L'hotfix è integrato su main preservando lo sviluppo: 100 file estranei sono
identici byte per byte a prima della fusione. Risolti esplicitamente soltanto
gli incroci di versione/changelog; le modifiche media/chiamate restano non
staged. Cargo metadata risolve con --locked.

Flatpak desktop ricompilato da `fecc851` con core e UI insieme, installato come
**0.12.7** e riavviato. SQLite integro, entrambi i file identità identici al backup,
actor/DID/peer ID invariati e “Ciao mondo!” presente nell’outbox pubblico locale.
Immagine e audio coincidono con hash precedenti e byte del relay. Anche il manifest
Flatpak sorgente punta allo stesso commit di sicurezza.

Il telefono ha già la build di sviluppo **8041 / 0.12.6**. Actor invariato e
“Ciao mondo!” presente nell'outbox locale. Nessun APK pubblico più vecchio o
candidata con meno funzioni è stato installato sopra quella build. La candidata
di sicurezza usa build 6042, codici APK 8042/10042, per un aggiornamento futuro.
Nessun messaggio, post o follow di prova è stato inviato a persone.

Il [rapporto inglese](../../audit/security_0.12.7_2026-12-20.md) contiene i link
agli advisory e gli stessi esiti operativi.

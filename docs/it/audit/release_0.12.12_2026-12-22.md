# Verifica della release Fedi3 0.12.12 — 2026-12-22

## Sorgente

Sorgente della release: `main` a `f6c8328debf8c24f30c979007a29988fb985ceba`, dopo le
pull request #130 e da #132 a #136 (media più leggeri, rimozione dei metadati,
conversione dei video su Android e PC, file della chat) e #138 (aumento di versione e
correzioni emerse dalle prove). Versione Flutter 0.12.12+6047; codice Android arm64 8047.

## Pubblicazione

[v0.12.12](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.12) è stata pubblicata
il 2026-12-22 alle 22:31:47 UTC (run 51179786568, secondo tentativo, tutti i job
superati). Il primo tentativo è stato annullato a mano prima che pubblicasse qualcosa,
perché un messaggio sulla prova del telefono era stato scambiato per la segnalazione di
un crash. Tutti i pacchetti scaricati corrispondono a `checksums.txt`:

```
2cb3d3a91b1b1cf0096cb43159e31810f11e8b2498ab08d04edd851ac5699dfe  Fedi3-linux-x86_64.AppImage
9ee019e27408fc669bd6a771cbb861ddcbe089513aaa5607a4016130c1c143c8  Fedi3-windows-x64.zip
1a5cba72269df1903ce82086b2fcfba9c18881a40550addccebbf538ed3d8b88  app-armeabi-v7a-release.apk
769b1335f87f7ab1ff12f773691517e93ab605db936cc08bc867cb7e616faf0c  app-arm64-v8a-release.apk
4b4a493e1cc1ca0932e24d1443308fc013b033d7ecca94e99ddc67ef5c97aa8d  app-x86_64-release.apk
e58ba7e6ac110231d3036f02cfc6fcb6cd9090b4fb5254efa96d276790aecada  fedi3_0.12.12-1_amd64.deb
```

## Relay

Di entrambi i relay è stato fatto il backup, poi sono stati aggiornati prima della
release dei client, con un'immagine compilata da `e0dbff7`. I commit successivi non
cambiano il codice del relay. Dopo la pubblicazione entrambi rispondono a healthz e
riportano 0.12.12 in nodeinfo.

## Dispositivi

Il telefono usa l'APK arm64 pubblicato, installato sul posto dopo il controllo di
SHA-256 e firma. Il PC usa un Flatpak compilato da `15cb589`, con sorgenti identici alla
release; non è identico byte per byte ai pacchetti pubblicati. Entrambi mantengono lo
stesso account, con 6 seguiti, 7 follower e 8 post, senza crash nei log.

## Emerso dalle prove

- I video verticali chiudevano l'app su PC senza accelerazione video: il renderer
  software di libmpv ritaglia le immagini ruotate con le dimensioni scambiate. Riprodotto
  fuori dall'app e corretto.
- Due dispositivi collegati si rimandavano di continuo gli stessi post, perché l'ora
  dell'ultima lettura era replicata come una modifica. In 45 secondi c'erano 159
  riscritture, 102 dal PC e 57 dal telefono; con entrambi aggiornati, nessuna.
- Corretti anche: fascia scura su reel e storie, finestra nera dopo la chiusura di una
  storia, riquadri vuoti per le foto non ancora arrivate.

## Controlli automatici

Rust fmt, clippy (`-D warnings`) e test, Flutter analyze e 436 test, quota PostgreSQL,
script di backup, conversione video su Windows, configurazione delle piattaforme e
pacchetti di rilascio superati sui sorgenti pubblicati.

## Limiti noti

- Il crash Android dopo l'uscita e la riapertura dell'app è stato corretto a partire dal
  suo rapporto e mai riprodotto. L'utente riferisce che la prova di riapertura funziona;
  i log del dispositivo non mostrano crash, ma nemmeno quella prova sulla build finale.
- L'assenza di riscritture è stata misurata con l'app del telefono bloccata dal PIN.
- Le foto vuote segnalate nella timeline non sono state riprodotte: i media rispondevano
  correttamente. La correzione copre l'attesa di un server lento.
- I file pubblicati prima di questa versione conservano i loro metadati.
- Valgono i limiti elencati nelle [note di rilascio](../../releases/v0.12.12.md). Gli APK
  Android mantengono il certificato debug del canale esistente.

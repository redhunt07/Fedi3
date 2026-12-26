# Verifica della release Fedi3 0.12.14 — 2026-12-24

## Sorgente

Sorgente della release: `main` a `0069871d0a87d0728e9797680e1bed7fe67b7a38`, con le pull
request elencate nel [changelog](../../../CHANGELOG.md) fino a #186. Versione Flutter
0.12.14+6049; codice Android arm64 8049.

## Pubblicazione

Il run CI 51578065175 ha compilato i pacchetti e una bozza (tutti i job superati).
[v0.12.14](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.14) è diventata pubblica il
2026-12-24 alle 12:19:51 UTC. Non è stata pubblicata con `scripts/sign_release.py`, quindi
per un po' è rimasta senza firma. I file pubblici sono stati poi confrontati con i checksum
conservati dal run CI, risultati identici, e `checksums.txt.sig` è stato aggiunto dal
computer del maintainer. I client fino alla 0.12.13 non leggono la firma; la 0.12.14 la
richiede per le versioni successive.

```
23ac7cce6a80dac53ab2303eb8a53a206915dd8b1536912b25ec4f714dc5101b  Fedi3-linux-x86_64.AppImage
fd9d33887bc7b6c7c3eda397359dc610e78d5b831179b30c35d7bb9c7c1ed75b  Fedi3-windows-x64.zip
0b2b91deb1028bdb5762f2eb17f2304c68b0338437aea37b4a2dc0940a34ae63  app-arm64-v8a-release.apk
7ef1e2ce865d81fcc14a419579d73e6abb56da9d1b27b5a2a13e3cfe95968471  app-armeabi-v7a-release.apk
25aef900251b928536b99e3c2baa944400f7ea6906a33a8727240d7d2bb47110  app-x86_64-release.apk
a498b70a240387f0193c1771a4e8a60aa592b2d02a07a1fe283b09f48a766956  fedi3_0.12.14-1_amd64.deb
```

## Relay

I relay `fedi3.redhunt07.ovh` e `fedi3.palermo.nohost.me` sono stati aggiornati dopo la
release dei client, con immagini compilate da `cd2038f`, i cui file sono identici ai sorgenti
della release. Entrambi riportano 0.12.14 in nodeinfo. Il server TURN del VPS non è stato
riavviato.

## Dispositivi

Due telefoni (Xiaomi 2201123G, OPPO CPH2859) e il PC usano versioni compilate da `cd2038f`,
installate sul posto con i loro dati. Non sono identiche byte per byte ai pacchetti
pubblicati. Sullo Xiaomi il sistema toglie il permesso a schermo intero pochi secondi dopo
ogni aggiornamento; la prima pagina dell'app lo chiede di nuovo.

Provati sui dispositivi con versioni precedenti di questa stessa release: chiamate accettate,
rifiutate e perse a telefono bloccato, videochiamate, videomessaggi, modifica di un post,
pagina dei permessi e collegamento di un telefono con il codice QR.

Una copia vuota e separata di `cd2038f` sul PC è entrata nell'account mostrando il suo codice
QR a un telefono. Ha ricevuto le stesse sei chat e gli stessi 244 messaggi del PC già
collegato, nello stesso ordine.

## Controlli automatici

Rust fmt, clippy (`-D warnings`) e test, Flutter analyze e test, quota PostgreSQL, script
di backup, conversione video su Windows, configurazione delle piattaforme, pacchetti di
rilascio e avvio dell'AppImage su Ubuntu 22.04 e 24.04 superati sui sorgenti pubblicati.

## Limiti noti

- Non esiste il resoconto di una prova su dispositivi per: accesso da un file di backup, avvisi di chiamata persa, connessione più rapida con i
  relay aggiornati e stesso ordine delle chat su telefoni e PC. Li coprono i test
  automatici.
- Non provati: chiamate verso uno Xiaomi bloccato e stato "assente" in background.
- Valgono i limiti elencati nelle [note di rilascio](../../releases/v0.12.14.md). Gli APK
  Android mantengono il certificato debug del canale esistente.

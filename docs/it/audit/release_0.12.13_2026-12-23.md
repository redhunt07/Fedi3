# Verifica della release Fedi3 0.12.13 — 2026-12-23

## Sorgente

Sorgente della release: `main` a `ccca0d2314426cfbc56925dd3f134de8d3a2b9a6`, con le pull
request #137, #139 e da #141 a #163 (nuovo aspetto dell'app, chiamate, recapito, ricerca,
sicurezza) e l'aumento di versione #162. Versione Flutter 0.12.13+6048; codice Android
arm64 8048. Le pull request #164 e #165 sono per la versione successiva.

## Pubblicazione

[v0.12.13](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.13) è stata pubblicata
il 2026-12-23 alle 11:38:41 UTC (run 51316088020, tutti i job superati). Prima, il run di
verifica 51309029040 aveva compilato gli stessi sorgenti (`a1b3d73`) senza pubblicarli.
Tutti i pacchetti scaricati corrispondono a `checksums.txt`:

```
648745fa69444f0631ad03906c31fae40b88093d5d48a01d60c8b07e2b30ae7c  Fedi3-linux-x86_64.AppImage
9b2194c5e515fde5ae650db138b65ab44a19a91713a7143fed2c3c926a7fee95  Fedi3-windows-x64.zip
08c6772891b6110cae3e9368a1a51eeaa20a9a651fcafaa40655e839061fbde3  app-armeabi-v7a-release.apk
5d42344deb659e2b2db80e458d5c28b8b0a752972b0267598df8a60528efeb1e  app-arm64-v8a-release.apk
de0a247f5469ac778cfbb3ae845cdb6f69195b0ce1be22a9232001ec9d612d7b  app-x86_64-release.apk
56e2a20a68e5484cf5872ea7331684b6a7c92f64ff76d3a415aef33b0360b6ab  fedi3_0.12.13-1_amd64.deb
```

## Relay

I due relay e il server TURN del VPS sono stati aggiornati prima della release dei client,
con un'immagine compilata da `a1b3d73`. Dopo la pubblicazione entrambi i relay rispondono
a healthz e riportano 0.12.13 in nodeinfo.

## Dispositivi

Il telefono (Android 15) usa l'APK arm64 pubblicato, installato sul posto dopo il controllo
di SHA-256 e firma. Il PC usa un Flatpak compilato da `a1b3d73`, con sorgenti identici alla
release; non è identico byte per byte ai pacchetti pubblicati. Entrambi mantengono lo
stesso account, con 6 seguiti, 7 follower e 8 post, si collegano al relay e non hanno crash
nei log.

## Controlli automatici

Rust fmt, clippy (`-D warnings`) e test, Flutter analyze e test, quota PostgreSQL, script
di backup, conversione video su Windows, configurazione delle piattaforme, pacchetti di
rilascio e avvio dell'AppImage su Ubuntu 22.04 e 24.04 superati sui sorgenti pubblicati.

## Limiti noti

- **Nuove schermate non provate a mano** su dispositivi reali: l'app sul telefono è
  bloccata dal PIN. Le coprono solo i test automatici e le schermate generate.
- Non provati su dispositivi reali: chiamate, anche tra due telefoni a schermo spento e in
  arrivo a schermo intero, videomessaggio da Windows, stato "assente" in background,
  notifiche della chat in background.
- I documenti in chat partono ancora senza compressione, anche se #137 l'aveva attivata: la
  0.12.12, la prima che apre i file compressi, era uscita da un giorno. La lettura resta
  attiva; l'invio va riattivato in una versione successiva.
- A ogni avvio il telefono registra `FlutterSecureStorage: Could not decrypt key`, come con
  la 0.12.12. Il profilo si apre comunque; la causa non è stata esaminata.
- Valgono i limiti elencati nelle [note di rilascio](../../releases/v0.12.13.md). Gli APK
  Android mantengono il certificato debug del canale esistente.

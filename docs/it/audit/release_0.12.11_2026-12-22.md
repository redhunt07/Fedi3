# Verifica della release Fedi3 0.12.11 — 2026-12-22

## Sorgente

Sorgente della release: `main` a `08640b3c562c7613b705040f776777223cb2c4ec`, dopo le
pull request #124 (inviti e primo avvio), #125 (storie viste), #126 (badge della
piattaforma), #127 (file della chat cifrati, verifica dei contatti, blocco dell'app),
#128 (unione delle tre e aumento di versione) e #129 (build Windows). Versione Flutter
0.12.11+6046; codici Android arm64 8046, x86_64 10046.

## Pubblicazione

[v0.12.11](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.11) è stata pubblicata
il 2026-12-22 alle 13:39:21 UTC (run 51066718034, tutti i 14 job superati, compresi
l'avvio AppImage su Ubuntu 22.04 e 24.04 e il controllo di avvio su Android 9). Una
prima run su `26ce1af` non ha pubblicato nulla: il pacchetto Windows non si compilava,
perché `local_auth_windows` usa `/await` e MSVC 14.52 lo rifiuta (STL1011). La #129
accetta quella deprecazione solo per il plugin. Tutti i pacchetti scaricati
corrispondono a `checksums.txt`:

```
95c0053c9c54da7b3221f787922e00bd29e9afdeed85bd9cb225e0a3f5244972  Fedi3-linux-x86_64.AppImage
2098337edd5d48aa564574f70e359c782f79176f3922fd26429b7476ade4814a  Fedi3-windows-x64.zip
c375e17ce9ec29278770a8131026cdb6d55f285062ab2b7089ab60f0d0fc724f  app-armeabi-v7a-release.apk
dd5e8986d3b208a8509af8c12d4d563c8fae6c00795bf3ba0c69e5f7878ddbe0  app-arm64-v8a-release.apk
baeea9633e5861930c71f1449e18c47fc27814bab1fb21664fa131e2888d4450  app-x86_64-release.apk
181399db43c918a55d009e18d55e0fb67597f843f71445a82510880b9aea7a15  fedi3_0.12.11-1_amd64.deb
```

## Relay

Prima è stato fatto il backup di entrambi i relay (dump PostgreSQL, media,
configurazione, identità e mailbox P2P; archivi verificati con `gzip -t`). La nuova
immagine è partita senza errori su una copia ripristinata del database del relay
principale in un PostgreSQL isolato; il dump di Palermo non è stato ripristinato. Il
relay principale e poi quello di Palermo sono stati aggiornati prima della release dei
client, ricreando solo il container del relay. L'immagine è stata compilata da
`f372151`, con sorgenti del relay identici a quelli pubblicati. Su entrambi: healthz,
readyz e le pagine di benvenuto rispondono 200, nodeinfo riporta 0.12.11, la pagina di
invito funziona per gli utenti locali e peer P2P, chiave di firma del relay, DID e
chiavi pubbliche degli utenti sono invariati.

## Dispositivi

Il PC (Flatpak) e un telefono Android sono stati aggiornati sul posto con i pacchetti
della prima run (`26ce1af`): l'unica modifica successiva ai sorgenti è il file CMake di
Windows. Non sono identici byte per byte ai pacchetti pubblicati. Entrambi mantengono
account, DID, peer, dispositivo e chiave, con 6 seguiti, 7 follower e 7 elementi
nell'outbox; nessun crash nei log. L'APK del telefono ha lo stesso certificato di firma
della 0.12.10.

## Controlli automatici

Rust fmt, clippy (`-D warnings`) e test, Flutter analyze e 421 test, quota PostgreSQL,
script di backup, configurazione delle piattaforme, documentazione e contratti di
rilascio superati sui sorgenti uniti.

## Limiti noti

- Non verificati su un telefono reale alla pubblicazione: sblocco con impronta,
  scansione del codice QR di verifica, apertura di un link di invito e scambio di file
  cifrati in chat tra due account aggiornati. Windows Hello è stato compilato ma non
  provato.
- Chi non ha la 0.12.11 non può aprire i nuovi file della chat.
- Il blocco dell'app copre l'interfaccia; non cifra i dati sul dispositivo.
- Restano i limiti delle dirette elencati per la 0.12.10. Gli APK Android mantengono il
  certificato debug del canale esistente.

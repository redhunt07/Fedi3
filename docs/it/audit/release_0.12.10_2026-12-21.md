# Verifica della release Fedi3 0.12.10 — 2026-12-21

## Sorgente

Candidato: `main` dopo le pull request #102 (aumento di versione), #103
(dirette, modalità occupato, stato di lettura, range dei media, dirette dello
schermo) e #105 (condivisione dello schermo su Android, barra di navigazione,
editor di storie/reel/post), #109 (dirette registrate dal core, fix del crash e
della banda scura in diretta, editor che si apre sulla fotocamera) e #108 (sezione Reel, menu Crea, storie più
ricche, dirette salvate nella storia). Versione Flutter 0.12.10+6045; codici Android
arm64 8045, x86_64 10045. Seguono #110-#112 (crash del replay, sincronizzazione tra dispositivi,
connessione degli spettatori), #114 (revisione completa), #115 e #116 (crittografia
ibrida post-quantum e migrazione sicura degli account), #117 (feed unico, vassoio
di storie e reel), #119 (notifiche) e le note di rilascio.

## Pubblicazione

[v0.12.10](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.10) è stata
pubblicata il 2026-12-22 alle 02:32:11 UTC da
`25c8ae5ab236bba516a5deacc69af83f57157343` (run 50949505172, tutti i 15 job
superati, compresi l'avvio AppImage su Ubuntu 22.04 e 24.04 e il controllo di
avvio su Android 9). Una run precedente su `bed4973` è stata annullata perché
`main` era cambiato prima della pubblicazione. Tutti i pacchetti scaricati
corrispondono a `checksums.txt`:

```
00a621ffbb601293142c229a85babc37311c845f70c00f7ad5f13127c2c7bc0b  Fedi3-linux-x86_64.AppImage
012602b3b739cff7b9e40f1b4f3eb33e061b72e2b8008465475155a14843b8fd  Fedi3-windows-x64.zip
9d1c6c6e907e180d202d3425db671d4c32fdc525669d6be8df83978921d0e0b0  app-armeabi-v7a-release.apk
66fe66ff947fae12eb9ea947cebef8edb30c177b22c922d3b7bfaa66b693c257  app-arm64-v8a-release.apk
db78db9cf9c79b55205216a580dcc8a1890c461dbbc25535a58caf304fd83802  app-x86_64-release.apk
99f6bce26e1a2cec8d450e98d30c291bf4e3d57bf12d762d8787b399d55db0d4  fedi3_0.12.10-1_amd64.deb
```

## Relay e dispositivi

Prima della release entrambi i relay sono stati salvati (dump PostgreSQL, media,
configurazione, identità e mailbox P2P, archivi verificati con `gzip -t`) e il
nuovo relay è stato avviato una volta su una copia ripristinata del database del
relay principale in un PostgreSQL isolato. Il relay principale è stato aggiornato
alle 01:41 UTC e quello di Palermo alle 01:45 UTC, ricreando solo il container del
relay. Su entrambi i controlli di salute e prontezza sono passati, nodeinfo
riporta 0.12.10, il peer P2P è invariato e i pacchetti d'identità sono intatti.
PC e telefono hanno mantenuto DID, peer e chiave dell'actor, seguiti, follower e
chat leggibili. Dopo il passaggio al nuovo formato degli account i relay non vanno
riportati alla 0.12.9, perché la sincronizzazione degli account si fermerebbe.

## Controlli automatici

- CI su ogni head unito: Rust fmt, clippy (`-D warnings`) e test, Flutter
  analyze e test, quota PostgreSQL, script di backup e configurazione delle
  piattaforme tutti superati. Una verifica completa della release (tutti i
  pacchetti, avvio AppImage su Ubuntu 22.04 e 24.04) è passata sull'head di #103.
- Test di integrazione di rete del core: chat P2P, tunnel del relay,
  replica multi-dispositivo, accettazione chat, policy di rete e di download
  dei media; test del relay (oltre 150 test in totale) superati.
- Nuovi test: le conferme di lettura coprono i messaggi precedenti, una
  diretta abbandonata non blocca la successiva, layout delle dirette limitati e
  condivisi con gli spettatori, range HTTP per i media, tracciamento della
  modalità occupato, marcatura SDP del riquadro.

## Controlli sui dispositivi

PC (Flatpak dal pacchetto Debian della CI, `--device=all`) e telefono Android
aggiornati sopra la versione esistente: stessa identità (DID e peer), stesso
certificato di firma (`8c5edc19…471b`), 6 seguiti, 7 follower e 5 post come
prima. Sono stati conservati un backup precedente all'aggiornamento e il
commit Flatpak precedente per il ripristino.

- Le note vocali si riproducono e si scorrono su PC (`206 Partial Content`).
- La webcam è visibile nella sandbox Flatpak; il riquadro della fotocamera di
  una diretta dello schermo viene mostrato sul PC.
- Una diretta dalla fotocamera del telefono termina con "Termina" e il suo
  annuncio sparisce dal vassoio; una diretta rimasta da una build precedente
  è stata rimossa.
- Il pannello "Vai in diretta" e gli altri pannelli dal basso restano sopra la
  barra di navigazione.
- Il relay `fedi3.redhunt07.ovh` ha risposto a healthz, readyz, WebFinger e
  actor in circa 0,2–0,3 s.

## Limiti noti

- La sezione Reel, il menu Crea, like e risposte alle storie e le dirette
  salvate nella storia e l'editor sulla fotocamera (#108, #109) hanno superato
  la CI ma non sono ancora stati verificati su un telefono. Il replay di una
  diretta tiene i primi 30 minuti e registra la diretta dello schermo senza il
  riquadro della fotocamera.

- Nelle sessioni Linux Wayland la cattura dello schermo in diretta è nera:
  la build Linux di flutter_webrtc cattura tramite X11. La fotocamera funziona.
- L'audio di sistema del PC non viene trasmesso nelle dirette dello schermo.
- Le dirette non sono cifrate end-to-end: il nodo SFU può accedere ai media.
- Gli APK Android mantengono il certificato debug del canale esistente.

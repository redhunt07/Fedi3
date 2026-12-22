# Verifica della release Fedi3 0.12.10 — 2026-12-21

## Sorgente

Candidato: `main` dopo le pull request #102 (aumento di versione), #103
(dirette, modalità occupato, stato di lettura, range dei media, dirette dello
schermo) e #105 (condivisione dello schermo su Android, barra di navigazione,
editor di storie/reel/post), #109 (dirette registrate dal core, fix del crash e
della banda scura in diretta, editor che si apre sulla fotocamera) e #108 (sezione Reel, menu Crea, storie più
ricche, dirette salvate nella storia). Versione Flutter 0.12.10+6045; codici Android
arm64 8045, x86_64 10045. I dettagli di pubblicazione e i checksum dei
pacchetti vengono aggiunti sotto al termine della pipeline di release.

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

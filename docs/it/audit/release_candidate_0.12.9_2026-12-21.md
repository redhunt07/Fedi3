# Release candidate Fedi3 0.12.9 — 21 dicembre 2026

**Stato: non approvata per la produzione.** La candidata è destinata al ramo
CI senza pubblicazione `codex/verify-release/v0.12.9`. Non pubblicare il tag
stabile né sostituire i container di produzione prima di completare tutti i
gate e le verifiche di dispositivi e distribuzione.

Ambito: Flutter 0.12.9+6044 e tutte le sei crate Rust 0.12.9, pubblicazione
visuale mobile, consumo desktop, scadenza, paginazione e filtro della ricerca
e dell'outbox in cache del relay. Non c'è un nuovo schema DB o server InstaPub
separato. Le storie sono contenuti pubblici effimeri nel feed, non una promessa
di cancellazione globale dei media.

## Evidenze locali

- Controllo workspace Rust, Clippy sulle modifiche visuali, analisi Dart e
  formattazione dell'intera app superati; controlli deploy/OpenAPI, contratto
  release, configurazione piattaforme, backup, directory relay, documentazione
  e ShellCheck superati.
- `cargo audit --no-fetch` riuscito con il database advisory locale (sei
  avvisi consentiti e un avviso sul lock dell'indice). Resta obbligatorio
  l'audit online in CI.
- Il precedente test del core locale ha restituito 102 superati, 14 falliti
  con `Operation not permitted` all'apertura di socket e tre ignorati. Non
  costituisce un risultato positivo finale del workspace.
- Il runner Flutter, dopo la preparazione di una cache SDK temporanea
  scrivibile, arriva al caricamento dei test ma non può aprire socket
  localhost. I widget e il test inbox firmato reale devono passare in CI.
- SSH verso il VPS documentato restituisce `socket: Operation not permitted`;
  controlli HTTPS e trasporto Git non disponibili nel sandbox locale.
  Nessun container, database, chiave o configurazione di produzione modificata.

## Gate residui

1. Richiedere esito positivo dell'intero grafo CI di verifica, inclusi Rust,
   Flutter, audit online, pacchetti Android/Windows/Linux e avvio Linux.
2. Usare account di test per verificare pubblicazione da telefono, ricezione
   desktop, byte di immagini/video, scadenza e rimozione, riconnessione, P2P
   e fallback relay. Verificare continuità della firma Android.
3. Su entrambi i relay documentati, eseguire backup DB/media/configurazione
   e identità e ripristino di prova; distribuire il commit verificato su
   relay, P2P infra e push gateway preservando le impostazioni locali.
   Verificare readiness, NodeInfo, WSS, push, metriche autenticate, peer ID
   e federazione reale di media e post visuali. Rollback in caso di errore.
4. Solo dopo questi controlli allineare main alla revisione verificata,
   richiedere la release stabile con il workflow documentato, controllare
   checksum e avvio/aggiornamento dei pacchetti, quindi aggiornare gli
   annunci/sito e i riferimenti del packaging. Conservare la release stabile
   precedente per il rollback.

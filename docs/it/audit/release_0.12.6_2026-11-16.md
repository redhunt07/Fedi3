# Fedi3 0.12.6 — verifica completata il 20 dicembre 2026

Pubblicata il **16 novembre 2026 alle 20:13:11 UTC**, sorgente
`da4e9df4615923938b6cf339104cccdf6f00445c`, client `0.12.6+6024`,
codici APK ARM64/x86_64 **8024/10024**.

Tutti i 14 job della [CI di release](https://github.com/redhunt07/Fedi3/actions/runs/43942983284)
sono passati: sorgenti, pacchetti Linux/Windows/Android e avvio AppImage su
Ubuntu 22.04/24.04. Il gate locale storico passa con **371 test Rust ordinari**,
due casi legacy separati, PostgreSQL isolato e **285 test Flutter**. Passato
anche il bootstrap IPFS sulla candidata 0.12.6 precedente, con sorgente P2P
invariato. Questi risultati sono di novembre, non nuovi test del checkout
in sviluppo a dicembre.

Il 20 dicembre sono stati riscaricati tutti i cinque pacchetti della
[release](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.6): SHA256 uguali
sia a checksums.txt sia ai digest GitHub. Le firme APK sono valide e preservano
il canale esistente. **Il certificato ereditato è Android Debug** e non costituisce
una firma di produzione: una migrazione di firma resta separata. Nessuna chiave
è stata ruotata e nessun asset pubblicato è stato sostituito.

Ripristinati cronologia profili, post, risposte, media, paginazione outbox e
coerenza dei suggerimenti con follow accettati/pendenti. La ricerca combinata
accetta i risultati disponibili. Scopri unisce i feed pubblici P2P e federati,
deduplica prima della paginazione e gestisce timestamp uguali con ID attività;
la cronologia privata resta esclusa. La cache recupera i media dello stesso
account caricati da altri dispositivi, persiste MIME/dimensione/nome e rispetta
P2P-only evitando cicli di inoltro. WSS/443 preserva la validazione TLS e Android
inizializza il contesto nativo prima del DNS.

Il Flatpak installato il 20 dicembre identifica il sorgente `da4e9df`: hash di
core e libreria Flutter uguali alla build finale. Core 0.12.6, actor e peer
preservati, SQLite integro, **327 candidati pubblici unici** per Scopri rispetto
ai due del solo feed P2P. Una lettura WSS restituisce “Ciao mondo!” e immagine
con 200 e byte uguali a HTTPS. Anche cache locale e relay coincidono per:

- Immagine, 65681 byte, SHA256 `cc047ad9882f55abc2af7c0e5f6c598d57c515433198eb0c3fdae1491a9a0b23`.
- Audio, 108820 byte, SHA256 `b47f067acd627fd542b58018640dd358aa30d70323f39d8967d17badb46b253c`.

A novembre sul telefono erano visibili “Ciao mondo!”, post/risposte di
peppenamir e post/risposte/media di Panormus. Il recupero media resiste al
riavvio e l'immagine recuperata viene servita anche via WSS. A dicembre il
telefono ha già la **build di sviluppo 8041**, con lavoro successivo su media e
chiamate: non è stato installato l'APK pubblico 8024 sopra quella build.
Preservati lavoro in corso e dati; nessun messaggio, post o follow di prova inviato.

Entrambi i relay rispondevano inizialmente con 0.12.6, readiness corretta e WSS.
Il tunnel SSH di Panormus è attivo; un nuovo accesso a chiave riesce senza
riabilitare password sul VPS. L'audit aggiornato a dicembre ha rilevato sette
segnalazioni di vulnerabilità successive alla release: fermato il nuovo deploy
della vecchia candidata. La correzione è sul branch
[`codex/security-release-0127`](https://github.com/redhunt07/Fedi3/tree/codex/security-release-0127).
Gli esiti del deploy sono nel [rapporto di sicurezza](security_0.12.7_2026-12-20.md).

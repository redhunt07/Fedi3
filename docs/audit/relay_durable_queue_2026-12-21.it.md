# Correzione della coda persistente dei relay — 2026-12-21

Ambito: consegne inbox lato relay, senza accesso amministrativo ai client reali
dei destinatari. Usati soltanto i normali tunnel autenticati di consegna.
Nessuna cancellazione di messaggi, decifratura, riscrittura di firme o elusione
della validazione.

## Problemi e correzione

Il primo rifiuto fermava lo svuotamento, eseguito solo al ricollegamento; un errore
poteva accodare di nuovo la busta di inoltro. TTL, quote e successo eliminavano
le righe. La correzione separa conservazione degli originali e registrazione degli
esiti, introduce lotti periodici con pause per elemento ed esclusione concorrente
per utente e impedisce l'accodamento ricorsivo dei tentativi. Le quote piene
rifiutano nuove ammissioni senza espellere richieste già accettate. Solo un 2xx
del destinatario completa la consegna; gli originali completati restano conservati.
La cancellazione esplicita di un account continua a rimuovere le sue copie.

Le tabelle aggiuntive per SQLite/PostgreSQL mantengono lo schema alla versione 2.
I trigger proteggono anche le righe eliminate da un vecchio binario e il successivo
avvio aggiornato ripristina gli originali mancanti senza sovrascriverli. Non si
ricostruiscono esiti sconosciuti al vecchio binario: consegna almeno una volta,
con ID originali stabili per la deduplicazione del destinatario.

## Preparazione ed evidenze

- Nuovi backup su entrambi i server di database, media, identità/configurazione e
  immagini precedenti; ripristino dei dump su PostgreSQL 16 isolato riuscito.
- SQL idempotente sulle due code reali ripristinate, confronto di tutte le colonne
  con l'archivio e prova di eliminazione/ripristino da vecchio binario: PASS.
- Protezione aggiuntiva sui database reali installata con blocco transazionale tra
  fotografia e attivazione: zero righe originali mancanti o modificate. L'operazione
  non ha cancellato righe dalle code reali.
- Regressioni su messaggi vecchi, rifiuto che non blocca il successivo, assenza di
  buste duplicate dopo errore, contenuto opaco identico, esclusione dei tentativi
  concorrenti, isolamento di dati malformati, ripetizione senza ricollegamento,
  quote atomiche, persistenza degli esiti e cancellazione esplicita dell'account.
- Suite relay: 135 PASS; due fixture PostgreSQL esplicite: PASS; Clippy senza
  warning, formattazione Rust, diff e parsing YAML OpenAPI: PASS.

Il rapporto esclude contenuti, dettagli delle code per destinatario, chiavi e
credenziali. Non recupera messaggi eliminati prima di backup o protezione. Le
richieste dei destinatari assenti o che rifiutano restano in attesa; non si inventano
esiti positivi per svuotare le code. Gli originali conservati richiedono controllo
dello spazio e capacità dei backup: non esiste cancellazione automatica dell'archivio.

## Deploy e controlli conclusivi

Entrambi i relay eseguono `0.12.10`, commit `cd2b8d78dd1b66726e89404c3c7f86260821a9bb`.
SHA-256 del binario identico verificato sui server:
`6f67974b89fe5498a830e83eaa00c2970a61a8d39e1589ece7ad3d7bcd1fd5e2`.
Build da archivi Git immutabili. Le modifiche concorrenti su main sono state
integrate preservandole; nessuna installazione o accesso amministrativo ai client reali.

Confrontati tutti gli originali dei backup iniziali ripristinati e delle successive
fotografie dei server con le righe conservate. Quattro elementi rimossi dalla
gestione precedente prima della protezione sono stati recuperati esattamente dal
nuovo backup di Palermo, mantenendo ID e contenuti opachi senza sovrascrivere righe
correnti. Gli esiti del vecchio binario sono sconosciuti: per il recupero vale la
stessa consegna almeno una volta. Alcuni vecchi core possono rispondere HTTP 200
con `undecryptable`: il relay ora mantiene questo esito in attesa. Il controllo
una tantum non ha trovato completamenti HTTP-200 ambigui da riconvalidare.

Identità, chiavi P2P e autenticazione conservate. I container infra e push non sono
stati ricreati. Su Palermo, verificato lo spazio libero, quota delle righe in
attesa aumentata da 500 a 5.000; limite dei byte invariato a 64 MiB. Lotti ridotti
da 50 a 10 sui due server per i 429 osservati dai destinatari, mantenendo le pause
progressive per elemento.

Readiness HTTPS pubblica e tra server: PASS; ciascun relay vede il peer HTTP online;
tunnel SSH di Palermo attivo. Due nodi P2P temporanei hanno scambiato byte esatti
in WSS in entrambe le direzioni attraverso ciascuna infrastruttura. Su Palermo un
primo avvio non aveva la prenotazione di destinazione; una nuova prova ha completato
lo scambio. Questo non dimostra la raggiungibilità di ogni peer reale. Hash esatti
dei binari finali verificati sui due server.

La coda ha superato gli elementi rifiutati e su Palermo sono state osservate
accettazioni reali dei destinatari, mantenendo anche gli originali completati.
Restano rifiuti 401, errori temporanei 429/502 e destinatari offline: le richieste
restano in attesa senza aggirare controlli o inventare successi. Nei log esaminati
nessun errore del database di replay o panic del relay. Non si dichiara che ogni
richiesta in coda sia già arrivata a destinazione.

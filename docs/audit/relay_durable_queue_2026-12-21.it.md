# Correzione della coda persistente dei relay — 2026-12-21

Ambito: consegne inbox lato relay, senza accesso ai client reali dei destinatari.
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
- Esiti della suite relay, fixture PostgreSQL e Clippy nei log operativi privati;
  le evidenze del deploy saranno aggiunte dopo la verifica conclusiva.

Il rapporto esclude contenuti, dettagli delle code per destinatario, chiavi e
credenziali. Non recupera messaggi eliminati prima di backup o protezione. Le
richieste dei destinatari assenti o che rifiutano restano in attesa; non si inventano
esiti positivi per svuotare le code. Gli originali conservati richiedono controllo
dello spazio e capacità dei backup: non esiste cancellazione automatica dell'archivio.

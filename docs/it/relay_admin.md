# Amministrazione del relay

Ogni relay porta con sé due strumenti di amministrazione che parlano con la stessa
API HTTP sotto `/admin`: un **pannello web** su `/admin` e **`relayctl`**, uno
strumento da riga di comando per gestione e debug. Entrambi si autenticano con il
token di amministrazione del relay (`FEDI3_RELAY_ADMIN_TOKEN`, almeno 32 caratteri).
Senza quel token non si raggiunge nulla, e il pannello si segna come `noindex`.

## Pannello web

Apri `https://<il-tuo-relay>/admin` e accedi con il token di amministrazione. Il
token viene scambiato con un cookie firmato, `HttpOnly`, limitato a `/admin` e
valido 12 ore; il browser non conserva mai il token stesso, e una richiesta vale
solo se porta anche l'intestazione propria del pannello, così un altro sito non può
sfruttare il cookie. Cambiare il token di amministrazione chiude subito ogni
sessione aperta.

Il pannello è disponibile in italiano e in inglese, con tema chiaro e scuro, e
funziona da telefono. Legge tutto attraverso `/admin/*` e non conserva dati propri.
Le sue schermate:

- **Panoramica** — account online, segnalazioni aperte, messaggi in attesa,
  richieste al secondo, errori, media e post indicizzati, più un giorno di storico
  e i dati del server.
- **Statistiche** — lo storico registrato (richieste, attività, errori e richieste
  oltre il limite, tempo di risposta, traffico con i dispositivi, messaggi in
  attesa, account, post, media e memoria) da 24 ore fino a un anno. I valori sono
  orari fino a una settimana, poi giornalieri, e si conservano per 400 giorni. Ogni
  grafico ha una vista a tabella.
- **Segnalazioni** — le segnalazioni di moderazione inviate dagli account, con
  l'account e i post segnalati; risolvine una quando è stata gestita.
- **Account** — cerca, filtra (online, offline, disabilitati) e ordina; crea un
  account (il token si vede una volta sola), disabilitalo o riabilitalo, disconnetti
  i suoi dispositivi, rigenera il suo token o eliminalo. Il dettaglio mostra i
  media, la connessione e i motivi per cui le ultime consegne sono fallite.
- **Post** — i post pubblici nell'indice di ricerca; rimuovine uno dalla ricerca e
  dalle timeline (resta una lapide firmata perché la rimozione si propaghi).
- **Media** — i file caricati per account e dimensione; elimina un file.
- **Blocchi** — i server e gli account che non possono scrivere al relay; aggiungine
  o rimuovine uno, con un motivo e una scadenza facoltativi.
- **Registro moderazione** — cosa hanno cambiato gli amministratori e quali
  tentativi sono stati rifiutati.
- **Federazione** — gli altri relay che questo conosce, i loro account e quando
  ciascuno è stato visto l'ultima volta.
- **Code di consegna** — i messaggi in attesa per account il cui dispositivo è
  offline, quanto è piena ogni coda e perché le consegne falliscono. I messaggi in
  attesa non vengono mai cancellati; puoi solo chiedere al relay di riprovarli ora.
- **Diagnosi** — controlli automatici di database, media, disco, ricerca, notifiche
  push, TURN, P2P, indirizzo pubblico, registrazioni, code ed errori recenti.
- **Log** — il log recente del relay, filtrato per livello e testo; puoi alzare il
  livello a debug o trace per qualche minuto senza riavviare.
- **Impostazioni** — attiva o disattiva la registrazione libera a caldo, e leggi
  l'ambiente con cui gira il relay (i segreti si mostrano solo come impostati o no).

### Una nota sul limite di richieste

L'amministrazione condivide il limite di richieste del relay, e su un relay molto
usato superarlo può bloccare per poco l'IP del client per tutto il sito. Il pannello
si aggiorna lentamente apposta; se scrivi script contro `/admin`, interroga con
calma.

## `relayctl`

`relayctl` esegue le stesse operazioni da un terminale, con output in inglese. È
incluso nell'immagine Docker del relay, quindi sul server la via più breve è:

```
docker compose exec relay relayctl status
docker compose exec relay relayctl doctor
```

Dentro il container trova il relay tramite l'ambiente del container stesso
(`FEDI3_RELAY_ADMIN_TOKEN` e `FEDI3_RELAY_BIND`), perciò non servono argomenti.

Dal tuo computer, salva un relay una volta e poi usalo per nome:

```
relayctl login home https://relay.example.org    # chiede il token, nascosto
relayctl status
relayctl --relay home users list
```

I relay salvati stanno in un file di configurazione `0600`
(`$XDG_CONFIG_HOME/fedi3/relayctl.json`). Il token di amministrazione non viene mai
accettato come argomento da riga di comando — si legge dal prompt, da `--token-file`
o da `RELAYCTL_TOKEN` — e `relayctl` rifiuta di inviarlo su HTTP in chiaro verso
qualsiasi cosa che non sia loopback, a meno di passare `--allow-http`. `RELAYCTL_URL`
e `RELAYCTL_TOKEN` servono per chiamate singole.

### Comandi

`--json` stampa la risposta grezza per gli script; `--yes` salta le conferme.

| Comando | Cosa fa |
| --- | --- |
| `status` | Cosa sta facendo il relay ora |
| `doctor` | Controlli dal client (raggiungibilità, sfasamento dell'orologio) più la diagnosi del relay; un'uscita diversa da zero segnala un controllo fallito |
| `stats [--period 24h\|7d\|30d\|90d\|1y]` | Storico come mini-grafici |
| `users list\|show\|create\|disable\|enable\|disconnect\|new-token\|delete` | Gestisci gli account |
| `queues list`, `queues retry <utente>` | Messaggi in attesa; riprova ora |
| `reports list [--handled]`, `reports resolve <id>` | Segnalazioni di moderazione |
| `blocks list\|add\|remove` | Blocca un dominio o un account |
| `posts list`, `posts remove <id>` | Post indicizzati |
| `media list`, `media delete <utente> <id>` | File caricati |
| `relays list\|add\|remove` | Relay collegati |
| `servers` | Server del fediverso che scrivono di più a questo relay |
| `audit` | Modifiche amministrative e tentativi rifiutati |
| `settings`, `registrations open\|closed\|default` | Impostazioni e registrazione libera |
| `logs [--follow --level --search]`, `log-level <livello> [--minutes]` | Log dal vivo e suo livello |
| `reindex` | Ricostruisci l'indice di ricerca |
| `login`, `logout`, `saved` | Gestisci i relay salvati |

Lo storico registrato (`stats`, la pagina Statistiche del pannello) comincia la
prima volta che il relay gira con questa versione; i periodi precedenti restano
vuoti finché il relay non è rimasto acceso abbastanza da riempirli.

## Documentazione collegata

- [Deploy del relay](deploy_relay.md) — configurazione, TLS e monitoraggio
- [Specifica OpenAPI](../openapi.yaml) — gli endpoint `/admin` per esteso

# FAQ

## Qual è la versione attuale?

L'ultima versione stabile è nella [pagina delle release](https://github.com/redhunt07/Fedi3/releases/latest). L'app mostra la
propria versione, e l'eventuale versione più recente, in **Impostazioni →
Aggiornamenti client**. I pacchetti esistono per Linux, Windows e Android; quelli
iOS e macOS non sono ancora pubblicati.

## Che aspetto ha il client?

La Home è un solo feed, con le storie in alto. Su computer una barra laterale
apre Reel, Cerca, Chat, Notifiche, Relay, Impostazioni e Account; sul telefono le
sezioni principali sono nella barra in basso. Vedi gli
[screenshot nella guida dell'app](app_guide.md#screenshot).

## Il relay è un server social completo?

No. Il relay fornisce compatibilità ActivityPub (actor, inbox/outbox, webfinger,
nodeinfo) e routing verso i core degli utenti tramite tunnel. Non tiene le chiavi
private e non è un'istanza Mastodon: è un ponte.

## Posso usare solo P2P senza relay?

Sì. Il core si avvia anche senza relay: la configurazione accetta un `relay_ws`
vuoto e il tunnel viene semplicemente disattivato. In questa modalità hai chat e
sincronizzazione P2P, ma **non** sei raggiungibile dalle istanze del fediverso
tradizionale, che parlano solo ActivityPub su HTTPS. Per la federazione con
Mastodon/Misskey serve un relay (tuo o pubblico).

## Chi vede il mio token del relay?

Nessuno tranne il relay. Il client lo invia come bearer token sul tunnel; il relay
ne conserva solo l'hash SHA-256. Il token non viene mai scritto nei log.

## Dove sono salvate le chiavi private?

Nella directory dati del core: la firma avviene in locale. Il relay ne conserva solo una copia cifrata,
che si apre con la tua chiave di recupero, per recuperare l'account su un nuovo dispositivo.

Su Windows, Linux e macOS la chiave dell'account e la coppia di chiavi P2P sono
cifrate (AES-256-GCM) con una chiave del dispositivo che Fedi3 custodisce nel
portachiavi di sistema (Gestione credenziali di Windows, il portachiavi di Linux,
il portachiavi di macOS). Le chiavi scritte in chiaro dalle versioni precedenti
vengono cifrate al primo avvio dopo l'aggiornamento. Una copia della sola
directory dati quindi non apre più l'account: per spostarlo o salvarlo usa il
backup cifrato o il collegamento di un dispositivo dall'app. Su Android la
chiave del dispositivo è protetta dal Keystore di Android, e con essa è cifrata
anche la copia delle impostazioni usata in background.

## La chat è cifrata?

Sì, con crittografia ibrida post-quantum (X25519 + ML-KEM-768, vedere
[post_quantum.md](post_quantum.md)). I messaggi sono firmati con RSA e ML-DSA-65. Un
contatto o un dispositivo fermo a una versione precedente alla 1.0 deve aggiornare
per leggere i nuovi messaggi. Non c'è una garanzia completa di ratcheting/forward
secrecy. Ciò che il relay conserva per un dispositivo offline è sigillato con lo
stesso scambio ibrido.

Anche foto, video e file inviati in chat sono cifrati, con una chiave per ogni file che
viaggia solo dentro il messaggio. I file inviati prima di questa novità restano com'erano.
Per avere la certezza che nessuno si sia messo in mezzo, apri **Verifica sicurezza** dal menu
di una chat e confronta il numero o inquadra il codice QR del tuo contatto.

## La chat mostra lo stato di consegna e lettura?

Sì. Le chat dirette mostrano il nome dell'interlocutore, bolle con spunte di
consegna/lettura e badge E2E. Puoi avviare una chat dai follower reciproci,
creare un gruppo dalla stessa schermata, allegare media, reagire, rispondere,
inoltrare, fissare messaggi, copiare un link invito ed eliminare messaggi. Solo i
gruppi possono essere rinominati; le chat dirette mantengono il nome
dell'interlocutore. I gruppi hanno ruoli owner/admin/member.

## Le chiamate sono cifrate end-to-end?

Tra poche persone sì: ogni fotogramma audio e video riceve un secondo strato AES-GCM,
con una chiave che viaggia solo dentro i segnali cifrati della chiamata. Un contatto
fermo a una versione precedente alla 1.0, le conferenze con molti partecipanti e le
dirette hanno la sola cifratura di WebRTC. Vedi [post_quantum.md](post_quantum.md).

Le chiamate usano WebRTC con signaling E2E nella chat; i media viaggiano su una
connessione propria. Sono supportate chiamate audio/video 1:1 e di gruppo, con
condivisione schermo, dispositivi audio selezionabili e ICE restart. Su
Android/iOS puoi passare dalla fotocamera anteriore a quella posteriore; il bridge
Linux riporta `NotImplemented` per quel cambio. Serve comunque un relay TURN
quando un percorso diretto è impossibile.

## Ci sono suoni di notifica?

Sì. Il client include tre suoni: attività della timeline, messaggi di chat e
chiamate in arrivo.

## Android mantiene le notifiche quando l'app è chiusa?

Sì, senza configurare nulla. Google sveglia l'app quando arriva un messaggio o una
chiamata; il risveglio non contiene mittente né testo. In **Impostazioni → Sicurezza →
Notifiche in background** puoi scegliere invece un'app UnifiedPush, che disattiva
Google, o la connessione diretta.

La connessione diretta si usa anche senza i servizi Google o quando il relay non offre
il push. Tiene attivo un servizio foreground con un engine Flutter headless che interroga lo spool del relay per attività di timeline, chat e chiamate in arrivo e
risveglia il core locale solo quando c'è qualcosa da consegnare, con suoni distinti
per attività, chat e chiamate. Da Android 14 dichiara `remoteMessaging` e sotto usa
`dataSync`; Android 15 limita i servizi `dataSync` a sei ore al giorno. Un'ottimizzazione
batteria aggressiva può ritardare la consegna: consenti a Fedi3 di restare attiva
in background. Vedi la [guida dell'app](app_guide.md).

## Dove sono le impostazioni?

Le impostazioni sono divise per argomento: l'account (profilo, richieste di follow,
post salvati e programmati, inviti, pacchetti iniziali, importazione di chi segui),
privacy, sicurezza e moderazione, aspetto e lingua, traduzione, audio, aggiornamenti
del client, dispositivi collegati e backup. **Avanzate** contiene server, rete, relay e
strumenti per sviluppatori. Il campo in alto cerca tra tutte le opzioni. Gli annunci si
aprono dalla barra dell'app; le notifiche push sono sotto Sicurezza.

## Come scopro un relay?

Il client legge la directory pubblica condivisa in
[`relays/relays.json`](../../relays/relays.json), misura ogni relay dal tuo
dispositivo e li ordina per latenza misurata. Vedere
[relay_directory.md](relay_directory.md) per il formato e il processo di
contribuzione. Una voce della directory è solo un annuncio: il client valida
comunque il relay con una misura.

## Telemetria?

La diagnostica del client è opzionale e resta sul dispositivo (due file di log,
fino a 2 MiB ciascuno). Non c'è upload automatico su GitHub o su un altro server.
Gli utenti possono cancellare o esportare i log manualmente. Le statistiche del
relay e la discovery pubblica dei peer sono funzioni server separate, scambiate
via HTTP.

## Dove sono salvati i media?

Sul relay: backend locale, S3 o WebDAV, configurabile con
`FEDI3_RELAY_MEDIA_BACKEND`. Il core mantiene una cache locale con limiti di
spazio e TTL.

## Perché alcune richieste federate vengono rifiutate con 401?

Il relay e il core verificano obbligatoriamente la firma HTTP su ogni POST
federato, richiedono un `Digest` valido e rifiutano le attività firmate da un
attore diverso da quello dichiarato. Se un'istanza remota non firma correttamente,
viene rifiutata: è il comportamento corretto, non un bug.

## Infrastruttura P2P/ICE avanzata?

Stack opzionali sono disponibili in `deploy/p2p_infra` e `deploy/turn` (coturn per
il NAT traversal). Il relay può anche pubblicare un pool TURN da un file privato
di operatori; vedere [network_resilience.md](network_resilience.md#operatori-turn-della-comunità).

## Posso esporre direttamente la porta del relay?

Meglio di no. Metti il relay dietro un reverse proxy TLS e lascia
`FEDI3_RELAY_BIND=0.0.0.0:8787` raggiungibile solo dalla rete interna di Docker.
Se esponi la porta, abilita comunque TLS e imposta
`FEDI3_RELAY_TRUST_PROXY_HEADERS` di conseguenza.

## Come faccio un backup?

Vedi [ops_backup_restore.md](ops_backup_restore.md). Gli script leggono la
configurazione da `.env`, verificano l'archivio e applicano una retention. Il
backup dell'app contiene le impostazioni e le chiavi dell'account, cifrate con la
tua passphrase, e permette di entrare da un altro dispositivo; messaggi e media non
sono inclusi.

## Come aggiorno il client?

Apri **Impostazioni → Aggiornamenti del client**: l'app controlla le release
stabili su GitHub e verifica lo SHA256 prima di installare. Gli AppImage Linux
x86_64 si sostituiscono conservando un backup, Windows x64 scarica uno ZIP
verificato e Android installa l'APK solo quando il certificato di firma coincide.
I client precedenti alla 0.10.0 richiedono un primo aggiornamento manuale. Vedi
[aggiornamenti del client](updates.md).

## Perché le chiamate richiedono TURN e come viene instradato l'audio?

Le chiamate derivano gli endpoint coturn dall'host del relay quando il relay
pubblica `FEDI3_RELAY_TURN_*`; le chiamate solo STUN falliscono se un peer è
dietro VPN o NAT carrier-grade. Su desktop **Impostazioni → Audio** seleziona e
prova microfono e uscita, e la condivisione schermo invia microfono e audio di
sistema del PC come tracce separate. Le videochiamate mobile possono passare dalla
fotocamera anteriore a quella posteriore. Vedi la [guida dell'app](app_guide.md).

## Quali lingue sono disponibili?

L'interfaccia del client è disponibile in inglese e italiano; la cambi in
**Impostazioni → Aspetto e lingua**. La documentazione è bilingue: inglese in
`docs/`, italiano in `docs/it/`. Altre lingue sono benvenute come contributi:
[Adding a language](../../CONTRIBUTING.md#adding-a-language) elenca i passi.

## Come migro un account su un altro relay?

Apri **Relay → Sposta su un altro relay**, scegli un
relay dalla lista e conferma. L'app controlla prima il nuovo relay, mantiene i
follower e annuncia il trasloco solo quando il nuovo relay serve davvero il tuo
account; se il nuovo relay non funziona resti dove sei. Un **relay di riserva**
tiene il tuo nome prenotato su un secondo relay, così ti sposti lì con un tocco
quando il tuo smette di rispondere. I campi del core che stanno dietro
(`previous_public_base_url`, `previous_relay_token`, `legacy_aliases`) sono
descritti in [core locale e modalità P2P](deploy_core.md).

## Posso usare più di un account?

Sì. **Impostazioni → Account su questo dispositivo** elenca gli account e ne
aggiunge un altro. Ne è aperto uno alla volta; gli altri restano separati, ognuno
con chiave, token e dati propri, e non ricevono notifiche né chiamate finché non
li apri. **Importa chi segui** legge il file CSV esportato da Mastodon.

## Chi può leggere un post per gli amici o una comunità privata?

Solo gli amici della tua lista, o i membri della comunità. Questi post sono cifrati
da un capo all'altro come la chat, viaggiano solo tra dispositivi Fedi3 e non
vengono mai pubblicati: non compaiono nelle ricerche, nelle pagine pubbliche dei
relay né su altri server. Chi usa Mastodon o Misskey non può riceverli.

## Che cosa trova la ricerca?

Solo i post pubblici: subito quelli sul tuo dispositivo, poi quelli dei relay
Fedi3, uniti per data. I post per i follower, quelli diretti, quelli per gli amici
e le chat non vengono mai cercati. I filtri (account, media, link, sondaggi,
periodo) raggiungono i post che non sono sul dispositivo solo se il tuo relay usa
la 0.20.0 o successiva; **Solo questo dispositivo** cerca senza interrogare il relay.

## Posso leggere i siti di notizie in Fedi3?

Sì, dalla 1.0. **Notizie** legge i feed di siti, blog e giornali (RSS, Atom, JSON Feed)
dentro l'app, con cartelle e importazione ed esportazione OPML. Le tue fonti e ciò che
hai letto ti seguono sugli altri dispositivi, cifrati; gli articoli vanno direttamente
dal sito al tuo dispositivo, quindi il relay non sa che cosa leggi. Vedi la
[guida dell'app](app_guide.md#timeline).

## L'app mi chiede di creare una nuova chiave di recupero. Perché?

Gli account creati prima della 1.0 hanno una chiave di recupero che non resiste a un
computer quantistico. Apri **Sicurezza → Mostra chiave di recupero → Crea una nuova
chiave** e salva quella nuova: la vecchia smette di funzionare. Account, contatti e
messaggi restano come sono.

## Sondaggi, citazioni e limiti alle risposte funzionano con Mastodon?

Sondaggi e voti funzionano nei due sensi con Mastodon e i server che lo seguono; i
follower ricevono i totali, mai chi ha votato cosa. Una citazione è mostrata come
citazione da Mastodon, Misskey e le loro famiglie, e come link altrove. La scelta
di chi può rispondere o citare è rispettata da Fedi3, Mastodon e GoToSocial; altri
server possono ignorarla, ma una risposta non consentita non ti viene mostrata.

## Perché un post programmato non è uscito all'ora scelta?

Un post programmato resta sul dispositivo su cui è stato scritto ed esce quando
Fedi3 è in funzione lì. Se il dispositivo era spento a quell'ora, il post esce
appena Fedi3 riparte.

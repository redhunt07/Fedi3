# Sincronizzazione chat multi-dispositivo, accesso QR e proprietà delle chiamate

Questo documento descrive il modello multi-dispositivo implementato da Fedi3:
un account (una identità attore) può essere usato da più client, la cronologia
delle chat viene replicata su ogni client collegato e una chiamata appartiene al
client che la accetta. È anche il contratto di implementazione per il core, il
relay e il client Flutter.

## Obiettivi

- Collegare un secondo client a un account esistente senza perdere l'identità
  dell'attore, i follower, i post o le chiavi di cifratura.
- Sincronizzare messaggi diretti e di gruppo, modifiche, eliminazioni, reazioni,
  ricevute e segnalazione delle chiamate su ogni client collegato dell'account.
- Consegnare gli envelope chat a un client che era offline quando sono stati
  inviati.
- Lasciare che ogni client collegato squilli per una chiamata in arrivo, ma far
  sì che esattamente un client possieda la chiamata: quando un client risponde,
  gli altri smettono di squillare e non possono entrare due volte nella stessa
  chiamata.
- Impedire al relay di leggere il contenuto delle chat o la chiave privata
  dell'account.

## Identità dell'account

Un account è identificato dal suo URL attore ActivityPub e dalla sua chiave di
firma RSA. Ogni client dello stesso account deve usare la stessa chiave privata
RSA, altrimenti i server remoti rifiutano le firme degli altri client. Anche la
identità chat deve essere condivisa, perché gli envelope
chat sono cifrati una sola volta per l'account e consegnati a ogni client
dell'account.

Il pacchetto di identità trasferito a un nuovo client contiene:

- `identity_private_key_pem`: la chiave privata RSA dell'attore;
- `chat_identity_public_b64` e `chat_identity_secret_b64`: l'identità chat, da cui
  derivano le chiavi di cifratura ibrida e di firma ML-DSA-65;
- la configurazione dell'account (username, dominio, URL base pubblico, URL
  WebSocket del relay e token del relay);
- il profilo dell'account e le impostazioni di moderazione (nome visualizzato,
  descrizione, avatar e banner, campi del profilo, approvazione manuale dei
  follower, domini e attori bloccati, relay AP, modalità di consegna dei post),
  così il client collegato si presenta e si comporta come quello originale;
- `chat_snapshot` (solo per l'abbinamento QR): lo stato attuale delle chat del
  client di origine, così il nuovo client parte con gli stessi thread, messaggi,
  reazioni, ricevute, pin e segnali di chiamata invece di una cronologia vuota.

Le chiavi dei [formati post-quantum](post_quantum.md) derivano dall'identità chat
condivisa e non vengono trasferite a parte.

I valori specifici del dispositivo (peer id P2P, indirizzo di bind locale, token
interno, directory dati locale) non vengono trasferiti. Ogni client mantiene i
propri.

### Envelope di identità sigillato

I pacchetti di identità vengono sempre sigillati prima di lasciare il
dispositivo. L'envelope è JSON:

```json
{
  "v": 2,
  "alg": "aes-256-gcm",
  "kdf": "hkdf-sha256",
  "salt_b64": "...",
  "nonce_b64": "...",
  "ciphertext_b64": "...",
  "mac_b64": "..."
}
```

La chiave AES-256 deriva con HKDF-SHA256 da una chiave di recupero indipendente
per il blob account oppure dal segreto casuale del QR. Il token relay serve
soltanto per autenticarsi e non cifra più le identità. L’app mostra la chiave di
recupero unita al token relay, come `<chiave di recupero>.<token relay>`: un solo
valore da conservare, alla creazione dell’account e nelle impostazioni Sicurezza.
Per un nuovo client serve quel valore, oppure le due parti salvate separatamente
da una versione precedente alla 0.12.17, oppure QR o backup.
Un recupero fallito non genera nuove identità sostitutive.

I pacchetti versione 3 differiscono solo nella chiave di recupero, cioè lo SHA-256 di
`fedi3-identity-recovery/v3:`, la chiave della versione 2, `:` e
`chat_identity_secret_b64`. I nuovi account la usano subito; quelli esistenti passano
quando l'utente crea una nuova chiave. Il relay risponde `409` a una versione precedente
a quella conservata.

Il relay riceve soltanto l'identificatore SHA-256 del segreto QR, con dominio
`fedi3-pair-id/v2:`, codificato base64url senza padding. Il segreto originale
rimane nel QR. Le specifiche esatte della derivazione sono nel documento inglese.
Gli upload v1 sono rifiutati; i vecchi blob sono conservati per la migrazione ma
non vengono serviti. Il client esistente aggiornato riscrive il proprio blob v1
con le stesse chiavi locali. Ciò non annulla eventuali esposizioni storiche.

## Endpoint del relay

Tutti gli endpoint seguenti sono serviti dal relay. `Authorization: Bearer
<token>` usa il token del relay dell'account; il relay memorizza solo il suo hash
SHA-256, quindi il token non è mai leggibile a riposo.

### Blob di identità dell'account

- `PUT /_fedi3/users/:user/identity`: memorizza o sostituisce l'envelope di
  identità sigillato dell'account. Corpo: l'envelope qui sopra. Risposta: `204`.
- `GET /_fedi3/users/:user/identity`: restituisce l'envelope sigillato o `404`.

Un client carica l'envelope solo quando il relay non ne ha uno, quindi il primo
client di un account stabilisce l'identità canonica. Un nuovo client lo scarica
durante l'accesso manuale e avvia il core con le chiavi trasferite.

### Sessione di abbinamento QR

- `PUT /_fedi3/pair/:code?user=:user`: memorizza un pacchetto di abbinamento
  sigillato per un codice di breve durata. Risposta: `204`. Il pacchetto è
  l'envelope di identità con la configurazione dell'account e lo snapshot chat
  dentro il testo cifrato. Le sessioni scadono dopo dieci minuti.
- `GET /_fedi3/pair/:code`: restituisce il pacchetto sigillato senza
  autenticazione (il codice è un segreto di 128 bit) oppure `404`/`410` se
  manca/scaduto.
- `GET /_fedi3/pair/:code/status`: `{"scanned": true}` dopo che un altro
  dispositivo ha letto il pacchetto. Chi mostra il QR lo usa per confermare la
  lettura.

Il client già autenticato mostra un codice QR contenente
`fedi3://pair?relay=<relay-base>&code=<code>`. Prima di mostrarlo esporta il
proprio pacchetto di identità (chiavi di identità, configurazione dell'account e
snapshot chat), lo sigilla con il codice e lo carica sul relay. Il dispositivo
non ancora autenticato scansiona il QR, scarica il pacchetto sigillato, lo
decifra e avvia il proprio core con l'identità trasferita e lo snapshot chat.

Un nuovo computer non ha bisogno della fotocamera. Mostra `fedi3://link?code=<code>`
con un proprio segreto casuale di 128 bit e chiede ogni tre secondi
`GET /_fedi3/pair/<hash del codice>` ai relay dell'elenco, più uno scritto
dall'utente. Il telefono già autenticato scansiona quel QR, chiede conferma, sigilla
il pacchetto con il codice e lo carica sul relay dell'account, come sopra. I relay
vedono solo l'hash, e un pacchetto che non si apre con il codice viene ignorato. Il
client autenticato può anche copiare il suo codice `fedi3://pair`, da incollare sul
computer.

### Spool di consegna chat

- `POST /users/:user/_fedi3/chat/inbox` (l'endpoint esistente per gli envelope
  chat): il relay aggiunge l'envelope allo spool del destinatario prima di
  inoltrarlo a un client online. La risposta è `202` anche quando nessun client
  è connesso.
  Lo stato online (`thread_id` che inizia con `presence:`) viene solo inoltrato,
  mai memorizzato.
- `GET /_fedi3/chat/spool?user=:user&after=:id&limit=:n`: restituisce gli
  envelope memorizzati per l'account dopo l'id di spool indicato, dal più vecchio
  al più recente, come
  `{"items":[{"id":1,"envelope":{...}}],"latest_id":1}`. Con `wait=:secondi` (al
  massimo 55) il relay trattiene la richiesta finché arriva un envelope. Con
  `account=:cursore` risponde anche quando lo stato dell'account è più recente.
  `pq=:keyid` indica le chiavi ibride del client. La risposta aggiunge `account_cursor`
  e `pq.ready`.

Gli envelope vengono eliminati dopo 90 giorni e limitati per account, così lo
spool non cresce senza limite. Lo spool memorizza solo testo cifrato.

Da Fedi3 0.12.16 il payload cifrato della chat può portare anche le emoji
personalizzate usate nel messaggio, ciascuna come nome e URL dell'immagine. Il
campo è opzionale e additivo, quindi non cambia né l'envelope né la cifratura; il
destinatario mostra le emoji del mittente da lì e ripiega sulla propria cache di
emoji per i messaggi inviati da client più vecchi, che non lo allegano.

### Stato di un account con più dispositivi

Ogni dispositivo comunica solo il proprio stato e i contatti uniscono quelli dei
dispositivi di un account: vince occupato su uno qualsiasi, poi online, AFK e
offline. Un dispositivo ripete il suo stato ogni minuto e non conta più dopo 150
secondi.

Con **Online** scelto, un dispositivo è occupato durante chiamate, live, storie e
reel; AFK quando l'app è in background o dopo 5 minuti senza tocchi, movimenti del
mouse o tasti, a meno che un video o un audio sia in riproduzione; altrimenti online.
Uno stato scelto a mano (occupato, AFK, offline) non cambia mai da solo e vale per
quel dispositivo.

Un'app Android in background ferma il core. Il suo servizio aggiunge `presence=away`
(o `busy`) alla lettura dello spool finché l'interfaccia è aperta. Quando nessun
client dell'account è connesso, il relay risponde a un envelope di stato con
`X-Fedi3-Recipient-Presence: away`, così il telefono non viene svegliato. Un'app
chiusa smette di dirlo e risulta offline entro pochi minuti.

## Prima sincronizzazione

Un dispositivo appena collegato, con il QR o con l'accesso manuale a un account la cui
identità è sul relay, mostra l'avanzamento della copia al posto della home.
`POST /_fedi3/sync/initial` la inizia e `GET` la segue: `percent` e, per `account`, `chat`
e `history`, se sono completi (`done`) e quanti elementi (`items`) sono arrivati. Lo stato
dell'account e lo spool delle chat devono essere completi. La cronologia degli altri
dispositivi si aspetta al massimo 20 secondi se nessuno risponde, perché possono essere
spenti. Dopo 15 secondi, anche senza relay, l'utente può aprire comunque l'app: la copia
continua.

Quello che è successo prima del collegamento è storia. I messaggi più vecchi, e quelli
scritti dall'account stesso, arrivano all'app come eventi `chat` di tipo `sync`, che
aggiornano le schermate aperte senza avvisi. Una menzione trovata nei vecchi post di un
account seguito prende la data del post e non genera avvisi.

Il pacchetto di abbinamento porta `chats_read`, fino a quando ogni conversazione è stata
letta sul dispositivo di origine. Se manca, tutto quello che c'è già risulta letto.

## Endpoint del core

- `GET /_fedi3/identity/export` (token interno): restituisce
  `{"public_key_pem","private_key_pem","chat_identity_public_b64","chat_identity_secret_b64"}`.
- `GET /_fedi3/chat/snapshot` (token interno): restituisce lo stato delle chat
  usato dal pacchetto di abbinamento QR:
  `{"v":1,"threads":[],"members":[],"messages":[],"statuses":[],"reactions":[],
  "pins":[],"call_signals":[],"truncated":false,"stories_seen":[]}`. I messaggi sono limitati ai
  10.000 più recenti (o a circa 8 MB di JSON); `truncated` segnala quando i
  messaggi più vecchi sono stati esclusi.
- `POST /_fedi3/chat/snapshot` (token interno): importa uno snapshot in modo
  idempotente. Thread, membri, messaggi, stati, reazioni, pin e segnali di
  chiamata vengono uniti al database locale; i duplicati vengono ignorati.
- La configurazione di avvio del core accetta `identity_private_key_pem`,
  `chat_identity_public_b64` e `chat_identity_secret_b64`. Quando la chiave
  privata è fornita diventa l'identità locale; quando le chiavi chat sono
  fornite e il database locale non ne ha, diventano l'identità chat locale.
- Il bundle chat non pubblica prekey. Gli envelope sono cifrati con la chiave di
  identità chat dell'account, quindi ogni client collegato può decifrarli. Le
  prekey restano supportate per decifrare envelope prodotti da client
  precedenti.

## Replicazione delle chat

Ogni client tiene aperta una richiesta sullo spool chat con il token dell'account
e applica localmente i nuovi envelope:

1. scarica gli envelope dopo il cursore memorizzato;
2. verifica e decifra ogni envelope;
3. memorizza il payload attraverso lo stesso percorso di ingresso usato dalla
   consegna live;
4. emette un evento UI `chat` così le schermate aperte si aggiornano;
5. avanza il cursore.

Un envelope di cui non si può scaricare la chiave del mittente viene conservato e
riprovato, sempre più di rado, per sette giorni.

Ogni client registra inoltre i messaggi che ha memorizzato o modificato. Gli altri
leggono quel registro via P2P (`/.fedi3/device/chat?after=:seq`) ogni 30 secondi quando
sono entrambi online, cifrato con la chiave condivisa. Così un nuovo client riceve la
cronologia completa e ciò che lo spool non contiene più. Una conversazione eliminata non
torna da un altro client.

Il cursore è persistito per client. Un client appena collegato parte dal più
vecchio envelope ancora nello spool, il che gli dà la cronologia recente anche
quando gli altri client sono offline.

I payload chat originati da un client vengono consegnati anche allo spool
dell'account stesso (copia di self-sync), così i messaggi inviati da un client
compaiono su ogni altro client dell'account. Questo vale per messaggi, modifiche,
eliminazioni, reazioni, ricevute e segnalazione delle chiamate.

## Chiamate

Gli inviti alle chiamate vengono consegnati a ogni client collegato del
destinatario attraverso lo spool. Ogni client squilla. Quando un client
risponde, invia un segnale `accept`; il core lo copia nello spool dell'account,
così gli altri client del destinatario vedono l'accept e chiudono la finestra di
squillo. Un client già in chiamata non squilla di nuovo. Il chiamante mantiene
come peer della chiamata il primo client che ha accettato e ignora le accettazioni
successive.

Una chiamata è quindi posseduta da esattamente un client, mentre ogni client ha
la possibilità di rispondere.

Ogni segnale che conclude una chiamata (`accept`, `decline`, `reject`, `leave`)
viene conservato sugli altri client, anche quando indica l'altra persona; SDP e
ICE no. La finestra di squillo si chiude quando il chiamante rinuncia o quando
questo account risponde o rifiuta su un altro client.

## Attività degli altri client

Un client in diretta o in chiamata invia un payload `device_activity` allo spool
del proprio account all'inizio, ogni 60 secondi e alla fine. È effimero: nulla
viene salvato in una conversazione. Gli altri lo accettano solo dal proprio
account e da un altro dispositivo, lo ignorano se ha più di 150 secondi e lo
dimenticano dopo 150 secondi senza notizie, così un client andato in crash non
risulta occupato a lungo. `GET /_fedi3/devices/activity` elenca le attività;
l'app segnala le chiamate con `POST`, il core segue le proprie dirette.

L'annuncio di una diretta appartiene al core, che lo elimina quando la diretta
finisce, quando l'app smette di interrogarlo per 60 secondi e, dopo un crash, al
riavvio. L'annuncio di una diretta non in corso su quel client è rifiutato con
`409`. `GET /_fedi3/timeline/lives` mostra la diretta del proprio account solo
finché un client la segnala, con `fedi3LiveHere` vero sul client che trasmette.

L'account può guardare la propria diretta da un altro client. Le richieste di
ingresso arrivano a tutti i client: risponde solo chi trasmette, e `to_device`
nei suoi segnali indica il client destinatario.

## Storie già viste

Il core conserva quali storie e reel l'account ha già visto (`stories_seen` nel
database locale, per 30 giorni) e invia quelli nuovi, pochi secondi dopo la visione, in
un payload `stories_seen` allo spool del proprio account. È cifrato come un messaggio di
chat e non entra mai in una conversazione. Gli altri lo accettano solo dal proprio
account; ciò che non è stato possibile inviare viene ritentato, anche dopo un riavvio. I
client precedenti a questa versione lo ignorano. `GET /_fedi3/stories/seen` elenca le
note viste, `POST` ne aggiunge, e l'evento UI `stories_seen` avvisa che un altro client
ne ha aggiunte. Un nuovo dispositivo riceve l'elenco completo con lo snapshot delle chat
del QR, e di nuovo con la prima pagina della cronologia che legge da un altro
dispositivo.

Il dispositivo che li ha guardati lo dice anche agli autori, con una `View` ActivityPub
firmata e indirizzata al solo autore, il cui `object` è l'elenco delle note. I dispositivi
dell'autore contano ogni persona una volta e si scambiano le visualizzazioni
(`object_views`, una famiglia estesa dello stato dell'account). Di un reel si conserva solo
un'impronta di chi guarda, e il numero è pubblicato come `views` nella sua Note.
`GET /_fedi3/views?object=` dà il numero e, per le storie dell'account, chi le ha viste;
l'evento UI `post_views` avvisa che un post ne ha una nuova.

## Media degli altri client

L'app chiede i media dell'account al core locale. Se il file o la sua anteprima
mancano, il core li chiede prima al relay e poi agli altri client via P2P. In
modalità solo P2P il relay non viene usato.

## Limitazioni

- La cronologia più vecchia della ritenzione dello spool del relay è disponibile
  su un nuovo client tramite il pacchetto di abbinamento QR, che porta uno
  snapshot delle chat, oppure da un altro client online e raggiungibile via P2P.
- Gli account senza relay (modalità solo P2P) mantengono la consegna diretta
  esistente e non usano lo spool; la cronologia multi-dispositivo è best effort.
- Per un account creato prima del supporto multi-dispositivo, il primo client
  avviato pubblica la propria identità. Se un client nuovo si avvia prima che il
  client originale abbia pubblicato, usare l'abbinamento QR: trasferisce
  l'identità originale ed evita una chiave dell'account non corrispondente.

### Isolamento delle code e dei dispositivi (14 novembre 2026)

Il relay verifica schema e firma RSA del mittente prima di accettare un envelope
chat. I limiti di righe e byte sono atomici: una coda piena rifiuta nuovi elementi
senza eliminare quelli accettati. La cancellazione account comprende identità,
sessioni QR, coda chat e tutte le registrazioni push; i lock impediscono scritture
tardive dopo la cancellazione.

Ogni installazione push ha il proprio `installation_id`; la revoca usa
`X-Fedi3-Push-Installation` e riguarda solo quel dispositivo. Le vecchie richieste
senza ID modificano soltanto lo slot legacy. Il limite è 32 installazioni attive.
I client desktop mantengono il core quando nascosti; Android lo delega al servizio
background, preservando le chiamate. Un avvio fallito non avanza il cursore della
coda, che è separato per account e relay.

I post propri sono dati permanenti: il core conserva gli alias autore attuali e
precedenti in `local_meta` e li esclude dalla pulizia della cache per TTL, numero
e byte, anche nei vecchi record privi di `actor_id`. Questo non modifica lo stato
di pin mostrato nell’interfaccia.


## Identità e sincronizzazione dello stato sociale

Un account è identificato dall’URL completo dell’attore e dalla chiave RSA. Lo
stesso nome su relay diversi identifica account distinti. I peer ID identificano
i dispositivi: la directory li raggruppa sotto l’attore. Per aggiungere un secondo
dispositivo bisogna abbinarlo o importare l’identità esistente. Una nuova chiave
con lo stesso nome e token non può sostituire l’account già registrato.

La directory locale è vincolata ad attore e chiave pubblica. Le directory storiche
compatibili restano al loro posto; i nuovi account usano percorsi distinti per
attore. Una chiave importata diversa, una directory appartenente a un altro
attore o una chiave mancante su un account esistente interrompono l’avvio senza
sovrascrivere l’identità.

I dispositivi abbinati replicano campi del profilo, follower, seguiti, richieste,
post propri, outbox, reazioni e metadati degli allegati. I record AES-256-GCM sono
cifrati con una chiave derivata dall'identità di chat condivisa dai dispositivi
collegati (vedi [post_quantum.md](post_quantum.md)) e firmati RSA. Il
relay conserva record opachi tramite GET/PUT autenticati
`/_fedi3/account/{user}/state`; i peer dello stesso account li scambiano anche via
`/.fedi3/device/account` con richieste firmate. I file multimediali restano nel
backend configurato: questa sincronizzazione non copia file locali arbitrari e
non sostituisce il backup completo.

Da Fedi3 0.20.0 si replicano anche gli hashtag seguiti e le liste di persone, e si
possono aggiungere altre famiglie di record senza rompere i dispositivi che non le
conoscono. Un relay conserva un record di qualsiasi famiglia ben formata (lettere
minuscole e `_`, al massimo 64 caratteri) senza conoscerla, con lo stesso controllo
di firma e la stessa quota. Li consegna solo a un client che li chiede con `ext=1`,
e un client salta le famiglie che non conosce; le rilegge dalla prima saltata quando
un aggiornamento gliene insegna altre. Lo stesso `ext=1` vale tra peer. I dispositivi
su 0.12.x non lo chiedono mai, quindi continuano a funzionare e non ricevono questi
record. Un relay su 0.12.x li rifiuta: il dispositivo invia il resto come sempre e
riprova con questi ogni 6 ore.

Il lettore di notizie usa la stessa strada per due famiglie: `news_feeds` (i feed
seguiti, con nome, cartella e il momento prima del quale tutto conta come letto) e
`news_marks` (gli articoli letti uno per uno o salvati, con ciò che serve a mostrare
un articolo salvato anche dove il suo feed non c'è più). Gli articoli non vengono
replicati: ogni dispositivo li scarica dai siti, quindi né il relay né gli altri
dispositivi li trasportano. I segni di lettura più vecchi di 45 giorni vengono
tolti su ogni dispositivo.

I campi del profilo aggiunti da ora in poi viaggiano come righe di `profile_extras`; il
primo è l'immagine dietro la pagina (`background_url`, `background_media_type`), poi i
post fissati (`pinned`) e lo stile della pagina (`style:accent`, `style:frame`, ...). Un
dispositivo non aggiornato si ferma a un campo della famiglia `profile` che non conosce,
mentre una famiglia intera la salta.

Le modifiche si uniscono per record e per singolo campo del profilo. Rimozioni
offline persistono come tombstone; un vecchio post modificato non annulla una
cancellazione. Le scritture locali concorrenti al download vengono conservate.
Le conferme riguardano soltanto la revisione caricata. I cursori sono distinti
per relay; un cambio di relay ripubblica tutto lo stato conservato. Gli errori
lasciano intatti i dati locali e sono visibili nelle impostazioni di rete.

Record e tombstone dell’account non scadono. Il relay rifiuta atomicamente nuovi
caricamenti oltre quota senza espellere dati sociali: 1.000.000 record e 1 GiB
per account per impostazione predefinita. Opzioni:
`FEDI3_RELAY_ACCOUNT_MAX_ROWS` (1.000–2.000.000),
`FEDI3_RELAY_ACCOUNT_MAX_BYTES` (1 MiB–16 GiB). L’eliminazione dell’account elimina
anche replica e chiave vincolata. La retention dello spool chat resta separata.

I vecchi client che firmano le ricevute dei forward possono provare la chiave
tramite una sfida fresca sul tunnel. Lasciare disattivata l’opzione di compatibilità
`FEDI3_RELAY_ALLOW_LEGACY_TUNNELS=true`, che aggira questa protezione.


La presenza del dispositivo sul relay è legata alla connessione autenticata e
al peer ID, non al solo nome dell’account. Gli heartbeat scadono dopo 150 secondi;
la disconnessione elimina subito la sessione attiva. I contatti storici restano
nella directory come offline. Le connessioni dei dispositivi abbinati restano
aperte contemporaneamente, con un target corrente per i forward pubblici.

L’invio chat conferma una scrittura atomica di messaggio e coda locale. Le
consegne rapide possono essere confermate entro due secondi; gli altri destinatari
restano in coda. `client_message_id` si riutilizza in caso di risposta ambigua:
lo stesso identificativo con testo diverso viene rifiutato. La presenza usa URL
completi degli attori e non attribuisce lo stato online ai classici utenti AP
omonimi privi di una presenza propria.

## Notifiche personali (0.12.2)

La replica cifrata `personal_notifications` contiene soltanto attività classificate come notifiche personali, escludendo le normali attività della timeline. Ogni dispositivo importa l’attività nella propria inbox senza ripetere gli effetti federativi. Lo storico viene recuperato senza nuovi avvisi.

Gli avvisi da mostrare sono registrati nel solo database locale. `POST /_fedi3/notifications/claim` li assegna atomicamente alla UI o al servizio in background, senza marcarli letti nella schermata notifiche. Replay e riavvii non assegnano nuovamente lo stesso evento.

La risposta autenticata dello spool relay include anche il cursore opaco `notifications_cursor`. Il poller Android esistente risveglia il core quando cambia, richiede la sincronizzazione e conferma il cursore solo dopo l’importazione. I provider push esterni restano opzionali e configurabili; rimangono applicabili le restrizioni del sistema operativo durante sospensioni prolungate.

Relay e peer recenti richiedono `notifications=1`; i client precedenti continuano a ricevere i record già supportati. Al primo aggiornamento si azzera soltanto il cursore di replica per recuperare lo storico saltato dai client precedenti. Identità, post, relazioni e chat locali sono conservati. Aggiornare il relay prima dei client 0.12.2.

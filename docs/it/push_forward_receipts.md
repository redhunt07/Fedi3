# Push nativi e forward verificabili

Fedi3 supporta notifiche push native su Android e iOS e un registro
transazionale dei forward le cui voci possono essere verificate in modo
indipendente dall'operatore del relay. Questa pagina copre i connettori mobile,
il contratto relay/gateway, i formati delle ricevute e gli strumenti di verifica.
Per la policy di retention e trasparenza lato relay, vedere
[network_resilience.md](network_resilience.md).

## Connettori mobile

Un push sveglia l'app quando è chiusa. Dice solo che c'è qualcosa da leggere:
non contiene mittente, conversazione o testo. L'app poi prende i contenuti dal suo
relay e mostra la vera notifica di chat, chiamata o attività.

### Android

Funziona senza configurare nulla. L'app sceglie come farsi svegliare in quest'ordine:

1. **Google**, predefinito. L'app si registra con i servizi Google del telefono
   tramite Web Push (`embedded-fcm-distributor`). Non ci sono progetti Firebase,
   `google-services.json` o account Google del relay: la registrazione è legata alla
   chiave VAPID pubblica del relay, quindi ogni relay può svegliare i propri utenti.
2. **UnifiedPush**, per chi lo preferisce. In **Impostazioni → Sicurezza → Notifiche
   in background**, **Come arrivano le novità** elenca le app UnifiedPush presenti
   sul telefono (ad esempio ntfy). Sceglierne una toglie la registrazione da Google.
3. **Connessione diretta**, il servizio permanente descritto
   [più sotto](#modalità-solo-push-integrata-senza-app-di-terze-parti). Si usa quando
   viene scelta, quando il telefono non ha i servizi Google e quando il relay non
   offre il push. Un account senza relay la usa sempre e tiene acceso il core, perché
   nessuno potrebbe inviare il risveglio.

Il servizio permanente si spegne solo quando si è visto che il push funziona: il
relay ha accettato l'indirizzo e un risveglio è davvero arrivato. Per questo il
relay ne invia uno subito dopo ogni registrazione. Da quel momento è il risveglio ad
avviare il servizio, che si ferma da solo dopo 30 secondi senza niente da fare. Se
l'indirizzo viene rifiutato o revocato, torna il servizio permanente.

Il risveglio è cifrato per il telefono (RFC 8291). Google o l'app UnifiedPush vedono
che un telefono viene svegliato e quando, non da chi né perché. Android può ritardare
i risvegli che spesso finiscono senza una notifica visibile.

### iOS

Il push è opt-in in **Impostazioni → Sicurezza → Notifiche push** e richiede un relay
con un gateway configurato.

Su iOS, registrazione/rotazione del dispositivo APNs, fallimento della
registrazione e callback delle notifiche in background sono implementati in
`AppDelegate.swift`. I callback nativi restano in coda finché Dart è pronto. Al
massimo otto callback possono essere in attesa; ciascuno si completa una sola
volta, con un fallback nativo di 25 secondi. Dart unisce i wakeup e usa una
finestra di sync limitata, rilasciando un core avviato in background. La consegna
e l'esecuzione da parte del sistema operativo restano discrezionali. Credenziali
mancanti o bloccate rimandano il sync senza sostituire un profilo. Le credenziali
push usano la classe Keychain device-only, after-first-unlock; abilitare il push
risalva in quella classe le credenziali relay iOS esistenti.

Il rinnovo dell'endpoint viene ritentato quando la UI torna in primo piano. La
disattivazione locale blocca subito i callback e richiede revoca al relay e
deregistrazione nativa. Cambi di account e di relay invalidano lo scope della
registrazione. La revoca sul relay può fallire offline: il connettore locale resta
disabilitato e la registrazione sul server scade dopo 180 giorni, o appena il
servizio push dice che l'indirizzo non esiste più. Ogni installazione ha un
`installation_id` indipendente conservato nel portachiavi del sistema. Per ogni
account si conservano fino a 32 registrazioni attive. `DELETE` porta
`X-Fedi3-Push-Installation` e revoca solo quel dispositivo. Le richieste senza
identificatore modificano solo lo slot storico.

## Configurazione del relay e protocollo

Per Android non c'è nulla da configurare. Il relay crea la propria chiave VAPID al
primo uso, la conserva nel database e parla direttamente con i servizi push. Gli serve
l'uscita HTTPS verso di loro (`fcm.googleapis.com` per Google). Un backup del database
comprende la chiave; se la chiave va persa, le app si registrano di nuovo da sole.

- `FEDI3_RELAY_PUSH_PROVIDERS`: `unifiedpush,apns` per impostazione predefinita.
  `unifiedpush` copre Google e le app UnifiedPush. `apns` vale solo con un gateway.
  Un valore vuoto spegne il push e le app Android usano la connessione diretta.

Apple richiede le credenziali di un team Apple, quindi passa da un gateway fornito
dall'operatore (quello di questo repository non parla con Apple):

- `FEDI3_RELAY_PUSH_GATEWAY_URL`: endpoint HTTPS pubblico che implementa il
  contratto seguente.
- `FEDI3_RELAY_PUSH_GATEWAY_TOKEN`: almeno 32 caratteri casuali, condivisi con
  quel gateway.

`FEDI3_RELAY_PUSH_VAPID_PUBLIC_KEY` non viene più letta.

`GET /_fedi3/relay/push-config` espone solo impostazioni enabled/provider/VAPID
pubblico. `PUT /_fedi3/relay/push/{username}` richiede il Bearer token
dell'account e accetta:

```json
{"provider":"unifiedpush","token":"https://push.example/opaque-endpoint","webpush_keys":{"pub_key":"BASE64URL_P256","auth":"BASE64URL_AUTH"}}
```

`webpush_keys` si può omettere per i distributori basati su topic come ntfy.

Per APNs usare `{"provider":"apns","token":"HEX_DEVICE_TOKEN"}` senza chiavi Web
Push. La registrazione richiede un account abilitato, valida la forma di
provider/token/chiavi e rifiuta destinazioni push HTTP private. La registrazione
dura 180 giorni. `DELETE` lo revoca; una `GET` autenticata restituisce
solo `pending_items`. Token e metadati di cifratura non sono mai restituiti dalle
API pubbliche di discovery.

Il primo risveglio parte subito dopo una registrazione, così l'app sa se il push
funziona (al massimo dieci al minuto per account). I successivi partono subito; due
per lo stesso account entro cinque secondi diventano uno alla fine della pausa, così
una chiamata subito dopo un messaggio squilla comunque. Ciascuno viene ritentato dopo
uno e quattro secondi se il servizio push non risponde. Una risposta 404 o 410 toglie
la registrazione. I fallimenti non eliminano lo spool.

Per APNs il gateway riceve una POST HTTPS autenticata con:

```json
{"provider":"apns","token":"HEX_DEVICE_TOKEN","event":"sync","ttl_secs":86400}
```

Deve usare team/key/topic appropriati e l'endpoint sandbox o production, con payload
`{"aps":{"content-available":1},"fedi3":{"event":"sync"}}`,
`apns-push-type: background`, priorità 5 e un identificatore di coalescing. Il gateway
deve autenticare il chiamante, unire i retry e rispettare il TTL; conosce la
destinazione del dispositivo, non i contenuti della chat né le credenziali
dell'account.

## ntfy self-hosted

Un relay può anche offrire un server ntfy a chi sceglie UnifiedPush. Il profilo
Compose `push` avvia `ntfy` e `push_gateway`; impostare `FEDI3_NTFY_BASE_URL` nel
`.env` privato di quel relay. `deploy/push_gateway/Caddyfile.example` mostra due
layout:

- Un sottodominio dedicato (richiede un record DNS): `ntfy.example.org`.
- Stesso dominio del relay, per relay senza sottodomini DNS: ntfy sotto `/ntfy`.

Le app che non restituiscono chiavi di cifratura ricevono `{"event":"sync"}` in
chiaro. `push_gateway` (`crates/fedi3_push_gateway`) parla con gli stessi servizi e
resta per i relay precedenti a questa modifica, che non svegliano i telefoni da soli.

## Modalità solo-push integrata (senza app di terze parti)

Android ha anche una modalità che non richiede né Google né un'altra app: il
foreground service dell'app funziona in modalità solo-push. Invece di tenere
vivi il core locale e lo swarm P2P, il servizio tiene aperta una richiesta allo
spool chat del relay via HTTPS autenticato (`GET /_fedi3/chat/spool?wait=90` con
il Bearer token dell'account) e ricorda l'ultimo id visto in `relay_spool.json`.
Il relay risponde appena arriva qualcosa, e questo sveglia il telefono anche a
schermo spento, quando Android ha fermato i timer dell'app. Un relay che non tiene
aperte le richieste viene interrogato ogni 15 secondi. Dove una richiesta di 90
secondi non sopravvive, dietro un proxy che si arrende dopo 60, le successive ne
durano 50. Dopo un errore la pausa raddoppia ogni volta, da 15 secondi a cinque
minuti. Le copie di ciò che l'utente ha scritto su un altro dispositivo non avviano
il core. Se le notifiche di Fedi3 sono
disattivate in Android il servizio non aspetta: si chiude da solo. La richiesta viene rifatta
quando il telefono cambia rete. Quando arrivano nuovi elementi il servizio tiene
acceso il processore per 30 secondi al massimo, poi avvia il core on-demand, lo adotta,
svuota lo spool, mostra le notifiche di chat, chiamate e timeline, e ferma di
nuovo il core dopo 30 secondi di quiete. In idle non ci sono core, tunnel relay
né swarm P2P; su un Xiaomi 2201123G (Android 15) la CPU in idle del servizio è
circa 0,1 % di un core.

Le chiamate sono protette: la schermata di chiamata mantiene il core attivo
finché la chiamata è in corso, così una chiamata avviata da una notifica non
viene chiusa dal timer di quiete. Tornando alla UI il core riparte normalmente.
Gli account solo-P2P (senza tunnel relay) tengono il core attivo, perché non c'è
uno spool relay da interrogare.

Android può comunque ritardare il servizio per risparmiare batteria e, da Android
14, può impedire a una chiamata in arrivo di accendere lo schermo. Quando uno di
questi limiti è attivo, **Impostazioni → Sicurezza**, sotto **Notifiche in
background**, lo segnala e apre la pagina del sistema per toglierlo.

## Build dei client mobile

Su Linux con Flutter, un JDK 17 completo, Android SDK 36 e NDK 28.2.13676358:

```sh
scripts/build_android.sh debug
```

Questo compila e impacchetta il core Rust ARM64, non solo la shell Flutter.
L'API minima Android è 24. `release` richiede `app/android/key.properties` e il
keystore di firma dell'operatore. Le librerie native/APK generati sono ignorati da
Git. I client Rust HTTPS/WSS mobile includono le root di fiducia Mozilla perché
le sandbox mobile non espongono le directory CA OpenSSL del desktop. La verifica
dei certificati resta attiva.

Per iOS usare macOS/Xcode. Una fase di build Runner invoca
`scripts/build_ios_core.sh`, producendo un archivio Rust statico per le
architetture device/simulator e mantenendo i simboli di processo FFI tramite le
impostazioni del linker xcconfig. Questa release Linux non può eseguire né
validare la build dell'Apple SDK. Configurare team Apple, bundle identifier e
provisioning profile con Push Notifications e Background Modes → Remote
notifications. `Runner.entitlements` usa `FEDI3_APNS_ENVIRONMENT`: Debug
predefinito `development`, Release/Profile `production`. Allineare ambiente/topic
APNs del gateway. Linux non può compilare, firmare né provare il target
UIKit/APNs; resta necessario un test su dispositivo provisionato.

## Significato delle ricevute

Il relay registra i forward non-GET e gli inserimenti riusciti nello spool in un
registro additivo e transazionale. Ogni ricevuta privata è firmata Ed25519 con la
chiave esistente del relay e lega sequenza, link precedente, identità del relay,
timestamp, un nonce opaco, stato HTTP e digest della richiesta. Quel digest lega
metodo, percorso, query, nonce e byte del corpo; non attesta ogni header HTTP in
ingresso.

Il core firma una conferma RSA-SHA256 indipendente dopo che il suo handler HTTP
restituisce. Lega attore, lo stesso digest della richiesta, stato, digest del
corpo della risposta e tempo. Un nonce fresco di 256 bit impedisce il riuso per un
tentativo diverso. Il relay verifica la conferma contro la chiave dell'attore in
cache prima di assegnare:

- `spooled`: accodato sul relay; nessuna dichiarazione di consegna al core.
- `core_acknowledged`: risposta del core verificata con stato 2xx.
- `core_rejected`: risposta del core verificata con stato non-2xx.
- `unverified_forward_response`: nessuna conferma del core verificata, inclusi
  client più vecchi o fallimenti di trasporto. Lo stato è registrato senza
  promuovere la dichiarazione.

Una risposta riuscita dell'handler del core non è una ricevuta di lettura umana,
né prova che un'altra istanza fediverse remota abbia elaborato un'attività in
uscita. La ricevuta di un envelope cifrato dello spool riprodotto lega i byte di
trasporto di quell'envelope.

Quando il relay riconsegna un envelope in coda attraverso il suo tunnel
autenticato, attesta quanto a lungo il messaggio ha atteso, così un messaggio
consegnato in ritardo è comunque accettato se era valido quando il relay lo ha
ricevuto. Un messaggio in coda che ha atteso più di 7 giorni viene rifiutato
perché troppo vecchio, così la coda offline non può servire a riproporre
attività firmate molto datate (da Fedi3 0.12.16; prima gli envelope annidati
dello spool venivano rifiutati come `date invalid` anche entro questa finestra).

Se la registrazione nel journal fallisce, il relay riporta
`X-Fedi3-Receipt-Status: unavailable` e registra il fallimento nel log; non
fabbrica una firma né annulla un'operazione HTTP già elaborata dal core.
L'emissione della ricevuta non garantisce che un operatore malevolo abbia
registrato ogni evento.

## Recupero e verifica indipendente

I forward restituiscono l'envelope firmato come JSON base64 in
`X-Fedi3-Forward-Receipt`. I proprietari di account abilitati possono anche
recuperare `GET /_fedi3/relay/receipts/{username}?after=0&limit=10` usando il
Bearer token del proprio relay. La `GET` pubblica
`/_fedi3/relay/forward-log?after=0&limit=100` restituisce solo i commitment, più
un checkpoint per quella testa esatta, firmato con Ed25519 e ML-DSA-65
(`pq_public_key_b64`, `pq_signature_b64`, sugli stessi byte). `/transparency` collega
queste API; il suo snapshot di policy firmato include anche la testa del journal
e la retention.

Una voce pubblica ha sequence, previous_hash, commitment e hash. Il commitment è
lo SHA256 del payload privato firmato. Il suo link hash è lo SHA256 dell'array
JSON UTF-8 compatto
`["fedi3-forward-log-link/v1", sequence, previous_hash, commitment]`.
Per un documento pubblico completo di pagina/log usare
`python3 scripts/verify_forward_receipt.py public-log.json --public-log --relay-key PINNED_KEY`.
Se serve la paginazione, raccogliere le voci fino alla testa firmata del
checkpoint; il verificatore rifiuta catene incomplete, riordinate o alterate.
Chiunque può verificare la sequenza dei link contro la testa firmata senza vedere
i dati privati di account/attore. I payload includono nonce casuali, impedendo
una semplice ipotesi del contenuto dai commitment pubblici.

Per verificare offline una ricevuta conservata (richiede Python `cryptography`):

```sh
python3 scripts/verify_forward_receipt.py receipt.json \
  --relay-key PINNED_ED25519_PUBLIC_KEY_BASE64 \
  --core-key independently_verified_actor_public_key.pem
```

Fissare la chiave del relay e quella dell'attore in modo indipendente; fidarsi
ciecamente delle chiavi incluse dall'operatore prova solo l'autoconsistenza. Il
verificatore rifiuta una conferma del core dichiarata senza la chiave del core
fornita indipendentemente. Conservare checkpoint/ricevute firmati esternamente
per rilevare storie incoerenti. Testimoni indipendenti e confronto automatico tra
checkpoint di relay differenti non sono implementati.

Inserimenti nel journal e inizializzazione delle chiavi sono serializzati
transazionalmente (SQLite IMMEDIATE / lock di riga PostgreSQL). Valori
predefiniti: `FEDI3_RELAY_RECEIPT_TTL_SECS=2592000` (30 giorni) e
`FEDI3_RELAY_RECEIPT_MAX_ROWS=100000`. I limiti sono 60 secondi–365 giorni e
1000–1000000 righe. La potatura del prefisso conserva un'ancora firmata della
testa e continua la numerazione delle sequenze. La pulizia periodica applica il
TTL anche quando non arrivano nuovi eventi. La cancellazione dell'account elimina
i suoi envelope privati/username ma conserva i commitment opachi fino alla
normale potatura del prefisso. I binari relay più vecchi ignorano le tabelle
additive del journal; il rollback del deployment non richiede di eliminarle.

Riferimenti: [UnifiedPush Android](https://unifiedpush.org/developers/spec/android/),
[connettore nativo Flutter ufficiale](https://pub.dev/packages/unifiedpush_android),
[registrazione Apple APNs](https://developer.apple.com/documentation/usernotifications/registering-your-app-with-apns).

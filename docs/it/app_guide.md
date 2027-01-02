# Guida all'app FEDI3

FEDI3 è composta da due parti che girano sulla tua macchina:

- l'**app** Flutter, che è l'interfaccia;
- il **core** Rust locale, che gestisce identità, crittografia, cache e federazione.

Il core ascolta su `127.0.0.1` ed è protetto da un token interno generato automaticamente. Il relay è opzionale: senza relay puoi comunque usare P2P e chat, ma non sei raggiungibile dalle istanze del fediverso tradizionale.

## Storie e Reel

Le storie sono nel vassoio in cima alla Home, la tua storia per prima: tocca un autore per aprire il
player a schermo intero. Le storie video durano quanto il video, tenendo
premuto si mette in pausa e scorrendo si passa all'autore successivo. Le storie
degli altri hanno un like e una risposta privata, inviata come messaggio
diretto. La sezione **Reel** (seconda nella barra laterale desktop, Ctrl+8) è
un feed verticale a schermo intero: tocca per l'audio, tieni premuto per la
pausa, doppio tocco per il like, trascina la linea in basso per spostarti nel video
e usa la colonna laterale per commentare, condividere o seguire. I commenti si aprono
mentre il video continua; su desktop funzionano anche le frecce e M. Sul telefono
il pulsante **Crea** nella barra della Home pubblica un post, una storia, un
reel o una diretta, e il cuore apre le notifiche. Android e iOS pubblicano una
storia (foto/video) o un reel (video), da un file oppure con il registratore
video; il core desktop rifiuta la pubblicazione
visuale. Il composer iniziale pubblica contenuti pubblici, con un limite di 20 MiB.
Le storie scadono nei feed Fedi3 dopo 24 ore; server esterni e copie in cache
possono conservare il contenuto. Anche i reel lasciano la sezione Reel dopo 24 ore, e
restano nella galleria **Media** del profilo dell'autore. Né le storie né i reel
compaiono nelle timeline o tra i post di un profilo.

Sotto la tua storia vedi quante persone l'hanno guardata: tocca il numero, o scorri verso
l'alto, per l'elenco di chi sono, prima chi ha messo like. Lo vedi solo tu, fino a un giorno
dopo la scadenza della storia. Le visualizzazioni di un reel sono un numero pubblico, nel
player e nella galleria **Media**, e nessuno vede i nomi. Ogni persona conta una volta, e
solo se usa una versione di Fedi3 che invia le visualizzazioni. Quindi l'autore di una
storia che guardi sa che l'hai guardata.

Il trasporto usa il normale Create(Note) ActivityPub di Fedi3 con
`fedi3MediaKind` (`story` o `reel`), un allegato multimediale e
`expiresAt` RFC 3339 generato dal core per le storie. Si utilizzano la
consegna P2P/relay e il backend media configurati, senza il server InstaPub.
I client tradizionali possono mostrare questi oggetti come post normali;
l'interoperabilità nativa con gli oggetti Story/Video di InstaPub e l'editor
completo con effetti e musica non sono ancora implementati.

## Dirette

Avvia una diretta con **Diretta** dal pulsante Crea (**+**). Scegli
**Fotocamera**, oppure **Schermo + fotocamera** per trasmettere lo schermo del
PC o del telefono con la fotocamera in un piccolo riquadro. Chi trasmette può
trascinare il riquadro ovunque, renderlo rotondo o quadrato, oppure
nasconderlo; gli spettatori lo vedono nella stessa posizione. Le dirette sono
riservate ai follower per impostazione predefinita e accolgono fino a 20
spettatori. Il video passa dall'SFU di chi trasmette e non è cifrato end-to-end;
chat e reazioni sì. Ogni commento della diretta porta un id stabile, così il tuo
commento compare una volta sola invece di tornare come eco una seconda volta; i
doppioni veri, da persone diverse o da un altro tuo dispositivo, restano visibili.
Su Android la cattura dello schermo chiede il permesso di
sistema e mostra una notifica di condivisione per tutta la durata della diretta.
Nelle sessioni Linux Wayland la cattura dello schermo è nera; la fotocamera
funziona.

Quando la diretta finisce, chi la guarda vede **Diretta terminata** con il
pulsante **Chiudi**.

Il core registra la diretta in parti da circa 30 secondi, da telefono e da PC.
Quando la termini, scegli **Condividi nella storia** per pubblicare fino ai
primi 30 minuti come parti di storia, che ripropongono commenti e reazioni nello
stesso momento, oppure **Elimina**. La diretta dello schermo viene registrata
senza il riquadro della fotocamera.

L'editor di storie e reel si apre sulla fotocamera: tocca il pulsante di scatto
per una foto, tienilo premuto per registrare fino a 60 secondi, doppio tocco per
cambiare fotocamera, e usa flash, galleria e la scelta Storia/Reel.

Durante una chiamata, una diretta, una storia o un reel Fedi3 è in modalità
occupato: nuovi messaggi in chat, annunci e aggiornamenti suonano senza banner
e lo stato "Online" appare agli altri come "Occupato" finché non esci.

## Screenshot

Le immagini vengono dal client reale con account dimostrativi. Per rigenerarle
vedi [website.md](website.md#screenshot).

Client desktop:

| Feed | Chat | Notifiche |
| :---: | :---: | :---: |
| <img src="../assets/screenshots/desktop-timeline.png" width="360" alt="Fedi3: Feed"> | <img src="../assets/screenshots/desktop-chat.png" width="360" alt="Fedi3: Chat"> | <img src="../assets/screenshots/desktop-notifications.png" width="360" alt="Fedi3: Notifiche"> |
| **Profilo** | **Composer** | **Relay** |
| <img src="../assets/screenshots/desktop-profile.png" width="360" alt="Fedi3: Profilo"> | <img src="../assets/screenshots/desktop-composer.png" width="360" alt="Fedi3: Composer"> | <img src="../assets/screenshots/desktop-relays.png" width="360" alt="Fedi3: Relay"> |
| **Impostazioni** | **Notizie** |  |
| <img src="../assets/screenshots/desktop-settings.png" width="360" alt="Fedi3: Impostazioni"> | <img src="../assets/screenshots/desktop-news.png" width="360" alt="Fedi3: Notizie"> |  |

Client Android:

| Feed | Elenco chat | Conversazione |
| :---: | :---: | :---: |
| <img src="../assets/screenshots/android-timeline.png" width="220" alt="Fedi3: Feed"> | <img src="../assets/screenshots/android-chat.png" width="220" alt="Fedi3: Elenco chat"> | <img src="../assets/screenshots/android-chat-conversation.png" width="220" alt="Fedi3: Conversazione"> |
| **Profilo** | **Impostazioni** | **Sondaggio e citazione** |
| <img src="../assets/screenshots/android-profile.png" width="220" alt="Fedi3: Profilo"> | <img src="../assets/screenshots/android-settings.png" width="220" alt="Fedi3: Impostazioni"> | <img src="../assets/screenshots/android-poll-quote.png" width="220" alt="Fedi3: Sondaggio e citazione"> |
| **Ricerca nella rete** | **Post per gli amici** | **Conversazione** |
| <img src="../assets/screenshots/android-search.png" width="220" alt="Fedi3: Ricerca"> | <img src="../assets/screenshots/android-private.png" width="220" alt="Fedi3: Post per gli amici"> | <img src="../assets/screenshots/android-conversation.png" width="220" alt="Fedi3: Conversazione"> |
| **Notizie** |  |  |
| <img src="../assets/screenshots/android-news.png" width="220" alt="Fedi3: Notizie"> |  |  |

Tour animato:

![Tour di Fedi3](../assets/screenshots/fedi3-tour.gif)

## Primo avvio

1. Apri l'app e scegli **Crea nuovo account**.
2. Scrivi uno **username**: lettere minuscole, cifre e `_`, da 1 a 64 caratteri. Non può essere cambiato senza migrare l'account.
3. Lascia il **relay** com'è: l'app sceglie il più veloce dell'[elenco condiviso](relay_directory.md). Puoi prenderne un altro dalla lista, oppure usare **Usa impostazioni relay personalizzate** per il tuo. Se il relay è chiuso ai nuovi account, o il nome è già preso, l'app lo dice prima di creare qualcosa.
4. Salva. L'app attende che il core sia in ascolto; se non parte, l'errore appare nella stessa schermata.
5. **Chi seguire** propone le persone del tuo relay ed elenchi per argomento. Nessuno viene seguito finché non confermi. La pagina resta nelle **Impostazioni** e nella Home vuota.

Gli elenchi vengono da [`starter-packs/`](../../starter-packs/README.md) nel repository, dove chiunque può proporre una modifica.

## Inviti

**Impostazioni > Invita qualcuno**, o il pulsante QR sul tuo profilo, dà un link
(`https://<relay>/invite/<utente>`) e il suo codice QR. Il link contiene solo il
tuo indirizzo pubblico: non dà accesso al tuo account e non scade.

Chi lo apre trova una pagina con i download e il pulsante **Apri in Fedi3**. Un
account nuovo creato dall'invito usa il tuo relay e ti trova già selezionato tra
le persone da seguire; chi ha già un account vede il tuo profilo. Su Android il
pulsante apre l'app. Sul computer scegli **Ho un invito** nella schermata di
benvenuto e incolla il link.

La pagina è servita dal relay, che deve avere una versione che la include. Se non
ce l'ha, l'app lo dice prima che tu condivida il link.

## Spostare l'account su un altro relay

**Relay > Sposta su un altro relay** sposta il tuo account su un relay diverso e
mantiene i follower. La pagina elenca i relay dell'elenco condiviso con il tempo
che ciascuno impiega a rispondere dal tuo dispositivo; **Un altro relay…**
accetta un indirizzo scritto a mano. Un relay viene controllato appena lo
scegli: deve rispondere, accettare nuovi account e avere il tuo nome libero. Un
relay solo su invito chiede il token che ti ha dato chi lo gestisce; non c'è
altro da compilare.

**Sposta account** chiede conferma, chiede al nuovo relay di accettare il tuo
account e non cambia nulla se rifiuta o non risponde. Poi riavvia il core, che esegue un `Move`
ActivityPub: ai tuoi follower viene chiesto di seguirti al nuovo indirizzo
(`@nomeutente@nuovo-relay`), il nuovo account pubblica `alsoKnownAs` che rimanda
al vecchio e il vecchio relay mantiene un reindirizzamento per chi ti cerca
ancora lì. Il `Move` viene inviato una sola volta. Se il nuovo relay o il token
non funzionano, l'app ripristina il relay precedente. I follower sui server
classici del fediverso si spostano solo dove quel server rispetta il `Move`;
tieni attivo il vecchio relay per un po', così gli altri ti trovano ancora.

## Se il tuo relay sparisce

**Relay > Se il relay sparisce** contiene due protezioni. Nessuna delle due
sposta qualcosa da sola.

**Relay di riserva.** Scegli un secondo relay: Fedi3 registra lì il tuo nome con
un token proprio e controlla la prenotazione ogni poche ore. Quando il tuo relay
non risponde da 30 minuti mentre quello di riserva risponde, l'app te lo dice
una volta e la schermata Relay mostra **Spostati su questo relay adesso**. Lo
spostamento è lo stesso di quello guidato qui sopra e funziona con il vecchio
relay spento: la cartella dell'account, la chiave, i follower e i post restano
sul dispositivo, i follower ricevono il `Move` e il vecchio relay viene avvisato
appena torna (il core riprova per 60 giorni).

**Indirizzo su un dominio tuo.** L'app non ha una schermata per questo: servono
un dominio, un sito che serva due file con i tipi giusti e un nuovo caricamento
dopo ogni cambio di relay. Il core lo supporta ancora per chi lo configura a
mano, vedi [decentralization.md](decentralization.md#pubblicazione-dellanchor).

## Più account e importazione dei seguiti

Nelle **Impostazioni**, sotto il tuo profilo, il gruppo **Account su questo
dispositivo** elenca gli altri account e la riga **Aggiungi un account**. Un
tocco su un account lo apre al posto di quello attuale; "Aggiungi un account"
porta alla prima schermata, dove puoi crearne uno nuovo o entrare in uno
esistente, e da cui puoi tornare a quelli già presenti.

È aperto un account alla volta. Gli altri restano in una cartella separata
(`accounts/<id>/` accanto alla configurazione) con le credenziali sigillate nel
portachiavi di sistema: chiavi, token e dati locali non si mescolano mai, e il
servizio in background di Android lavora solo per l'account aperto. Per questo
notifiche e chiamate arrivano solo per l'account aperto. Tema, lingua e le altre
preferenze di aspetto sono del dispositivo e valgono per tutti gli account.

**Importa chi segui** (Impostazioni > Account, e in "Chi seguire") legge il file
CSV dei seguiti esportato da Mastodon (Preferenze > Importa ed esporta > Esporta
dati) oppure un elenco incollato con un indirizzo per riga. L'importazione segue
gli account pochi alla volta, continua mentre usi l'app e alla fine mostra quanti
sono stati seguiti, quanti seguivi già e quali non sono stati raggiunti, che puoi
riprovare. Vale solo per l'account che l'ha avviata.

## Marchio

Il marchio di Fedi3 è la F neon retrò su un globo orbitale. Compare nella
schermata di benvenuto e nella shell, ed è l'icona di avvio su desktop, Android,
iOS, macOS e Windows.

## Salvataggio della configurazione

La configurazione viene salvata in modo atomico nella directory dati dell'app, con permessi `600` su POSIX. Se il file è corrotto, l'app prova a recuperarlo dal backup e, se non ci riesce, ti avvisa invece di sovrascrivere silenziosamente.

## Timeline

- La Home è un unico feed con tutti i post che ti arrivano.
- Il pulsante filtri sceglie la fonte: tutto, gli account che segui, Scopri (post pubblici da Fedi3 e dal fediverso), la rete Fedi3 (post pubblici di tutti gli account Fedi3, letti da tutti i relay conosciuti, anche di chi non segui) o solo gli altri server del fediverso. Lo stesso menu tiene solo media, risposte, boost o i post che ti menzionano.
- I filtri attivi compaiono sopra i post; tocca la **x** per toglierli. Al riavvio dell'app il feed riparte da tutto.
- **Hashtag e liste** hanno le loro schede sopra la Home, accanto a essa. Segui un hashtag dai risultati della sua ricerca (**Segui**) o da **Filtri → Hashtag e liste**; lì crei una lista e la riempi cercando per nome, oppure da un profilo con **… → Aggiungi a una lista**. Una lista può contenere anche persone che non segui: i loro post pubblici vengono letti dai loro server e compaiono nella lista, non nella Home. Le due schede sono in ordine di tempo e contengono solo quello che hai scelto: niente viene scelto in base a quello che leggi. La scheda di un hashtag mostra i post pubblici sul tuo dispositivo e quelli che il tuo relay conosce, quindi il relay vede quale hashtag viene chiesto, come per una ricerca. Hashtag e liste ti seguono sugli altri tuoi dispositivi, cifrati come il resto dell'account; un dispositivo o un relay non aggiornato alla 0.20.0 non li trasporta ancora.
- **Notizie** è un lettore dei feed che siti, blog e giornali pubblicano (RSS, Atom, JSON Feed). Sul computer è una sezione sotto la Home, con un pannello a destra che contiene le tue fonti, le cartelle, i filtri (tutti, da leggere, salvati) e il pulsante che segna tutto come letto; sul telefono è la scheda **Notizie** accanto alla Home. Aggiungi una fonte da **+** o da **Gestisci le fonti**: scrivi l'indirizzo del sito e Fedi3 trova il suo feed. Gli articoli sono elencati dal più recente, con l'immagine e le prime righe; toccandone uno si apre dentro l'app, come testo pulito con le sue immagini, i link e le citazioni e niente che esegua codice o tracci. Quando un sito mette nel feed solo l'inizio, **Leggi tutto** apre la pagina. Da un articolo puoi **Pubblicare su Fedi3**, inviarlo in una chat, copiare o condividere il link, salvarlo, e scegliere la dimensione del testo o nascondere le immagini. Le fonti si possono mettere in cartelle, e importare da un altro lettore o esportare con un file OPML; se l'elenco supera il limite, l'app dice quante fonti sono rimaste fuori. Le tue fonti, le cartelle, ciò che hai letto e ciò che hai salvato sono uguali su tutti i tuoi dispositivi, cifrati come il resto dell'account (dispositivi e relay devono avere la 0.20.0 o successiva). Gli articoli invece li scarica ogni dispositivo direttamente dai siti, solo mentre l'app è aperta: il relay non viene mai a sapere che cosa segui o leggi, e i siti vedono l'indirizzo della tua connessione, come quando li visiti. Niente viene scelto o ordinato in base a quello che leggi.
- I post più vecchi si caricano mentre scorri. I nuovi non spostano quello che stai leggendo: un pulsante in alto dice quanti sono e ti ci porta. Anche toccare di nuovo **Home** riporta in cima.
- Tocca due volte una foto o un video per mettere Mi piace; tieni premuto il cuore per scegliere un'altra reazione. Trascina in alto o in basso una foto aperta per chiuderla, o toccala due volte per ingrandirla.
- Sul telefono il video in vista parte da solo senza audio, uno alla volta e solo con reti senza limite di dati. Si disattiva in **Impostazioni → Aspetto e lingua → Riproduci i video da soli**.
- Il badge in alto a destra in un post mostra la piattaforma del server dell'autore, ognuna con il suo colore, e il nome dell'istanza. Tienilo premuto, o passaci sopra con il mouse, per la versione e l'indirizzo. L'app chiede una volta a ogni server il suo NodeInfo pubblico e conserva la risposta sul dispositivo per 7 giorni; un server che non risponde non ha badge.
- Una risposta mostra sopra di sé il post a cui risponde, unito da una linea. Aprendo un post si vede tutta la sua conversazione, anche le risposte che conosce solo il server del post: le linee uniscono ogni risposta a ciò a cui risponde, solo le vere diramazioni si spostano a destra, e un tocco su una linea chiude il suo ramo. Una risposta che il suo server non consegna è indicata al suo posto, con il link alla sua pagina.
- Le reazioni sono una riga di emoji sotto il post. Toccane una per aggiungere la tua o toglierla; tienila premuta, o usa il tasto destro, per vedere chi l'ha messa. I numeri di Mi piace, boost, emoji e risposte vengono letti dal server del post.
- Mi piace, risposta, boost, reazione e salva sono sotto il post; modifica, elimina, copia link e le azioni sull'autore sono nel suo menu **…**.
- La fonte Federata raccoglie i post pubblici degli altri server, compresi quelli delle richieste di follow in attesa; la fonte Seguiti li mostra solo dopo l'accettazione.
- Le pagine profilo tengono i post dell'account e uniscono i post pubblici già nella cache del core locale, ignorando le attività di un'altra identità.
- I media si aprono nel viewer integrato: swipe per navigare, tap per il toggle audio. La didascalia compare per intero sotto il media.
- Un profilo ha tre schede, **Post**, **Risposte** e **Media**: scorri o tocca per cambiare. Tocca la foto per vederla grande e l'indirizzo per copiarlo; **Messaggio** apre la chat con un account Fedi3 che segui. **Modifica profilo** mostra la pagina come la vedono gli altri: tocca la copertina o la foto per cambiarla.

## Ricerca

La ricerca guarda in **tutta la rete Fedi3**: nei post già sul tuo dispositivo e in
quelli che conosce il tuo relay. I relay si scambiano i post pubblici, quindi trovi
anche un post scritto su un altro relay. Quello che è sul dispositivo compare subito
e il resto della rete arriva dopo; se il relay non risponde, una riga sopra i
risultati dice che vedi solo i post sul dispositivo.

- Si trovano solo i post **pubblici**. I post per chi ti segue, per gli amici, per
  una comunità e quelli diretti non entrano mai nella ricerca, né sul dispositivo né
  su un relay.
- Quello che scrivi va solo al relay del tuo account, mai agli altri dispositivi.
  Con **Filtri → Solo questo dispositivo** non esce dal dispositivo.
- Scrivi le parole da trovare, in qualsiasi ordine. Un post si trova anche dal suo
  avviso di contenuto, dalla descrizione delle immagini e dalle scelte del sondaggio.
- Il pulsante dei filtri nel campo restringe la ricerca a un account, ai post con
  media, link o sondaggi, e a un periodo. Ogni filtro in uso ha sopra i risultati
  un'etichetta che lo toglie.
- Gli stessi filtri si possono scrivere: `"parole esatte"`, `-parola` per
  escluderla, `#hashtag`, `from:nome` o `from:nome@server`, `has:media` (anche
  `image`, `video`, `audio`, `link`, `poll`), `after:2026-01-31` e
  `before:2026-01-31`.
- L'indirizzo di un post trova quel post, anche su un server mai incontrato.
- Le persone si trovano con poche lettere del nome o dell'indirizzo, come `mar`, `@mar` o `mario@ser`. Prima compare chi segui, chi ti segue e chi è nelle tue chat. Per trovare con il nome mostrato le persone che conosce il tuo relay serve un relay con la 1.0.4 o successiva.

## Pubblicare

- Il composer accetta testo, media e visibilità (pubblico, non in elenco, follower, diretto). Chi può leggere il post è indicato sotto il tuo nome; la barra sopra la tastiera contiene foto, emoji, formato del testo, avviso sul contenuto e anteprima.
- **Modifica** nel menu **…** di un tuo post apre la stessa pagina con testo, avviso e media. Chi può leggerlo non cambia, perché la modifica va a chi ha ricevuto il post.
- Ogni media allegato può avere una didascalia fino a 1500 caratteri. Viene pubblicata come `name` ActivityPub dell'allegato, quindi le altre piattaforme la ricevono come descrizione del media (testo alternativo su Mastodon). Le descrizioni ricevute compaiono come didascalie, tranne quelle che ripetono solo il nome del file.
- Il testo viene sempre convertito in HTML con escaping: i caratteri `<`, `>`, `&`, `"` e `'` non rompono il rendering né aprono injection.
- La sintassi MFM (`**grassetto**`, `:emoji:`) è supportata.
- Scrivi `@` e una lettera in un post, una risposta, un commento o una chat per scegliere una persona da un elenco, con un tocco o con le frecce e Invio. In una chat l'elenco è fatto sul dispositivo, senza chiedere al relay.
- Le note dirette non compaiono nella outbox pubblica.
- **Cita** (le virgolette sotto un post) apre il composer con quel post sotto il tuo testo. La citazione viene pubblicata nelle forme lette da Mastodon (`quote`, FEP-044f), Misskey (`quoteUrl`, `_misskey_quote`) e Fedibird (`quoteUri`), con un'ultima riga `RE:` per i server che non mostrano citazioni. L'autore del post citato lo riceve e, come richiede Mastodon, gli viene chiesta l'approvazione; quando arriva viene aggiunta al post.
- **Risposte e citazioni** nel composer sceglie chi può rispondere (tutti, follower, solo le persone menzionate) e chi può citare il post (tutti, follower, nessuno). La scelta di partenza è in **Impostazioni → Privacy → Nuovi post**. Viene pubblicata come `interactionPolicy` (`canReply` come GoToSocial, `canQuote` come Mastodon). Solo un post pubblico può essere citato.
- La scelta di un autore viene applicata dove decide Fedi3: l'app non propone una risposta o una citazione che l'autore ha rifiutato e il core non la invia; una risposta che il tuo post non ammetteva non viene salvata; una citazione che il tuo post non ammetteva non genera notifiche e riceve un `Reject` alla richiesta di approvazione. Un server che ignora la policy può comunque pubblicare la sua risposta o citazione ai propri utenti.
- **Sondaggio** aggiunge un sondaggio a un post nuovo: da due a sei opzioni di 50 caratteri al massimo, una durata da cinque minuti a sette giorni e, con **Più risposte**, più di una scelta. Un post ha i media oppure un sondaggio, non entrambi. Le opzioni e la scadenza non si cambiano dopo la pubblicazione; il testo sì. In un sondaggio di altri scegli e premi **Vota**: un voto non si può cambiare. I risultati compaiono dopo il tuo voto, alla chiusura, e subito nei tuoi sondaggi, dove non voti. Chi ha votato non viene mai mostrato, a nessuno. I sondaggi sono gli oggetti `Question` di Mastodon, quindi funzionano con ogni server che li legge.
- **Programma** fissa il giorno e l'ora in cui parte un post nuovo; il pulsante diventa **Programma**. **Post programmati**, nella barra in alto dell'editor e in **Impostazioni > Account**, elenca i post in attesa, dal più vicino, per modificarli, pubblicarli subito o eliminarli. Restano sul dispositivo dove sono stati scritti, non vengono copiati sugli altri tuoi dispositivi e ne escono solo alla loro ora. A quell'ora Fedi3 deve essere attivo su quel dispositivo: altrimenti il post parte appena riparte. La durata di un sondaggio programmato comincia quando viene pubblicato.

## Amici e comunità

<img src="../assets/screenshots/android-private.png" width="220" alt="Fedi3: post per gli amici"> <img src="../assets/screenshots/android-community.png" width="220" alt="Fedi3: una comunità privata">

- Il lucchetto in alto nella Home apre **Privato**, con due schede: **Amici** e **Comunità**. Il numero sul lucchetto conta i post privati che non hai ancora visto su questo dispositivo.
- **Amici** è un elenco che vedi solo tu. Lo scegli tra chi ti segue e usa Fedi3; nessuno viene avvisato quando aggiungi o togli qualcuno, e chi è nell'elenco non vede gli altri. Un post "per gli amici" arriva solo all'elenco com'è nel momento in cui lo invii.
- Chi ti ha scelto come amico compare nella tua pagina **Amici** con **Esci**: da quel momento non ricevi più i suoi post per gli amici.
- Una **comunità** è uno spazio privato con un nome e dei membri. Ogni membro legge e scrive i post e può invitare persone; chi l'ha creata può togliere membri, rinominarla o eliminarla. Uscendo da una comunità i suoi post spariscono dal tuo account.
- Per scrivere usa **Scrivi agli amici**, **Scrivi** dentro una comunità, oppure scegli **Amici** o una comunità dove il composer chiede chi può leggere il post. Testo, formattazione, avviso sul contenuto e media funzionano come in un post pubblico.
- Questi post sono cifrati end-to-end con le stesse buste della chat, una per ogni lettore, e i loro media sono file cifrati. Non vengono mai pubblicati: non sono oggetti ActivityPub, non entrano nell'outbox, nella sincronizzazione del relay, nel feed della rete Fedi3 né nella ricerca, e non si possono condividere, citare o collegare.
- Una risposta a un post per gli amici la legge solo l'autore; l'autore può rispondere a tutti o a un solo amico. In una comunità le risposte le leggono tutti i membri. Le reazioni funzionano come in chat.
- Un post privato può essere eliminato per tutti dal suo autore, non modificato. I post privati fanno salire il numero sul lucchetto, senza notifica di sistema.
- Gli account di altri software del fediverso e le versioni di Fedi3 precedenti alla 0.20.0 non possono leggere questi post, quindi non si possono aggiungere.

## Chat

- Le chat sono 1:1 o di gruppo. La consegna preferisce il circuito P2P; quando non è disponibile l'envelope viene inviato via HTTPS al percorso del peer sul relay (`/users/<nome>/_fedi3/chat/inbox`), così la chat funziona anche nelle installazioni solo-relay. In entrambi i casi il contenuto resta cifrato end-to-end.
- I messaggi della chat usano AES-256-GCM con chiavi per messaggio derivate da uno scambio ibrido X25519 + ML-KEM-768 ([dettagli](post_quantum.md)), firmati con RSA e ML-DSA-65. Il relay non vede il contenuto della chat. Ciò che conserva per un dispositivo offline è sigillato con lo stesso scambio ibrido. Le chiamate tra poche persone cifrano audio e video una seconda volta con una chiave inviata tramite la chat.
- I file della chat vengono cifrati sul dispositivo con una nuova chiave AES-256-GCM per ogni file e salvati nel backend media configurato. La chiave viaggia solo dentro il messaggio cifrato, nel frammento dell'indirizzo del file, quindi il gestore dello storage vede un file opaco e la sua dimensione. Il core locale lo decifra a un indirizzo loopback firmato; l'app permette di salvare il file, mai di copiare quell'indirizzo. I contatti non aggiornati vedono un file che non riescono ad aprire finché non aggiornano. I file inviati prima di questa versione restano non cifrati.
- **Verifica sicurezza**, nel menu di una chat diretta, mostra un numero uguale da entrambe le parti e il suo codice QR. Confrontalo di persona o in chiamata, oppure inquadra il codice del contatto, e segna il contatto come verificato; la scelta vale anche sugli altri tuoi dispositivi.
- L'app avvisa quando la chiave di un contatto cambia, per esempio dopo una reinstallazione. Se il contatto era verificato, i messaggi restano in attesa sul tuo dispositivo finché non verifichi o accetti la nuova chiave.
- Supporta reazioni, file, GIF e stato di lettura.
- Il servizio notifiche dichiara `remoteMessaging` su Android 14+ (con fallback a `dataSync`
  sotto): Android 15 limita i foreground service `dataSync` a sei ore al giorno.
- Su Android il backup si salva con la pagina di sistema che chiede dove mettere un
  file (`DocumentSaver.kt`); si può anche condividere o copiare.
- Seguire qualcuno importa anche i suoi post pubblici recenti nella timeline home;
  i peer Fedi3 vengono interrogati tramite il relay come i server classici.
- Gli envelope di chat per un membro offline vengono accodati nel core del mittente
  e ritentati finché gira (backoff limitato); il destinatario deduplica per message id.
- Le animazioni decorative (alone di presenza, anello di selezione, marchio)
  girano per pochi cicli e poi si fermano: una schermata statica non viene
  ridisegnata a 60fps, quindi la CPU in idle resta vicina a zero.
- Le notifiche di attività, chat e chiamata usano tre suoni distinti inclusi nell'app, basati sui toni di messaggio, menzione e squillo di Discord.
  Le notifiche di attività sono emesse anche dalla shell, così arrivano nel
  pannello di notifica mentre l'utente è su un'altra scheda.
  (`res/raw/fedi3_activity`, `fedi3_chat`, `fedi3_call`).
- Le chiamate in arrivo suonano in ogni sezione con un solo avviso (`incoming_call_notifications.dart`), e con una notifica di sistema mentre l'app è in background. Una chiamata accettata o rifiutata su un altro dispositivo smette di suonare.
- Una chiamata appartiene all'app, non alla sua schermata (`services/call/call_session.dart`): si può ridurre a una barra e riaprire. Su Android `CallService` tiene attivi microfono e camera a schermo spento o in un'altra app; senza un servizio in primo piano Android li silenzia. Una chiamata che arriva a telefono bloccato si apre sopra la schermata di blocco (`CallOverLock`): una copertura nasconde l'app finché la pagina della chiamata non riempie lo schermo, e ridurre o chiudere la chiamata riporta alla schermata di blocco. Le pagine di una chiamata stanno in un navigatore tutto loro (`CallLayer`) sopra il PIN dell'app: si usano senza, e da lì non si può aprire altro. Non aggiungervi mai un'altra pagina.
- `IncomingCallNotifications` avvisa anche delle chiamate perse. `SettledCalls` tiene su disco le chiamate a cui si è risposto, rifiutate o già segnalate, perché l'app e il servizio in background leggono a turno gli stessi segnali.
- `BackgroundSetupScreen` è la prima pagina dopo la configurazione e dopo un aggiornamento finché Android nega qualcosa che serve alle chiamate: notifiche, servizio in background, nessun limite della batteria, chiamate a schermo bloccato.
- Una chiamata tra poche persone collega ogni dispositivo agli altri (`mesh_transport.dart`). Una conferenza di gruppo usa una sola connessione verso il core del partecipante che la ospita, che inoltra i media di tutti (`conference_transport.dart`, `sfu.rs`). Quando chi ospita esce, gli altri ne scelgono un altro.
- La condivisione schermo richiede un foreground service `mediaProjection` su Android.
  Android 14+ rifiuta l'avvio tipizzato finché l'app-op della proiezione non esiste,
  quindi il servizio parte come `dataSync` mentre il dialogo di consenso è aperto e
  passa a `mediaProjection` appena l'utente accetta. Su MIUI/HyperOS il flusso ha due
  passaggi (consenso, poi scelta dell'app da condividere); il servizio viene fermato
  quando la condivisione termina.
  l'app avvia `ScreenShareService` prima di chiedere la proiezione e lo ferma alla fine.
- Le chiamate usano WebRTC tra client. Android richiede `ACCESS_NETWORK_STATE` e `ACCESS_WIFI_STATE`: senza questi permessi il network monitor di WebRTC lancia un'eccezione e manda in crash il processo alla prima chiamata.
- Le chiamate richiedono un relay TURN raggiungibile quando un interlocutore è dietro una VPN o un NAT dell'operatore: STUN scopre solo gli indirizzi e non può ritrasmettere i media. Il client ricava gli endpoint `turn:` dall'host del relay quando sono configurate le credenziali ICE, e il relay pubblica il proprio pool coturn agli account autenticati (`FEDI3_RELAY_TURN_*`). Offerte e risposte includono i candidati raccolti in una breve finestra; una connessione persa viene riparata con riavvii ICE finché non torna, e «Riprova» tenta subito. Il signaling può concludersi mentre i media non passano: la schermata di chiamata mostra lo stato ICE, non solo «risposta ricevuta».
- Su desktop, **Impostazioni > Audio** permette di scegliere microfono e uscita usati dalle chiamate e di provarli. Il test del microfono registra cinque secondi con un indicatore di livello e riproduce la registrazione sull'uscita scelta; il test dell'uscita riproduce un breve tono senza cambiare l'audio predefinito di sistema. Un dispositivo mancante ricade sul predefinito al momento della chiamata. Su Linux l'AppImage usa lo stack GStreamer e PulseAudio/PipeWire dell'host per riproduzione e routing; installa `gstreamer` con i plugin base/good e `pipewire-pulse` o `pulseaudio`. La condivisione schermo mantiene il microfono e aggiunge l'audio di sistema del PC come seconda traccia, così l'interlocutore sente entrambi. L'audio di sistema viene preso dall'uscita predefinita: se non hai scelto un'uscita della chiamata, l'app sposta la chiamata su un altro dispositivo per la durata della condivisione, così l'interlocutore non risente la propria voce attraverso il loopback; un'uscita scelta esplicitamente viene mantenuta. Il video della webcam rispetta il formato nativo invece di essere tagliato alla forma del riquadro. Su Android e iOS le videochiamate hanno un pulsante per passare dalla fotocamera frontale a quella posteriore.
- Sui telefoni il pulsante della fotocamera nella barra dei messaggi scatta una foto con un tocco, o gira un video finché resta premuto, fino a tre minuti su Android. Prima dell'invio si vede il risultato e si può scrivere una didascalia. **Foto e video** nel menu **+** sceglie quelli già presenti sul telefono.
- Foto, file, messaggi vocali e videomessaggi si inviano nella chat. Un messaggio può contenere solo l'allegato, senza testo. Un messaggio compare subito nella chat e parte in sottofondo. Se l'invio non riesce resta lì, con i pulsanti per riprovare o eliminarlo, finché non chiudi l'app. Un messaggio vocale o un videomessaggio non riuscito mostra l'errore con l'azione Riprova.
- La chat e l'elenco delle chat mostrano chi sta scrivendo. Tieni premuto un tuo messaggio per vedere quando è stato letto e, in un gruppo, chi l'ha letto e chi non ancora. Per l'avviso di scrittura anche l'altra persona deve avere la 1.0.3 o successiva.
- Con il testo vuoto il pulsante di invio è un microfono. Un messaggio vocale si può mettere in pausa, riascoltare ed eliminare prima dell'invio. Porta con sé durata e forma d'onda (`durationMs` e `waveform` nell'allegato cifrato), che si vedono prima di scaricare il file. I vocali consecutivi si riproducono uno dopo l'altro, a 1x, 1,5x o 2x (`services/voice/voice_player.dart`).
- Un videomessaggio dura fino a 60 secondi e nella chat è un cerchio (`note` nell'allegato). Telefoni e Mac lo registrano con l'encoder di sistema. Su Linux e Windows la libreria WebRTC dell'app non sa scrivere file: l'app invia camera e microfono al proprio core con una connessione interna al computer, e il core scrive il file (`note_record.rs`, `/_fedi3/chat/video-note/*`). Le registrazioni vengono cancellate dal disco quando sono inviate o eliminate.
- La creazione di un gruppo lo annuncia ai membri scelti con un payload di sistema (elenco membri e titolo), così ogni partecipante riceve la conversazione prima del primo messaggio. Chi non segui e a cui non hai mai scritto direttamente può aprire al massimo tre gruppi con te finché non scrivi in uno di essi, e tutte queste persone insieme al massimo cinquanta. Gli eventi di gruppo (creato, rinominato, membro aggiunto/rimosso, uscita, eliminazione, nuovo amministratore, permessi cambiati) compaiono come avvisi centrati che dicono chi ha fatto cosa.
- Ogni membro conserva gli stessi membri, ruoli, nome, foto, descrizione e permessi (`chat_groups.rs`). Non esiste un server dei gruppi: ogni modifica porta un numero ed è accettata solo da chi può farla. Un dispositivo che ne ha persa una, o che riceve un messaggio da una persona che non conosce, chiede lo stato attuale a chi scrive o al proprietario. L'elenco viene controllato anche una volta al giorno e quando si apre la pagina del gruppo.
- Solo i gruppi si possono rinominare; le chat dirette mostrano sempre l'handle dell'altra persona. I ruoli sono owner/admin/member e le azioni sui messaggi (reagisci, rispondi, inoltra, copia, fissa, modifica, elimina) sono disponibili con una pressione prolungata o con il tasto destro. Trascina un messaggio di lato per rispondere; con il mouse, rispondi e reagisci appaiono accanto al messaggio.
- **Info gruppo**, nel menu di un gruppo o toccando il suo nome, mostra tutti i membri e permette a proprietario e amministratori di cambiare nome, foto e descrizione, rimuovere persone e decidere se gli altri membri possono scrivere, aggiungere persone, modificare il gruppo o fissare messaggi. Il proprietario nomina gli amministratori e può cedere il gruppo; se esce, il gruppo passa a un amministratore o al primo dei membri.
- I gruppi creati prima della 1.0.4 riavranno il loro proprietario: è chi li ha creati. Per vedere gli stessi ruoli tutti i membri devono avere la 1.0.4 o successiva.
- Il link di invito fa entrare chi lo possiede, appena è online il dispositivo di uno dei membri indicati nel link. Proprietario e amministratori possono creare un nuovo link, e quello vecchio smette di funzionare. I link creati prima della 1.0.4 non funzionano più.
- Una chat si può silenziare, segnare come letta o da leggere e svuotare dal suo menu. **Svuota chat** ed **Elimina per me** cambiano solo i tuoi dispositivi. In un gruppo proprietario e amministratori possono eliminare per tutti i messaggi di chiunque. Un testo non inviato resta nella chat come bozza su quel dispositivo.
- Nell'elenco, trascina una conversazione di lato per fissarla in alto o per toglierla.
- Durante una videochiamata i pulsanti si spostano dopo pochi secondi: tocca il video per riaverli. La tua immagine si trascina in qualsiasi angolo. In una chiamata di gruppo tocca una persona per ingrandirla; uno schermo condiviso è grande da solo.
- Limite noto: non c'è *forward secrecy*. Se una chiave privata viene compromessa, i messaggi passati diventano leggibili.

## Notifiche

- Ogni notifica è costruita dall'app sul telefono. Un push la sveglia soltanto, senza mittente né testo.
- Su Android serve il permesso `POST_NOTIFICATIONS` (richiesto all'avvio) e il permesso `INTERNET`.
- Su Android l'app viene svegliata da Google senza configurare nulla. **Impostazioni > Sicurezza > Notifiche in background > Come arrivano le novità** permette di passare a un'app UnifiedPush, che disattiva Google, o alla connessione diretta. La connessione diretta è anche la riserva sui telefoni senza servizi Google e con i relay che non offrono il push.
- Con la connessione diretta Android mantiene attivo un servizio in primo piano mentre l'app è in background; con il push il servizio resta attivo solo il tempo che serve a un risveglio. Il servizio ospita un motore Flutter headless che interroga lo spool chat del relay e avvia il core locale solo quando c'è qualcosa da consegnare; il core pubblica le notifiche di chat, chiamate e attività e si ferma di nuovo dopo un periodo di quiete, quindi nessun core o swarm P2P resta attivo in idle. Si controlla in **Impostazioni > Sicurezza > Notifiche in background**; durante l'esecuzione viene mostrata una piccola notifica persistente.
- La lista delle notifiche si aggiorna in testa senza azzerare quelle già lette. È divisa in oggi, ieri, questa settimana e precedenti; ciò che è arrivato dall'ultima visita è evidenziato, e le notifiche su un post ne mostrano la prima foto, se non ha un avviso sul contenuto.
- Su Linux e Windows il numero di notifiche e chat da leggere compare in rosso sull'icona nella barra delle applicazioni o nel dock e su quella nell'area di notifica. Su Linux il dock deve supportare questo numero. Ciò che arriva mentre la finestra è dietro ad altre resta da leggere finché non torni a usarla.

## Impostazioni

- Il campo in alto cerca tra tutte le opzioni, anche quelle dentro le altre pagine.
- **Avanzate**: account e server, rete, relay e strumenti per sviluppatori.
- **Sicurezza > Blocco dell'app**: un PIN da 4 a 8 cifre, e l'impronta o il volto dove il dispositivo li ha, chiesto all'avvio e dopo il tempo che scegli. Finché è attivo le notifiche non mostrano il testo dei messaggi, e l'elenco delle app recenti non mostra che cosa era aperto. Copre l'interfaccia; non cifra i file sul disco, che restano protetti dal sistema. Un PIN dimenticato non si può reimpostare: reinstalla e accedi con la chiave di recupero o da un altro dispositivo.
- **Sicurezza**: chiave di recupero, blocco dell’app, visibilità del profilo. Per registrarsi basta lo username: i token li crea l’app e restano nascosti, e un relay a invito chiede il codice dato da chi lo gestisce.
- **Privacy**: consenso alla telemetria (opzionale), cache dei media, blocco per dominio.
- **Moderazione**: account bloccati, account silenziati e server bloccati, ognuno con il pulsante per annullare la scelta. Blocca, silenzia e segnala sono nel menu di ogni post, profilo, reel e chat diretta. Il blocco chiude i follow nei due sensi e ferma post, messaggi e chiamate; il silenziamento nasconde solo post e avvisi. Nella stessa pagina ci sono **parole e hashtag silenziati**: un post che ne contiene uno sparisce da feed, ricerca e notifiche su tutti i tuoi dispositivi, nessuno viene avvisato, i tuoi post restano e la chat non viene mai filtrata. Una parola vale solo intera (`gatto` nasconde "Gatto!" e `#gatto`, non "gattopardo"); `#gatto` nasconde solo quell'hashtag. Il menu di un post silenzia i suoi hashtag con un tocco, oppure apre l'elenco per aggiungere una parola qualsiasi. La segnalazione arriva agli amministratori del tuo relay e, per gli account di altri server, anche ai loro.
- **Rimuovi l'account da questo dispositivo**: chiede conferma. Salva prima la chiave di recupero (**Impostazioni > Sicurezza**).
- **Backup**: esporta e importa impostazioni, preferenze e chiavi dell'account come file JSON cifrato (AES-GCM, passphrase di almeno 12 caratteri). Su un altro dispositivo: **Login → Importa un file di backup**. Messaggi e media non sono inclusi.
- **Lingua**: italiano e inglese.

Ogni modifica alla configurazione riavvia il core e attende che sia pronto. Se il nuovo valore non funziona, l'app ripristina la configurazione precedente.

## Installazione su Android

Dall'[ultima release](https://github.com/redhunt07/Fedi3/releases/latest) scarica l'APK per il tuo dispositivo:
`app-arm64-v8a-release.apk` per i telefoni a 64 bit, `app-armeabi-v7a-release.apk`
per i vecchi telefoni ARM a 32 bit (dalla 0.12.10) o `app-x86_64-release.apk` per
gli emulatori. Verifica lo SHA256 con `checksums.txt`.

Questi pacchetti sono compilati come release, firmati con il certificato del progetto
(si chiama "Android Debug"), e non sono
distribuzioni Play Store. Un aggiornamento deve avere lo stesso certificato. Se devi
cambiare certificato e reinstallare, esporta prima un backup e salva la chiave di
recupero.

## Build Android ed emulatore

- `scripts/build_android.sh debug` e `profile` compilano il core per ARM a 32 bit (`armeabi-v7a`), ARM64 e x86_64.
- `scripts/build_android.sh release` produce tre APK separati. Usare ARM64 sui telefoni con sistema operativo a 64 bit, ARMv7 sui firmware a 32 bit e x86_64 sugli emulatori. La build singola si avvia con `scripts/build_android.sh release armeabi-v7a`. La pipeline verifica le librerie ELF e include tutte e tre le varianti nei checksum. Senza `android/key.properties` la firma usa la chiave debug.
- Compatibilità legacy: vedere [la procedura di verifica Redmi 7](android_legacy.md). Il supporto ARM32 è una nuova variante da verificare su hardware reale prima della distribuzione.
- Le librerie native rimaste da una build precedente vengono rimosse prima di ogni build, così un APK di release non trasporta ABI pensate solo per l'emulatore.
- Requisiti: Android SDK, NDK 28.2.13676358 e un JDK 17 completo (`javac` è necessario; il solo JRE fa fallire la build Gradle).
- Android non espone la directory `HOME`, quindi l'app salva la configurazione nella directory di supporto dell'app e passa un `data_dir` esplicito al core. Entrambi i percorsi restano nella sandbox dell'app.
- Emulatore: avvia un AVD `x86_64` ed esegui `flutter run -d emulator-5554` (oppure installa l'APK di debug con `adb install`). L'APK di debug contiene già il core x86_64.
- Il relay registra un username alla prima connessione del tunnel. Se l'username esiste già con un altro token, il tunnel viene rifiutato: usa un nuovo username o ruota il token tramite l'API admin del relay.
- Misure su build di release (emulatore x86_64, 4 GB di RAM): avvio a freddo circa 0,5 s, PSS circa 130 MB in primo piano e 145 MB con il servizio di notifiche in background, CPU in background circa 0,2% di un core. Il thread raster di Flutter segnala circa il 50% di CPU sull'emulatore perché il guest usa il rendering software; quel valore non è rappresentativo di un dispositivo reale con GPU.

## Problemi comuni

| Sintomo | Causa probabile | Rimedio |
|---|---|---|
| "Core non avviato" | porta occupata o username non valido | cambia il bind o correggi lo username |
| Timeline vuota | relay non raggiungibile o token errato | verifica il token nelle impostazioni |
| Nessuna federazione in ingresso | dominio pubblico non risolve verso il relay | controlla DNS e il tunnel |
| Spinner infinito | il core non risponde | l'app rileva il guasto entro pochi secondi e tenta il riavvio |
| Media non visibili | backend media del relay non configurato | controlla `FEDI3_RELAY_MEDIA_BACKEND` |
| Messaggio di chat fermo sull'orologio | peer irraggiungibile sia via P2P sia via relay | controlla il tunnel del peer e `fedi3.log` nella directory dati del core |

Le immagini degli altri server restano nella cartella `pictures` della cache di sistema (`lib/services/picture_cache.dart`), fino a 200 MB: le prime a uscire sono quelle che non si vedono da più tempo. Una copia vale da 1 a 30 giorni, come dice il suo server, poi viene ricontrollata. Ciò che serve il core locale, come le immagini delle chat cifrate, non viene mai copiato lì. Togliere un account svuota la cartella.

La diagnostica nativa del core viene aggiunta a `fedi3.log` nella directory dati del core (accanto a `fedi3.db`); su Android è l'unico posto dove i log del core sono visibili.

Per il relay vedi [deploy_relay.md](deploy_relay.md) e [troubleshooting.md](troubleshooting.md). Per compilare l'app da sorgente vedi [build_linux.md](build_linux.md).

### Credenziali e portachiavi Linux

Le build Linux richiedono `libsecret` e un Secret Service attivo nella sessione
utente, per esempio GNOME Keyring oppure KWallet con il servizio Secret Service
abilitato. Per compilare, installare `libsecret-1-dev` e `libjsoncpp-dev` su
Debian/Ubuntu, oppure `libsecret` e `jsoncpp` su Arch.

Se il portachiavi è bloccato o non disponibile, Fedi3 mostra una schermata di
recupero: sbloccare il portachiavi e premere **Riprova**. Il programma conserva
configurazione e account e non propone la creazione di un nuovo profilo in
questa condizione. Un JSON danneggiato viene segnalato separatamente. Non
cancellare `config.json` per risolvere un problema del portachiavi.

La cache privata in chiaro `background_config.json` serve solo all'engine del
servizio Android quando il Keystore non è disponibile a quell'engine. I client
desktop non la usano per aggirare un portachiavi bloccato. Le vecchie copie
desktop, compreso l'eventuale file temporaneo, vengono eliminate dopo l'accesso
riuscito al portachiavi; se questo è indisponibile restano conservate per il
recupero, senza essere caricate.

## Compilazione su Linux

Il codice nativo di tray e finestra viene compilato anche durante i test Flutter.
Su Debian o Ubuntu installa `libgtk-3-dev libx11-dev libxi-dev` insieme ai
prerequisiti Flutter e media esistenti (`libmpv-dev`). Sono dipendenze di build;
le librerie GTK/X11/Xi a runtime arrivano dal sistema o dal runtime Flatpak.

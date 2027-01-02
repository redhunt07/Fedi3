# Codec e compressione dei media

Fedi3 applica una politica di codec e compressione a ogni tipo di media. La
regola è comprimere solo quando questo non degrada il media: l'originale
salvato resta com'è oppure viene ricodificato in modo lossless o ad alta
qualità, e le anteprime sono file derivati che non lo sostituiscono mai. Fanno
eccezione le foto e i video inviati dall'app a qualità standard, resi più piccoli di
proposito. I metadati privati sono sempre rimossi (vedi [Metadati privati](#metadati-privati)).

## Upload

Tutti gli upload passano dal crate condiviso `fedi3_media` prima di essere
salvati, sia nel core locale sia nel relay. La pipeline classifica il payload da
magic bytes e MIME type e applica il profilo corrispondente.

### Immagini

L'app comunica al core la scelta fatta in **Impostazioni > Aspetto e lingua > Qualità delle
foto e dei video che invii** con l'header `X-Fedi3-Quality`. Con `standard`, il valore
predefinito:

- le foto JPEG scendono a 2048 px sul lato più lungo e a qualità 85;
- una PNG o WebP opaca diventa una JPEG con gli stessi limiti quando è almeno quattro
  volte più piccola del file lossless. Succede con le foto; screenshot, disegni e
  immagini con trasparenza restano lossless.

Con `high`, senza header, e sempre sul relay, valgono solo le regole qui sotto.

- PNG/GIF/WebP statiche: ricodificate in WebP lossless solo se almeno il 10%
  più piccole. I pixel restano identici; GIF/WebP/APNG animate non sono mai
  ricodificate per non perdere l'animazione; i media animati non hanno
  un'anteprima statica, quindi le tile della timeline continuano a caricare
  l'originale animato.
- AVIF/HEIC/HEIF (immagini ISO-BMFF) sono accettate così come sono: le feature
  del decoder non sono abilitate, quindi vengono salvate senza
  ricodifica né anteprima derivata. Da Android 9 in poi l'app le converte prima in JPEG
  (`PhotoConverter.kt`), perché molti browser e piattaforme non le mostrano; se il
  telefono non riesce a leggerne una, o se ha trasparenza, parte l'originale.
- JPEG: ricodificate a qualità 92 solo se almeno il 10% più piccole. In genere si
  risparmia il 20-40% sugli originali della
  fotocamera. La qualità è visivamente lossless per le foto.
- Le immagini oltre 4096 px sul lato più lungo vengono ridimensionate con un
  filtro Lanczos prima del salvataggio. Il limite è sopra qualsiasi dimensione
  di visualizzazione.
- Il profilo colore RGB (ICC) dell'originale resta nell'immagine ricodificata e
  nell'anteprima, così le foto a gamma ampia mantengono i colori.
- Ogni immagine riceve un placeholder blurhash e un'anteprima derivata (lato
  massimo 960 px: JPEG qualità 85 per le foto, WebP lossless per grafica e
  screenshot).

### Audio e video

Audio e video sono già compressi dallo stack di cattura, quindi ricodificarli
introdurrebbe perdita generazionale. La pipeline riconosce container e codec
(H.264/HEVC/VP8/VP9/AV1, Opus/AAC/MP3/Vorbis/FLAC) e mantiene invariati i dati
audio e video.
I codec efficienti vengono riconosciuti come tali; i payload PCM/WAV restano
come caricati e possono essere convertiti dalle impostazioni di cattura.

L'app converte i video prima di cifrarli o caricarli. Android usa Media3
Transformer con i codec hardware del telefono (`VideoCompressor.kt`); Linux usa la modalità
di codifica di libmpv, già necessaria per la riproduzione, con l'encoder x264 o OpenH264
del sistema (`mpv_video_converter.dart`); Windows usa i propri codec
(`video_converter.cpp`, Windows.Media.Transcoding):

- H.264 e AAC in MP4, l'unico formato riprodotto da tutte le piattaforme a cui
  arriva un post;
- 720p a 2,5 Mbps, oppure 1080p a 5 Mbps con **Impostazioni > Aspetto e lingua > Qualità delle foto
  e dei video che invii**; al massimo 30 fotogrammi al secondo, HDR convertito in SDR;
- meno bit per i video lunghi, così rientrano nel limite di upload di 20 MiB, fino a
  700 kbps (circa tre minuti);
- un video già H.264/AAC in MP4 e abbastanza leggero parte com'è, e così uno che il
  dispositivo non riesce a convertire, entro il limite. Su Linux il file convertito viene
  riaperto prima dell'invio, perché libmpv omette una traccia quando manca il suo encoder.

Windows converte i video HEVC e VP8/VP9 solo quando è installata l'estensione
corrispondente del Microsoft Store; altrimenti parte l'originale. Le parti di una diretta registrata
restano VP8.

I telefoni salvano i video verticali come immagini orizzontali più una rotazione. Il
convertitore Android li scrive già dritti. Su Linux e Windows il player gira gli altri con
un filtro (`video_player.dart`), perché il renderer software di libmpv chiude l'app quando
riceve un'immagine ruotata.

Le impostazioni di cattura usano codec efficienti in modo esplicito:

- note audio: AAC-LC, 48 kHz, mono, 96 kbps (trasparente per la voce e circa un
  terzo del precedente payload 128 kbps stereo);
- note video: 480p a 1,5 Mbps con l'encoder del telefono o del Mac. Su Linux e Windows VP8
  a 720p30 e Opus, registrati dal core e convertiti come gli altri video;
- chiamate: Opus a 48 kHz mono con FEC in banda, vedere sotto.

### Metadati privati

Posizione GPS, fotocamera, autore, date e miniature incorporate sono rimossi da ogni
foto e video prima del salvataggio, anche quando il media non viene ricodificato:

- JPEG: EXIF, XMP, IPTC, commenti e tutto ciò che segue l'immagine (i filmati delle
  foto in movimento). Restano la rotazione e il profilo colore.
- PNG e WebP: blocchi EXIF, XMP e di testo.
- HEIC e AVIF: gli elementi EXIF e XMP.
- MP4, MOV e 3GP: i blocchi `udta`, `meta` e XMP, e le tracce di metadati in cui le
  action cam registrano la posizione. I file audio mantengono titolo, artista e
  copertina, e perdono la posizione.

I file ISO-BMFF sono azzerati sul posto, quindi i dati multimediali non si spostano.
GIF, WebM, Matroska, tracce di sottotitoli e documenti come i PDF non sono modificati.

### Connessioni lente

Un upload ha 30 secondi più il tempo per trasferire il file a 64 KiB/s (60 secondi
più lo stesso tempo nell'app), invece di un limite fisso. I download dei media usano
la stessa regola per il file più grande e si fermano quando un server non invia nulla
per 20 secondi.

## Anteprime e banda

L'anteprima è salvata accanto all'originale come `<stem>.thumb` ed è servita
dalla stessa rotta media con `?thumb=1`:

```
GET /users/{username}/media/{id}?thumb=1
```

I client richiedono l'anteprima per le tile di timeline e chat e l'originale per
il visualizzatore a schermo intero. I server non Fedi3 ignorano il parametro e
continuano a servire l'originale, quindi l'URL resta compatibile. Quando
l'anteprima manca la rotta risponde `404` invece di trasmettere l'originale: per
un video significherebbe scaricare l'intero file solo per un poster. Il client
ricade sull'immagine originale o sul primo frame del player. Le anteprime sono
eliminate insieme al media originale dal relay e dal GC dello storage del core.
I media su WebDAV non hanno copia locale, quindi la loro anteprima ricade
sull'URL originale.

### Poster dei video

Il client Flutter estrae il primo frame di ogni video caricato con `media_kit`
(JPEG, best-effort) e lo invia a
`POST /users/{username}/media/{id}/poster`. Il core lo salva come `<stem>.thumb`
accanto alla copia locale e lo inoltra al relay, che memorizza la stessa chiave.
Le tile di timeline e chat mostrano così un poster statico economico invece di
un rettangolo nero, e il player inline sovrappone il poster finché il decoder
non presenta il primo frame. I video caricati prima di questa funzione, o i
video Fedi3 federati senza poster, ricadono su un player in pausa che decodifica
il primo frame. Per i media non Fedi3 il client evita `?thumb=1` perché quei
server trasmetterebbero l'intero video; il poster arriva dal player in pausa.

### Video web incorporati

Le anteprime dei link riproducono i video web dentro Fedi3, senza aprire un
browser. Tutti tranne quelli di YouTube usano il player del progetto:

- YouTube su Android, Windows, iOS e macOS: il suo player incorporato, quello che
  offre alle altre app, nella web view del sistema (`EmbeddedPage`; WebView2 su
  Windows). Agli altri player YouTube risponde quasi sempre con un controllo che
  chi guarda non sia un bot, che non viene aggirato. Le sue condizioni danno forma
  a `YouTubePlayer`: niente copre il player, è alto almeno 200 punti e il
  `Referer` dice quale app lo mostra (senza, YouTube risponde con l'errore 153).
  È quello di `youtube-nocookie.com` e si carica solo dopo un tocco. Un link al
  suo interno si apre nel browser.
- YouTube su Linux, che non ha una web view: la risposta `player` di InnerTube. Si
  preferisce un file con immagini e suono, poi la playlist delle dirette, poi una
  traccia H.264 e una AAC unite in un indirizzo `edl://`. Ogni file viene chiesto
  una volta prima dell'uso. Quando YouTube rifiuta, e capita spesso, la scheda
  propone il browser.
- PeerTube (pagine con `og:platform`): la risposta `/api/v1/videos/{id}` del
  server. Il miglior file intero con immagini, fino a 1080p, è preferito alla
  playlist HLS. I file dentro una playlist sono a pezzi e un video lungo
  impiegherebbe minuti ad aprirsi. È il ripiego del player condiviso qui sotto.
- Vimeo: la risposta pubblica `player.vimeo.com/video/{id}/config`, tranne per i
  video cifrati.
- Altre pagine: `og:video`/`twitter:player:stream`, tag `<video>`/`<source>` e
  JSON-LD `contentUrl`; gli URL relativi sono risolti rispetto alla pagina.
- FFmpeg prima della 8.0 perde il segno quando salta in una playlist HLS fatta di
  pezzi MP4, o ne cambia l'immagine. Per aprirla, per cambiare qualità e per un
  salto oltre la parte caricata, `HlsSeek` scrive una copia della
  playlist senza i pezzi precedenti, con una sola immagine e il suo audio, e il
  player apre quella. Le altre playlist si spostano come al solito.
- File diretti e manifest HLS/DASH (`mp4`, `webm`, `mov`, `m3u8`, `mpd`) sono
  riprodotti così come sono.

Gli indirizzi degli stream scadono, quindi vengono cercati a ogni riproduzione.
Un video cifrato, o il cui sito chiede un accesso o una verifica, non viene
aggirato: la card dice che si può guardare solo sul suo sito e propone di aprirlo.
Dailymotion rifiuta a caso gran parte delle richieste delle sue playlist, quindi i
suoi link si aprono nel browser.

### Video di PeerTube condivisi mentre si guardano

Chi guarda un video di PeerTube passa i suoi segmenti agli altri, nella pagina web
come in Fedi3. `app/lib/services/peertube/` è il port di ciò che il player di
PeerTube fa con p2p-media-loader, e parla lo stesso protocollo:

- `PeerTubeVideo` chiede al server la playlist HLS, lo SHA-256 di ogni segmento,
  il tracker e i server STUN. `SwarmNaming` costruisce il nome comune a chi guarda
  la stessa dimensione: è cambiato in PeerTube 8.3 e dopo la 9.0, e un tracker
  esclude chi chiede un nome che non conosce.
- `SwarmTracker` trova gli altri spettatori con il tracker WebTorrent del server,
  `WebRtcDialer` si collega a loro con i canali dati WebRTC e `SegmentPeer`
  scambia i segmenti.
- `PeerTubeStream` è la playlist che il player apre, servita dal dispositivo a sé
  stesso su `127.0.0.1` sotto un percorso segreto. Ciò che serve entro 6 secondi
  arriva dal server, e così i 30 secondi successivi se nessuno spettatore li ha.
  I segmenti seguenti, fino a 3 minuti più avanti, arrivano dagli spettatori. Il
  segmento di un altro spettatore si usa solo se il suo SHA-256 è quello
  pubblicato.
- `IsolateFetcher` scarica dai server in un isolate a parte: in quello che disegna
  l'app, il primo segmento impiegava più di tre volte tanto.

Funziona per i post di PeerTube e per i link ai suoi video, da PeerTube 7.1 in
poi. Dirette, server più vecchi, server senza tracker e video senza playlist
arrivano solo dal server, e così tutto quando il flusso condiviso non parte. Linux
ha bisogno anche di un server audio (PulseAudio o PipeWire), perché senza la
libreria WebRTC chiude l'app.

Gli altri spettatori possono vedere l'indirizzo IP del dispositivo, come sul sito
di PeerTube. Nessuno viene contattato prima che il video parta. **Impostazioni >
Privacy > Video** disattiva lo scambio, e con una connessione mobile a consumo il
dispositivo riceve soltanto. Le statistiche del player dicono quanti peer sono
collegati e quanta parte del video è arrivata da loro.

### Controlli del player

Il player inline gestisce i propri controlli invece di affidarsi ai default di
piattaforma: play/pausa, seek, volume/mute, selezione della traccia video
(risoluzione), modalità di adattamento e pulsante tutto schermo/riduci. Un tap
sulla superficie del video mostra i controlli e viene assorbito, così la card
del post non apre il thread; il pulsante pausa alterna poi la riproduzione. I
controlli si nascondono durante la riproduzione e restano visibili in pausa.
Quando la tile esce quasi del tutto dallo schermo il player mette in pausa
automaticamente.

## Chiamate

`CallMediaPolicy` (client) applica il profilo codec/bitrate delle chiamate:

| Profilo | Audio | Video |
| --- | --- | --- |
| Chiamata audio 1:1 | Opus 48 kHz mono, 32 kbps, FEC in banda | - |
| Videochiamata 1:1 | Opus 32 kbps | 720p30, 1,5 Mbps, degradazione bilanciata |
| Chiamata di gruppo | Opus 24 kbps per peer | cattura 720p ridotta a 480p, 500 kbps per peer, 24 fps |
| Condivisione schermo | Opus 32 kbps | 15 fps, 2,5 Mbps, priorità alla risoluzione |

Il microfono viene catturato come singolo canale mono a 48 kHz con cancellazione
dell'eco, soppressione del rumore e guadagno automatico. I transceiver audio
preferiscono Opus con FEC in banda; la negoziazione video è lasciata a WebRTC
così gli encoder hardware e RTX restano disponibili.

### Condivisione schermo su Linux/Wayland (limite noto)

La condivisione schermo usa `getDisplayMedia`, che su Linux passa dal portale
XDG (PipeWire). Su KDE Plasma Wayland con stack GL Mesa/zink il capturer
restituisce frame neri: l'area condivisa appare nera sul dispositivo remoto con
il solo cursore del compositor visibile. Verificato il 18 novembre 2026 (Plasma
Wayland, 1920x1080 SDR, `flutter_webrtc` 1.6.3, la release corrente): sia la
sorgente schermo intero sia la singola finestra risultano nere, mentre lo stream
viene comunque prodotto e inviato (RTP attivo, circa 190 kbps per una schermata
quasi statica), quindi il difetto è solo visivo.

Spectacle cattura correttamente lo stesso schermo. Questo circoscrive il
problema al percorso di cattura app/plugin, ma non ne accerta la causa precisa.
Un successivo test reale del 19 novembre ha riprodotto la cattura nera anche con
`GDK_BACKEND=x11`: libwebrtc rileva la sessione Wayland indipendentemente da GTK.
Questa variabile **non è una soluzione verificata**; non eliminare le variabili
di sessione per aggirare il consenso del portale.

Il doppio selettore ha una spiegazione distinta nei sorgenti della dipendenza
`flutter_webrtc` 1.6.3 / libwebrtc m150.7871.07 distribuita: l'enumerazione avvia
un capturer e la cattura effettiva ne avvia un altro. Non dipende dalla richiesta
di audio di sistema. Restano necessari una correzione nativa e un nuovo test
reale; la protezione dai tocchi ripetuti evita soltanto richieste app concorrenti.

## Limiti

- `MAX_IMAGE_DIM` 8192 px e `MAX_IMAGE_ALLOC_BYTES` 512 MiB proteggono dalle
  bombe di decompressione. Il core locale rifiuta un upload immagine non
  decodificabile con `415`; il relay, la cui verifica di firma ha già
  riconosciuto il tipo dichiarato, mantiene il payload invariato senza
  anteprima.
- `max_body_bytes` limita comunque l'intero corpo dell'upload.
- La quota media per utente del relay è conteggiata sulla dimensione compressa.

## Verifica

- `cargo test -p fedi3_media`: sniffing codec, ricodifica PNG lossless,
  ricodifica JPEG solo se più piccola, ridimensionamento, anteprima e blurhash.
- `cargo test -p fedi3_core -p fedi3_relay`: comportamento di upload/serve/delete,
  inclusa la rotta `?thumb=1` e la contabilità della quota.
- `flutter test test/unit/media_codec_policy_test.dart`: URL anteprima e
  costanti/vincoli della politica delle chiamate.
- `flutter test test/unit/mpv_video_converter_test.dart` (Linux): una conversione reale.
- `flutter test test/unit/web_video_test.dart`: risoluzione di URL video
  diretti/HLS senza scaricare il payload.
- Test poster: `video_poster_is_stored_and_served_as_preview` (core) e
  `media_video_poster_is_served_as_preview` (relay), incluso il `404` per
  un'anteprima mancante.

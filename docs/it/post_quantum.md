# Crittografia post-quantum e compressione

Un computer quantistico abbastanza grande romperebbe RSA e le curve ellittiche. I dati
registrati oggi potrebbero quindi essere letti in futuro, perciò lo scambio delle chiavi
deve cambiare prima che quel computer esista. Fedi3 usa uno scambio **ibrido**: X25519
insieme a ML-KEM-768 (FIPS 203). Un attaccante deve rompere entrambi.

## Che cosa è protetto

| Dati | Protezione |
| :--- | :--- |
| Messaggi, reazioni, ricevute di chat e segnali delle chiamate | X-Wing (X25519 + ML-KEM-768), AES-256-GCM, end-to-end |
| Stato dell'account sul relay (post, seguiti, impostazioni, blocchi) | AES-256-GCM con una chiave condivisa solo dai dispositivi collegati |
| Cronologia delle chat tra dispositivi collegati | la stessa chiave condivisa |
| Richieste P2P tra peer Fedi3 | X-Wing con chiavi che durano al massimo 12 ore |
| Connessioni QUIC e HTTPS aperte da core e relay | X25519MLKEM768 quando l'altro lato lo supporta |
| Pacchetto di identità sul relay | chiave di recupero che dipende anche dall'identità chat |

## Che cosa non lo è

- Le firme ActivityPub restano RSA perché tutti gli altri server lo richiedono. Una firma
  registrata oggi non rivela nulla in futuro; per falsificarla il computer quantistico
  serve subito.
- Audio e video di chiamate e dirette usano WebRTC, il cui handshake DTLS non è
  post-quantum. Le richieste che ripiegano su un canale dati WebRTC hanno lo stesso
  limite.
- Il relay legge le attività federate quando arrivano e le conserva per un core offline
  cifrate con RSA-OAEP. I media dei post non sono cifrati end-to-end; i file
  inviati in chat sì, e il relay ne vede solo la dimensione.
- Le richieste HTTPS fatte direttamente dall'app Flutter usano la libreria TLS della
  piattaforma.
- La chat non ha un ratchet: chi ottiene le chiavi di un dispositivo può leggere i
  messaggi cifrati con quelle chiavi.
- Un relay può dichiarare che è presente un dispositivo vecchio e tenere così un account
  sul formato chat precedente, che usa Kyber768 senza X25519. Non può leggere i messaggi
  in questo modo e non può riportare lo stato dell'account al formato precedente.

Un server HTTPS ha bisogno di un proxy che offra X25519MLKEM768. Caddy 2.10 e successivi
lo fa per impostazione predefinita; nginx richiede OpenSSL 3.5 o successivo.

## Chiavi

Tutti i dispositivi collegati condividono già un'identità chat Kyber768. Il suo segreto
contiene 32 byte casuali che nessun dato pubblico rivela: i dispositivi ne derivano le
nuove chiavi con HKDF-SHA256 e concordano senza un nuovo abbinamento.

La chiave pubblica ibrida è pubblicata nel bundle chat come `pq` (`alg`, `public_b64`,
`signature_b64`) con una firma propria. La firma del resto del bundle è calcolata senza
quel campo, così i client precedenti la verificano ancora.

## Envelope chat, versione 2

`v` vale 2 e `kem_alg` è `x-wing-768`; il testo cifrato del KEM è di 1120 byte. Gli altri
campi mantengono il loro significato. L'intestazione è autenticata. Il testo in chiaro è
compresso e poi riempito, così la lunghezza rivela solo l'ordine di grandezza.

Un client usa la versione 2 solo se il relay e tutti i dispositivi del destinatario
possono leggerla. Ogni dispositivo dichiara le proprie chiavi quando interroga il relay;
il relay risponde `pq.ready` quando tutti i client visti nelle ultime 24 ore hanno le
stesse chiavi. Finché un dispositivo non è aggiornato, i nuovi messaggi usano la
versione 1. I contatti conservano un profilo fino a un'ora, quindi un dispositivo con una
versione precedente può perdere i messaggi inviati nell'ora dopo il suo ritorno. Li legge
dallo spool appena viene aggiornato.

## Stato dell'account, versione 2

Il formato precedente derivava la chiave da quella RSA. Quando tutti i dispositivi sono
pronti, i record vengono caricati di nuovo come versione 2 e sostituiscono i precedenti
sul relay. Il passaggio è definitivo. Un dispositivo con una versione precedente conserva
i propri dati e riprende la sincronizzazione dopo l'aggiornamento.

## Chiave di recupero dell'identità

I nuovi account pubblicano un pacchetto versione 3. In un account esistente la chiave di
recupero salvata continua a funzionare finché il proprietario non sceglie **Sicurezza →
Mostra chiave di recupero identità → Crea una nuova chiave**. La nuova chiave va
conservata e la vecchia smette di funzionare. Il relay non accetta una versione
precedente al posto di una più recente. Se il pacchetto va pubblicato di nuovo, per
esempio su un altro relay, mantiene la versione della chiave che l'utente possiede.

Un dispositivo con chiavi chat diverse dal resto dell'account, cosa possibile al primo
avvio delle versioni precedenti, le prende da solo da un pacchetto versione 2.

## Richieste P2P

Un peer consegna una chiave temporanea su `/.fedi3/pq/key`; le richieste vengono poi
sigillate con quella chiave e inviate a `/.fedi3/pq/request`. La connessione libp2p
autentica il peer. Un peer che risponde `404` è più vecchio e riceve richieste normali
sulla connessione libp2p cifrata, come prima. Lo stato `421` indica che la chiave è stata
sostituita.

## Compressione

I dati cifrati non si comprimono, quindi la compressione avviene prima della cifratura. È
senza perdita (DEFLATE) e viene saltata quando non riduce i dati, come per foto e video.
Si applica a chat, cronologia, stato dell'account e richieste P2P. Le risposte HTTP
ricevute da core e relay usano gzip. La compressione di immagini, audio e video è
descritta in [media_codec.md](media_codec.md).

## Aggiornamento

1. Aggiornare il relay. I client esistenti continuano a funzionare.
2. Aggiornare l'app su tutti i dispositivi dell'account.
3. I nuovi formati partono da soli entro pochi minuti.
4. Creare e conservare una nuova chiave di recupero.

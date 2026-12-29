# Crittografia post-quantum e compressione

Un computer quantistico abbastanza grande romperebbe RSA e le curve ellittiche. I dati
registrati oggi potrebbero quindi essere letti in futuro, e le firme potrebbero essere
falsificate. Per questo Fedi3 usa crittografia **ibrida** tra i propri nodi: l'algoritmo
classico insieme a uno post-quantum, così che un attaccante debba romperli entrambi.

- Scambio delle chiavi: X25519 + ML-KEM-768 (FIPS 203), combinati come X-Wing.
- Firme: RSA o Ed25519 + ML-DSA-65 (FIPS 204).

Ibrida, e non solo post-quantum, perché i nuovi algoritmi e le loro librerie sono
giovani: se in uno di essi si trova un difetto, quello classico regge ancora. Tutto ciò
che vedono i server ActivityPub classici resta com'era, e non si accorgono di nulla.

## Che cosa è protetto

| Dati | Protezione |
| :--- | :--- |
| Messaggi, reazioni, ricevute di chat, segnali delle chiamate, post per gli amici e community private | X-Wing, AES-256-GCM, end-to-end; firmati con RSA + ML-DSA-65 |
| Audio e video delle chiamate tra poche persone | un secondo strato AES-GCM su ogni fotogramma, con una chiave che viaggia nei segnali della chiamata |
| Stato dell'account sul relay (post, seguiti, impostazioni, blocchi) | AES-256-GCM con una chiave condivisa solo dai dispositivi collegati |
| Cronologia delle chat tra dispositivi collegati | la stessa chiave condivisa |
| Attività che il relay conserva per un core offline | X-Wing verso la chiave dell'account |
| Attività inviate a una casella P2P o sul canale dati WebRTC | X-Wing verso la chiave del destinatario |
| Richieste tra nodi Fedi3 via P2P | X-Wing con chiavi che durano al massimo 12 ore |
| Post che viaggiano per gossip tra dispositivi | firmati con RSA + ML-DSA-65 |
| Telemetria, avvisi di trasloco e checkpoint di trasparenza dei relay | firmati con Ed25519 + ML-DSA-65 |
| Connessioni QUIC e HTTPS aperte dal core e dal relay | X25519MLKEM768 quando l'altro lato lo supporta |
| Pacchetto d'identità sul relay | chiave di recupero che dipende anche dall'identità della chat |

## Che cosa non lo è

- Le firme HTTP di ActivityPub restano RSA perché ogni altro server lo richiede. Una
  firma registrata oggi non rivela nulla in futuro; per falsificarne una serve il
  computer quantistico in quel momento.
- Il relay legge le attività federate quando arrivano: vengono da server che di tutto
  questo non sanno nulla. I media dei post non sono cifrati end-to-end; i file inviati
  in chat sì, e il relay ne vede solo la dimensione.
- Le conferenze con molti partecipanti e le dirette passano da un core che inoltra i
  media, e mantengono la sola cifratura DTLS di WebRTC. Le dirette sono comunque
  pubbliche. Le chiamate con un contatto fermo a una versione precedente alla 1.0
  hanno lo stesso limite.
- Le connessioni libp2p su TCP, WebSocket e circuiti relay usano Noise con X25519. Le
  richieste al loro interno sono sigillate come descritto sotto; i post pubblici via
  gossip non sono segreti. L'identità di un nodo libp2p e i record di scoperta sono
  Ed25519 e RSA.
- Le richieste HTTPS fatte direttamente dall'app Flutter usano la libreria TLS della
  piattaforma.
- Gli aggiornamenti dell'app sono firmati con Ed25519.
- La chat non ha un ratchet: chi ottiene le chiavi di un dispositivo può leggere i
  messaggi cifrati per esse.

Un server HTTPS ha bisogno di un proxy che offra X25519MLKEM768. Caddy dalla 2.10 lo fa
in modo predefinito; nginx richiede OpenSSL 3.5 o successivo.

## Chiavi

Tutti i dispositivi collegati condividono l'identità della chat, 2400 byte casuali che
nessun dato pubblico rivela. Da essa derivano ogni altra chiave con HKDF-SHA256, e così
concordano senza un nuovo abbinamento: la chiave X-Wing, la chiave dello stato
dell'account e la chiave di firma ML-DSA-65.

Il bundle della chat di un account le pubblica come `pq`: `alg` e `public_b64` per la
chiave X-Wing, `sig_alg` e `sig_public_b64` per la chiave di firma, con `signature_b64`
(RSA) e `pq_signature_b64` (ML-DSA-65) che le legano entrambe all'account. Un contatto
fissa le due chiavi insieme: il numero di sicurezza le copre entrambe, e un contatto che
all'improvviso mostra un'altra chiave di firma, o nessuna, è trattato come un contatto
la cui chiave è cambiata.

Un relay deriva la propria chiave ML-DSA-65 dal seme Ed25519, quindi non ha nulla di
nuovo da conservare o da salvare. Gli altri relay la fissano al primo contatto e da
allora rifiutano telemetria e avvisi di trasloco di quel relay privi della sua firma.

## Envelope della chat

`v` vale 2 e `kem_alg` è `x-wing-768`; il testo cifrato del KEM è di 1120 byte.
L'intestazione dell'envelope è autenticata. Il testo in chiaro è compresso e poi
riempito, quindi la sua lunghezza rivela solo l'ordine di grandezza. `signature_b64` è
la firma RSA e `pq_signature_b64` quella ML-DSA-65, sugli stessi byte; una volta che il
mittente pubblica una chiave di firma, un envelope senza la seconda firma è rifiutato.

I formati precedenti alla 1.0 (solo Kyber768 per la chat, una chiave derivata da RSA per
lo stato dell'account, RSA-OAEP per le consegne P2P) non vengono più scritti. Un relay
1.0 usa ancora RSA-OAEP per la coda di un account il cui core non ha pubblicato una
chiave ibrida. Lo stato dell'account nel vecchio formato viene ancora letto una volta e
ricaricato nel nuovo.

## Post di rete

Un post che raggiunge altri dispositivi per gossip porta `fedi3Proof` con la firma RSA
dell'autore e, come `pqAlg` e `pqSignature`, quella ML-DSA-65. Un dispositivo che
conosce la chiave di firma dell'autore le richiede entrambe.

## Chiave di recupero dell'identità

I nuovi account pubblicano un pacchetto versione 3. Un account creato prima mantiene
valida la chiave di recupero salvata finché il proprietario non ne crea una nuova:
l'app lo dice all'avvio e porta a **Sicurezza → Mostra chiave di recupero → Crea una
nuova chiave**. La nuova chiave va poi salvata e la vecchia smette di funzionare.
Nessun altro può farlo, nemmeno chi gestisce il relay: il pacchetto è cifrato con una
chiave che hanno solo i dispositivi. Il relay non accetta una versione più vecchia
sopra una più nuova.

## Chiamate

Ogni connessione di una chiamata riceve una chiave casuale di 256 bit, inviata con
l'offerta dentro i segnali della chiamata, che sono messaggi di chat. Entrambi i lati
cifrano poi ogni fotogramma audio e video con AES-GCM prima che WebRTC aggiunga la
propria cifratura. Se uno dei due non può, la chiamata prosegue come prima.

## Richieste P2P

Un nodo distribuisce una chiave temporanea su `/.fedi3/pq/key`; le richieste vengono
poi sigillate verso di essa e inviate a `/.fedi3/pq/request`. La connessione libp2p
autentica il nodo. Lo stato `421` significa che la chiave è stata sostituita.

## Compressione

I dati cifrati non si comprimono, quindi la compressione avviene prima della cifratura.
È senza perdita (DEFLATE) e viene saltata quando non riduce i dati, come con foto e
video. Si applica a chat, cronologia delle chat, stato dell'account e richieste P2P. Le
risposte HTTP verso il core e il relay usano gzip. La compressione di immagini, audio e
video è descritta in [media_codec.md](media_codec.md).

## Aggiornare alla 1.0

1. Aggiornare prima il relay. I client 0.20 continuano a funzionare con esso.
2. Aggiornare l'app su ogni dispositivo dell'account. Un dispositivo lasciato a una
   versione precedente non legge più i nuovi messaggi di chat, né ciò che il relay ha
   conservato per lui mentre era offline, finché non viene aggiornato.
3. Creare e salvare una nuova chiave di recupero se l'app lo chiede.

# Privacy

Fedi3 è il client di un social network. Invia in rete ciò che pubblichi o scrivi, alle persone e ai
server a cui è destinato, e chiede ai server ciò che vuoi vedere. Non ha pubblicità né analisi
dell'uso, e non invia da solo al progetto log o dati di utilizzo.

## Che cosa resta sul dispositivo

- Le chiavi private dell'account. Il relay che scegli ne conserva solo una copia cifrata, per
  recuperare l'account su un nuovo dispositivo: si apre con la tua chiave di recupero, che l'app non
  invia mai.
- Il database con post, chat e impostazioni, e le immagini degli altri server tenute in cache.
- I log di diagnostica. Puoi leggere, esportare o cancellare quelli dell'app; nessuno li riceve se non
  li invii tu.

## Che cosa esce dal dispositivo, e verso chi

| Verso | Che cosa | Quando |
| --- | --- | --- |
| Il relay che scegli | Il tuo indirizzo di rete, nome dell'account, profilo, post pubblici con i loro media, presenza, chat cifrate e dati cifrati dell'account | Finché l'account usa quel relay. Senza relay, niente di questo |
| Altri server e persone del fediverso | Ciò che pubblichi per loro, follow, reazioni e risposte, firmati dal tuo account | Quando agisci |
| I server dei post che leggi | Il tuo indirizzo di rete e la richiesta del post, dell'immagine, del video o dell'anteprima della pagina | Quando il contenuto viene mostrato, se non è già sul dispositivo |
| Altri dispositivi Fedi3 | Il tuo indirizzo di rete, nella consegna diretta e nelle chiamate | Mentre si usa la rete peer-to-peer |
| Server STUN di Cloudflare e Google, TURN del relay | Il tuo indirizzo di rete; il TURN trasporta anche audio e video cifrati | Durante una chiamata o una diretta. Lo STUN serve anche a due dispositivi per trovare un percorso diretto |
| GitHub, e jsDelivr come copia di riserva | Il tuo indirizzo di rete e una semplice richiesta di elenco dei relay, annunci, starter pack e nuove versioni | All'avvio, ogni poche ore o quando apri quelle pagine |
| Google, oppure l'app UnifiedPush che scegli (Android) | Un risveglio cifrato, senza mittente e senza testo | Quando arriva qualcosa e l'app è chiusa. Puoi passare al collegamento diretto |
| Chi guarda lo stesso video di PeerTube, il suo server e i server STUN che indica | Il tuo indirizzo di rete e le parti del video che hai già | Mentre guardi il video. Puoi disattivarlo nelle impostazioni di privacy. Con una connessione mobile a consumo ricevi soltanto |
| YouTube (Android, Windows, macOS, iOS) | Il tuo indirizzo di rete e ciò che raccoglie il suo player, che è una pagina web | Dopo che tocchi un video di YouTube in un post |
| I siti delle tue fonti di notizie | Il tuo indirizzo di rete, come con un browser | Mentre l'app è aperta, se aggiungi fonti |
| Servizi di GIF e di traduzione | Le parole che cerchi o il testo che chiedi di tradurre | Solo se imposti il servizio con una tua chiave o un tuo indirizzo |

Ognuno di questi servizi ha le proprie regole sulla privacy. Quanto a lungo un relay conserva i suoi
log lo decide chi lo gestisce: chiedi al gestore di quello che usi.

## I limiti da conoscere

- I post pubblici sono pubblici, e gli altri server ne tengono una copia. Eliminando un post si chiede
  loro di eliminarlo; potrebbero non farlo.
- Le chat sono cifrate da un capo all'altro. Foto e video nei post no. Che cosa è protetto, e come, è
  in [Cifratura post-quantum](post_quantum.md).
- Il relay sa chi consegna a chi e quando, anche dove non può leggere il contenuto: vedi
  [Decentralizzazione](decentralization.md).

## Domande

Apri una segnalazione su [GitHub](https://github.com/redhunt07/Fedi3/issues), oppure scrivi in privato
come descritto in [SECURITY.md](../../SECURITY.md) se la questione è riservata.

# Ordine del feed e dei reel

Home e Reel hanno due ordini, uno accanto all'altro: **In evidenza** e **Più recenti**. La
scelta resta salvata. In evidenza mette per primi i post recenti più popolari, con regole
uguali per tutti. Non profila mai chi legge.

## Cosa usa

| Dato | Usato |
| --- | --- |
| Ora di pubblicazione | Sì |
| Persone che hanno risposto, condiviso o messo Mi piace | Sì, come numero |
| Account che segui, blocchi o silenzi | Sì: li hai scelti tu |
| Reel già visti | Solo per metterli in fondo |
| Cosa guardi, per quanto tempo, apri, cerchi, commenti o ti piace | Mai |
| Punteggi degli autori, gruppi di lettori simili | Mai |

L'ordine è calcolato sul tuo dispositivo (`crates/fedi3_core/src/ranking.rs`).

## La formula

Ogni post parte dalla sua ora di pubblicazione e guadagna o perde alcune ore. Vince il più alto.

| Motivo | Home | Reel |
| --- | --- | --- |
| Segui chi lo condivide | +6 h | +4 h |
| È una risposta | −4 h | nessuno |
| Ogni post successivo dello stesso account in 24 ore | fino a −2 h, al massimo −12 h in tutto | uguale |
| Popolarità | fino a `36 × N / (N + 60)` h | fino a `48 × N / (N + 10)` h |

`N` è il numero di post arrivati nelle ultime 24 ore, contandone al massimo 3 per account.
Così la popolarità si adatta al traffico. Nella Home vale al massimo 5 ore con 10 post al
giorno, 18 con 60 e 33 con 600. Nei Reel vale 24 ore già con 10.

Le ore perse per i post successivi dello stesso account seguono il traffico allo stesso
modo: si moltiplicano per `N / (N + 60)` nella Home e `N / (N + 10)` nei Reel. Con 10 post
al giorno chi scrive tre post di fila perde circa mezz'ora sul primo, che resta vicino agli
altri; con 600 ne perde quasi 4.

La popolarità va da 0 a 1 e si misura rispetto agli altri post delle ultime 72 ore, su scala
logaritmica. Dieci reazioni sono molte su una rete piccola e poche su una grande.

- **Reazioni verificate:** sono arrivate al dispositivo firmate da chi le ha fatte. Una
  risposta vale 3, una condivisione 2, un Mi piace 1. Una persona conta una volta per post.
  Le tue reazioni e quelle dell'autore non contano.
- **Totali dichiarati:** vengono dal server del post, che potrebbe inventarli. Danno al
  massimo metà della popolarità, e il più alto resta fuori dal confronto.

Poi:

- lo stesso account non compare due volte in quattro post di fila, se ce ne sono altri
  indietro di dodici ore al massimo: un post di giorni fa non ne supera uno nuovo per questo;
- nei Reel un posto ogni cinque va a un reel con meno di 3 punti, estratto a sorte;
- i reel già visti vanno in fondo.

L'ordine si calcola quando apri il feed e non cambia mentre leggi. I post nuovi aspettano
dietro al loro pulsante. **Perché lo vedo**, nel menu di un post, elenca le sue ore.

## Totali senza nomi

Un Mi piace arriva solo all'autore del post. Perché gli altri sappiano che un post è
popolare, un post pubblico dichiara quante persone hanno reagito in `likes`, `shares` e
`replies` (`totalItems`), i campi che usa Mastodon. Non dice mai chi.

Quando si apre In evidenza, il core chiede i totali di al massimo 40 post recenti,
ciascuno al massimo ogni 30 minuti. Tutti i post recenti fanno a turno, letti o no, quindi
le richieste non rivelano cosa leggi. Ogni altro elenco di post chiede allo stesso modo
per tutti i post di ogni pagina che carica, che tu li scorra o no. I server di quei post
vedono comunque una richiesta firmata dal tuo account, come per ogni post che il core
scarica. In modalità solo P2P non si chiede nulla.

## Boost dello stesso post

Quando più account condividono lo stesso post, il post compare una volta sola. Il boost
mostrato nomina gli altri: "Boost di Anna e altre 2 persone". In evidenza vale per tutto
l'ordine; in Più recenti per ogni pagina che l'app carica.

## Cosa mi sono perso

Dopo almeno 4 ore di assenza, Home si apre con la scheda **Cosa mi sono perso**. Copre il
tempo in cui l'app è rimasta chiusa, al massimo 7 giorni (2 la prima volta), e solo gli
account che segui. Ha due gruppi (`crates/fedi3_core/src/catchup.rs`):

- **Scrivono di rado**: post di account che negli ultimi 30 giorni hanno inviato al massimo
  4 post e boost, e che segui da almeno una settimana. Al massimo 2 per account, 20 in
  tutto, dal più recente. Le risposte restano fuori.
- **Condivisi da più persone**: post condivisi da due o più account che segui, ciascuno una
  volta sola, dal più condiviso, 20 al massimo.

I post restano gli stessi finché chiudi la scheda o ti assenti di nuovo. Account bloccati e
silenziati e parole silenziate restano fuori come ovunque.

| Dato | Usato |
| --- | --- |
| Account che segui | Sì: li hai scelti tu |
| Quanto ognuno di loro ha pubblicato e condiviso | Sì: è ciò che hanno fatto loro, non tu |
| Quando l'app è stata aperta l'ultima volta | Solo per delimitare il periodo; resta sul dispositivo |
| Cosa leggi, per quanto tempo, apri, cerchi, commenti o ti piace | Mai |

## API

`GET /_fedi3/timeline/catchup` restituisce `quiet` e `shared`; `POST
/_fedi3/timeline/catchup/seen` chiude la scheda. Un boost che ne rappresenta diversi porta
`fedi3BoostedBy`, gli altri account che hanno condiviso il post.


`order=ranked` su `/_fedi3/timeline/{home,unified,federated,dht,discover,reels}`. La prima
pagina contiene anche `newest`, gli id degli ultimi arrivi. Ogni elemento ha `fedi3Rank` con
le ore di ogni motivo. Il cursore è opaco. Senza `order` non cambia nulla.

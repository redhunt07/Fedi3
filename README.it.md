<div align="center">

<img src="docs/assets/branding/fedi3_logo.png" width="132" alt="Logo di Fedi3">

# Fedi3

**Il client del fediverso che tiene il tuo account sul tuo dispositivo.**

Fedi3 parla ActivityPub con Mastodon e Misskey, cifra le chat da un capo all'altro
e collega le persone direttamente, peer to peer. Nessuna istanza da affittare o a cui affidare le chiavi.

[![CI](https://github.com/redhunt07/Fedi3/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/redhunt07/Fedi3/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/redhunt07/Fedi3?label=release&color=8b7cff)](https://github.com/redhunt07/Fedi3/releases/latest)
[![Licenza: AGPL-3.0-only](https://img.shields.io/badge/license-AGPL--3.0--only-blue.svg)](LICENSE)
[![Core: Rust](https://img.shields.io/badge/core-Rust-f97316.svg)](Cargo.toml)
[![Client: Flutter](https://img.shields.io/badge/client-Flutter-38bdf8.svg)](app)

[**Scarica**](https://github.com/redhunt07/Fedi3/releases/latest) ·
[Sito](https://redhunt07.github.io/Fedi3/it/) ·
[Documentazione](docs/it/README.md) ·
[FAQ](docs/it/faq.md) ·
[English](README.md)

<img src="docs/assets/screenshots/fedi3-tour.gif" width="880" alt="Tour animato di Fedi3 su desktop e Android: feed, notizie, chat, post per gli amici, sondaggi e citazioni, conversazioni, ricerca, profilo, relay e impostazioni">

</div>

> [!NOTE]
> Fedi3 1.0 cifra più delle versioni precedenti: aggiorna prima il relay e poi tutti i
> dispositivi, perché uno fermo alla 0.20 non legge i nuovi messaggi di chat. Leggi le
> [note di release](https://github.com/redhunt07/Fedi3/releases) prima di aggiornare e
> conserva una copia della chiave di recupero.

## Perché Fedi3

Su quasi tutti i social, federati o no, il tuo account è una riga nel database di
qualcun altro. Fedi3 lo sposta sul tuo telefono o computer: un core Rust locale
custodisce l'identità, firma i post e cifra i messaggi.

- **Le chiavi restano a te.** I relay instradano il traffico e non ricevono mai le chiavi private.
- **Dentro il fediverso.** Chi usa Mastodon o Misskey ti vede e ti segue come qualsiasi altro account.
- **Funziona peer to peer.** Gli utenti Fedi3 si raggiungono direttamente, con o senza relay.
- **Tutto aperto.** Client, core e relay sono AGPL-3.0-only e stanno in questo repository.

## Funzioni

| | |
| :--- | :--- |
| **Un solo feed** | Post, storie e reel in un unico posto. Filtri per fonte (seguiti, Scopri, rete Fedi3, federata) e per media, risposte, boost e menzioni. |
| **Chat cifrata** | Chat 1:1 e di gruppo con cifratura ibrida post-quantum (X25519 + ML-KEM-768), gruppi con amministratori, permessi e link di invito, reazioni, sticker, note vocali e video. Anche foto, video e file sono cifrati. |
| **Chiamate e dirette** | Chiamate audio e video, condivisione dello schermo e dirette fino a 20 spettatori. |
| **Più dispositivi** | Colleghi telefono e computer con un codice QR; post, chat e impostazioni restano sincronizzati. |
| **Post espressivi** | Formattazione MFM, avvisi sul contenuto, più allegati e quattro livelli di visibilità. Citi un post, aggiungi un sondaggio, programmi un post per dopo e scegli chi può rispondere o citarlo. |
| **Amici e comunità** | Post che leggono solo gli amici che scegli, e comunità private con i loro membri. Sono cifrati da un capo all'altro come la chat e non vengono mai pubblicati. |
| **Una Home su misura** | Segui hashtag e crei liste di persone, ognuna nella sua scheda. Silenzi parole e hashtag. Dopo alcune ore di assenza, «Cosa mi sono perso» riporta ciò che non vorresti perdere, senza tracciare quello che leggi. |
| **Ricerca nella rete** | Cerchi in tutta la rete Fedi3, con filtri per account, media, link, sondaggi e periodo. Si trovano solo i post pubblici e il dispositivo controlla ogni risultato. |
| **Notizie** | Leggi nell'app i feed RSS, Atom e JSON di siti, blog e giornali. Fonti e articoli letti sono gli stessi su tutti i dispositivi e il relay non sa cosa leggi. |
| **Conversazioni leggibili** | Una risposta mostra il post a cui risponde, e una conversazione si apre intera, con i post precedenti sopra e le risposte sotto, anche quelle degli altri server. |
| **Più account** | Tieni più account nella stessa app, ognuno con chiave e dati propri, e porti da Mastodon le persone che segui con un file CSV. |
| **Strumenti di tutela** | Blocca, silenzia e segnala da ogni post, profilo, reel o chat. Verifica un contatto con un numero o un codice QR e blocca l'app con PIN o impronta. |
| **Inizio semplice** | Scegli un nome utente e segui persone e argomenti suggeriti, con una sola chiave di recupero da conservare. Inviti gli amici con un link o un codice QR. |
| **Libertà di relay** | Sposti l'account su un altro relay in pochi tocchi mantenendo i follower, o tieni pronto un relay di riserva per il giorno in cui il tuo smette di rispondere. |
| **Self-hosting** | Il tuo relay con Docker Compose, su una VPS o su YunoHost. |

## Screenshot

| Home | Notizie |
| :---: | :---: |
| <img src="docs/assets/screenshots/desktop-timeline.png" width="430" alt="Feed su desktop"> | <img src="docs/assets/screenshots/desktop-news.png" width="430" alt="Notizie dai siti seguiti su desktop"> |
| **Chat** | **Profilo** |
| <img src="docs/assets/screenshots/desktop-chat.png" width="430" alt="Chat cifrata su desktop"> | <img src="docs/assets/screenshots/desktop-profile.png" width="430" alt="Pagina profilo su desktop"> |
| **Relay** | **Notifiche** |
| <img src="docs/assets/screenshots/desktop-relays.png" width="430" alt="Elenco e telemetria dei relay"> | <img src="docs/assets/screenshots/desktop-notifications.png" width="430" alt="Notifiche su desktop"> |

<p align="center">
  <img src="docs/assets/screenshots/android-timeline.png" width="200" alt="Feed su Android">
  <img src="docs/assets/screenshots/android-chat-conversation.png" width="200" alt="Conversazione cifrata su Android">
  <img src="docs/assets/screenshots/android-profile.png" width="200" alt="Profilo su Android">
  <img src="docs/assets/screenshots/android-settings.png" width="200" alt="Impostazioni su Android">
</p>

<p align="center">
  <img src="docs/assets/screenshots/android-poll-quote.png" width="200" alt="Un sondaggio e un post citato nel feed">
  <img src="docs/assets/screenshots/android-search.png" width="200" alt="Ricerca in tutta la rete Fedi3 con i filtri">
  <img src="docs/assets/screenshots/android-private.png" width="200" alt="Post per gli amici, cifrati da un capo all'altro">
  <img src="docs/assets/screenshots/android-conversation.png" width="200" alt="Una conversazione con le risposte sotto il post a cui rispondono">
</p>

Gli screenshot mostrano il client reale con account dimostrativi.

## Installazione

Ogni release pubblica i pacchetti con i checksum SHA256 nella
[pagina delle release](https://github.com/redhunt07/Fedi3/releases/latest).

| Sistema | Pacchetto |
| :--- | :--- |
| Linux x86_64 | `Fedi3-linux-x86_64.AppImage` |
| Debian e Ubuntu | `fedi3_<versione>-1_amd64.deb` |
| Windows x64 | `Fedi3-windows-x64.zip` |
| Android, telefoni a 64 bit | `app-arm64-v8a-release.apk` |
| Android, vecchi telefoni ARM a 32 bit (dalla 0.12.10) | `app-armeabi-v7a-release.apk` |
| Android, emulatori x86_64 | `app-x86_64-release.apk` |

Poi apri Fedi3, scegli un nome utente e un relay dall'elenco, oppure prosegui
senza. La [guida dell'app](docs/it/app_guide.md) accompagna il primo avvio.

- Su Linux serve un Secret Service attivo, per esempio GNOME Keyring o KWallet.
- I pacchetti Android sono firmati con il certificato del progetto (si chiama
  "Android Debug", ma l'app è compilata come release) e si installano a mano; un aggiornamento deve avere lo stesso certificato.
- Non ci sono ancora pacchetti iOS e macOS.
- Le ricette AUR, Flatpak e F-Droid sono in [`packaging/`](packaging/aur); vedi [distribuzione](docs/it/distribution.md).

<details>
<summary><b>Installazione dai sorgenti con uno script</b></summary>

Leggi uno script prima di eseguirlo. `--update-only` (o `-UpdateOnly`) aggiorna senza
reinstallare le dipendenze.

```bash
# Debian e Ubuntu
curl -fsSL https://raw.githubusercontent.com/redhunt07/Fedi3/main/scripts/install_deb.sh | bash

# Arch e derivate
curl -fsSL https://raw.githubusercontent.com/redhunt07/Fedi3/main/scripts/install_arch.sh | bash
```

```powershell
# Windows (PowerShell, diritti di amministratore per gli strumenti di build)
powershell -ExecutionPolicy Bypass -Command "iex (iwr -useb https://raw.githubusercontent.com/redhunt07/Fedi3/main/scripts/install_windows.ps1); Install-Fedi3"
```

</details>

## Come funziona

```mermaid
flowchart LR
  subgraph Device["Il tuo dispositivo"]
    App["Client Flutter"] -->|FFI| Core["Core Rust<br/>identità, chiavi, cache"]
  end
  Core <-->|libp2p| Peers["Altri dispositivi Fedi3"]
  Core <-->|tunnel| Relay["Relay (opzionale)"]
  Relay <-->|ActivityPub| Fediverse["Mastodon, Misskey, …"]
  Relay <-->|HTTP| Mesh["Altri relay"]
```

Il client parla con un core che gira sullo stesso dispositivo. Il core raggiunge gli
altri utenti Fedi3 direttamente via libp2p. Un relay dà all'account un indirizzo
pubblico, così le istanze classiche possono raggiungerlo, e conserva le consegne
mentre sei offline.

| Componente | Percorso | Responsabilità |
| :--- | :--- | :--- |
| Client | [`app/`](app) | Interfaccia, media, chiamate, impostazioni |
| Core | [`crates/fedi3_core`](crates/fedi3_core) | ActivityPub, firme, cifratura, archivio, P2P |
| Relay | [`crates/fedi3_relay`](crates/fedi3_relay) | Federazione, routing, media, ricerca, coda offline |
| Protocollo | [`crates/fedi3_protocol`](crates/fedi3_protocol) | Tipi e crittografia condivisi da core e relay |
| Servizi P2P | [`crates/fedi3_p2p_infra`](crates/fedi3_p2p_infra) | Mailbox e circuit relay |

Per approfondire: [decentralizzazione](docs/it/decentralization.md) ·
[rete P2P](docs/it/p2p_network.md) · [interoperabilità](docs/it/interop.md).

## Gestire un relay

A un relay servono un dominio, Docker e Docker Compose. Su Debian, Ubuntu o Arch
l'installer configura TLS, segreti e servizi:

```bash
sudo git clone https://github.com/redhunt07/Fedi3.git /opt/fedi3
cd /opt/fedi3
sudo bash scripts/install_server.sh
```

| La tua situazione | Guida |
| :--- | :--- |
| Un server pulito | [Installazione del server](docs/it/deploy_server.md) |
| YunoHost usa già le porte 80 e 443 | [YunoHost](docs/it/deploy_yunohost.md) |
| Configurazione manuale, TLS, media, monitoraggio | [Deploy del relay](docs/it/deploy_relay.md) |
| Un relay pubblico che altri possano trovare | [Directory dei relay](docs/it/relay_directory.md) |

## Sicurezza

- Le chiavi private restano nella cartella dati del core. Un relay ne conserva solo una copia cifrata, che si apre con la tua chiave di recupero.
- Ogni richiesta federata deve avere una firma HTTP valida dell'autore dichiarato.
- Il core ascolta su loopback per impostazione predefinita e richiede un token interno.
- Le richieste in uscita bloccano gli indirizzi privati e limitano redirect e dimensioni.

Conta conoscere anche i limiti: la chat non ha forward secrecy, foto e video dei
post non sono cifrati end-to-end e chi ospita una diretta può accedere ad audio e video.
[Crittografia post-quantum](docs/it/post_quantum.md) elenca con precisione che cosa è protetto.

Segnala le vulnerabilità in privato, come descritto in [SECURITY.md](SECURITY.md).

### Politica di firma del codice (Code signing policy)

I file di Fedi3 per Windows non sono ancora firmati con un certificato: Windows può avvisare o, con
Controllo intelligente delle app attivo, bloccarli. Dalla 0.12.14 ogni release ha un elenco di checksum
firmato dal progetto. Ruoli e come controllare un file sono nella
[politica di firma del codice](docs/it/code_signing_policy.md); che cosa esce dal dispositivo è in
[Privacy](docs/it/privacy.md).

## Sviluppo

Servono Rust stabile, Flutter 3.47 o successivo (le release usano la 3.50.4) e le
[dipendenze di build per Linux](docs/it/build_linux.md).

```bash
scripts/build_core.sh          # core nativo; build_core.ps1 su Windows
cd app
flutter pub get
flutter run
```

```bash
# Dalla radice del repository
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# Da app/
flutter analyze --fatal-infos
flutter test
```

I test non richiedono Docker né servizi esterni.

## Contribuire

Aiutano le segnalazioni riproducibili, i test di interoperabilità, le traduzioni, la
documentazione e le pull request mirate. L'app parla italiano e inglese; per aggiungere
la tua lingua segui [Adding a language](CONTRIBUTING.md#adding-a-language). Parti da [CONTRIBUTING.md](CONTRIBUTING.md) e
dal [codice di condotta](CODE_OF_CONDUCT.md). Se gestisci un relay,
[aggiungilo alla directory](relays/README.md).

[Changelog](CHANGELOG.md) · [Annunci](ANNOUNCEMENTS.it.md) ·
[Governance](GOVERNANCE.md) · [Etica](ETHICS.md)

## Licenza

Fedi3 è distribuito con licenza [AGPL-3.0-only](LICENSE); vedi anche [NOTICE](NOTICE) e la
[politica su nome e marchio](TRADEMARK_AND_NAME.md). Se modifichi una parte offerta
attraverso una rete, devi offrire ai suoi utenti il sorgente della tua versione.

Creato e mantenuto da [RedHunt07](https://github.com/redhunt07).

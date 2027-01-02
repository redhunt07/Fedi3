<div align="center">

<img src="docs/assets/branding/fedi3_logo.png" width="132" alt="Fedi3 logo">

# Fedi3

**The fediverse client that keeps your account on your device.**

Fedi3 speaks ActivityPub with Mastodon and Misskey, encrypts your chats end to end
and connects people directly, peer to peer. No instance to rent or to trust with your keys.

[![CI](https://github.com/redhunt07/Fedi3/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/redhunt07/Fedi3/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/redhunt07/Fedi3?label=release&color=8b7cff)](https://github.com/redhunt07/Fedi3/releases/latest)
[![License: AGPL-3.0-only](https://img.shields.io/badge/license-AGPL--3.0--only-blue.svg)](LICENSE)
[![Core: Rust](https://img.shields.io/badge/core-Rust-f97316.svg)](Cargo.toml)
[![Client: Flutter](https://img.shields.io/badge/client-Flutter-38bdf8.svg)](app)

[**Download**](https://github.com/redhunt07/Fedi3/releases/latest) ·
[Website](https://redhunt07.github.io/Fedi3/) ·
[Documentation](docs/README.md) ·
[FAQ](docs/faq.md) ·
[Italiano](README.it.md)

<img src="docs/assets/screenshots/fedi3-tour.gif" width="880" alt="Animated tour of Fedi3 on the desktop and on Android: home feed, news, chat, posts for friends, polls and quotes, conversations, search, profile, relays and settings">

</div>

> [!NOTE]
> Fedi3 1.0 encrypts more than earlier versions did, so update the relay first and then
> every device: a device left on 0.20 cannot read new chat messages. Read the [release notes](https://github.com/redhunt07/Fedi3/releases)
> before you update, and keep a copy of your recovery key.

## Why Fedi3

On most social networks, federated or not, your account is a row in somebody
else's database. Fedi3 moves it to your phone or computer: a local Rust core holds
your identity, signs your posts and encrypts your messages.

- **Your keys stay with you.** Relays route traffic; they never receive your private keys.
- **Part of the fediverse.** People on Mastodon and Misskey see and follow you like any other account.
- **Works peer to peer.** Fedi3 users reach each other directly, with or without a relay.
- **Open, all of it.** Client, core and relay are AGPL-3.0-only and live in this repository.

## Features

| | |
| :--- | :--- |
| **One home feed** | Posts, stories and reels in one place. Filter by source (following, Discover, Fedi3 network, federated) or by media, replies, boosts and mentions. |
| **Encrypted chat** | 1:1 and group chat with hybrid post-quantum encryption (X25519 + ML-KEM-768), groups with administrators, permissions and an invitation link, reactions, stickers, voice and video notes. Photos, videos and files are encrypted too. |
| **Calls and lives** | Audio and video calls, screen sharing and live broadcasts for up to 20 viewers. |
| **Several devices** | Link a phone and a computer with a QR code; posts, chats and settings stay in sync. |
| **Expressive posts** | MFM formatting, content warnings, multiple attachments and four visibility levels. Quote a post, add a poll, schedule a post for later, and choose who can reply to or quote it. |
| **Friends and communities** | Posts that only the friends you choose can read, and private communities with their own members. Both are end-to-end encrypted like the chat and are never published. |
| **A Home you shape** | Follow hashtags and make lists of people, each in its own tab. Mute words and hashtags. After some hours away, "What I missed" brings back what you would not want to lose, without tracking what you read. |
| **Network search** | Search the whole Fedi3 network, with filters for account, media, links, polls and period. Only public posts are found, and the device checks every result. |
| **News** | Read the RSS, Atom and JSON feeds of sites, blogs and newspapers inside the app. Sources and read articles are the same on all your devices, and the relay does not know what you read. |
| **Readable conversations** | A reply shows the post it answers, and a conversation opens whole, with the earlier posts above and the replies below, also those of other servers. |
| **Several accounts** | Keep more than one account in the same app, each with its own key and data, and bring the people you follow from Mastodon with a CSV file. |
| **Safety tools** | Block, mute and report from any post, profile, reel or chat. Verify a contact with a number or a QR code, and lock the app with a PIN or fingerprint. |
| **Easy start** | Choose a username and follow suggested people and topics, with one recovery key to keep. Invite friends with a link or a QR code. |
| **Relay freedom** | Move your account to another relay in a few taps and keep your followers, or keep a backup relay ready for the day yours stops answering. |
| **Self-hosting** | Run your own relay with Docker Compose, on a VPS or on YunoHost. |

## Screenshots

| Home | News |
| :---: | :---: |
| <img src="docs/assets/screenshots/desktop-timeline.png" width="430" alt="Home feed on the desktop"> | <img src="docs/assets/screenshots/desktop-news.png" width="430" alt="News from followed sites on the desktop"> |
| **Chat** | **Profile** |
| <img src="docs/assets/screenshots/desktop-chat.png" width="430" alt="Encrypted chat on the desktop"> | <img src="docs/assets/screenshots/desktop-profile.png" width="430" alt="Profile page on the desktop"> |
| **Relays** | **Notifications** |
| <img src="docs/assets/screenshots/desktop-relays.png" width="430" alt="Relay list and telemetry"> | <img src="docs/assets/screenshots/desktop-notifications.png" width="430" alt="Notifications on the desktop"> |

<p align="center">
  <img src="docs/assets/screenshots/android-timeline.png" width="200" alt="Home feed on Android">
  <img src="docs/assets/screenshots/android-chat-conversation.png" width="200" alt="Encrypted conversation on Android">
  <img src="docs/assets/screenshots/android-profile.png" width="200" alt="Profile on Android">
  <img src="docs/assets/screenshots/android-settings.png" width="200" alt="Settings on Android">
</p>

<p align="center">
  <img src="docs/assets/screenshots/android-poll-quote.png" width="200" alt="A poll and a quoted post in the feed">
  <img src="docs/assets/screenshots/android-search.png" width="200" alt="Search across the Fedi3 network with filters">
  <img src="docs/assets/screenshots/android-private.png" width="200" alt="Posts for friends, end-to-end encrypted">
  <img src="docs/assets/screenshots/android-conversation.png" width="200" alt="A conversation with the replies under the post they answer">
</p>

The screenshots show the real client with demonstration accounts.

## Install

Every release publishes its packages with SHA256 checksums on the
[releases page](https://github.com/redhunt07/Fedi3/releases/latest).

| System | Package |
| :--- | :--- |
| Linux x86_64 | `Fedi3-linux-x86_64.AppImage` |
| Debian and Ubuntu | `fedi3_<version>-1_amd64.deb` |
| Windows x64 | `Fedi3-windows-x64.zip` |
| Android, 64-bit phones | `app-arm64-v8a-release.apk` |
| Android, older 32-bit ARM phones (from 0.12.10) | `app-armeabi-v7a-release.apk` |
| Android, x86_64 emulators | `app-x86_64-release.apk` |

Then open Fedi3, choose a username and pick a relay from the list, or continue
without one. The [app guide](docs/app_guide.md) walks through the first start.

- Linux needs a running Secret Service, such as GNOME Keyring or KWallet.
- Android packages are signed with the project's own certificate (its name reads
  "Android Debug", the app itself is a release build) and are
  installed by hand; an update must carry the same certificate.
- There are no iOS or macOS packages yet.
- AUR, Flatpak and F-Droid recipes are in [`packaging/`](packaging/aur); see [distribution](docs/distribution.md).

<details>
<summary><b>Install from source with a script</b></summary>

Read a script before you run it. `--update-only` (or `-UpdateOnly`) updates without
reinstalling the dependencies.

```bash
# Debian and Ubuntu
curl -fsSL https://raw.githubusercontent.com/redhunt07/Fedi3/main/scripts/install_deb.sh | bash

# Arch and derivatives
curl -fsSL https://raw.githubusercontent.com/redhunt07/Fedi3/main/scripts/install_arch.sh | bash
```

```powershell
# Windows (PowerShell, administrator rights for the build tools)
powershell -ExecutionPolicy Bypass -Command "iex (iwr -useb https://raw.githubusercontent.com/redhunt07/Fedi3/main/scripts/install_windows.ps1); Install-Fedi3"
```

</details>

## How it works

```mermaid
flowchart LR
  subgraph Device["Your device"]
    App["Flutter client"] -->|FFI| Core["Rust core<br/>identity, keys, cache"]
  end
  Core <-->|libp2p| Peers["Other Fedi3 devices"]
  Core <-->|tunnel| Relay["Relay (optional)"]
  Relay <-->|ActivityPub| Fediverse["Mastodon, Misskey, …"]
  Relay <-->|HTTP| Mesh["Other relays"]
```

The client talks to a core that runs on the same device. The core reaches other
Fedi3 users directly over libp2p. A relay gives the account a public address, so
that classic instances can reach it, and holds deliveries while you are offline.

| Component | Path | Responsibility |
| :--- | :--- | :--- |
| Client | [`app/`](app) | Interface, media, calls, settings |
| Core | [`crates/fedi3_core`](crates/fedi3_core) | ActivityPub, signatures, encryption, storage, P2P |
| Relay | [`crates/fedi3_relay`](crates/fedi3_relay) | Federation, routing, media, search, offline queue |
| Protocol | [`crates/fedi3_protocol`](crates/fedi3_protocol) | Types and cryptography shared by core and relay |
| P2P services | [`crates/fedi3_p2p_infra`](crates/fedi3_p2p_infra) | Mailbox and circuit relay |

Read more: [decentralization](docs/decentralization.md) ·
[P2P network](docs/p2p_network.md) · [interoperability](docs/interop.md).

## Run a relay

A relay needs a domain, Docker and Docker Compose. On Debian, Ubuntu or Arch the
installer configures TLS, secrets and services:

```bash
sudo git clone https://github.com/redhunt07/Fedi3.git /opt/fedi3
cd /opt/fedi3
sudo bash scripts/install_server.sh
```

| Your situation | Guide |
| :--- | :--- |
| A clean server | [Server installation](docs/deploy_server.md) |
| YunoHost already uses ports 80 and 443 | [YunoHost](docs/deploy_yunohost.md) |
| Manual setup, TLS, media, monitoring | [Relay deployment](docs/deploy_relay.md) |
| A public relay others can find | [Relay directory](docs/relay_directory.md) |

## Security

- Private keys stay in the core's data directory. A relay keeps only an encrypted copy, which opens with your recovery key.
- Every federated request needs a valid HTTP signature that belongs to the declared author.
- The core listens on loopback by default and requires an internal token.
- Outbound requests block private addresses and limit redirects and response sizes.

Know the limits, too: chat has no forward secrecy, photos and videos in
posts are not end-to-end encrypted, and the host of a live can access its audio and video.
[Post-quantum encryption](docs/post_quantum.md) lists exactly what is protected.

Report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

### Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org). The application is in progress: Windows files are not signed
yet. Roles, what is signed and how to check it are in the
[code signing policy](docs/code_signing_policy.md); what leaves your device is in
[Privacy](docs/privacy.md).

## Develop

You need Rust stable, Flutter 3.47 or newer (releases use 3.50.4) and the
[Linux build dependencies](docs/build_linux.md).

```bash
scripts/build_core.sh          # native core; build_core.ps1 on Windows
cd app
flutter pub get
flutter run
```

```bash
# From the repository root
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# From app/
flutter analyze --fatal-infos
flutter test
```

The tests need neither Docker nor external services.

## Contribute

Bug reports you can reproduce, interoperability tests, translations, documentation
and focused pull requests all help. The app speaks English and Italian; to add
your language, follow [Adding a language](CONTRIBUTING.md#adding-a-language). Start with [CONTRIBUTING.md](CONTRIBUTING.md) and
the [Code of Conduct](CODE_OF_CONDUCT.md). If you run a relay,
[add it to the directory](relays/README.md).

[Changelog](CHANGELOG.md) · [Announcements](ANNOUNCEMENTS.md) ·
[Governance](GOVERNANCE.md) · [Ethics](ETHICS.md)

## License

Fedi3 is released under [AGPL-3.0-only](LICENSE); see also [NOTICE](NOTICE) and the
[name and trademark policy](TRADEMARK_AND_NAME.md). If you change a part that is
offered over a network, you must offer its users the source of your version.

Created and maintained by [RedHunt07](https://github.com/redhunt07).

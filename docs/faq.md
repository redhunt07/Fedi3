# FAQ

## What is the current version?

The latest stable version is on the [releases page](https://github.com/redhunt07/Fedi3/releases/latest). The app shows its own
version, and any newer one, in **Settings → Client updates**. Packages exist for
Linux, Windows and Android; iOS and macOS packages are not published yet.

## What does the client look like?

Home is a single feed with stories on top. On a computer a sidebar opens
Reels, Search, Chat, Notifications, Relays, Settings and Account; on a phone the
main sections are in the bottom bar. See the
[screenshots in the app guide](app_guide.md#screenshots).

## Is the relay a complete social server?

No. The relay provides ActivityPub compatibility (actor, inbox/outbox, webfinger,
nodeinfo) and routing to users' cores through the tunnel. It does not hold
private keys and is not a Mastodon instance: it is a bridge.

## Can I use only P2P without a relay?

Yes. The core also starts without a relay: the configuration accepts an empty
`relay_ws` and the tunnel is simply disabled. In this mode you have chat and P2P
synchronization, but you are **not** reachable from traditional fediverse
instances, which only speak ActivityPub over HTTPS. For federation with
Mastodon/Misskey you need a relay (your own or public).

## Who sees my relay token?

Nobody except the relay. The client sends it as a bearer token on the tunnel; the
relay keeps only its SHA-256 hash. The token is never written to the logs.

## Where are the private keys stored?

In the core data directory: signing happens locally. The relay keeps only an encrypted copy, which
opens with your recovery key, to recover the account on a new device.

On Windows, Linux and macOS the account key and the P2P keypair are encrypted
(AES-256-GCM) with a device key that Fedi3 keeps in the system credential store
(Windows Credential Manager, the Linux keyring, the macOS keychain). Keys written
in the clear by older versions are encrypted at the first start after the update.
A copy of the data directory alone therefore no longer opens the account: to move
or save it, use the encrypted backup or the device link in the app. On Android the
device key is protected by the Android Keystore, and the copy of the settings used
in the background is encrypted with it as well.

## Is the chat encrypted?

Yes, with hybrid post-quantum encryption (X25519 + ML-KEM-768, see
[post_quantum.md](post_quantum.md)). Messages are signed with RSA and ML-DSA-65. A
contact or a device on a version before 1.0 has to update to read new messages.
There is no full ratcheting/forward-secrecy guarantee. What the relay keeps for an
offline device is sealed with the same hybrid key exchange.

Photos, videos and files sent in chat are encrypted too, with a key for each file
that travels only inside the message. Files sent before this was added stay as they
were. To be sure that nobody is in between, open **Verify security** from the menu
of a chat and compare the number or scan the QR code of your contact.

## Does the chat show delivery and read status?

Yes. Direct chats show the interlocutor's username, chat bubbles with
delivery/read check marks and an E2E badge. You can start a chat from mutual
followers, create a group from the same screen, attach media, react, reply,
forward, pin messages, copy an invite link and delete messages. Only groups can
be renamed; direct chats keep the interlocutor's username. Groups have
owner/admin/member roles.

## Are calls end-to-end encrypted?

Between a few people, yes: every audio and video frame gets a second AES-GCM layer,
with a key that travels only inside the encrypted call signals. A contact on a version
before 1.0, conferences with many participants and lives have the encryption of WebRTC
alone. See [post_quantum.md](post_quantum.md).

Calls use WebRTC with E2E chat signaling; media flows on its own connection. 1:1
and group audio/video calls are supported, with screen sharing, selectable audio
devices and ICE restart. On Android/iOS you can switch between the front and back
camera; the Linux bridge reports `NotImplemented` for that switch. A TURN relay is
still required when a direct path is impossible.

## Are there notification sounds?

Yes. The client bundles three sounds: timeline activity, chat messages and
incoming calls.

## Does Android keep notifications when the app is closed?

Yes, with no setup. Google wakes the app when a message or a call arrives; the wakeup
carries no sender or text. In **Settings → Security → Background notifications** you can
choose a UnifiedPush app instead, which turns Google off, or the direct connection.

The direct connection is also used without Google services or when the relay does not
offer push. It keeps a foreground service with a headless Flutter engine that polls the relay spool for timeline, chat and incoming-call activity and wakes the
local core only when there is something to deliver, with separate sounds for
activity, chat and calls. Android 14+ declares `remoteMessaging` and falls back
to `dataSync` below; Android 15 caps `dataSync` services at six hours per day.
Aggressive battery optimization can still delay delivery: allow Fedi3 to run in
the background. See the [app guide](app_guide.md).

## Where are the settings?

Settings lists its pages by topic: the account (profile, follow requests, saved and
scheduled posts, invitations, starter packs, import of who you follow), privacy,
security and moderation, appearance and language, translation, audio, client updates,
linked devices and backup. **Advanced** holds the server, network, relays and developer
tools. The field at the top searches all the options. Announcements open from the app
bar; push settings are under Security.

## How do I discover a relay?

The client reads the shared public directory in
[`relays/relays.json`](../relays/relays.json), probes each relay from your device
and ranks them by measured latency. See [relay_directory.md](relay_directory.md)
for the format and the contribution process. A directory entry is only an
advertisement: the client still validates the relay with a probe.

## Telemetry?

Client diagnostics are optional and stay on the device (two log files, up to
2 MiB each). There is no automatic upload to GitHub or another server. Users can
clear or export logs manually. Relay statistics and public peer discovery are
separate server features exchanged via HTTP.

## Where is media stored?

On the relay: local backend, S3 or WebDAV, configurable with
`FEDI3_RELAY_MEDIA_BACKEND`. The core keeps a local cache with space limits and
TTL.

## Why are some federated requests rejected with 401?

The relay and the core mandatorily verify the HTTP signature on every federated
POST, require a valid `Digest` and reject activities signed by an actor different
from the one declared. If a remote instance does not sign correctly, it is
rejected: this is the correct behavior, not a bug.

## Advanced P2P/ICE infrastructure?

Optional stacks are available in `deploy/p2p_infra` and `deploy/turn` (coturn for
NAT traversal). The relay can also publish a TURN pool from a private operator
file; see [network_resilience.md](network_resilience.md#community-turn-operators).

## Can I expose the relay port directly?

Better not. Put the relay behind a TLS reverse proxy and leave
`FEDI3_RELAY_BIND=0.0.0.0:8787` reachable only from the internal Docker network.
If you expose the port, enable TLS anyway and set
`FEDI3_RELAY_TRUST_PROXY_HEADERS` accordingly.

## How do I make a backup?

See [ops_backup_restore.md](ops_backup_restore.md). The scripts read the
configuration from `.env`, verify the archive and apply a retention. The app
backup holds the settings and the keys of the account, encrypted with your
passphrase, and signs in on another device; messages and media are not included.

## How do I update the client?

Open **Settings → Client updates**: the app checks stable GitHub releases and
verifies the SHA256 before installing. Linux x86_64 AppImages replace themselves
keeping a backup, Windows x64 downloads a verified ZIP, and Android installs the
APK only when the signing certificate matches. Clients older than 0.10.0 need one
manual upgrade first. See [client updates](updates.md).

## Why do calls need TURN, and how is audio routed?

Calls derive coturn endpoints from the relay host when the relay publishes
`FEDI3_RELAY_TURN_*`; STUN-only calls fail when a peer sits behind a VPN or
carrier-grade NAT. Desktop **Settings → Audio** selects and tests the microphone
and output, and screen sharing sends the microphone and the PC system audio as
separate tracks. Mobile video calls can switch between the front and back camera.
See the [app guide](app_guide.md).

## Which languages are available?

The client UI is available in English and Italian; switch it in
**Settings → Appearance & language**. Documentation is bilingual: English in
`docs/`, Italian in `docs/it/`. Other languages are welcome as contributions:
[Adding a language](../CONTRIBUTING.md#adding-a-language) lists the steps.

## How do I migrate an account to another relay?

Open **Relays → Move to another relay**, choose a relay
from the list and confirm. The app checks the new relay first, keeps your followers
and announces the move only once the new relay really serves your account; if the
new relay does not work you stay where you are. A **backup relay** keeps your name
reserved on a second relay, so that you can move there with one tap when yours
stops answering. The core fields behind it (`previous_public_base_url`,
`previous_relay_token`, `legacy_aliases`) are described in
[local core and P2P mode](deploy_core.md).

## Can I use more than one account?

Yes. **Settings → Accounts on this device** lists the accounts and adds another.
One account is open at a time; the others wait apart, each with its own key,
tokens and data, and receive no notifications or calls until you open them.
**Import who you follow** reads the CSV file exported by Mastodon.

## Who can read a post for friends or a private community?

Only the friends on your list, or the members of the community. These posts are
end-to-end encrypted like the chat, travel only between Fedi3 devices and are never
published: they do not appear in searches, on relays' public pages or on other
servers. People on Mastodon or Misskey cannot receive them.

## What does search find?

Only public posts: those on your device at once, then those of the Fedi3 relays,
merged by date. Posts for followers, direct posts, posts for friends and chats
are never searched. The filters (account, media, links, polls, period) reach posts
that are not on your device only when your relay runs 0.20.0 or later; **This
device only** searches without asking the relay.

## Can I read news sites in Fedi3?

Yes, since 1.0. **News** reads the feeds of sites, blogs and newspapers (RSS, Atom, JSON
Feed) inside the app, with folders and OPML import and export. Your sources and what
you have read follow you to your other devices, encrypted; the articles go straight
from the site to your device, so the relay does not learn what you read. See the
[app guide](app_guide.md#timeline).

## The app asks me to create a new recovery key. Why?

Accounts made before 1.0 have a recovery key that does not resist a quantum computer.
Open **Security → Show recovery key → Create a new key** and save the new one: the old
one stops working. Your account, contacts and messages stay as they are.

## Do polls, quotes and reply limits work with Mastodon?

Polls and votes work both ways with Mastodon and the servers that follow it; the
followers receive totals, never who voted what. A quote is shown as a quote by
Mastodon, Misskey and their families, and as a link elsewhere. The choice of who
can reply or quote is respected by Fedi3, Mastodon and GoToSocial; other servers
may ignore it, but a reply you did not allow is not shown to you.

## Why did a scheduled post not go out on time?

A scheduled post stays on the device it was written on and goes out when Fedi3 is
running there. If the device was off at that time, the post goes out as soon as
Fedi3 starts again.

# FEDI3 Announcements

Official updates from the maintainers. This page is read directly from the Git
repository and the client checks it periodically. The Italian counterpart is
[ANNOUNCEMENTS.it.md](ANNOUNCEMENTS.it.md).

## 2027-01-02 — Fedi3 1.0.6

With Fedi3 1.0.6 your profile page becomes your own: you can choose a background, the colour, a frame for the avatar and the style of your name, and pin up to 5 public posts at the top. Avatar, cover and background can be animated GIFs, which move only on the profile page to save battery. A label says whether a person follows you. In chats, web addresses are links you can open, with a preview prepared by the sender and encrypted with the message, and mentioned people show with their picture and short name. With the light theme the fields to comment on stories, lives and reels are readable again. On Linux the window no longer turns black with some NVIDIA cards. To see chat previews, frames and name styles both sides need this version. Accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v1.0.6) · [Notes and limitations](docs/releases/v1.0.6.md)

## 2027-01-02 — Fedi3 1.0.5

Fedi3 1.0.5 makes notifications and chats on Android more reliable and the app lighter everywhere. Notifications arrive again after an update installed with the phone locked, and a chat opened soon after a notification keeps showing new messages. Choosing a file from a cloud drive such as Nextcloud no longer closes the app, and a file that cannot be used is explained in plain words. Pictures already seen stay on the device and are not downloaded again at each start; those of encrypted chats are never kept there. Phones without Google or UnifiedPush, such as those with GrapheneOS, are woken less often, with an updated relay. On Linux the packages are about a third smaller. Texts, corners and colours are the same on every page. Accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v1.0.5) · [Notes and limitations](docs/releases/v1.0.5.md)

## 2027-01-01 — Fedi3 1.0.4

Fedi3 1.0.4 gives groups the same people, roles and name for every member. Whoever created a group is its owner again and can name administrators, and a new page holds photo, description, members and invitation link. A post of another server opens with its whole conversation, with lines that tie each reply to the post it answers, and reactions are one row of emoji. People are found with a few letters of their name, and writing @ opens a list to choose from. On Linux and Windows the number of unread notifications and chats is on the icon of the app, where the desktop supports it. On phones the chat has a camera button. In groups all the members need this version, and invitation links made before no longer work. Accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v1.0.4) · [Notes and limitations](docs/releases/v1.0.4.md)

## 2026-12-31 — Fedi3 1.0.3

Fedi3 1.0.3 makes chats clearer and faster: you see who is typing and who has read a message, and what you send appears at once. Under your own stories you see who watched them, and reels show their number of views. On Linux the app is smoother, because the graphics card draws it again, and it no longer closes at the first video. The false notice of a relay down for hours is gone, activities from servers such as Loops arrive, and with an updated relay the public posts of someone offline can still be read. On Android, with the app closed, Fedi3 fetches only what has arrived. To see typing, readers and views, both sides need this version. Accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v1.0.3) · [Notes and limitations](docs/releases/v1.0.3.md)

## 2026-12-30 — Fedi3 1.0.2

With Fedi3 1.0.2, messages and calls wake the Android app when it is closed, with no setup. Google only wakes the phone and does not see who wrote or what. If you prefer, choose a UnifiedPush app under Security, which turns Google off, or the direct connection used so far. Phones without Google services and accounts without a relay go on as before. Four small fixes come with it, for News, reels, custom emoji and the status setting. Relay operators update to let their users' phones be woken: no account or key is needed. Accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v1.0.2) · [Notes and limitations](docs/releases/v1.0.2.md)

## 2026-12-30 — Fedi3 1.0.1

Fedi3 1.0.1 fixes 1.0 on Linux, Windows and Android. With the app closed phones use less data and battery, because a message or a notice makes them fetch only that, and linked devices no longer send each other whole copies of the account state while the relay already copies the changes. The chat list says what the last message holds even when it is a GIF, a photo, a video, an audio or a file. On the computer News fills as soon as Fedi3 is online. Update every device to get the whole saving; accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v1.0.1) · [Notes and limitations](docs/releases/v1.0.1.md)

## 2026-12-29 — Fedi3 1.0.0

Fedi3 1.0.0 is the first official version, for Linux, Windows and Android: the beta phase is over. What Fedi3 devices and relays exchange now uses hybrid post-quantum encryption, and calls between a few people are encrypted a second time. News brings the RSS, Atom and JSON feeds of sites, blogs and newspapers into the app, the same on all your devices. The QR scanner reads the whole picture, followers and following show everyone, and pages and menus share the look of the Home. Update the relay first and then all your devices: a device left on 0.20 cannot read new chat messages. If the app asks you to create a new recovery key, do it in Security and keep the new one. Accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v1.0.0) · [Notes and limitations](docs/releases/v1.0.0.md)

## 2026-12-28 — Fedi3 0.20.1

Fedi3 0.20.1 fixes the defects found while trying 0.20.0 on Windows and Android. Highlights no longer mixes posts of days ago with the new ones; profile pages show replies and counts as Home does, and a tap on the number of replies, likes, boosts or quotes opens them under the post; hashtags written in the app are found by who follows them; a post deleted by its author also leaves the Fedi3 network feed of the other devices; a group left on one device leaves the others; Windows keeps a single window. Relay operators update the image for the known-peers fixes. Accounts, followers, posts and chat stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.20.1) · [Notes and limitations](docs/releases/v0.20.1.md)

## 2026-12-27 — Fedi3 0.20.0

Fedi3 0.20.0 is available for Linux, Windows and Android, and it is the largest update before 1.0. You can vote on polls from Mastodon and add one to your posts, schedule a post for later, quote a post and choose, post by post, who can reply to it and who can quote it. Posts for friends and private communities are end-to-end encrypted like the chat and are never published. Follow a hashtag or make a list of people and each gets its own tab above the Home; mute the words and hashtags you do not want to read; after some hours away, "What I missed" brings back the posts you would have lost, without tracking what you read. Search now covers the whole Fedi3 network, with filters, and finds only public posts. Conversations show the post a reply answers and open with the earlier posts above and the replies below. You can keep several accounts in the same app and import who you follow from Mastodon. Accounts, followers, posts and chats stay the same; relay operators should update, because search filters, hashtags and lists reach other devices only through relays on 0.20.0. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.20.0) · [Notes and limitations](docs/releases/v0.20.0.md)

## 2026-12-27 — Fedi3 0.12.17

Fedi3 0.12.17 is available for Linux, Windows and Android. Signing up no longer shows any token: the app creates the relay token and the internal token by itself, and there is one recovery key to keep instead of three values. The account's private key is no longer a readable file: it is encrypted with a key kept in the system credential store, or protected by the Android Keystore, and existing installs are converted at the first start. A new "Move to another relay" page moves your account to a different relay in a few taps and keeps your followers, and a backup relay keeps your name reserved on a second relay, so you can move there with one confirmed tap when your relay stops answering. Replies that a Mastodon server forwards to the followers of the account that was replied to are no longer refused; the app reads them again from their writer's server. In the Fedi3 network feed, a public post from another device is shown only when its author signed it with the account key. After the update, a copy of the data folder alone no longer opens the account: use the encrypted backup or the device link, and do not go back to an older version. Accounts, followers, posts and chats stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.17) · [Notes and limitations](docs/releases/v0.12.17.md).

## 2026-12-27 — Fedi3 0.12.16

Fedi3 0.12.16 is available for Linux, Windows and Android. The full post editor is back, with the complete formatting bar for both new posts and edits. Messages that waited in the relay's queue while a device was offline are now delivered when it comes back, instead of being refused as "date invalid", within a seven-day limit. In post text, hashtags and web addresses are tappable links, also in Markdown; the same hashtag is no longer repeated below the text, bold written with `**` works even when the closing `**` is on the next line, and a false `#39` from an apostrophe is gone. In chat, a custom `:emoji:` is drawn as its picture and travels with the message, so the person who receives it sees it even for an emoji they have never met. A live comment you post appears once, and the stream's information panel shows the right details. On phones, an app left in the background no longer keeps turning its internal engine off and on, which could drop an incoming call. On Windows, right-clicking the icon near the clock opens a menu to show the window or quit the app. Deleting a chat or a group no longer turns the window black. QR scanning now uses the free ZXing engine instead of Google's ML Kit, so the app carries no Google dependency for the camera. The relay's public web pages describe the fediverse software it works with and link the `/admin` panel, and the version shown on those pages and in nodeinfo now follows the release. Accounts, keys and chats stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.16) · [Notes and limitations](docs/releases/v0.12.16.md).

## 2026-12-26 — Fedi3 0.12.15

Fedi3 0.12.15 is available for Linux, Windows and Android. Video plays more smoothly: on Linux the app stays responsive while a video runs, and reels and the feed keep scrolling without the next video jumping or restarting. More of the fediverse comes through: posts, follows and reactions from GoToSocial, Friendica, Ghost, Hollo, Hackers' Pub, Misskey and Hubzilla that were refused or not shown now arrive, and profiles on servers that answer only signed requests, such as mastodon.social, open in the app. Writing `@name@server` delivers the post and a notification; names, addresses and hashtags are links on every platform, and an apostrophe no longer makes a false hashtag. Your emoji reactions show on Misskey and Pleroma and count as a like where reactions do not exist, and your replies reach the whole Lemmy or PieFed community. When an account moves to another server, is blocked or is deleted, your follows and lists follow suit. For relay operators, a new web administration panel at `/admin` and a `relayctl` command-line tool bring analytics, moderation and management; the relays hold up better under load with new metrics, and the relay's P2P service no longer answers the public IPFS network. Accounts, keys and chats stay the same. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.15) · [Notes and limitations](docs/releases/v0.12.15.md).

## 2026-12-24 — Fedi3 0.12.14

Fedi3 0.12.14 is available for Linux, Windows and Android. Videos of YouTube, PeerTube, Vimeo and news sites play in the app when the site allows it, and video messages record on phones again. Calls connect sooner and can be answered from the locked screen of Android; a first page asks for the permissions they need, and can be skipped. A published post is edited on the same full page that writes a new one. Home and Reels open with Highlights, which puts the popular recent posts first, and the Fedi3 network filter shows the public posts of every Fedi3 user. A notification tells you about missed calls. A computer without a webcam is linked by scanning its code with the phone, and the backup also holds the keys of the account: make a new one. A device that you just linked shows how much is still to be copied and no longer rings for the past. The posts of Lemmy communities, PeerTube, Funkwhale and Mobilizon are shown with title and picture. On Linux and Windows the next updates are installed only if they carry the signature of the project. Accounts, keys and chats stay the same. APKs retain the existing channel’s debug certificate. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.14) · [Notes and limitations](docs/releases/v0.12.14.md).

## 2026-12-23 — Fedi3 0.12.13

Fedi3 0.12.13 is available for Linux, Windows and Android. The app has a new look: full-width posts, photos and videos on phones, with stories, reels, profiles, chat, calls and settings redesigned. Calls come back by themselves when the network changes and go on with the screen off on Android; conferences no longer end when somebody leaves. There are video messages on every platform and a caption for each photo or video. The automatic cleanup that could delete your older photos and videos from the device is fixed: update as soon as you can. Search finds accents, emoji and accounts, and restricted posts, edits and deletions are checked better. Accounts stay the same; relay operators update the relay first, together with the TURN service. APKs retain the existing channel’s debug certificate. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.13) · [Notes and limitations](docs/releases/v0.12.13.md).

## 2026-12-22 — Fedi3 0.12.12

Fedi3 0.12.12 is available for Linux, Windows and Android. The GPS position and other private metadata are now removed from every photo and video you send; before, some files kept them. Videos are converted before they are sent, so they use less data and play everywhere, photos are lighter, and Android sends HEIC photos as JPEG. Uploads no longer stop after 15 seconds on slow connections. Portrait phone videos no longer close the desktop app. Reels are only in the Reels section and last 24 hours like stories; afterwards they stay in the media gallery of the profile. Files already published are not changed: delete and publish again a photo that shows a place you want to keep private. Accounts stay the same; relay operators update the relay first. APKs retain the existing channel’s debug certificate. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.12) · [Notes and limitations](docs/releases/v0.12.12.md).

## 2026-12-22 — Fedi3 0.12.11

Fedi3 0.12.11 is available for Linux, Windows and Android. Invite friends with a link or a QR code; a new account only needs a username and starts with people to follow. Photos, videos, voice notes and files sent in chat are now end-to-end encrypted, the app warns when a contact's security key changes, and a PIN or fingerprint can lock the app. Watched stories stay watched on all your devices, and posts show the platform and server of their author. Contacts need 0.12.11 to open new chat files. Accounts and profiles stay the same; relay operators update the relay first. APKs retain the existing channel’s debug certificate. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.11) · [Notes and limitations](docs/releases/v0.12.11.md).

## 2026-12-22 — Fedi3 0.12.10

Fedi3 0.12.10 is available for Linux, Windows and Android. It brings one home feed with source filters and a new stories and reels tray, hybrid post-quantum encryption for chat and account sync, block, mute and report, a new Reels tab, a Create button for posts, stories, reels and lives, richer stories, live broadcasts (beta) that can be saved to your story, streamed from the camera or the screen with a draggable round or square camera bubble, a busy mode that silences banners during calls, lives, stories and reels, read ticks shared across devices, voice notes that play on desktop, and a cleaner story, reel and post editor. Lives can now be ended, and screen sharing on Android 14+ no longer closes the app. On Linux Wayland sessions the screen capture of a live is still black. Accounts and profiles stay the same after the update; relay operators update the relay first. Afterwards create and save a new identity recovery key in the Security settings. APKs retain the existing channel’s debug certificate. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.10) · [Notes and limitations](docs/releases/v0.12.10.md).

## 2026-12-21 — Fedi3 0.12.8

Fedi3 0.12.8 is available for Linux, Windows and Android. It includes profile history recovery, combined search, media caching, P2P updates, and media and call improvements. Desktop packages include the native libraries required at startup. The client reports the new version; Android installation requires user confirmation. APKs retain the existing channel’s debug certificate. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.8) · [Notes and limitations](docs/releases/v0.12.8.md).

## 2026-11-16 — Fedi3 0.12.4

Fedi3 0.12.4 (build 4020) fixes voice/video note playback and adds media attachments to post replies. Failed sends preserve the reply draft and reuse uploaded files. Public-site metadata, setup instructions and privacy information have been corrected. Attachment files in the media backend are not end-to-end encrypted. Upgrade the relay first and keep existing profiles and data. [Release](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.4) · [Note / Notes](docs/releases/v0.12.4.md).

## 2026-11-15 — Fedi3 0.12.3

Fedi3 0.12.3 (build 4019) makes the public relay visible and verifiable: the bilingual landing page now shows the relay mesh, connected peers and users, and real relay/federation traffic live, while `nodeinfo/2.0` identifies the relay as Fedi3 with its real version. Client behaviour is unchanged from 0.12.2; packages are rebuilt at 0.12.3+4019. Upgrade the relay to get the new page. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.3) · [Italian and English notes](docs/releases/v0.12.3.md).

## 2026-11-15 — Fedi3 0.12.2

Fedi3 0.12.2 (build 4018) brings encrypted personal-notification replication, durable per-device alert claims, Android notification wakes and surviving paired-device relay tunnels. It also fixes desktop credential-cache isolation, custom relay ports and large-text layouts. Packages cover Linux AppImage, Debian/Ubuntu, Windows and Android, with SHA256 checksums. Upgrade the relay before clients. [Release and downloads](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.2) · [Italian and English notes](docs/releases/v0.12.2.md).

## 2026-11-15 — Release preparation checks

Current development changes fix large-text layouts, quick login with custom relay ports and desktop credential-cache isolation. Optional push hostnames now reach Caddy through Compose. The [release checklist](docs/release_checklist.md) documents repeatable checks and package/device validation. These changes are under verification; this entry does not announce a published package.

## 2026-11-12 — Fedi3 0.11.11 released

Build 0.11.11 (4015) is available on the [release page](https://github.com/redhunt07/Fedi3/releases/tag/v0.11.11) with the Linux x86_64 AppImage, the Windows x64 ZIP, the Android arm64-v8a and x86_64 APKs and SHA256 checksums. It collects the work published since 0.11.10: multi-device chat sync with QR pairing, playable voice and video notes, the push-only Android service with lower background drain and P2P suspension, and the optional self-hosted push gateway. The QR login direction is inverted: the already logged-in client shows the code and the new device scans it. [Changelog](CHANGELOG.md) · [Screenshots](README.md#screenshots).

## 2026-11-11 — Integrated push-only service: notifications without an idle core

The Android foreground service can now run in push-only mode, with no third-party distributor and no idle core. While the app is backgrounded, the service only polls the relay chat spool over authenticated HTTPS every 15 seconds and stores the last seen id; when something new arrives it starts the local core on demand, drains the spool, shows chat, call and timeline notifications, and stops the core again after a 30-second quiet period. There is no P2P swarm and no relay tunnel while idle.

Measured on a Xiaomi 2201123G (Android 15): the poller returns `items=0` on a settled spool and the service's idle CPU is about 0.1 % of a core, with no core wakeups in the logs. A first poll on a large backlog drains at most 50 historical items once and then advances the cursor. Calls keep the core held for their whole duration; P2P-only accounts (no relay tunnel) keep the core running because there is no spool to poll. The mode is opt-in under **Settings → Security → Background notifications**, and the UnifiedPush/gateway path remains available for anyone who prefers a distributor.

## 2026-11-11 — Self-hosted push gateway with ntfy, per relay

Fedi3 can now wake a phone through a self-hosted push gateway instead of keeping a background service alive. The new `fedi3_push_gateway` (in `crates/fedi3_push_gateway`, shipped as the `push` Compose profile with an ntfy container) accepts the relay's authenticated wakeups and delivers them to UnifiedPush distributors. Two transports are supported: Web Push distributors (NextPush) with `webpush_keys` and VAPID encryption, and topic-style distributors such as ntfy, where the app registers a keyless topic URL and the gateway publishes the plain `{"event":"sync"}` wakeup. The relay accepts keyless registrations and the mobile client accepts clear wakeups.

Each relay runs its own gateway and ntfy instance. Every URL is per relay, so one relay's settings never affect another. Relays with DNS subdomains use dedicated hosts; relays without them mount the gateway under a path of the relay domain (`/_fedi3/push`) and ntfy under `/ntfy`, configured in that relay's `.env`. `deploy/push_gateway/Caddyfile.example` shows both layouts.

With a distributor installed and push enabled, the client can stop its own foreground service and let the distributor hold the wakeup connection; notifications arrive without the core running. Existing FGS mode remains available.

## 2026-11-11 — Background P2P suspension: idle drain close to mainstream apps

A backgrounded client no longer keeps the whole P2P mesh alive. When the UI goes away and a relay tunnel is configured, the core closes the DHT and gossip connections and keeps only the relay peers that serve the store-and-forward mailbox and our relay reservations; inbound relay circuits stay open so peers delivering messages are not disconnected mid-request and forced to retry. Returning to the foreground bootstraps both DHTs and redials the known Fedi3 peers immediately, so P2P resumes with the same reachability as before. P2P-only accounts (no relay tunnel) keep their swarm running, because the relay is not there to cover delivery.

The remaining background cadences were stretched as well: device sync to 60 s, mailbox to 120 s, the SSE keep-alive to 30 s and the tunnel ping to 30 s (60 s in doze), with the pong watchdog scaled to match.

On a Xiaomi 2201123G (Android 15) the core's background CPU is now 1.2-1.4 % of a core, down from 5.6 % after the previous round and roughly 24 % before the work started; the app holds 11 TCP sockets (relay tunnel, pooled HTTPS and the loopback UI) instead of 138, the relay circuit churn that kept waking the runtime is gone, and no background radio traffic is measured once the sync settles. Timeline, chat, notifications and the foreground P2P resume were exercised on the device.

## 2026-11-10 — Lower battery drain and heat on Android

The client no longer keeps a phone's CPU busy while it sits in the background. The core now exposes a process-wide power profile: the app switches it to foreground, background or doze with the activity lifecycle, and every network poller stretches its cadence instead of running at the foreground rate. Chat spool checks go from 3 s to 10 s (30 s in doze), device sync from 5 s to 30 s, WebRTC signalling from the configured interval to 10 s, the P2P mailbox from 15 s to 60 s, relay and legacy sync to 15/30 minutes, and the delivery queue, object fetch and storage GC back off the same way. Foreground latency is unchanged.

Two background drains were removed outright: mDNS is now off by default on Android and iOS (the open multicast socket held a WiFi multicast wakelock for hours; relays and the DHT already provide discovery), and the libp2p swarm is capped at 48 established connections, at most 2 per peer, with bounded pending dials. Before the cap the public DHT kept dialing every peer it learned about and the swarm grew past 130 idle connections on a phone, which is what kept the CPU warm. IPv6 addresses are filtered out when the device has no IPv6 route, the gossipsub heartbeat is 5 s instead of 1 s, and inactive tabs no longer tick animations.

On a Xiaomi 2201123G (Android 15) the core's background CPU dropped from roughly 24 % of a core (bursts above 60 %) to 5-10 %, the connection count stays at 24-44 instead of climbing past 130, and no multicast wakelock is held. Timeline, chat, notifications and WebRTC signalling were exercised on the device after the change.

## 2026-11-09 — Multi-device sync, QR login and playable media notes

Voice notes and video notes now load and play on both sides: the client reads the camelCase `mediaType` field written by newer cores, falls back to the file name or URL extension when the type is empty or generic, and shows a play control on the recipient's bubble instead of a bare attachment. Video notes keep the inline player with the play overlay; audio notes keep the dedicated voice bubble. The recorder now enables the audio track for video notes too, so the recorded clip carries sound.

An account can now be used from several clients. The first client publishes a sealed identity package (RSA signing key, Kyber chat identity key and account configuration) to the relay; the relay stores only the sealed envelope and cannot read the keys. A new client logs in manually and downloads the package, or shows a QR code (`fedi3://pair?relay=…&code=…`) that the already logged-in phone scans: the phone seals its identity and a chat snapshot with the one-time code and uploads it, and the desktop starts with the same account, threads, messages, reactions, receipts, pins and call signals. Per-device values (P2P peer id, bind address, internal token, data directory) stay local.

Chat activity is replicated to every linked client through a relay spool: messages, edits, deletions, reactions, receipts and call signalling are stored as ciphertext for up to 90 days and fetched by every client of the account. A client that was offline catches up when it reconnects; a manual-login client bootstraps its chat list from the spool, and a QR-linked client starts from the pairing snapshot. Calls ring on every linked client, but the first accept owns the call: the accept is replicated to the account's other clients, they stop ringing, and a client already in a call does not ring again.

P2P-only accounts keep the existing direct delivery and do not use the spool. History older than the spool retention is available on a new client through the QR pairing snapshot. The new **Link a new device** entry in Settings starts the scanner on mobile or shows the QR on desktop, and **Sync activity across devices** in Networking controls activity replication.

The pairing package also carries the account profile and moderation settings, so a linked client shows the same display name, summary, avatar, banner, profile fields, blocked lists, AP relays and delivery mode. Chat snapshots are imported in a single transaction and large histories get a longer client timeout; after a core restart the client drops stale keep-alive sockets and restarts the core when it is still running the previous configuration, so the first request after pairing no longer fails.

## 2026-11-09 — Stable relay reservations and reachable mobile P2P

The relay no longer refuses client reservations in a loop: the per-peer budget
is raised to 8 and the reservation rate limiter refills over time instead of one
token every two minutes. The core requests a single reservation per relay (the
response already covers both TCP and QUIC), retries with exponential backoff
from 5 seconds up to 2 minutes, and periodically re-discovers the relay's P2P
address, so a phone that started before its network was ready becomes reachable
without restarting the app. On Android the system DNS resolver panicked because
the NDK context was never initialised: the core now catches the panic and keeps
going with IP multiaddresses, so mobile P2P actually starts. Build 0.11.10
(2013).

## 2026-11-09 — Fedi3 0.11.9 released

Build 0.11.9 (2012) is available on the [release page](https://github.com/redhunt07/Fedi3/releases/tag/v0.11.9) with the Linux x86_64 AppImage, the Windows x64 ZIP, the Android arm64-v8a and x86_64 APKs and SHA256 checksums. It collects the fixes published since 0.11.1: composer cleanup, single Android task, relayed P2P addresses, migrated outbox normalization, profile banners, the neon logo, continuous navigation particles and a clean Linux startup log. The Windows ZIP is built by CI from the same tag. [Changelog](CHANGELOG.md) · [Screenshots](README.md#screenshots).

## 2026-11-09 — Clean Linux startup output

The Linux client no longer prints the benign ATK critical about a missing plug
ID. Flutter's embedder calls `atk_socket_embed` before ATK can provide a plug
ID; the runner now filters only that message, so other accessibility
diagnostics remain visible. Build 0.11.9 (2012).

## 2026-11-09 — Continuous particle effects in the navigation rail

The selected section's particle field and the brand mark now animate
continuously instead of stopping after a few turns. Flutter mutes tickers while
the app is not visible, so background battery use is unchanged. Build 0.11.8
(2011).

## 2026-11-09 — Composer cleanup, presence layout and single Android task

The composer no longer repeats the file picker and MFM cheatsheet buttons; the
attachment action remains in the media area and toolbar. The presence selector
keeps all four states on one row on narrow phones. Android now uses a single
task (`singleTask`) and the keep-alive notification reuses it, so recent apps
no longer shows a second offline Fedi3 session. Build 0.11.7 (2010).

## 2026-11-09 — Android keep-alive service start fix

The keep-alive foreground service now enters the foreground from `onCreate` and
is started while the app is still in the foreground (`onPause`), so Android's
five second `startForeground` window cannot expire during a slow Flutter engine
teardown. Build 0.11.6 (2009).

## 2026-11-09 — P2P relayed addresses and migrated outbox authorship

Cores now reserve a circuit on the relay's P2P infrastructure and publish the
relayed address in the actor document, so peers behind NAT can dial each other
directly through the relay. Migrated outbox activities are rewritten to the
current actor in the core and in the relay proxy, so classic instances see the
right author. The Alice → RedHunt07 follow is accepted in the current test
accounts, so followers-only posts are delivered too.

## 2026-11-09 — Timelines: federated posts and profile consistency

Public posts from accounts whose follow request is still pending are now polled
into the federated timeline instead of being ignored until acceptance. Profile
pages keep only the posts authored by that profile and merge the public posts
the local core already cached, so a migrated account no longer shows another
identity's posts. The outbox of a migrated account rewrites the authorship of
old activities to the current actor. The Android build is 0.11.5 (2008).
[Docs](docs/app_guide.md).

## 2026-11-09 — Profile banners sit behind the avatar

Profile banners now fill the profile header behind the avatar instead of a
separate card below it. The default gradient is only used when the account has
no banner image. The Android build is 0.11.5 (2008).
[Docs](docs/app_guide.md).

## 2026-11-09 — Fedi3 0.11.4: new logo and app icons

The Fedi3 mark is now the neon retro F over an orbital globe. It replaces the
placeholder hub mark on the welcome screen and in the shell, and it is the
launcher icon for the desktop AppImage, Android, iOS, macOS and Windows. The
Android build is 0.11.4 (2007). Android also gets an adaptive icon and a
monochrome notification icon.
[Docs](docs/app_guide.md).

## 2026-11-09 — Calls: screen share keeps the microphone and camera framing

Sharing the screen no longer silences the operator: the call sends the
microphone and the PC system audio as separate tracks, so the far end hears
both. The system audio comes from the default output on Linux; when no call
output is chosen, the app moves the call to another device for the duration of
the share, so the other side does not hear its own voice through the loopback. Camera frames are now
shown with their native aspect ratio instead of being cropped to the tile, and
one-to-one calls fit the available area. On Android and iOS, video calls have a
button to switch between the front and back camera; the Android build is
0.11.3 (2006). Notification and call sounds now use Discord's message, mention
and call-ring tones. Desktop **Settings > Audio** shows the same routing hint.
[Docs](docs/app_guide.md).

## 2026-11-08 — Calls: automatic TURN and desktop audio settings

Calls could ring, be accepted and hang up correctly while no audio or video
ever flowed. The cause was ICE: configured TURN credentials were ignored unless
a `turn:` URL was typed by hand, so STUN-only calls failed whenever a peer sat
behind a VPN or carrier-grade NAT. The client now derives coturn endpoints from
the relay host, offers and answers carry the candidates gathered in a short
window, and a failed media path triggers up to two automatic ICE restarts plus
a Retry action. Relays can publish the coturn pool to authenticated accounts
(`FEDI3_RELAY_TURN_*`), and late call signals are no longer dropped after one
minute. Desktop **Settings > Audio** selects and tests the microphone and output
used by calls, without changing the system-wide default. Linux playback and routing use the host GStreamer and PulseAudio/PipeWire stack.
[Docs](docs/app_guide.md).

## 2026-11-08 — Android fix release 0.11.1

[0.11.1](https://github.com/redhunt07/Fedi3/releases/tag/v0.11.1) fixes the
Android call and notification failures reported after 0.11.0. The release
resource shrinker had removed the bundled notification sounds, so Android
rejected every alert with `invalid_sound`; calls and messages produced no
notification at all while the app was closed. The keep-alive engine also
registered plugins twice and lost the Keystore-backed configuration, so it
stopped polling. Both are fixed, with an app-private config fallback for the
headless engine. Incoming calls now ring in foreground and background, invite
and accept signals are retried, chat retries run every five seconds, and the
chat composer and call controls stay above the Android navigation bar. Android
calls no longer expose screen sharing, so audio/video calls do not start the
MediaProjection service; desktop calls keep it. Unanswered incoming-call prompts
expire after one minute and close when the caller hangs up.
[Verification and limits](docs/audit/release_0.11.1_2026-11-08.md).

## 2026-11-08 — Linux and Android release 0.11.0

[0.11.0](https://github.com/redhunt07/Fedi3/releases/tag/v0.11.0) combines the updated
Android client with the 0.10.1 AppImage repairs. It includes background
notifications, calls, chat attachments and followed-peer timeline backfill.
Packages are a Linux x86_64 AppImage and Android ARM64/x86_64 APKs with SHA256.
The APKs use the local debug signing key and are intended for sideloading.
[Verification and limits](docs/audit/release_0.11.0_2026-11-08.md).

## 2026-11-08 — Android chat media, notifications and relay update

The Android client was hardened end to end on two real devices against the
public relay.

- Chat accepts photos, files, voice notes and video messages, including messages
  that carry only an attachment. Empty recordings are discarded instead of
  uploading an empty body, and media uploads no longer hit the small inbox rate
  limit.
- Video messages record real files and show a poster frame; group member rows
  keep names readable.
- Notification rows no longer duplicate, and activity, chat and call alerts keep
  their three distinct sounds while the app is closed.
- Followed Fedi3 peers are polled and backfilled into the home timeline, so posts
  from people you follow appear without a manual refresh.
- The public relay was redeployed from the current main branch; it now exposes
  `/_fedi3/relay/push-config`. UnifiedPush stays optional until an operator
  configures a gateway; the foreground service covers notifications meanwhile.
- Validation: 51 Rust tests and 189 Flutter tests passed; idle CPU stays under
  1% of a core and memory stays flat around 200 MB.


## 2026-11-08 — 0.10.1 released: Linux AppImage startup fix

[Version 0.10.1 is published](https://github.com/redhunt07/Fedi3/releases/tag/v0.10.1)
for Linux x86_64 and Windows x64. It fixes the 0.10.0 AppImage startup failure on
newer desktops, caused by older bundled system libraries shadowing host GLib
requirements (`MOUNT_2_40` / `LIBSYSTEMD_251`). Fontconfig uses the host's font
libraries and configuration together.

The packaged GUI now passes required first-frame startup checks on Ubuntu 22.04
and 24.04 before publication, in addition to the existing tests and audit. Linux
0.10.0 users affected by the failure should download 0.10.1 manually, since their
old client cannot start its updater. Profiles, keys, credentials and messages
remain in their existing data directories; no reset or migration is needed.

[Publication verification](docs/audit/release_0.10.1_2026-11-08.md).

## 2026-11-08 — 0.10.0 released: client updates and compatible security fixes

[Version `0.10.0` is published](https://github.com/redhunt07/Fedi3/releases/tag/v0.10.0) for Linux x86_64 and Windows x64, with SHA256 checksums. Existing
clients need a manual first upgrade to receive the new updater.

- The client can check stable releases from Settings, announce newer versions
  and download packages with SHA256 verification. Linux x86_64 AppImages support
  atomic replacement with a previous-version backup; Windows x64 uses a verified
  ZIP with guided installation. Other platforms keep their installation source.
- RSA operations use AWS-LC and the Rust WebRTC transport uses the current stack.
  Existing profile keys, public keys, DIDs, signatures and encrypted messages
  remain compatible; old/new RSA and WebRTC interoperability was tested.
- Validation: 304 standard Rust tests and 184 Flutter tests passed, alongside
  old/new RSA and WebRTC interoperability checks. GitHub CI and native Linux/Windows
  release builds passed. The dependency audit reports zero vulnerabilities with
  no ignored advisories; five maintenance notices remain.
- Client diagnostics stay on the device, with bounded logs and manual export.
  There is no automatic telemetry upload or Git push.
- Relay directory fallback, core authentication diagnostics and submillisecond
  RTT reporting were corrected.

Details: [updates](docs/updates.md), [compatibility verification](docs/audit/crypto_compatibility_2026-11-08.md),
[security policy](SECURITY.md) and [changelog](CHANGELOG.md).

## 2026-11-07 — YunoHost relay installation

`scripts/install_yunohost.sh` installs a full Fedi3 node on YunoHost without
conflicting with the existing nginx on ports 80/443. It runs the server
installer with an external TLS proxy, writes a YunoHost nginx location with
WebSocket support and SSO bypass, opens 4001/tcp and 4001/udp in the YunoHost
firewall, and verifies the public HTTPS endpoint. A full node contributes the
relay to the HTTP relay mesh and runs the libp2p mailbox/circuit-relay
infrastructure. See `docs/deploy_yunohost.md`.

## 2026-11-07 — One-command server installer

A new installer sets up a Fedi3 server on Debian/Ubuntu derivatives and Arch
derivatives. It offers three modes: relay + P2P infrastructure, relay only, or
P2P only, with optional TURN and Meilisearch. The script installs Docker,
checks DNS/ports, writes `.env` and `relay-secrets.txt` with random secrets,
selects the Compose profile, starts the stack and verifies the health checks.
See `docs/deploy_server.md`.

## 2026-11-07 — Relay directory and latency ranking

Relay discovery no longer depends on a single bootstrap relay:

- `relays/relays.json` is a public, Git-hosted list of relays that anyone can
  extend with a pull request; CI validates every entry.
- The client reads the list, probes each relay from the device and ranks them
  by measured latency in milliseconds, with explicit TLS, timeout and network
  failures.
- The Rust core reads the same list during relay sync, and the relay service can
  seed its HTTP mesh from it when no manual seeds are configured.
- Cached directory copies keep the first-run screen usable when GitHub is
  unreachable.

## 2026-11-07 — Security, reliability and repository update

This update hardens federation, the relay and the client without changing the
protocol:

- Federation fetches validate every redirect and cap response bodies; relay
  inbox signatures are bound to the declared actor.
- Relay: bounded database concurrency, streaming media with Range/ETag, graceful
  shutdown, atomic media quota and account deletion that removes blobs.
- Core: 4 MiB P2P frame cap, atomic inbox deduplication, stricter device
  signatures, typed dead-letter classification and bounded legacy sync.
- Client: no UI freeze when the core fails, keyring recovery screen, encrypted
  settings backup, foreground-aware polling, notification taps and preserved
  chat drafts.
- Repository: English documentation with Italian counterparts, CI checks (Rust,
  Flutter, scripts and PostgreSQL), cleaned runtime data.

No protocol-breaking change: interoperability with classic ActivityPub
instances is preserved.

## 2026-11-02 — E2E calls, audio and video notes

1:1 and group audio/video calls in a P2P mesh, with screen sharing and PC audio.
Signalling travels in encrypted chat envelopes, while media goes directly
between peers over WebRTC. Recordable audio and video notes were also added to
the composer.

## 2026-11-02 — Global chat search

Search now covers all of the user's conversations, stays local to the core (no
query sent to the network), is limited to threads the user is a member of, and
searches message text only. The client opens the thread directly with the
filter active.

## 2026-11-02 — Chat: pinned messages, full search and invites

Groups can pin a shared message (owner and admins only), search now queries the
full history in the core, and groups have a copyable invite link and a join flow
from the Chat screen.

## 2026-11-02 — Chat: search and forward

Added message search inside a conversation and forwarding of a message, with
attachments, to another chat or group. Search filters only the messages already
loaded; forwarding uses the existing E2E path.

## 2026-11-02 — Telegram-style new chat

Chat creation is now a dedicated screen: pick a mutual contact (sorted by
interactions or alphabetically) and open the conversation immediately, or select
multiple people and create a named group. Groups support owner/admin/member
roles and renaming.

## 2026-11-02 — Discover and grouped notifications

The Discover tab now shows trending hashtags and suggested accounts with one-tap
follow. Repeated notifications from the same author are grouped and can be
expanded.

## 2026-11-02 — Saved posts available offline

Bookmarks now keep a local copy of the post: the new "Saved" screen (Settings or
right rail) shows them even without a network and lets you remove them with a
swipe.

## 2026-11-02 — Tags actually open posts

Fixed the tag path: counts only include tags with existing posts, names are
normalized, and clicking a hashtag opens search with the matching posts instead
of empty results.

## 2026-11-01 — Discover trending hashtags

The right rail now shows the most used hashtags in the fediverse and opens them
directly in search. Also fixed hashtag search, which previously always returned
zero results.

## 2026-11-01 — More usable notifications and composer

Notifications are now compact rows with avatars, presence status and quick
actions. The composer supports drag-and-drop files and native selection with
attachment previews; chat has a rounded Telegram-style composer with a gradient
send button.

## 2026-11-01 — Telegram-style chat and presence

Chats have bubbles with tails, avatars and delivery checks: single, double, and
double with an indicator when every member has read. Online, busy, AFK and
offline status travels between Fedi3 users even across different relays through
encrypted envelopes, expires automatically and is visible on client avatars.

## 2026-11-01 — Client restyling

New visual pass: fixed Fedi3 logo with glowing particles, aurora glow in the
rail, mesh profile banner with overlapping avatar, card-based chat list, composer
highlighted in the sidebar and more compact post actions. Search is reachable
from the timeline bar and empty states are branded.

## 2026-11-01 — Advanced composer and new client

The Fedi3 client introduces a full editor-style composer: toolbar for headings,
fonts, sizes, alignment, lists, quotes, links and media, live preview and
document statistics. Publishing remains fediverse-compatible.

- New rail with particle effects and fixed logo.
- Shortcuts Ctrl+1..7, Ctrl+N, Ctrl+F and Esc.
- Removed the quick composer: the sidebar opens the editor directly.

## 2026-10-30 — OpenAPI spec and interoperability

Published the OpenAPI 3.1 specification for core and relay
(`docs/openapi.yaml`), with 66 documented endpoints. Interoperability tests
against real Mastodon and Misskey instances remain green.

## 2026-10-25 — Security and decentralization

Anchored identity separated from transport, encrypted spool and relay mesh are
in production. The client shows core and tunnel status in real time.

---

For reports and proposals: https://github.com/redhunt07/Fedi3/issues

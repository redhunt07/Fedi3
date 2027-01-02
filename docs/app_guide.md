# FEDI3 app guide

FEDI3 is made of two parts that run on your machine:

- the Flutter **app**, which is the interface;
- the local Rust **core**, which handles identity, cryptography, cache and federation.

The core listens on `127.0.0.1` and is protected by an automatically generated internal token. The relay is optional: without a relay you can still use P2P and chat, but you are not reachable from traditional fediverse instances.

## Stories and reels

Stories sit in the tray on top of Home, your own story first;
tap an author to open the full-screen player. Video stories last as long as the video, holding pauses, and swiping
turns to the next author. Other people's stories have a like and a private
reply, sent as a direct message. The **Reels** tab (second in the desktop
sidebar, Ctrl+8) is a full-screen vertical feed: tap to mute, hold to pause,
double tap to like, drag the line at the bottom to move in the video, and use the
side rail to comment, share or follow. Comments open while the video keeps playing; on
desktop the arrow keys and M work too. On phones the **Create** button on the
home bar publishes a post, a story, a reel or a live, and the heart opens the
notifications. Android and iOS can publish a photo/video story or a video reel,
from a file or the video recorder; the desktop core rejects visual publishing.
The initial composer uses public visibility and the existing media limit (20 MiB).
Stories expire in Fedi3 feeds 24 hours after publication; external servers and
cached copies may retain their media. Reels leave the Reels section after 24 hours
too, and stay in the **Media** gallery of their author's profile. Neither appears
in the timelines or among the posts of a profile.

Under your own story you see how many people watched it: tap the number, or swipe up, for
the list of who they are, those who liked it first. Only you see it, until a day after the
story expires. The views of a reel are a public number, in the player and in the **Media**
gallery, and nobody sees the names. Each person counts once, and only those who use a
version of Fedi3 that sends views. So the author of a story you watch knows that you
watched it.

Transport uses Fedi3's normal ActivityPub Create(Note) with
`fedi3MediaKind` (`story` or `reel`), one media attachment, and a
core-generated RFC 3339 `expiresAt` for stories. It uses the configured
P2P/relay delivery and media backend, not the InstaPub server. Legacy clients
can render these objects as ordinary posts; native InstaPub Story/Video object
interop and a full effects/music editor are not implemented.

## Live broadcasts

Start a live with **Live** in the create button (**+**). Choose **Camera**, or
**Screen + camera** to stream the PC screen or the phone display with the
camera as a small bubble. The broadcaster can drag the bubble anywhere, switch
it between round and square, or hide it; viewers see it in the same place.
Lives are followers-only by default and hold up to 20 viewers. Video goes
through the broadcaster's SFU and is not end-to-end encrypted; chat and
reactions are. Each live comment carries a stable id, so your own comment
appears once instead of echoing back a second time; genuine duplicates, from
different people or from another of your own devices, still show. On Android, screen capture asks for the system permission and
runs a screen-sharing notification while the live lasts. On Linux Wayland
sessions the screen capture is black; the camera works.

When the live ends, viewers see **Live ended** with a **Close** button.

The core records the live in parts of about 30 seconds, on phones and on PC.
When you end it, choose **Share to story** to publish up to the first 30
minutes as story parts, which replay the comments and reactions at the same
moment, or **Discard**. A screen live is recorded without the camera bubble.

The story and reel composer opens on the camera: tap the shutter for a photo,
hold it to record up to 60 seconds, double tap to switch camera, and use the
flash, the gallery and the Story/Reel switch.

While you are in a call, a live, a story or a reel, Fedi3 is in busy mode: new
chat messages, announcements and updates play their sound without a banner,
and an "Online" status is shown to others as "Busy" until you leave.

## Screenshots

The images come from the real client with demonstration accounts. To regenerate
them see [website.md](website.md#screenshots).

Desktop client:

| Home feed | Chat | Notifications |
| :---: | :---: | :---: |
| <img src="assets/screenshots/desktop-timeline.png" width="360" alt="Fedi3: Home feed"> | <img src="assets/screenshots/desktop-chat.png" width="360" alt="Fedi3: Chat"> | <img src="assets/screenshots/desktop-notifications.png" width="360" alt="Fedi3: Notifications"> |
| **Profile** | **Composer** | **Relays** |
| <img src="assets/screenshots/desktop-profile.png" width="360" alt="Fedi3: Profile"> | <img src="assets/screenshots/desktop-composer.png" width="360" alt="Fedi3: Composer"> | <img src="assets/screenshots/desktop-relays.png" width="360" alt="Fedi3: Relays"> |
| **Settings** | **News** |  |
| <img src="assets/screenshots/desktop-settings.png" width="360" alt="Fedi3: Settings"> | <img src="assets/screenshots/desktop-news.png" width="360" alt="Fedi3: News"> |  |

Android client:

| Home feed | Chat list | Conversation |
| :---: | :---: | :---: |
| <img src="assets/screenshots/android-timeline.png" width="220" alt="Fedi3: Home feed"> | <img src="assets/screenshots/android-chat.png" width="220" alt="Fedi3: Chat list"> | <img src="assets/screenshots/android-chat-conversation.png" width="220" alt="Fedi3: Conversation"> |
| **Profile** | **Settings** | **Poll and quote** |
| <img src="assets/screenshots/android-profile.png" width="220" alt="Fedi3: Profile"> | <img src="assets/screenshots/android-settings.png" width="220" alt="Fedi3: Settings"> | <img src="assets/screenshots/android-poll-quote.png" width="220" alt="Fedi3: Poll and quote"> |
| **Network search** | **Posts for friends** | **Conversation** |
| <img src="assets/screenshots/android-search.png" width="220" alt="Fedi3: Search"> | <img src="assets/screenshots/android-private.png" width="220" alt="Fedi3: Posts for friends"> | <img src="assets/screenshots/android-conversation.png" width="220" alt="Fedi3: Conversation"> |
| **News** |  |  |
| <img src="assets/screenshots/android-news.png" width="220" alt="Fedi3: News"> |  |  |

Animated tour:

![Fedi3 tour](assets/screenshots/fedi3-tour.gif)

## First start

1. Open the app and choose **Create new account**.
2. Type a **username**: lowercase letters, digits and `_`, from 1 to 64 characters. It cannot be changed without migrating the account.
3. Leave the **relay** as it is: the app picks the fastest one in the [shared directory](relay_directory.md). Choose another from the list, or **Use custom relay settings** for your own. A relay that is closed to new accounts, or on which the name is taken, is reported before anything is created.
4. Save. The app waits for the core to be listening; if it does not start, the error is shown on the same screen.
5. **Who to follow** proposes people on your relay and lists by topic. Nobody is followed until you confirm. The page stays in **Settings** and in the empty Home.

The lists come from [`starter-packs/`](../starter-packs/README.md) in the repository, where anyone can propose a change.

## Invitations

**Settings > Invite someone**, or the QR button on your profile, gives a link
(`https://<relay>/invite/<user>`) and its QR code. The link holds only your public
address: it gives no access to your account and does not expire.

Whoever opens it finds a page with the downloads and the **Open in Fedi3**
button. A new account created from the invitation uses your relay and finds you
already selected among the people to follow; someone who already has an account
sees your profile. On Android the button opens the app. On a computer choose
**I have an invitation** in the welcome screen and paste the link.

The page is served by the relay, which must run a version that includes it. When
it does not, the app says so before you share the link.

## Moving to another relay

**Relays > Move to another relay** moves your account to a different relay and
keeps your followers. The page lists the relays of the shared directory with the
time each one takes to answer from your device; **Another relay…** takes an
address typed by hand. A relay is checked as soon as you choose it: it must
answer, accept new accounts and have your name free. An invite-only relay asks
for the token its operator gave you; nothing else has to be filled in.

**Move account** asks for confirmation, asks the new relay to take your account
and changes nothing if it refuses or does not answer. It then restarts the core, which performs an
ActivityPub `Move`: your followers are asked to follow you at the new address
(`@username@new-relay`), the new account publishes `alsoKnownAs` pointing back
to the old one, and the old relay keeps a redirect for anyone who still looks
for you there. The move is sent once. If the new relay or the token does not
work, the app restores the previous relay. Followers on classic fediverse
servers move only where that server honours `Move`; keep the old relay running
for a while so the others still find you.

## If your relay disappears

**Relays > If the relay disappears** holds two protections. Neither moves
anything by itself.

**Backup relay.** Pick a second relay: Fedi3 registers your name there with its
own token and checks the reservation every few hours. When your relay has not
answered for 30 minutes while the backup one does, the app tells you once and
the Relays screen shows **Move to this relay now**. The move is the same as the
guided one above, and it works with the old relay switched off: your account
directory, key, followers and posts stay on the device, followers receive the
`Move`, and the old relay is told where you went as soon as it is back (the core
retries for 60 days).

**Address on your own domain.** The app has no screen for it: it needs a
domain, a site that serves two files with the right types and a new upload after
every change of relay. The core still supports it for people who set it up by
hand, see [decentralization.md](decentralization.md#publishing-the-anchor).

## Several accounts and importing follows

In **Settings**, below your profile, the group **Accounts on this device** lists
the other accounts and the row **Add an account**. A tap on an account opens it
in place of the current one; "Add an account" leads to the first screen, where
you can create a new one or sign in to an existing one, and from which you can
go back to those already on the device.

One account is open at a time. The others wait in a folder of their own
(`accounts/<id>/` next to the configuration) with their credentials sealed in
the system keyring: keys, tokens and local data never mix, and the Android
background service works for the open account only. This is why notifications
and calls arrive for the open account only. Theme, language and the other
appearance preferences belong to the device and apply to every account.

**Import who you follow** (Settings > Account, and in "Who to follow") reads the
CSV file of follows exported by Mastodon (Preferences > Import and export > Data
export) or a pasted list with one address per line. The import follows the
accounts a few at a time, goes on while you use the app and ends with how many
were followed, how many you already followed and which were not reached, which
you can retry. It only acts for the account that started it.

## Branding

The Fedi3 mark is the neon retro F over an orbital globe. It appears on the
welcome screen and in the shell, and it is the launcher icon on desktop,
Android, iOS, macOS and Windows.

## Configuration storage

The configuration is saved atomically in the app data directory, with `600` permissions on POSIX. If the file is corrupted, the app tries to recover it from the backup and, if it fails, warns you instead of silently overwriting.

## Timeline

- Home is a single feed with every post that reaches you.
- The filter button chooses the source: everything, accounts you follow, Discover (public posts from Fedi3 and the fediverse), the Fedi3 network (public posts of every Fedi3 account, read from all known relays, also from accounts you do not follow), or the other servers of the fediverse only. The same menu keeps only media, replies, boosts or posts that mention you.
- The filters in use are shown above the posts; tap their **x** to remove them. The feed starts again from everything when the app restarts.
- **Hashtags and lists** have their own tabs above the Home, beside it. Follow a hashtag from its search results (**Follow**) or from **Filters → Hashtags and lists**; make a list there and fill it by name, or from a profile with **… → Add to a list**. A list can hold people you do not follow: their public posts are read from their servers and appear in the list, not in the Home. Both tabs are in order of time and hold only what you chose: nothing is picked from what you read. A hashtag tab shows the public posts on your device and the ones your relay knows, so the relay sees which hashtag is asked for, as with a search. Hashtags and lists follow you to your other devices, encrypted like the rest of the account; a device or a relay that is not updated to 0.20.0 does not carry them yet.
- **News** is a reader of the feeds that sites, blogs and newspapers publish (RSS, Atom, JSON Feed). On a computer it is a section under the Home, with a panel on the right that holds your sources, the folders, the filters (all, to read, saved) and the button that marks all as read; on a phone it is the **News** tab beside the Home. Add a source from **+** or **Manage sources**: write the address of the site and Fedi3 finds its feed. Articles are listed from the latest, with the picture and the first lines; touching one opens it inside the app, as clean text with its pictures, links and quotes and nothing that runs or tracks. When a site puts only the beginning in its feed, **Read it all** opens the page. From an article you can **Post on Fedi3**, send it in a chat, copy or share its link, save it, and choose the text size or hide pictures. Sources can be put in folders, and brought in from or out to another reader as an OPML file; if the list goes past the limit, the app says how many sources were left out. Your sources, their folders, what you have read and what you saved are the same on all your devices, encrypted like the rest of the account (devices and relay need 0.20.0 or later). The articles themselves are downloaded by each device straight from the sites, only while the app is open: the relay never learns what you follow or read, and the sites see the address of your connection, as when you visit them. Nothing is picked or ordered by what you read.
- Older posts load while you scroll. New posts do not move the one you are reading: a button at the top says how many there are and takes you there. Tapping **Home** again also goes back to the top.
- Tap a photo or a video twice to like the post; hold the heart to choose another reaction. Drag an open photo up or down to close it, or tap it twice to enlarge it.
- On phones the video in view plays by itself without sound, one at a time, only on networks without a data limit. Turn it off in **Settings → Appearance & language → Play videos by themselves**.
- The badge in the top right corner of a post shows the platform of the author's server, each with its own color, and the name of the instance. Hold it, or point at it with the mouse, for the version and the address. The app asks each server once for its public NodeInfo and keeps the answer on the device for 7 days; a server that does not answer has no badge.
- A reply shows above it the post it answers, joined by a line. Opening a post shows its whole conversation, also the replies that only the server of the post knows: the lines tie each reply to what it answers, only real branches move to the right, and a tap on a line folds its branch. A reply that its server does not hand over is named in its place, with a link to its page.
- Reactions are one row of emoji under the post. Tap one to add yours or take it back; hold it, or right-click it, to see who gave it. The numbers of likes, boosts, emoji and replies are read from the server of the post.
- Like, reply, boost, react and save are below the post; edit, delete, copy link and the actions on the author are in its **…** menu.
- The Federated source holds public posts from other servers, including those of pending follow requests; the Following source shows them only after the follow is accepted.
- A profile has three tabs, **Posts**, **Replies** and **Media**: swipe or tap to change. Tap the picture to see it large and the address to copy it; **Message** opens the chat with a Fedi3 account you follow. **Edit profile** shows the page as the others see it: tap the cover or the picture to change it.
- Profile pages keep the posts authored by that account and merge the public posts cached by the local core, ignoring activities from another identity.
- Media open in the integrated viewer: swipe to navigate, tap to toggle audio. The caption is shown in full under the media.

## Search

Search looks in the **whole Fedi3 network**: the posts already on your device and
those your relay knows. Relays exchange their public posts, so a post written on
another relay is found too. What is on the device appears at once and the rest of
the network follows; if the relay does not answer, a line above the results says
that you see only the posts on the device.

- Only **public** posts can be found. Posts for followers, for friends, for a
  community and direct ones never enter the search, on the device or on a relay.
- What you type goes only to the relay of your account, never to other devices.
  **Filters → This device only** keeps it on the device.
- Write the words to find, in any order. A post is found also by its content
  warning, the description of its pictures and the choices of its poll.
- The filter button in the field narrows the search to one account, to posts with
  media, links or polls, and to a period. Each filter in use has a chip above the
  results that removes it.
- The same filters can be typed: `"exact words"`, `-word` to leave one out,
  `#hashtag`, `from:name` or `from:name@server`, `has:media` (also `image`,
  `video`, `audio`, `link`, `poll`), `after:2026-01-31` and `before:2026-01-31`.
- The address of a post finds that post, also on a server never met before.
- People are found with a few letters of their name or address, such as `mar`, `@mar` or `mario@ser`. Who you follow, chat with or are followed by comes first. Finding the people your relay knows by the name they show needs a relay on 1.0.4 or later.

## Publishing

- The composer accepts text, media and visibility (public, unlisted, followers, direct). Who can read the post is under your name; the bar above the keyboard holds photos, emoji, formatting, the content warning and the preview.
- **Edit** in the **…** menu of your post opens the same page with its text, warning and media. Who can read it does not change, because the edit goes to those who received the post.
- Replies from the timeline and activity view accept up to eight media attachments, including replies without text. Remove unwanted files before sending; failed sends keep the draft and reuse completed uploads.
- Each attached media can have a caption of up to 1500 characters. It is published as the ActivityPub `name` of the attachment, so other platforms receive it as the media description (alt text on Mastodon). Received descriptions are shown as captions, except those that only repeat the file name.
- The text is always converted to HTML with escaping: the characters `<`, `>`, `&`, `"` and `'` do not break rendering nor open injection.
- MFM syntax (`**bold**`, `:emoji:`) is supported.
- Write `@` and a letter in a post, a reply, a comment or a chat to choose a person from a list, with a tap or with the arrow keys and Enter. In a chat the list is made on the device, without asking the relay.
- Direct notes do not appear in the public outbox.
- **Quote** (the quotation mark under a post) opens the composer with that post under your text. The quote is published in the forms that Mastodon (`quote`, FEP-044f), Misskey (`quoteUrl`, `_misskey_quote`) and Fedibird (`quoteUri`) read, with a last `RE:` line for servers that show no quotes. The author of the quoted post receives it and, as Mastodon requires, is asked for approval; the approval is added to the post when it arrives.
- **Replies and quotes** in the composer chooses who can reply (everyone, followers, only the people mentioned) and who can quote the post (everyone, followers, nobody). The starting choice is in **Settings → Privacy → New posts**. It is published as `interactionPolicy` (`canReply` as GoToSocial, `canQuote` as Mastodon). Only a public post can be quoted.
- The choice of an author is applied where Fedi3 decides: the app does not offer a reply or a quote that the author refused and the core does not send it; a reply that your post did not allow is not stored; a quote that your post did not allow gets no notification and a `Reject` to the request for approval. A server that ignores the policy can still publish its reply or quote to its own users.
- **Poll** adds a poll to a new post: two to six options of up to 50 characters, a duration from five minutes to seven days and, with **Several answers**, more than one choice. A post has media or a poll, not both. The options and the end cannot be changed once the post is out; its text can. On a poll of somebody else you choose and press **Vote**: a vote cannot be changed. The results show after your vote, when the poll ends, and at once on your own polls, where you do not vote. Who voted is never shown, to anybody. Polls are the `Question` objects of Mastodon, so they work with every server that reads those.
- **Schedule** sets the day and time a new post goes out; the button then reads **Schedule**. **Scheduled posts**, in the top bar of the editor and under **Settings > Account**, lists the posts that wait, soonest first, to change, publish now or delete. They are kept on the device they were written on, are not copied to your other devices and leave it only at their time. Fedi3 must be running on that device then: otherwise the post goes out as soon as it starts again. The time of a scheduled poll starts when it is published.

## Friends and communities

<img src="assets/screenshots/android-private.png" width="220" alt="Fedi3: posts for friends"> <img src="assets/screenshots/android-community.png" width="220" alt="Fedi3: a private community">

- The lock at the top of Home opens **Private**, with two tabs: **Friends** and **Communities**. A number on the lock counts the private posts you have not seen on this device.
- **Friends** is a list that only you see. Choose it among the people who follow you and use Fedi3; nobody is told when you add or remove somebody, and the people in it do not see each other. A post "for friends" reaches only the list as it is when you send it.
- Somebody who chose you as a friend appears in your **Friends** page with **Leave**: after that you no longer receive their posts for friends.
- A **community** is a private space with a name and members. Every member reads and writes its posts and can invite people; who created it can remove members, rename it or delete it. Leaving a community removes its posts from your account.
- To write, use **Write to friends**, **Write** inside a community, or choose **Friends** or a community where the composer asks who can read the post. Text, formatting, a content warning and media work as in a public post.
- These posts are end-to-end encrypted with the same envelopes as the chat, one for each reader, and their media are encrypted files. They are never published: they are not ActivityPub objects, they do not enter the outbox, the relay sync, the Fedi3 network feed or the search, and they cannot be boosted, quoted or linked.
- An answer to a post for friends is read by its author only; the author can answer everybody or one friend. In a community every member reads the answers. Reactions work as in the chat.
- A private post can be deleted for everybody by its author, not edited. Private posts raise the number on the lock, not a system notification.
- Accounts on other fediverse software and Fedi3 versions before 0.20.0 cannot read these posts, so they cannot be added.

## Chat

- Chats are 1:1 or group. Delivery prefers the P2P circuit; when that is unavailable the envelope is posted over HTTPS to the peer's relay path (`/users/<name>/_fedi3/chat/inbox`), so chat works in relay-only deployments too. The message body stays end-to-end encrypted either way.
- Chat messages use AES-256-GCM with per-message keys derived from a hybrid X25519 + ML-KEM-768 exchange ([details](post_quantum.md)), signed with RSA and ML-DSA-65. The relay does not see the chat content. What it keeps for an offline device is sealed with the same hybrid exchange. Calls between a few people encrypt audio and video a second time with a key sent through the chat.
- Chat files are encrypted on the device with a new AES-256-GCM key for each file and stored in the configured media backend. The key travels only inside the encrypted message, in the fragment of the file address, so the storage operator sees an opaque file and its size. The local core decrypts it at a signed loopback address; the app offers to save the file, never to copy that address. Contacts that are not updated see a file they cannot open until they update. Files sent before this version stay unencrypted.
- **Verify security**, in the menu of a direct chat, shows a number that is the same on both sides and its QR code. Compare it in person or on a call, or scan the code of the contact, and mark the contact as verified; the choice is shared with your other devices.
- The app warns when the key of a contact changes, for example after reinstalling. If the contact had been verified, messages wait on your device until you verify or accept the new key.
- It supports reactions, files, GIFs and read status.
- The notification service declares `remoteMessaging` on Android 14+ (falling back to
  `dataSync` below): Android 15 caps `dataSync` foreground services at six hours per day.
- On Android the backup is saved with the system page that asks where to put a file
  (`DocumentSaver.kt`); it can also be shared or copied.
- Following someone also backfills their recent public posts into the home
  timeline; Fedi3 peers are polled through the relay like classic servers.
- Chat envelopes for a member that is offline are queued in the sender core and
  retried while it runs (bounded backoff); the recipient dedupes by message id.
- Decorative animations (presence glow, selection ring, brand mark) run for a
  few cycles and then settle: a static screen does not render at 60fps, so
  idle CPU stays near zero and battery use is minimal.
- Activity, chat and call notifications use three distinct bundled sounds based on Discord's message, mention and call-ring tones.
  Activity notifications are raised by the app shell too, so they reach the
  notification shade while the user is on another tab.
  (`res/raw/fedi3_activity`, `fedi3_chat`, `fedi3_call`).
- Incoming calls ring in every section with one prompt (`incoming_call_notifications.dart`), and with a system notification while the app is in the background. A call answered or refused on another device stops ringing.
- A call belongs to the app, not to its screen (`services/call/call_session.dart`): it can be reduced to a bar and opened again. On Android `CallService` keeps microphone and camera working with the screen off or in another app; without a foreground service Android silences them. A call that arrives on a locked phone opens above the lock screen (`CallOverLock`): a cover hides the app until the page of the call fills the screen, and reducing or ending the call goes back to the lock screen. The pages of a call live in a navigator of their own (`CallLayer`) above the PIN of the app: they are used without it, and nothing else can be opened from there. Never push another page into it.
- `IncomingCallNotifications` also tells of missed calls. `SettledCalls` keeps on the disk the calls that were answered, refused or already told of, because the app and the background service read the same signals in turn.
- `BackgroundSetupScreen` is the first page after the setup and after an update while Android withholds something that calls need: notifications, the background service, no battery limits, calls on the locked screen.
- A call between a few people connects each device to the others (`mesh_transport.dart`). A group conference uses one connection to the core of the participant that hosts it, which forwards the media of everybody (`conference_transport.dart`, `sfu.rs`). When the host leaves, the others choose a new one.
- Screen sharing needs a `mediaProjection` foreground service on Android. Android 14+
  rejects the typed start until the projection app-op exists, so the app starts
  `ScreenShareService` as `dataSync` while the consent dialog is open and switches it to
  `mediaProjection` as soon as the user accepts. On MIUI/HyperOS the flow has two steps
  (consent, then the app to share); the service is stopped when sharing ends.
- Calls use WebRTC between clients. Android needs `ACCESS_NETWORK_STATE` and `ACCESS_WIFI_STATE`: without them the WebRTC network monitor throws and aborts the process on the first call.
- Calls need a reachable TURN relay when a peer is behind a VPN or carrier-grade NAT: STUN only discovers addresses and cannot relay media. The client derives `turn:` endpoints from the relay host when ICE credentials are configured, and the relay publishes its coturn pool to authenticated accounts (`FEDI3_RELAY_TURN_*`). Offers and answers carry the candidates gathered in a short window; a lost connection is repaired with ICE restarts until it comes back, and **Retry** tries at once. Signaling can complete while media fails: the call screen shows the ICE state, not just "answered".
- On desktop, **Settings > Audio** selects the microphone and the output used by calls and tests them. The microphone test records five seconds with a live level meter and plays the recording back on the chosen output; the output test plays a short tone without changing the system-wide default. A missing device falls back to the system default at call time. On Linux the AppImage uses the host GStreamer and PulseAudio/PipeWire stack for playback and routing; install `gstreamer` with its base/good plugins and `pipewire-pulse` or `pulseaudio`. Screen sharing keeps the microphone and adds the PC system audio as a second track, so the far end hears both. The system audio comes from the default output: when no call output is chosen, the app moves the call to another device for the duration of the share, so the other side does not hear its own voice through the loopback; an explicitly chosen output is kept. Camera video is shown with its native aspect ratio instead of being cropped to the tile. On Android and iOS, video calls have a button to switch between the front and back camera.
- On phones the camera button of the message bar takes a photo with a tap, or a video while it is held, up to three minutes on Android. The picture is shown with a caption field before it is sent. **Photos and videos** in the **+** menu picks those already on the phone.
- Photos, files, voice messages and video messages can be sent in the chat. A message may carry only an attachment, without text. A message appears in the chat at once and is sent in the background. One that cannot be sent stays there with buttons to try again or discard it, until you close the app. A failed voice or video message shows the error with a retry action.
- The chat and the list of chats show who is typing. Hold one of your messages to see when it was read and, in a group, who has read it and who has not yet. The other person needs 1.0.3 or later for the typing notice.
- With an empty text the send button is a microphone. A voice message can be paused, heard and thrown away before it is sent. It carries its length and shape (`durationMs` and `waveform` in the encrypted attachment), so they are shown before the file is downloaded. Voice messages in a row play one after the other, at 1x, 1.5x or 2x (`services/voice/voice_player.dart`).
- A video message lasts up to 60 seconds and is a circle in the chat (`note` in the attachment). Phones and Macs record it with the system encoder. On Linux and Windows the WebRTC library of the app cannot write files: the app sends camera and microphone to its own core with a connection inside the computer, and the core writes the file (`note_record.rs`, `/_fedi3/chat/video-note/*`). Recordings are deleted from the disk when they are sent or discarded.
- Creating a group announces it to the selected members with a system payload (member list and title), so every participant gets the thread before the first message. Somebody you neither follow nor ever wrote to directly can open at most three groups with you until you write in one of them, and all such people together at most fifty. Group events (created, renamed, member added/removed, left, deleted, new administrator, changed permissions) appear as centered notices that say who did what.
- Every member keeps the same list of members, roles, name, photo, description and permissions (`chat_groups.rs`). There is no group server: each change carries a number and is accepted only from somebody allowed to make it. A device that missed one, or gets a message from a person it does not know, asks the sender or the owner for the current state. The list is also checked once a day and when the page of the group is opened.
- Only groups can be renamed; direct chats always show the other person's handle. Roles are owner/admin/member, and message actions (react, reply, forward, copy, pin, edit, delete) are available from a long press or a right click. Drag a message to the side to answer it; with a mouse, reply and react appear beside the message.
- **Group info**, in the menu of a group or with a tap on its name, shows all the members and lets owner and administrators change name, photo and description, remove people, and decide whether the other members can write, add people, change the group or pin messages. The owner names the administrators and can hand over the group; an owner who leaves hands it to an administrator, or to the member who comes first.
- Groups made before 1.0.4 get their owner back: it is who created them. All the members need 1.0.4 or later to see the same roles.
- The invitation link lets in whoever has it, as soon as the device of a member named in the link is online. Owner and administrators can make a new link, and the old one stops working. Links made before 1.0.4 do not work any more.
- A chat can be muted, marked as read or unread, and cleared from its menu. Clearing and **Delete for me** change only your own devices. In a group, owner and administrators can delete the messages of anybody for everyone. A text that was not sent stays in the chat as a draft on that device.
- In the list, drag a conversation to the side to pin it at the top or to unpin it.
- During a video call the buttons move away after a few seconds: tap the video to have them back. Your own picture can be dragged to any corner. In a group call tap somebody to make them large; a shared screen is large by itself.
- Known limit: there is no *forward secrecy*. If a private key is compromised, past messages become readable.

## Notifications

- The app builds every notification on the phone. A push only wakes it, with no sender or text.
- On Android the `POST_NOTIFICATIONS` permission is needed (requested on startup) and the `INTERNET` permission.
- On Android the app is woken by Google with no setup. **Settings > Security > Background notifications > How news arrives** can switch to a UnifiedPush app, which turns Google off, or to the direct connection. The direct connection is also the fallback on phones without Google services and with relays that do not offer push.
- With the direct connection Android keeps a foreground service running while the app is in the background; with push the service runs only for as long as a wakeup needs it. The service hosts a headless Flutter engine that polls the relay chat spool and starts the local core only when there is something to deliver; the core then posts chat, call and activity notifications and stops again after a quiet period, so no core or P2P swarm stays alive while idle. It is controlled in **Settings > Security > Background notifications**; a small persistent notification is shown while it runs.
- The notification list updates at the top without clearing those already read. It is grouped into today, yesterday, this week and earlier; what arrived since the last visit is highlighted, and notifications about a post show its first photo unless it has a content warning.
- On Linux and Windows the number of unread notifications and chats is shown in red on the icon in the taskbar or dock and on the one in the system tray. On Linux the dock must support this number. What arrives while the window is behind others stays unread until you use the window again.

## Settings

- The field at the top searches all the options, also those inside the other pages.
- **Advanced**: account and server, network, relays and developer tools.
- **Security > App lock**: a PIN of 4 to 8 digits, and fingerprint or face where the device has them, asked when the app starts and after the time you choose. Notifications do not show the text of messages while it is on, and the list of recent apps does not show what was open. It covers the interface; it does not encrypt the files on the disk, which stay protected by the system. A forgotten PIN cannot be reset: reinstall and sign in with the recovery key or another device.
- **Security**: recovery key, app lock, profile visibility. Signing up asks for a username only: the tokens are created by the app and stay out of sight, and an invite-only relay asks for the code its operator gave out.
- **Privacy**: telemetry consent (optional), media cache, per-domain blocking.
- **Moderation**: blocked accounts, muted accounts and blocked servers, each with the button that takes the choice back. Block, mute and report are in the menu of every post, profile, reel and direct chat. A block ends both follows and stops posts, messages and calls; a mute only hides posts and alerts. **Muted words and hashtags** are in the same page: a post that holds one disappears from feeds, search and notifications on all your devices, nobody is told, your own posts stay and chat is never filtered. A word hides whole words only (`cat` hides "Cat!" and `#cat`, not "category"); `#cat` hides only that hashtag. The menu of a post mutes its hashtags with one tap, or opens the list to add any word. A report goes to the administrators of your relay and, for accounts of other servers, to theirs.
- **Remove account from this device**: asks for confirmation. Save the recovery key first (**Settings > Security**).
- **Backup**: export and import the settings, the preferences and the keys of the account as an encrypted JSON file (AES-GCM, passphrase of at least 12 characters). On another device: **Log in → Import a backup file**. Messages and media are not included.
- **Language**: Italian and English.

Every change to the configuration restarts the core and waits for it to be ready. If the new value does not work, the app restores the previous configuration.

## Installing on Android

From the [latest release](https://github.com/redhunt07/Fedi3/releases/latest), download the APK for your device:
`app-arm64-v8a-release.apk` for 64-bit phones, `app-armeabi-v7a-release.apk` for
older 32-bit ARM phones (from 0.12.10) or `app-x86_64-release.apk` for emulators.
Verify its SHA256 against `checksums.txt`.

These are release builds, signed with the project's own certificate (its name reads
"Android Debug"), and are not Play
Store distributions. An update must carry the same certificate. If you have to
change certificate and reinstall, export a backup and save the recovery key first.

## Android build and emulator

- `scripts/build_android.sh debug` and `profile` build the core for 32-bit ARM (`armeabi-v7a`), ARM64 and x86_64.
- `scripts/build_android.sh release` produces three split APKs. Use ARM64 for 64-bit Android, ARMv7 for 32-bit firmware and x86_64 for emulators. Build a single ABI with `scripts/build_android.sh release armeabi-v7a`. The pipeline validates ELF libraries and includes all three variants in release checksums. Without `android/key.properties`, the release uses the debug key.
- Legacy compatibility: see [the Redmi 7 verification procedure](android_legacy.md). ARM32 is a new candidate variant requiring real-device validation before distribution.
- Stale native libraries from an earlier profile are removed before each build, so a release APK never carries emulator-only ABIs.
- Requirements: Android SDK, NDK 28.2.13676358, and a full JDK 17 (`javac` is required; a JRE alone fails the Gradle build).
- Android exposes no `HOME` directory, so the app stores its configuration in the app support directory and passes an explicit `data_dir` to the core. Both paths stay inside the app sandbox.
- Emulator: start an `x86_64` AVD and run `flutter run -d emulator-5554` (or install the debug APK with `adb install`). The debug APK already contains the x86_64 core.
- The relay registers a username on the first tunnel connection. If a username already exists with another token, the tunnel is rejected: use a new username or rotate the token through the relay admin API.
- Measured on a release build (x86_64 emulator, 4 GB RAM): cold start about 0.5 s, PSS about 130 MB in the foreground and 145 MB with the background notification service, background CPU about 0.2% of one core. The Flutter raster thread reports about 50% CPU on the emulator because the guest falls back to software rendering; that figure is not representative of a real device with a GPU.

## Common problems

| Symptom | Probable cause | Remedy |
|---|---|---|
| "Core not started" | port already in use or invalid username | change the bind or fix the username |
| Empty timeline | relay unreachable or wrong token | verify the token in settings |
| No incoming federation | public domain does not resolve to the relay | check DNS and the tunnel |
| Endless spinner | the core is not responding | the app detects the failure within a few seconds and attempts a restart |
| Media not visible | relay media backend not configured | check `FEDI3_RELAY_MEDIA_BACKEND` |
| Chat message stays on the clock | peer unreachable over both P2P and relay | check the peer's relay tunnel and `fedi3.log` in the core data directory |

Pictures of other servers are kept in the `pictures` folder of the system cache (`lib/services/picture_cache.dart`), up to 200 MB: the ones not seen for the longest time go first. A copy is used for 1 to 30 days, as its server says, then checked again. What the local core serves, such as the pictures of encrypted chats, is never copied there. Removing an account empties the folder.

Native core diagnostics are appended to `fedi3.log` in the core data directory (next to `fedi3.db`); on Android that file is the only place where core logs are visible.

For the relay see [deploy_relay.md](deploy_relay.md) and [troubleshooting.md](troubleshooting.md). To build the app from source see [build_linux.md](build_linux.md).

### Credentials and Linux keyring

Linux builds require `libsecret` and an active Secret Service in the user
session, for example GNOME Keyring or KWallet with the Secret Service
enabled. To build, install `libsecret-1-dev` and `libjsoncpp-dev` on
Debian/Ubuntu, or `libsecret` and `jsoncpp` on Arch.

If the keyring is locked or unavailable, Fedi3 shows a recovery screen:
unlock the keyring and press **Retry**. The program keeps configuration and
account and does not propose creating a new profile in this condition. A
corrupted JSON is reported separately. Do not delete `config.json` to solve a
keyring problem.

The private plaintext `background_config.json` cache exists only for Android's
keep-alive engine when the Keystore is unavailable to that engine. Desktop
clients do not use it to bypass a locked vault. Legacy desktop copies (including
a pending temporary file) are removed after successful vault access; unavailable
vaults preserve them for recovery without loading them.

## Building on Linux

The native desktop tray/window code also builds during Flutter tests. On Debian
or Ubuntu, install `libgtk-3-dev libx11-dev libxi-dev` alongside the existing
Flutter and media prerequisites (`libmpv-dev`). These are build dependencies;
GTK/X11/Xi runtime libraries are supplied by the target system or Flatpak runtime.

# Changelog

All notable changes to FEDI3 are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.6] - 2027-01-02

- Linux: with some NVIDIA cards, mostly older ones, the whole window no longer turns black when small pictures are on the screen, for example after opening the emoji.
- Chats: web addresses in a message are links you can open, and the first one
  shows its preview with title, text and picture. Who writes the message makes the
  preview and sends it encrypted with the text, so opening a chat does not contact
  the linked site. Both sides need this version to see it.
- Chats and posts: a named account shows its picture, its short name and the badge
  of its server instead of the whole address. With the mouse its preview opens on
  hover; on a phone a tap shows who it is, with the way to the profile.
- A click on a name while its preview is open goes to the profile at the first try.
- Profiles: you can choose a picture for the background of your page, and the people
  who open it see it too, also from Sharkey and Akkoma. The backgrounds of their
  accounts show in Fedi3.
- Profiles: avatar, banner and background can be animated GIFs. They move on the page
  of the profile and stand still in lists, chats and posts, so that they do not use the
  battery; they stand still everywhere if the system asks for less motion. An animated
  picture can be up to 10 MB.
- Profiles: you can pin up to 5 of your public posts at the top of your page, from the
  menu of the post. They show on Mastodon and the other servers too, and the posts that
  their accounts pinned show in Fedi3.
- Profiles: you can choose the color of your page, a frame for the avatar (three of them
  move) and the font and the colors of your name. Who uses Fedi3 sees them; the frame
  shows also beside your posts.
- Profiles: a "Follows you" label under the name shows when that person follows
  you, next to what you already see about following them.
- Stories, lives and reels: with the light theme the field for a comment or a
  reply is readable again, over bright pictures too.
- Chat: the hint of the message field is shorter and always stays on one line.

## [1.0.5] - 2027-01-02

- Android: phones that wait for news without Google or UnifiedPush, such as those with GrapheneOS, use less battery. The direct connection wakes the phone about half as often with an updated relay, no longer starts the whole app for what you wrote on another device, and slows down instead of insisting when something fails.
- Opening the app again after a while downloads less: it stops at the posts it already has, and reads everything again only every six hours.
- Android: notifications arrive again after an update installed with the phone locked. The app believed it was on the screen and only played a sound until it was opened.
- Android: a message that woke the phone could be stored without a notification when it arrived before the app was ready to show it.
- Android: with the notifications of Fedi3 turned off in the system, the app no longer stays active in the background to look for news it could not show. Accounts without a relay go on as before.
- Changing account no longer leaves the followed hashtags, the lists and the news of the previous account on screen until the new ones arrive, and the news of the new account are refreshed at once.
- Linux: the app no longer needs WebKitGTK, about 120 MB of system libraries that it loaded without using them.
- Profiles and Discover open faster, and every received post costs less work: they no longer read all the stored posts.
- The app opens sooner: the first page no longer waits for the video library, the
  notifications of the system and the diagnostics.
- A new message or notification updates only its badge, not every page that is
  open: less work for the processor at each message.
- Pictures of people, stories and emoji take less memory: they are decoded at
  the size they are shown.
- Linux: the AppImage and the deb are about a third smaller. They no longer carry
  a Java virtual machine that nothing used.
- Android: choosing a file from a cloud drive such as Nextcloud, for a profile picture, a post or a chat, no longer closes the app. The file is downloaded in the background, with a notice while you wait.
- A file that cannot be used now says why, in plain words: format not supported or damaged, not readable, or too large. A profile picture or a cover only accepts images.
- Same look everywhere: texts, rounded corners and the colours of presence, likes
  and calls now follow one scale instead of some twenty sizes chosen page by page.
  Small texts that had to be read are a little larger.
- An open chat shows at once what arrived while the app was reconnecting to its own engine, for example after coming back to it: before, new messages could take up to 15 seconds or until the chat was opened again.
- Android: opening the app soon after a notification no longer stops its engine a little later. New messages and "is typing" went missing meanwhile, and a notification arrived for the chat already open.
- The app no longer downloads again, at each start, the pictures it has already
  shown: it keeps up to 200 MB of them on the device, asks their server again
  only when they get old, and shows them without a connection too. Pictures of
  encrypted chats are never kept there, and removing an account clears them.

## [1.0.4] - 2027-01-01

- Chat: on phones a camera button takes normal photos and videos, up to three minutes on Android, and sends them with a caption. The + menu also opens the photos and videos already on the phone.
- Chat: the buttons of the message bar are aligned with the text.
- Stories and reels: the close and flash buttons are at the top of the camera.
- Groups: every member now sees the same people, roles and name. A device that missed a change asks for it, so nobody stays with an incomplete list or misses the messages of people it did not know.
- Groups: whoever created a group is its owner again, also in the groups made before this version. The owner names administrators, can hand over the group, and the roles reach all the members. All of them need this version.
- Groups: new info page with photo, description, members, invitation link and what the members can do. People can be searched and added several at a time.
- Groups: the invitation link now really lets people in, and can be replaced. Links made by earlier versions no longer work.
- Groups: owner and administrators can delete the messages of anybody, and notices say who did what.
- Chat: mute, mark as read or unread and clear a chat; delete a message only for yourself; drafts; number of unread messages; who wrote last in a group; a tap on a quote or on the pinned message goes to it.
- People are found with a few letters of their name or address: `mar`, `@mar` or
  `mario@ser` are enough, in Search, in lists and when adding someone to a group.
  Who you follow, chat with or are followed by comes first.
- Writing `@` and a letter in a post, a reply, a comment or a chat opens a list of
  people to choose from, with the finger or with the arrow keys and Enter. In a chat
  the list is made on the device, without asking the relay.
- Followers and following: the own lists still stopped at 20 people, because
  the link to the next page was not read back correctly. They now show
  everyone, and the own profile lists posts past the first 20 for the same
  reason.
- Conversations: a post of another server opens with its whole conversation, rebuilt from
  that server (Mastodon, Misskey, Lemmy, PieFed and those that publish their replies). A
  reply that its server does not hand over is named in its place, with a link to its page.
- Conversations: lines tie each reply to the post it answers, a dialogue reads straight
  down and only real branches move to the right. Branches fold on their line, the author
  of the conversation is marked, and a tap on a reply opens it.
- Home: a reply shows the post it answers above it, joined by a line, and the replies
  opened under a post are the same tree as in the conversation.
- Replies: likes, boosts and emoji of the replies are shown and work, and a reply you send
  appears at once under the post.
- Reactions: one row of emoji with their pictures. A tap adds yours or takes it back, a
  long press or a right click shows who gave it. Custom emoji reach other servers with
  their picture, and an emoji is no longer counted twice.
- Posts: the numbers of likes, boosts, emoji and replies are read from the server of the
  post, in every list and for boosted posts too.
- Conversations on a computer: the page is a column in the middle, as wide as Home, and no
  longer fills the whole window. Photos and videos take at most about half the height of the
  window, in Home too.
- News on a computer: the rows of sources and filters above the articles are gone.
  The panel on the side now has everything: all, to read, saved, folders you can
  open, and mark all as read. A button brings you back to the top, as in the Home.
- News: importing a list of sources (OPML) no longer fails on a phone because the
  app was pausing behind the file picker, accepts lists that are not written
  perfectly, and says how many sources were left out when you reach the limit.
- News: articles of an imported list appear as they arrive, and one site that does
  not answer no longer holds back the others. Feeds that start with an empty line,
  such as the one of Il Post, are read.
- Linux and Windows: the number of unread notifications and chats is shown in red on
  the icon of the taskbar or dock, and on the icon in the system tray.
- Linux: the open window is recognised as the Fedi3 of the menu, so the dock keeps a
  single icon for it.
- Desktop: a notification that arrives while the window is behind others stays unread
  until the window is used again.

## [1.0.3] - 2026-12-31

- Linux, AppImage and packages that carry their own libmpv: fix the app closing at the
  first video or reel on computers where another version of libmpv is installed, such as
  Ubuntu 24.04 and Zorin OS 18. Both were loaded, and one drew the videos of the other.
- Reels on Linux: fix a crash while going through the videos, or leaving them, on
  computers without a working sound system.
- Linux with an NVIDIA card: videos are decoded by the processor, without the video
  decoders of the driver.
- Linux and Windows: closing a video while it is being drawn no longer uses memory
  that was just freed.
- Linux: videos are drawn by the graphics card instead of the processor, and those
  taller than 1080 lines, such as most reels, fill their space again.
- Chat: a message leaves the text field and appears in the chat as soon as it is
  sent, without waiting for the other person's device. Pressing Enter several
  times no longer sends it twice, and text written meanwhile stays separate.
- Chat: a message that could not be sent stays in the chat with buttons to try
  again or discard it.
- Chat: a message sent from one device no longer shows up as unread on the other
  devices of the same account.
- Chats: you now see when somebody is typing, in the chat and in the list of chats. A group says
  who, or that several people are. Before, the notice never left the device.
- Chats: hold one of your messages to see when it was read and, in a group, who has read it and
  who has not yet. As on Telegram, in a group the ticks light up with the first reader.
- Chats: a message no longer counts as read while the chat is hidden behind another section or
  the window is not in use.
- Linux: the graphics card draws the window again. The AppImage, deb, AUR and
  Flatpak packages, and the app itself with an NVIDIA card, could leave the whole
  interface to the processor, which made scrolling and clicks slow. If a driver
  does not work, `FEDI3_SOFTWARE_RENDERING=1` brings the old behaviour back.
- Desktop: a new chat message, a notification or a changed setting no longer
  redraws every post of the timeline.
- Linux: the app describes its interface to screen readers only when one is
  running, which makes every screen lighter.
- Timeline: when the live connection fails, the app waits before trying again
  instead of reloading at every redraw.
- Linux: the AppImage, deb and AUR packages follow the session of the desktop,
  Wayland or X11, instead of always using X11.
- Linux: with an NVIDIA driver that lacks what the new drawing engine needs, the
  app uses the previous one instead of showing a black window.
- Relays: the app no longer says that the relay has not answered for hours when it was the
  device that was off, and the notice leaves as soon as the relay answers.
- Conversations: the earlier posts are now read also from servers that answer only to signed
  requests. When one is missing the page says whether it was deleted or is not public, or
  whether its server is not answering, and then offers to try again.
- Fediverse: activities signed only in the newer way (RFC 9421), as those of Loops, are now
  accepted. Before, the relay queued them and the device refused them for ever.
- Relay: the public posts of someone whose device is offline or does not answer are still
  readable, from the copy that the device published. Before, other servers got an error.
- P2P: devices that do not answer are tried at growing intervals, up to five minutes. Before,
  one app could ask a relay for the same absent device every few seconds.
- Relay behind a CDN: `FEDI3_TRUSTED_PROXIES` and `FEDI3_CLIENT_IP_HEADERS` give the relay the
  real address of a visitor, so its limits no longer stop unrelated servers together.
- Stories: under your own story you see how many people watched it, and a tap or a swipe up
  lists who they are, with a heart for those who liked it. Only you see it.
- Reels: the number of views is shown in the player and in the Media gallery of a profile.
  Views are counted between people who have this version or a later one.
- Android: when a wakeup starts Fedi3 from scratch, it only fetches what the wakeup
  announced. It used to begin as if the app were open, reading every feed again.
- Android: with the app closed, the posts of who is followed are no longer read at
  all: the Home catches up when the app is opened.

## [1.0.2] - 2026-12-30

- News: a source added on another device shows its articles as soon as it
  arrives, without having to pull down the list.
- Reels: the selected item of the bottom bar can be read in the light theme too.
- Posts: custom emoji in the name of the author and in the "Boost by" line are
  drawn instead of their code.
- Settings, Status: the four states are written at the same size, also on narrow
  phones.
- Android: messages and calls now wake the app when it is closed, with no setup. Google
  only wakes the phone and sees no sender or text. **Settings → Security → Background
  notifications → How news arrives** can switch to a UnifiedPush app, which turns Google
  off, or to the direct connection used so far. Phones without Google services and relays
  that are not updated keep the direct connection.
- Calls and messages that arrive with the app closed are read as soon as Fedi3 starts:
  it could wait ten seconds more.
- Relay: wakes Android phones by itself, with a key it creates at the first use. No push
  gateway or account is needed any more, and
  `FEDI3_RELAY_PUSH_VAPID_PUBLIC_KEY` is no longer read.

## [1.0.1] - 2026-12-30

- Phones use less data and battery with the app closed: when a message or a notice
  wakes Fedi3, it fetches only that. It used to read again the latest posts of
  everyone who is followed, each time. The Home catches up when the app is opened.
- Linked devices no longer send each other the whole state of the account every half
  minute while the relay already copies what changes: several megabytes each time.
- Fixed: the list of chats said "No messages" when the last message was a GIF, a
  photo, a video, a voice message or a file without text. It now says what it is,
  and so do the notification and the quote of a reply.
- Fixed: the list of chats draws custom emoji instead of their code, and no longer
  shows the text of a last message that was deleted.
- Fixed: on the computer the News section could stay on a notice about being
  offline, with the sources listed beside it, when the app had opened it before
  the connection was up. It now fills as soon as Fedi3 is online, and the notice
  no longer talks about blocks.

## [1.0.0] - 2026-12-29

- Maintenance for 1.0: the Rust and Flutter libraries are brought up to date
  (Rust 1.100.1, Flutter 3.50.4), the build no longer prints warnings from our
  own code, and the libraries that were withdrawn or no longer maintained
  (`chrono` and the old Kyber one among them) are gone.
- QR codes are read with the current scanner of the same free library; on
  Windows and macOS the in-app browser window has the system title bar.
- Android: the app is built with the Kotlin support of the Android Gradle
  Plugin, as the next Flutter versions require.
- Followers and following: the lists now show everyone, not only the first 20
  people. The same lists used to pick people for a new chat, for friends-only
  posts and in search are complete too (up to 500 people each).
- News: a reader of the feeds of sites, blogs and newspapers (RSS, Atom, JSON
  Feed). A section under the Home on the computer, a tab beside the Home on the
  phone. Articles open inside the app as clean text with their pictures; from one
  you can post on Fedi3, send it in a chat, share or save it. Sources go in folders
  and can be imported from or exported to another reader (OPML).
- News: sources, folders, read and saved articles are the same on all the devices
  of the account. Each device downloads the articles straight from the sites while
  the app is open, so the relay does not learn what is followed or read.
- Fixed: the QR scanner looked only at the middle of the picture, so a code that
  filled the screen or stood to one side was never read, with no sign of why. The
  whole picture is read now.
- QR scanner: pointed at a Fedi3 code meant for another page, the page says which
  code it needs instead of staying silent.
- Sub-pages brought in line with the Home and the settings: followers and
  following, follow requests, new chat, search in chats, network, client
  updates, announcements, emoji palette, GIFs, diagnostics and "Who to follow"
  now use the same groups, rows and empty states, and stay in the reading
  column on a computer instead of stretching across the window.
- Follow requests show the picture and the name of who asks, and when.
- Menus: every entry has an icon, the choice in use is marked, and what cannot
  be undone is in red, in the menus of posts, profiles, chats, lists, scheduled
  posts, communities and the relay administration.
- Fixed: the translation timeout read "# seconds" instead of the number.
- QR pages (invitation, log in with QR, contact verification): when the camera
  cannot be used, the message is in the colours and the language of the app.

### Security
- Post-quantum for 1.0: everything Fedi3 peers exchange among themselves now uses
  hybrid cryptography only. What a relay keeps for an offline device, P2P mailboxes
  and the WebRTC data channel are encrypted with X25519 + ML-KEM-768 instead of
  RSA; chat messages, published keys and network posts carry an ML-DSA-65
  signature next to the RSA one; relays sign to each other with Ed25519 +
  ML-DSA-65. Classic ActivityPub servers see no difference.
- Calls between a few people encrypt audio and video a second time, with a key
  exchanged through the encrypted chat.
- The old chat format (Kyber768 alone) and its unmaintained library are gone.
  Update the relay first and then every device: a device left on 0.20 no longer
  reads new chat messages until it is updated.
- An account with a recovery key from before the post-quantum one is told at
  start to create a new one, in Security.
- Discovery records without a signature, sent by very old clients, are refused.

## [0.20.1] - 2026-12-28

- Highlights: on a network with few posts, the earlier posts of someone who wrote
  several times in a row no longer sink under older posts of other people. A poll,
  a post with limited replies or a quote could look lost after a refresh; they were
  only pushed down. The hours lost for writing again now follow the traffic.
- Fixed: on the computer, the side panel announced a quote of your post as a
  mention.
- Fixed: after a switch of account the profile could stay without posts and without
  the followers row until it was refreshed by hand.
- Accounts: adding, opening or removing an account shows that the app is working,
  and no longer waits three seconds for a background task to stop.
- Notifications: "Follow back" is not offered for who you already follow, and says
  "Request sent" once pressed.
- Fixed: a mention in the middle of a sentence was drawn on a line of its own.
- The recovery key shows digits in colour and capital letters in bold, so `0` and
  `O`, `1`, `l` and `I` are told apart when it is copied by hand.
- The banner about new announcements comes once per announcement, not at every
  start or switch of account.
- Android: the notice of the background service is in Italian on an Italian phone
  from the first start.
- Windows: the page shown when the credentials cannot be read no longer gives
  advice for Linux.
- Translations: the public DeepLX address used by default now asks for a personal
  key and answered with the address of a notice, which was shown as the translation.
  A refusal of the service is told as such, with a button to the translation
  settings, and no service is preset any more.
- Notifications: "Follow back" also goes away when the follow was made from the
  profile or on another device.
- Chat: leaving a group on one device takes it away from the other devices of the
  account. Before, it stayed there without the account among its members and could
  not be left; such a group can now be left.
- Relay: "Known peers" lists the devices connected now or seen in the last seven
  days. A relay tells the others only about the devices connected to it, so two
  relays no longer keep each other's old devices forever, and a device that stays
  connected for weeks is not forgotten.
- Polls: a poll that accepts several answers says so under its options, also to
  who cannot vote and after it has ended.
- Home: the source chosen in the filters ("Following", "Fedi3 network"…) is kept
  after a restart and a switch of account.
- Windows: starting Fedi3 while it is open brings its window forward. Before, a
  second window opened and said that the core was not started.
- A hashtag written with the editor of the app is now a hashtag for everyone: the
  post carries it as a tag, shows up in the tab of who follows it and in the
  trends, and its link leads to the tag instead of nowhere. Posts published
  before this version stay as they are.
- The notification of a quote shows what its author wrote, without the line
  `RE:` and the address of the quoted post.
- Highlights: with few accounts in the feed, posts of days ago took turns with the
  new ones, one per account, so three posts written in a row ended far apart under
  old posts. Keeping the posts of one account apart now brings forward only posts
  at most twelve hours behind.
- Profile pages: the posts read from the server of the profile now carry what the
  device knows about them, as in Home: the replies, the reactions and their counts,
  the post answered or quoted.
- The reply icon shows how many replies a post has; a tap opens the post with its
  replies and the box to write one, a second tap closes it. Up to ten replies are
  shown under the post, the rest in the conversation.
- The quote icon shows how many posts quote a post. A tap on the number of likes,
  boosts or quotes opens under the post who liked or boosted it, or the quoting
  posts; a tap on the icon still likes, boosts or quotes. The lists hold what
  reached this device, and quotes are counted from this version on.
- Login: when a device still holds the data of an old installation with another
  identity for the same username, the login by QR code or recovery key now
  explains it in plain words and offers "Set the old data aside and try again".
  The old data is only renamed (`old.<time>.<name>` next to it), never deleted.
- Fedi3 network: a public post deleted by its author also goes away from the
  devices that had it only from the network, without following the author. The
  deletion travels signed by the author, like the post, and is accepted only for
  posts under the address of that account. Devices not yet updated keep the post.
- Relay: "Known peers", which also feeds "On your relay" in "Who to follow", no
  longer lists the devices of accounts deleted from the relay, even when another
  relay still tells of them.
- Replies: a reply that reached the device with its conversation, without being
  addressed to the account, was counted under the post but missing from the
  replies shown ("1 reply" and nothing inside). It is now listed.

## [0.20.0] - 2026-12-27

- Conversations: a reply in a feed shows the post it answers in a small card, with
  its author and the start of its text, and never just its address. A tap opens
  the conversation.
- Conversations: "Show replies" appears only under the posts that have replies and
  says how many; it shows the first three, oldest first, and a link to the whole
  conversation.
- Conversations: the page of a conversation opens on the post you chose, with the
  posts it answers above it, back to the first one, and the replies below, each
  under the post it answers. A bar says how many replies there are and lets you
  read the replies to the first post from the oldest or from the newest.
- Conversations: when you open one, Fedi3 asks the servers of the conversation for
  the replies that never reached your device, so the page no longer shows only
  what your account was sent. Nothing is asked until you open it.
- Fixed: the post that a reply answers was never shown above it, and opening the
  replies under a post could leave an empty space instead of the replies.
- Posts for friends: choose a list of friends, that only you see, among the people
  who follow you and use Fedi3, and write posts that only they read. The posts are
  end-to-end encrypted like the chat and are never published, so they do not
  appear in searches or on other servers.
- Private communities: a private, encrypted space with a name and members, where
  every member reads and writes posts and answers. The lock at the top of Home
  opens both.
- Home: you can follow a hashtag and make lists of people, and each one gets its own
  tab above the Home. Follow a hashtag from its search results; make a list in
  **Filters → Hashtags and lists** and fill it by name, or from a profile with
  **Add to a list**. A list can hold people you do not follow: their public posts
  appear in the list, not in the Home. Both tabs are in order of time and hold only
  what you chose. The bar appears once you follow something. Hashtags and lists
  reach your other devices once they, and the relay, are on this version.
- Account sync between devices can carry new kinds of data without stopping the
  devices and relays that do not know them yet.
- Accounts: you can keep several accounts in the same app. Settings shows the accounts on the device, with "Add an account" and a tap to switch. One account is open at a time and the others wait apart, each with its own key, tokens and local data, so nothing of one account is ever read by another; notifications and calls arrive for the open account only. The first screen offers the way back to the accounts already on the device.
- Follows: "Import who you follow" (Settings and "Who to follow") reads the CSV file that Mastodon exports, or a pasted list with one address per line, and follows those accounts a few at a time while you keep using the app. It tells apart the accounts followed now, those you already followed and those whose server did not answer, which can be retried. Addresses that are not a public server name are ignored.
- Muted words and hashtags: posts that contain a word, a phrase or a hashtag you muted disappear from your feeds, search and notifications, on all your devices. Nobody is told, your own posts stay, and chat is never filtered. A word hides whole words only (`cat` hides "Cat!" and `#cat`, not "category"). The hashtags of a post can be muted with one tap from its menu, with a way back; the whole list is in Settings, under Moderation.
- "What I missed": after some hours away, Home opens with a card that brings back the posts of people you follow who publish rarely, and the posts that several people you follow boosted. It is chosen from who you follow and how much they publish; what you read, like or search is never used.
- Feed: when several people boost the same post, it appears once, with who boosted it ("Boosted by Anna and 2 others"), instead of once for each of them.
- Search covers the whole Fedi3 network and is much faster. Posts on your device are
  kept in a search index and appear at once; those of the relays follow, merged by
  date. Words are found in any order and inside longer words, also in content
  warnings, picture descriptions and poll choices.
- Search filters: one account, posts with media, links or polls, and a period, from
  the filter button in the search field. They can also be typed: `"exact words"`,
  `-word`, `#hashtag`, `from:name`, `has:media`, `after:2026-01-31`,
  `before:2026-01-31`. **This device only** searches without asking the relay.
- Search: when the relay does not answer, the posts on the device are still shown,
  with a line that says so.
- Relay: search understands several words and the same filters. Relays need this
  version for the filters to find posts that are not on the device.
- Polls: a poll from Mastodon and the servers that follow it now shows its options, how
  many people voted and how long it lasts; until now only the question was shown. You
  can vote from the post, with one answer or several as the poll allows, and see the
  results after voting or when it ends.
- Polls: the editor can add a poll to a new post, with two to six options, a duration
  from five minutes to seven days and, if you want, several answers. Votes reach you
  from any server; the followers receive the totals, never who voted what, and neither
  do you.
- Scheduled posts: **Schedule** in the editor publishes a post, also one with a poll,
  at the day and time you choose. **Scheduled posts**, in the editor and in Settings,
  lists them to change, publish at once or delete. A scheduled post stays on the
  device it was written on and goes out when Fedi3 is running there: if the device is
  off at that time, it goes out as soon as Fedi3 starts again.
- Posts: a new Quote button writes a post that quotes another one. The quoted
  post is shown under your text, in the editor and in the feed, and its author is
  told. Mastodon, Misskey and the servers of their families show it as a quote;
  the others get a link to the quoted post.
- Posts: you choose who can reply to a post (everyone, your followers, only the
  people you mention) and who can quote it (everyone, your followers, nobody),
  per post in the editor and as a default in Settings, Privacy. Fedi3, Mastodon
  and GoToSocial respect the choice. A reply that you did not allow is not shown
  to you, and a quote that you did not allow is neither notified nor approved.
- Posts: the feed shows the post that a post quotes, and says when the author
  limited the replies. A post that cannot be quoted has no Quote button.
- Fixed: the post quoted by a post from Mastodon or Misskey was never shown, and
  its "RE: address" line is no longer repeated in the text.
- Fixed: after a switch of account the Account page could show a network error that
  stayed until the app was restarted. The page was read before the core had started.

### Security
- Search shows only public posts. Until now a search on the device also found the
  posts for followers and the direct ones stored there, and the hashtag list counted
  them. A device also checks every post a relay answers with: one that is not public
  or does not match the search is not shown.

## [0.12.17] - 2026-12-27

- Inbox: replies that a Mastodon server passes on to the followers of the account that was
  replied to are no longer refused. They were signed by that account, not by their writer,
  so the app answered 401 and the relay kept about a hundred of them in its queue for ever.
  The app now reads such a reply again from the server of its writer and shows what that
  server says; nothing in the forwarded copy is believed.
- Relay: a queued message that the device refuses now says why (sender key unavailable,
  signature invalid, or signed by another account) instead of one generic reason.
- Sign-up: "Relay token" and "Internal token" are gone from the first-run screens. The app
  creates both by itself, and an invite-only relay now asks for its invite code in the form.
- Recovery key: one value to keep instead of three. It already contains the relay token, so
  signing in on a new device asks for the username, the relay address and that key. Keys saved
  with an earlier version still work through "I have two separate codes".
- Settings: the internal token moved behind a "for developers" row under Security and is no
  longer repeated under Server and connection.
- Relays: a new "Move to another relay" page moves your account to a different
  relay in a few taps and keeps your followers. Choose a relay from the list, the
  app checks it at once, and if the new relay does not work you stay where you
  are. A relay move is now announced once instead of on every restart.
- Relays: a move is announced to the old relay and to your followers only once the
  new relay really serves your account, so a relay that refuses you can no longer
  leave your old address pointing nowhere.
- Relays: a backup relay keeps your name reserved on a second relay. When your
  relay stops answering, the app tells you and you move there with one confirmed
  tap, keeping account, followers and posts, even if the old relay never comes
  back.
- Networking settings: the field for an address on your own domain (identity
  anchor) is gone from the app. Saving a domain whose files were wrong made the
  account unreachable. The core still supports it when set by hand and can now
  check the published files (`GET /_fedi3/anchor/verify`).
- Fixed: changing relay, or setting an own-domain address, opened an empty
  account with a new key instead of the existing one.
- Followers are now moved when the address really changes (also when the
  own-domain address is set) and not on a relay change that keeps it.

### Security
- The account's private key is no longer a readable file: it is encrypted with a
  key kept in the system credential store (Windows, Linux, macOS) or protected by
  the Android Keystore,
  and existing installs are converted at the first start. To move or save an
  account use the encrypted backup or the device link, since a copy of the data
  folder alone no longer opens it.
- Fedi3 network feed: a public post that arrives from other devices is shown only
  when its author signed it with the key of the account. Until now a device on the
  network could publish a post under the name of somebody else. Posts from clients
  up to 0.12.16, which do not sign, still appear, read from the relay of their
  author a few minutes later instead of at once.

## [0.12.16] - 2026-12-26

- Phones: an app left in the background no longer keeps turning its own engine off and on again. The background service and the open app each managed the one internal engine, and on some phones (where a backgrounded app lingers as "still in view") they fought over it, stopping and restarting it every couple of minutes. Each restart dropped the live connection — so the online status got stuck or flickered — and briefly tore down the paths that incoming calls arrive on, so a call could be missed. The background service now steps aside whenever the app itself is in front, and only takes over the engine once the app is truly in the background.
- Messages that waited in the relay's queue while a device was offline are delivered when it comes back, instead of being refused as "date invalid". These messages are kept encrypted and wrapped more than once; while unwrapping them the app used to forget how long the relay had held them, so it judged the sender's original (by then days-old) signature too old and the relay kept retrying in vain. The app now carries the relay's waited-time through to the final check. It trusts that time only for messages that arrived over the relay's own authenticated connection, never a value a sender could set, and keeps a seven-day limit so an old message cannot be replayed (the app also ignores messages it has already seen). Messages whose signature was already stale before the relay ever received them, older than seven days, or whose signature does not verify, stay in the queue.
- Relay: a message that was queued before the recipient's key was known is encrypted with that key now, on its way out, so it too carries the waited-time instead of looping on a date rejection.
- Relay: the version on the relay's web pages and in nodeinfo now follows the release instead of staying on an older number, and a release check fails the build if the two drift apart.
- Posts: hashtags and web addresses written in a post are now links you can tap, also in posts written in Markdown, and the same hashtags are no longer shown a second time in a row below the text. Bold text written with `**` works even when the closing `**` is on the next line, so the asterisks no longer stay visible.
- Posts: a false hashtag made of digits only, such as `#39` from the apostrophe of a word, is no longer listed, whichever server the post comes from.
- Chat: a custom `:emoji:` is drawn as its picture in a message instead of staying as text between colons. A message now carries the pictures of the emoji it uses, so the person who receives it sees them even for an emoji they have never come across, and two servers that share an emoji name each keep their own picture.
- QR scanning for device pairing, contact verification and invites no longer uses Google's ML Kit. It now runs on the free ZXing engine (zxing-cpp, compiled from source), so the app carries no Google dependency for the camera scanner. Scanning behaves the same.
- Posts: the full post editor is back — the boxed editor with the complete formatting bar at the top, both for writing a new post and for editing one already published, as it was in 0.12.10, keeping the fixes made since.
- Live streams: a comment you post appears once instead of twice, and the stream's information panel shows the right details.
- Relay: the public web pages describe the fediverse software the relay works with and link to the `/admin` panel.
- Desktop: when Fedi3 keeps running in the background, right-clicking its icon near the clock now opens its menu, so you can show the window or quit the app for good. On Windows the menu never appeared and the app could not be closed from there; it worked already on Linux, where the panel opens the menu.
- Chat on computers: deleting a chat, deleting a group or leaving a group no longer turns the whole window black. In the two-pane desktop layout, closing the open conversation now clears the selection and refreshes the list instead of tearing down the shell.

## [0.12.15] - 2026-12-26

- Relay: a web administration panel at `/admin` with analytics, moderation and management — accounts, reports, posts, media, blocks, delivery queues, federation, a moderation log, self-service diagnosis, a live log and runtime settings. It is available in English and Italian, in a light and dark theme, and works on a phone. You sign in with the admin token, which is exchanged for a short-lived cookie that the browser cannot read.
- Relay: a `relayctl` command-line tool for management and debugging, shipped inside the relay image, so `docker compose exec relay relayctl status` and `relayctl doctor` work with the container's own configuration. It never takes the admin token as a command-line argument.
- Follows: accounts on servers that show their profiles only to signed requests, such as some Mastodon servers, can confirm a follow and send posts again. The app asked for their key without a signature, refused what they sent and then blocked them for an hour.
- Fediverse: posts, follows and reactions of GoToSocial, Friendica, Ghost, Hollo, Hackers' Pub, Misskey and Hubzilla that were refused or not shown now arrive. An emoji reaction from Misskey is no longer counted as a plain like.
- Fediverse: profiles and posts of servers that show them only to signed requests, such as mastodon.social and every GoToSocial, open in the app.
- Posts: people written as `@name@server` get the post and a notification, and names, addresses and hashtags are links on every platform. A direct message still goes only to who you chose. An apostrophe no longer adds a false hashtag `#39`.
- Reactions: your emoji reactions show on Misskey and Pleroma, and count as a like on the platforms that have no reactions.
- Communities of Lemmy and PieFed: your replies reach the whole community, and leaving one works.
- Follows: when an account moves to another server, the app follows it there. An account that blocks you or is deleted leaves your lists.
- Videos on Linux: the app stays smooth while a video plays. Each frame of the video stopped the drawing of the whole window until it was due, so scrolling and animations went no faster than the video.
- Videos: the buttons of the player are no longer built again with every frame, and while they are hidden nothing is.
- Reels: a swipe stays smooth, because the next video opens when the page has stopped, and the one you leave no longer jumps back to its beginning before it is out of sight.
- Feed on phones: a video opens when the list has stopped, not while it scrolls.
- P2P service of the relay: it no longer answers the public IPFS network. Unknown nodes used it as their server and filled its memory. Very old Fedi3 clients, which only know the IPFS protocol name, no longer find other devices through it.

## [0.12.14] - 2026-12-24

- Feed: **Fedi3 network** shows the public posts of every Fedi3 account, also those you do not follow. The app reads them from all the relays it knows, instead of keeping only what arrived while it was connected to their devices.
- Feed: **Federated** no longer repeats the posts of Fedi3 accounts, **Mentions of you** keeps the posts that mention you instead of anybody, and a filter that hides most posts goes on looking for older ones by itself.
- Relay: the public posts of who is seldom online no longer leave the index for good when they expire.
- Home and Reels open with **Highlights**: recent posts, the popular ones first. The more posts arrive, the more popularity counts; with few posts the order is almost by time. The rules are the same for everyone and nothing you watch, like or search changes them. **Most recent** is one tap away and stays chosen.
- Posts and reels: **Why am I seeing this**, in their menu, says what moved them up or down.
- Public posts declare how many people reacted, without names, in the same fields as Mastodon.
- Missed calls: a notification says who called and when, and a tap opens the chat. It also comes when this account was in another call, and when the phone was off or without a network, unless another device answered. A call that you refused no longer rings again when you leave the app right after.
- Calls connect faster after the answer. The relay reads the key of who sends a signal once instead of each time, which took seconds and made relays refuse their own requests (`429`); this needs an updated relay. The app sends a refused call signal again at once instead of after two seconds.
- New computer without a webcam: **Log in → Log in with QR** now shows a code on the computer, and the phone where you are signed in scans it from **Settings → Link a new device → Scan the code of a computer**. You can also copy the code on one device and paste it on the other. No keys to type. Update both devices.
- Backup: the file now holds the keys of your account, encrypted with your passphrase, so importing it on another device signs you in. The sign-in page asks for the passphrase and no longer refuses encrypted backups. Backups made with earlier versions have no keys: make a new one.
- Backup on Android: **Save backup file** asks where to put the file, and a backup received by mail or chat can be chosen when importing.
- Linked devices: a phone or computer that you just linked first shows how much of the account is still to be copied and how long it takes, and opens the app when everything is there. What happened before does not ring, does not fill the notifications and is not unread again: chats read on the other device stay read, and stories already watched stay watched.
- Linked devices: a message that you write on one device no longer alerts you on the others.
- Chat: the conversations have the same order on all your devices, by the date of their last message.
- Settings: after you remove the account from a phone, the page to sign in or register opens, instead of an empty screen.
- Lemmy communities: their posts are shown with title, author and picture, once each, instead of cards with only technical addresses. Comments are listed under their post, and votes no longer appear in the feed. The unreadable cards already saved go away by themselves.
- Link previews and posts: titles are no longer cut at the first apostrophe, and codes such as `&nbsp;` or `&#x27;` show as the character they stand for.
- Dark theme on phones: the bar with the system buttons follows the theme of the app, and links have its color instead of a dark purple.
- Android: the Back button returns to the home from the other sections, instead of closing the app.
- Feed: the play button goes away when a video starts by itself, and older posts that arrive late are no longer counted as new.
- Notifications: follows, replies and mentions no longer stay hidden behind the posts of a busy feed. Older ones are looked for by themselves when a page has none for you, and **Load more** no longer stays under an empty list.
- Link previews: an article is no longer shown as a video that never starts because of its subtitles, its web player or the logo of the site: a tap opens it in the browser.
- Feed and profiles: videos of PeerTube, tracks of Funkwhale, threads of Lemmy, events of Mobilizon, articles and polls are shown, with their title and picture. Videos and tracks play in the app.
- Videos: one that cannot be played says so and offers to try again or to open it in the browser, instead of staying on its picture.
- Links to videos: PeerTube videos play in the app, like the YouTube and Vimeo ones that allow it. The others say that they can only be watched on their site and offer to open it.
- Videos: a jump far ahead in some PeerTube videos no longer stops them at the end, on every system.
- Android: videos of PeerTube and of sites such as Sky TG24 no longer skip their first seconds, and the full screen button is no longer cut off.
- Posts: after you edit or delete one, every page shows it, and its card no longer keeps the video of the old link.
- Search: the address of a post, or of its web page, finds that post, also on servers you never met before.
- Profiles: posts no longer show through the name and the followers after you turn the phone.
- Settings: the search ignores accents.
- Profiles: a picture without a small preview is shown in the gallery instead of a gray square.
- Chat: the list of conversations shows changes to a group in your language.
- Write a post: the text takes the whole page, with who can read it under your name and a single bar of tools above the keyboard. Formatting opens only when you ask for it, and photos are larger, with their caption beside them.
- Live: the name and picture of who broadcasts are always in sight, commands are on the side, and two taps on the video send a heart.
- Relays, relay administration, backup, account and server, and audio have the look of the other settings. Tokens and passwords are covered until you ask to see them, and the relay administration asks for its token only once.
- Updates: on Linux and Windows the app installs a new version only if it carries the signature of the project, besides matching its checksum.
- App lock: on Android 13 and later the system keeps no picture of the app in the list of recent apps while a PIN is on.
- TURN: it works on a server behind a home router (`TURN_PRIVATE_IP`), also when the public address changes (`TURN_EXTERNAL_HOST`), and relays only the UDP traffic that calls use.
- Link previews: the app reads only the start of a page and never asks an address of the home network for one.
- P2P mailbox: when a mailbox is full, the oldest message of the sender who fills it is dropped, not the messages of the others.
- Chat: people you neither follow nor ever wrote to can open only a few groups with you until you answer. What is left out shows no notification and is not confirmed as delivered.
- Relay: when the database fails, the details stay in the log and clients get a generic answer. The HTTPS header no longer asks browsers to preload the domain.
- Installers: Flutter and Docker Compose are installed only if they match their published checksum, and the server installer keeps the real SSH port open when it enables a firewall.
- Relay backups can be read only by the user who makes them.
- Self-hosted push: the gateway receives only its own settings instead of the whole `.env`, and the version of ntfy is fixed.
- Calls: the sound starts sooner after the answer. A phone or computer of the other person that is switched off no longer delays the call, and messages reach the other devices without waiting for it.
- Posts: a published post is edited on the same page that writes a new one, with formatting, emoji, preview, captions, and media to add, remove or put in order. The formatting is no longer lost, and a content warning or a file can really be taken away.
- Android with the screen off: calls and messages arrive at once instead of waiting for the next check, and whoever has the app in the background is shown as away more reliably. The first page of a new installation, and of this update, asks for what calls and messages need: notifications, background activity, no battery limits and calls on the locked screen. It can be skipped, and it comes back when Android takes one of them away. **Settings → Security** has the same choices.
- Android: a call can be answered from the locked screen. Only its page is shown there, and the rest of the app still asks to unlock the phone. The PIN or the fingerprint of Fedi3 is not asked for a call either: it lies below the call, and is there again when the call ends or is reduced, also when the app was left open before a long call. The call no longer rings from the start again and again.
- Android: while the app is hidden only its background service watches for calls. Before, both did, and a call could stay silent on the locked phone. Closing and opening the app again is also faster, because the core stops in 3 seconds at most.
- Video messages: recording works on phones again. It ended with "nothing was recorded" or never ended when the keyboard closed as the camera opened, and the camera and microphone stayed on.
- Android: a menu opened while you write no longer opens behind the keyboard.
- Posts: an edit or a deletion made while the app saves something else is no longer lost on this device.
- Calls: an answer given while the phone is still getting its network back is no longer lost.
- Relay access: when the relay refuses the account token of a device, the app says so on every page and explains how to fix it, instead of showing "Online" and a technical error.

## [0.12.13] - 2026-12-23

- Feed: posts, photos and videos use the whole width of the phone, with larger text and like, reply, boost, react and save always in sight. Older posts load by themselves before you get to the end, a refresh leaves the posts on screen, and new ones wait behind a button at the top while you read.
- Feed: tap a photo twice to like it, tap Home again to go back to the top, and drag an open photo down to close it. Media behind a content warning stay hidden until you open the post.
- Stories: they open from the picture of their author and close back into it, also by dragging them down. The time of a photo starts when it can be seen, and the next story is ready before you tap.
- Reels: comments open below the video, which keeps playing above them, or beside it on a computer. Drag the line at the bottom to move in the video. Sound stops when another page is in front, and leaving the section closes the videos.
- Profiles: a full-width cover that closes into a bar with the name while you scroll, a larger picture that opens with a tap, followers and following easy to read, and posts, replies and media side by side: swipe between them. The gallery opens photos and videos in the app instead of the browser, and older posts load by themselves. **Message** opens the chat with a Fedi3 account you follow, and unfollowing asks first.
- Edit profile: the page shows your profile as the others see it while you change it. A tap on the cover or on the picture changes or removes it, and leaving with unsaved changes asks first.
- Chat: messages of the same person stay together, with the day above them and the time inside. Drag a message to answer it, hold it to react with one tap, copy or forward it, and drag a conversation to pin it. Photos are larger, and a button brings you back to the latest message.
- Chat: only the owner and the admins of a group see the button that removes somebody, and a direct chat no longer offers to add people.
- Calls: a video fills the screen and the buttons move away until you touch it. Drag your own picture to the corner you prefer. Without video you see the photo of the person, in a conference the tiles share all the space and whoever speaks is outlined.
- Calls: an incoming call takes the whole screen of the phone, with the photo of the caller and two large buttons.
- Settings: a search field finds any option, the groups are clearer and every page has the same look. Account and server, network, relays and developer tools are together under **Settings → Advanced**.
- Search: before you type you see your recent searches, the hashtags of the moment and who to follow. The choice of where to search is in the field.
- Notifications: grouped by day and by week, with the photo of the post they are about, the new ones highlighted and the filters always in sight. Older ones load by themselves.
- Feed: on phones the video in view plays by itself without sound, one at a time and only on networks without a data limit. **Settings → Appearance & language → Play videos by themselves** turns it off.
- Posts: an edit, a deletion or the withdrawal of a reaction counts only when it comes from its author. A boosted post is always read from its own server.
- Chat: deleting a direct chat removes it from your devices only, and a direct chat always has the same two people. In a group everybody can invite, rename and leave; only the creator deletes the group, and only the creator or an administrator removes people.
- Relay: a notice that an account moved, received from another relay, no longer changes an account with the same name hosted here.
- Direct connections: their setup messages reach only the account they are meant for, count only when they come from the other side, and one account cannot fill the queue of somebody else. Both the app and the relay need the update.
- Messages from other servers: a message is accepted late only when it really waited in a mailbox, and a sender can no longer declare it.
- Relay: search shows a post as its author wrote it, whoever passes it on. What users serve through the relay cannot run scripts or set cookies on its address, a blocked sender gets the same answer as the others, and another relay cannot change what is known about accounts hosted here.
- Relay: `FEDI3_RELAY_TELEMETRY_TOKEN` is sent only to the relays in `FEDI3_RELAY_SEED_RELAYS`. Relays that share the token must list each other there.
- TURN: calls can no longer be used to reach the private network of the server. Update the compose file and restart the TURN service.
- Chat: a message edited while the chat is open shows its new text at once, and the reactions no longer disappear from the other messages when a new one arrives.
- Captions: every photo, video or file attached to a post or a reply can have its own caption. It appears with the media in the feed and in full in the viewer, and reaches the other platforms as the media description (alt text on Mastodon). Descriptions written on other platforms are shown in the same way.
- Fix photos and videos of your own posts being deleted from your device: the automatic cleanup kept only the 50 most recent ones, or 200 MB. Your files are now never deleted, and the space limit applies only to what is kept of other people.
- Fix search in the app: words with accents and emoji found nothing, and searching for an account often showed no one because its posts took all the places. A search in posts now looks only at what they say, no longer at addresses and technical data. For the same reason, the list of who reacted with an emoji was empty.
- Relay: search, synchronization between relays and the profile copy shown while you are offline contain only public and unlisted posts. Anything else stored by earlier versions is removed when the updated relay starts.
- Timelines, stories and reels open faster, above all after weeks of use: the app reads only the posts it shows instead of everything it stored.
- Notifications: scrolling back no longer skips some of them.
- Relay: deleted posts also disappear from relay search and from the other relays, instead of staying up to 30 days.
- Fix empty previews in the timeline, seen above all on computers: a picture that fails to load is asked for again instead of staying empty until you scroll away, pictures with a signed address load at the first attempt, and videos from other servers show their color and are recognized as videos.
- Relay: fix hashtag suggestions, hashtag search on SQLite and the paging of profiles read through another relay. The profile of an offline user shows the newest posts.
- Less data and battery: when nothing changed, the app no longer compares all of your posts every few seconds to keep your devices aligned, and it does not send the relay the same posts again at every check. Both the app and the relay need the update for the second one.
- Relay: `FEDI3_RELAY_SPOOL_DELIVERED_KEEP_DAYS` deletes inbox messages that were already delivered after the given number of days. It is off by default, and messages still waiting are never deleted.
- Relay: the online status of contacts is delivered only to connected apps and no longer stored with the messages. It woke a phone in the background every minute, which connected and disconnected each time, and slowly filled the space reserved for its messages. Stored status is removed when the updated relay starts.
- Posts: editing one of your posts keeps its line breaks, a link written as plain text gets its preview, and a new search no longer shows a post under the name and picture of the author of a previous result.
- Status: with **Online** chosen, you are shown away when the app is in the background or after 5 minutes without doing anything, unless a video or audio is playing, and offline when it is closed. With several devices, busy on any of them wins, then online, then away. Contacts need this version to see it; for phones in the background, update the relay too.
- Privacy: knowing the exact address of a followers-only post, a direct post or a message received from another server is no longer enough to read it. The app now shows it only to its audience, and a deleted post is no longer served to others.
- Messages and posts reach more people when a direct connection is not possible: a copy left in the mailbox of your relay no longer replaces the delivery through the recipient's relay, which may be another one.
- Messages that waited in a mailbox for more than a few minutes are no longer refused, a large mailbox no longer gets stuck, and a phone that starts without a connection finds its mailbox when the connection comes back.
- Devices linked to the same account keep finding each other: announcing one no longer hides the others, and an invalid record published by someone else is ignored.
- In the background, sending directly to a contact works again. The direct connection restarts by itself after an error instead of waiting for the app to be reopened.
- Less data and battery: the profiles of the accounts you follow are no longer downloaded every 30 seconds to look for new posts, and unreachable devices are asked less often.
- Relay: a request that is too large receives 413 instead of disconnecting the recipient's device, again and again at every reconnection.
- Relay: an activity is not lost when the sender closes the connection before the answer, and the sender receives 202 once it is stored for an offline user, so it does not send it again.
- Relay: relays exchange data in parallel, so a slow or unreachable one no longer delays the others, an interrupted exchange resumes without skipping posts, and relays that no longer exist leave the list.
- Chat: group notices, reactions and edits reach members who were offline when they were made, and accounts without a direct connection. Messages keep being tried for a whole day, no longer about 40 minutes, and somebody offline no longer slows down the messages for the others.
- Chat: editing a message with a photo or a file no longer removes it.
- Calls: a call that loses the network comes back by itself, also when the Wi-Fi changes to mobile data. The screen says who is connecting, reconnecting or muted and how good the connection is.
- Calls: keep using the app during a call. The call shrinks to a bar at the top, and a tap opens it again. An audio call becomes a video call, or shares a screen, without calling again.
- Calls: they ring in every chat and section with one prompt, the caller hears the ringing tone, and a call answered on another device stops ringing here. A second call while you are talking does not interrupt the first.
- Android: a call goes on with the screen off or in another app. The screen turns off near the ear, and the notification has a button to hang up.
- Group conferences: they no longer end for everybody when somebody leaves. When the person hosting it goes away another one takes over in about a second, and only people of the group can join or change it.
- Voice messages: they show the shape of the voice and the length, play one after the other at 1x, 1.5x or 2x, and can be paused, heard and thrown away before sending. The microphone is in the place of the send button while the text is empty.
- Video messages: up to a minute with sound, shown as a circle that plays in the chat. They can be recorded on Linux and Windows too. A voice or video message that could not be sent stays in the chat until you send it again or throw it away.
- Privacy: recordings are deleted from the device as soon as they are sent or discarded, and the network addresses exchanged for a call are deleted from the local database after it.

## [0.12.12] - 2026-12-22

- Fix the app closing on Linux and Windows computers without video acceleration when it showed a portrait video recorded with a phone.
- Fix a crash on Android when opening a video after leaving the app and coming back.
- Reels have their own place: they are only in the Reels section, no longer in the stories tray, in the timelines or among the posts of a profile. Stories and boosted stories stay out of the timelines and profiles too.
- Reels and stories: nothing darkens the photo or video any more; text and buttons have a thin shadow instead.
- Fix the window staying black after closing a story or a live with a double click, or just as the story ended.
- Fix the profile page reloading again and again: every post that arrived, whoever wrote it, reloaded it with a spinner. It now updates quietly, at most once a minute, and at once for your own changes.
- Fix two linked devices sending each other the same posts without stopping: reading one of your posts counted as an edit, reached the other device and was read again there. It used data and battery for nothing.
- Photos in the timeline show a colored box with a progress ring until they arrive, instead of an empty space when the server of the author is slow.
- Reels last 24 hours like stories. Afterwards a reel stays only in the Media gallery of its author's profile; stories disappear.
- Privacy: the GPS position and the other private metadata are now removed from every photo and video you send. Before, they stayed in photos that were not worth compressing again, in HEIC and AVIF photos and in videos. Files already published are not changed.
- Android: videos are converted on the phone before they are sent, to H.264 at 720p, so they use less data, start sooner and play on every platform. Long videos that were over the 20 MiB limit now fit. **Quality of the photos and videos you send**, in the settings, keeps 1080p.
- Windows and Linux: videos are converted in the same way before they are sent, with the codecs of the system.
- Photos are sent at up to 2048 px, a fraction of the size of the original and still sharp on every screen. Screenshots and drawings stay lossless. The high quality in the same setting keeps up to 4096 px.
- Android: HEIC and AVIF photos are sent as JPEG, so everyone can see them.
- Photos from wide-gamut cameras keep their colors after compression.
- Large files are no longer interrupted after 15 seconds on slow connections: the time allowed follows the size of the file.
- Chat files compressed before encryption can be opened. This version still sends them as before; a following one will compress documents, once your contacts can read them.

## [0.12.11] - 2026-12-22

- Invitations: a link and a QR code (**Settings > Invite someone**, or the QR button on your profile) bring a friend to a page with the downloads and a button that opens Fedi3. Their new account uses your relay and finds you among the people to follow. Update the relay first: it serves the page (`GET /invite/<user>`).
- Who to follow: after creating an account the app proposes people on the same relay and lists by topic (news from Italy and the world, technology and AI, gaming, privacy, free software and more), chosen one by one. The lists live in [`starter-packs/`](starter-packs/README.md) and change without a new release.
- Creating an account only asks for a username: the fastest relay in the directory is chosen automatically. A closed relay or a name already taken is reported before the account is created.
- Stories: what you have watched stays watched after closing the app and on your other devices, reels in the tray included. When someone adds a story, their ring lights up again and opens from the new one.
- Posts show a two-part badge in the top right corner with the platform of the author's server (Fedi3, Mastodon, Misskey, Sharkey, Pleroma, Pixelfed and others, each with its own color) and the name of the instance. The platform is read once per server from its public NodeInfo and kept on the device for 7 days.
- Photos, videos, voice notes and files sent in chat are end-to-end encrypted: each file has its own key, which travels only inside the message, and the relay stores an opaque file (`/_fedi3/chat/media`). Contacts must update to open them; files sent before stay as they were.
- The app warns when the security key of a contact changes. **Verify security**, in the menu of a direct chat, compares a number or a QR code; messages to a verified contact whose key changed wait until you verify or accept the new one (`/_fedi3/chat/contact_keys`). Verifications are shared between linked devices.
- App lock with a PIN, and with fingerprint or face where available (**Settings > Security**). While it is on, notifications do not show the text of messages.

## [0.12.10] - 2026-12-22

- Notifications: a like, reaction or boost shows the text of your post instead of its address, reactions show the emoji used, and a tap opens the post (tap the avatar for the profile). When the post has been deleted the notification says so.
- One home feed instead of four timelines: Home, Following, Discover and Federated are now sources in the filter button (Everything, Following, Discover, Fedi3 network, Federated), next to the media, reply, boost and mention filters. The filters in use stay in sight above the posts, each with a button that removes it. The desktop column layout, which showed the four timelines side by side, is gone.
- New home bar: create on the left, the name in the middle (tap it to go back to the top), filters and the activity heart on the right. The first section is now called Home.
- The stories tray shows stories and reels together, with larger rings: your own story first with a "+" to add to it, then the lives, then what you have not watched yet. A reel shows its first frame and opens the reels from there; the tray keeps the newest reel of each author for 7 days. Lives start from the create button.
- Hybrid post-quantum encryption (X25519 + ML-KEM-768) for chat, the account state kept by the relay, chat history between devices and P2P requests; HTTPS connections of the core and the relay offer X25519MLKEM768 first. The previous formats stay in use with contacts and devices that are not updated. Update the relay first, then every device ([docs/post_quantum.md](docs/post_quantum.md)).
- New identity recovery key that does not depend on RSA alone. Saved keys keep working until you create the new one in the Security settings, also after changing relay. A device with other chat keys than the rest of the account corrects itself.
- Lossless compression before encryption for chat, account state and P2P requests, with padding that hides the length of messages; gzip for HTTP responses.
- Linked devices receive messages at once: the relay holds the request until something arrives (`GET /_fedi3/chat/spool?wait=`), instead of being asked every 3 seconds. A new device also receives the full chat history from the others over P2P, with edits and deletions.
- Blocked accounts, muted accounts and blocked servers are shared between linked devices.
- Fix chat messages lost when the sender's key could not be fetched at that moment: they are kept and tried again for a week.
- Fix two chat keys created at the first start: tasks that started together could each generate one, and a device linked in that moment could not read the chats.

- Block, mute and report from the menu of every post, profile, reel and direct chat. A block ends both follows and hides the account everywhere; a mute hides posts and alerts and can be undone at once; a report goes to the relay administrators and, for other servers, as an ActivityPub `Flag`. **Settings > Moderation** lists blocked accounts, muted accounts and blocked servers instead of two text boxes (`/_fedi3/blocks`, `/_fedi3/mutes`, `/_fedi3/report`).
- Relay administration: new Reports and Blocks tabs (`/admin/reports`), and readable user and audit details.
- When a live ends, viewers see a full-screen "Live ended" message with a Close button. The broadcaster's core tells them before anything else and repeats a signal that was not delivered.
- Network: the relay tunnel reconnects at once when the app returns to the foreground, no longer drops a healthy connection after a pause or during a long upload, and no longer stops for good after a slow handshake. The relay closes tunnels silent for 200 seconds, so messages wait in the spool instead of going to a dead phone.
- Delivery: up to 8 servers are served side by side, so one slow server no longer holds up the others; temporary failures are retried for about a day and refused deliveries stop earlier.
- WebRTC peer requests run in parallel, keep the addresses that arrive before the answer and fail fast when the connection is lost.
- Fix settings pages that dropped the identity and chat keys of a linked device when saved, and a server page that changed the relay and the TURN servers just by being opened.
- Settings are grouped by account, devices, privacy, appearance and network. Removing the account from a device now asks first and offers the recovery key. The pairing page confirms when the QR code has been scanned.
- Posts show their text at once instead of a spinner that moved the page, and profiles use one readable column on wide windows.
- Lives and calls are in sync between your devices: each device tells the others what it is doing through the encrypted chat spool, so a live appears and disappears everywhere within seconds. The core now removes the announcement when a live ends, also when the app was closed or crashed (after 60 seconds without the app, or at the next start), so an account no longer looks live for hours (`GET`/`POST /_fedi3/devices/activity`).
- Fix lives that opened late or never on a viewer behind a firewall: the viewer's core dropped the broadcaster's network addresses, so only the broadcaster could try to connect. The addresses now travel with the offer, the ones that arrive early are kept, the viewer joins again when the connection fails or takes more than 10 seconds, and the broadcaster sends a keyframe as soon as a viewer connects. The core also stops forwarding media to a viewer whose connection is not ready, which filled the log.
- A call answered, declined or given up by the caller stops ringing on every device of the account, and the home shows when you are in a call on another device.
- Photos and videos published from one device open at once on the others: the core asks the relay first instead of waiting up to 15 seconds for the other device, and also fetches the preview.
- Reels tab: a full-screen vertical feed with snap scrolling, the next reel opened in advance, tap to mute, hold to pause, double tap to like with a heart burst, like/comment/share/mute/more actions, author with a follow button, expandable caption and a progress line. On desktop the reels stand in a 9:16 column and the arrow keys move between them.
- Phone navigation: Home, Search, Reels, Chat, Account. The home bar has a create button (post, story, reel, live) and a heart with the unread count that opens the notifications. The old visual feed button and the compose button over the timeline are gone.
- Stories: video stories last as long as the video, holding pauses the video too, the authors turn like a cube, and other people's stories have a like and a private reply field.
- Lives saved to the story: the core records the broadcast itself (VP8 + Opus into WebM parts of about 30 seconds, up to 30 minutes), on phones and on PC. When the live ends the broadcaster can share it to the story or discard it. Each part carries the comments, reactions and joins of its time, which the story player shows again at the same moment (`POST /_fedi3/live/replay`, `/_fedi3/live/replay/part`, `/_fedi3/live/replay/discard`).
- A reel or a photo posted without a caption shows its media in the timeline instead of "Unsupported item" and the raw address.
- Fix a crash on phones when sharing a live to the story: the hidden player that takes the video poster decoded the WebM parts with the hardware decoder without a surface (SIGSEGV in libmpv); it now decodes in software.
- Fix a crash on phones when going live: the app no longer runs a second video encoder next to the broadcast.
- Fix the dark band that covered most of the live screen; the camera now shows with only a light shade behind the top bar and the chat.
- Your own live shows first in the stories tray, also on your other devices, where you can open it and watch it like any viewer. The tray refreshes every 20 seconds, so a new live appears without reopening the home.
- Story and reel composer opens straight on the camera: tap the shutter for a photo, hold it (or tap in reel mode) to record up to 60 seconds, switch camera with the button or a double tap, flash, gallery, and a Story/Reel switch. The capture is then shown full screen with a caption and one share button.

- Live from the screen: choose **Screen + camera** to stream the PC screen or the phone display with the camera as a bubble the broadcaster drags anywhere and makes round or square (or hides); viewers see the same layout. The SFU forwards a second video slot for the camera and the core relays the layout with the live heartbeat (`POST /_fedi3/live/layout`, `screen` in `/_fedi3/live/start`).
- Fix lives that could not be ended: the "End" button and the back gesture asked for confirmation and then stayed on the live screen, so the broadcast and its announcement never stopped.
- Android 14+: sharing the screen in a live or a call no longer closes the app. The app asks for capture consent, waits until the mediaProjection foreground service runs, and only then starts the capture.
- Bottom sheets (go live, reactions, emoji, filters, chat attachments and others) and the reel caption and buttons stay above the Android navigation bar on edge-to-edge devices.
- Story and reel editor: large preview, Gallery and Record side by side and a single Publish button at the top. Compose no longer repeats the Emoji button, hides the drop zone on phones, shows "Sensitive media" only with attachments and labels the visibility button; the desktop right column no longer duplicates "What's happening".
- The stories and reels screen no longer shows an error when opened.
- Busy mode: while a call, live, story, reel or the story/reel composer is open, chat, update and announcement banners are not shown (sounds still play and unread counters still grow), any banner already on screen is cleared, and an online user is published as busy until the screen closes.
- Chat, update and announcement banners disappear on their own again: a SnackBar with an action button persisted until tapped.
- Live announcements no longer appear in the feed as an unsupported item; they belong to the stories tray.
- Flatpak: allow camera access (`--device=all`) so lives and video calls can capture the webcam.
- Voice notes and videos can seek and play on desktop: the core serves media with HTTP byte ranges (`206 Partial Content`, `Accept-Ranges: bytes`) instead of ignoring the `Range` header.
- Chat read state: a "seen" receipt now marks every earlier message of the thread as seen in the core database, so the read ticks are right on every linked device and after a reopen, including messages from clients that send one receipt per sender. Opening a chat shows the cached ticks at once, and sending receipts no longer delays loading the conversation (the core answers immediately and delivers them in the background).
- A live left running by an app that crashed or was killed no longer blocks the next one: the core replaces a broadcast whose app stopped polling for 20 seconds.

- Fix "Could not decrypt key" on Android: keep secrets in a dedicated flutter_secure_storage namespace, migrate them from the old store, reseal from the app-private cache when the keystore fails, and delete vault entries no longer referenced (each save used to leak one).
- QR pairing packages expire one minute after their first read instead of staying on the relay for ten minutes.
- Readable nested threads: thin thread rails, indentation capped at 3 levels on phones and 6 on desktop, replies loaded level by level in parallel.
- Video posters are taken a tenth into the clip and scaled to 960 px JPEG by the core and relay.
- Feed media keep their real proportions (4:5 to 1.91:1), show the blurhash colour while loading and use alt text; images are no longer decoded twice.
- Chat read receipts are cumulative (one per sender), and older messages load when scrolling to the top.
- Live broadcasts: "Go live" from the stories tray, followers-only by default, up to 20 viewers per live. The broadcaster's core forwards its camera to every viewer through the SFU in broadcast mode (viewers receive only and a new viewer renegotiates nobody). Live chat and reactions travel encrypted in the chat envelope, the chat floats over the video and fades, reactions drift up the side, the viewer count lists who is watching, and the stats button shows codec, resolution, bitrate, loss, round trip and route. Lives of followed accounts appear first in the tray with a red ring; the announcement is removed when the live ends and expires on its own after four hours.
- Network stats panel on every video player and in calls.
- Stories tray on top of Home with a full-screen story player; immersive reels with a like/discussion/link rail; like and boost counts beside their buttons.
- Cut idle CPU of the core on phones from about a quarter of a core to under 5% (measured on a Xiaomi 2201123G, app idle on the timeline): reuse pooled SQLite connections instead of reopening the database (and re-reading its schema) for every query, cache sealed account-state envelopes so a linked device pulling the account page no longer triggers one RSA-2048 signature per record every five seconds, pull the full account state from a linked device at most every 30 seconds (chat still replicates on the fast cadence), cache the derived account public key, and query the public IPFS DHT on a slower cadence (no Kademlia auto-bootstrap on top of the five-minute tick; bootstrap every 30 min, provider announcement hourly, provider lookup every 15 min unless the mesh has fewer than four peers).
- Flatpak: build libmpv without Lua. LuaJIT crashed the Flutter process with SIGSEGV as soon as a video player was created; media_kit does not use mpv scripts.

- Add remote access to the core client API: scoped (`read`/`write`), optionally expiring client tokens (`Authorization: Bearer f3c_…`) stored as hashes, with owner revocation and rotation, self-logout, an internal-only management API, a route allowlist that keeps identity export and token management internal, a plain-HTTP transport guard and an exact-origin CORS allowlist that never exposes `X-Fedi3-Internal`. See `docs/remote_access.md`.
- Complete the OpenAPI specification (1.1.0): document every core and relay route, add the `clientToken` scheme and `x-fedi3-client-scope` markers, fix invalid path parameters so the document validates as OpenAPI 3.1, and check the markers against the core allowlist in CI.
- Redesign the app interface: bundle the Inter typeface, refine the Aurora palette and unify buttons, tabs, menus, dialogs, sheets, tooltips and snackbars in the theme; replace the desktop rail with a labelled sidebar (compact icon rail below 1280 px) with a primary "Write a post" button, unread counters and presence/core status; use outlined/filled navigation icons with badges on mobile; make posts easier to read (`@user@host` handles, hashtags as inline links, spaced action bar, coloured like/boost states); align timeline tabs with the post column; move "Post" to the composer app bar; rebuild the welcome screen around two clear choices; fix presence pills and recorder dialogs in the light theme.

## [0.12.9] - 2026-12-21

- Add mobile-only photo/video stories and video reels, browsable on desktop and mobile through a dedicated feed and viewer.
- Deliver visual posts as compatible ActivityPub Notes using existing P2P, relay and media paths; distinguish them with `fedi3MediaKind`.
- Set story expiry in the core at publication, enforce the desktop publication restriction in Rust, preserve the expiry through caption edits, and hide expired stories from core feeds, object reads and relay cached outboxes/search.
- Add separate cursor-paginated visual timeline endpoints and prevent equal-timestamp posts from being skipped.
- Preserve visual metadata in relay replication; existing clients can still display compatible Notes.

## [0.12.8] - 2026-12-21

- Refresh cached TURN credentials before expiry and when account credentials change.
- Handle video poster decoder failures without leaving an unhandled timeout; validate uploaded posters as actual decodable images before replacing previews.

- Pass the coturn settings (realm, external IP, port range, static user/password) into the TURN container environment: the shell entrypoint reads them at runtime, so compose substitution alone left coturn without a realm and the profile restart-looped.
- Seed the private DHT from known Fedi3 peers persisted in earlier sessions, run the local Kademlia node in server mode, store discovery records locally and republish the self record after the first successful bootstrap.
- Sign P2P discovery records (`/fedi3/peer/<peer_id>` and `/fedi3/did/<did>`) with the account RSA key, add a ten-minute expiry and verify signature, identity and freshness on lookup; v1 unsigned records remain accepted as legacy.
- Issue time-limited TURN credentials per account instead of sharing one static username/credential: the relay signs `<expiry>:<user>` with HMAC-SHA1 when `FEDI3_RELAY_TURN_SECRET` is set, the TTL is bounded (60..86400 s), the endpoint is rate limited, and the legacy static pair still works when the secret is absent. The coturn compose profile switches to `--use-auth-secret` automatically when `TURN_SECRET` is provided. Verified in production: the pool returns `<expiry>:<user>`, a real PC↔Android call relays through TURN with those credentials, and an expired credential is rejected.
- Fix coturn refusing relayed peers that live on the relay's own public IP: the compose profiles now publish `TURN_EXTERNAL_IP` as a public/private mapping, so two allocations on the same TURN can exchange media instead of failing every ICE check.
- Retry the TURN pool request on transient relay failures (up to three attempts on network errors, 429 and 5xx) and reuse a valid pool for five minutes, so one flaky response no longer leaves a call with STUN only.
- Drive call signalling from the core SSE stream instead of a 400 ms heartbeat: missed events are covered by a 2 s safety-net poll while ringing and 5 s once media is connected, cutting wake-ups without changing the wire protocol.
- Enable screen sharing in Android calls: the mediaProjection foreground service is armed before `getDisplayMedia`, platform detection follows the Flutter target, and the service is stopped when the call ends or the screen is disposed so no stale "Sharing your screen" notification remains. Verified end-to-end on a Xiaomi 2201123G (Android 12/HyperOS) with the remote peer rendering the shared screen.
- Fix the Android screen-share crash on Android 14+/HyperOS: `startForeground` with the mediaProjection type threw `SecurityException` because the service was armed before the consent dialog. The service now starts as `dataSync` until the projection app-op exists, retries `mediaProjection` afterwards, without depending on the privileged `CAPTURE_VIDEO_OUTPUT` permission.
- Publish TURN ICE servers with the origin IP when the relay hostname is proxied by Cloudflare (UDP 3478 is not forwarded), and document the `FEDI3_RELAY_TURN_URLS` override: without it clients resolved the proxy address, so STUN worked while every TURN allocation failed.
- Fix the crash when publishing a post with an image attachment: the blurhash preview encoder was given RGB bytes while it requires RGBA, so it read past the buffer and panicked on every image larger than two pixels.
- Add a shared media codec/compression pipeline for every media kind: images are re-encoded losslessly or at visually-lossless quality (WebP lossless for PNG/GIF/static WebP, JPEG quality 92 for photos, EXIF stripping, 4096 px cap), every image gets a blurhash and a 960 px preview served with `?thumb=1`; audio/video keep their efficient codec byte-for-byte, audio notes are captured as mono 48 kHz 96 kbps AAC-LC and video notes at 720p30.
- Add a call media policy: Opus 48 kHz mono with in-band FEC and 32/24 kbps caps, 720p30 at 1.5 Mbps for 1:1 video, downscaled 500 kbps per peer in group calls, and resolution-priority screen sharing at 15 fps/2.5 Mbps.
- Add video posters: the client extracts the first frame with media_kit and uploads it through `POST /users/{username}/media/{id}/poster`; the core and relay store it as the derived preview, feed/chat tiles show it instead of a black rectangle, and the player overlays it until the first decoded frame. A missing preview now answers `404` instead of streaming the full video.
- Play web videos inside Fedi3 with the project player: link previews reverse-scrape YouTube (InnerTube `ANDROID_VR`, muxed H.264/AAC), Vimeo player config, `og:video`/`<video>`/JSON-LD sources and direct MP4/WebM/HLS URLs, with poster/title and a browser fallback when no stream is exposed.
- Fix the screen-share renegotiation error (`the order of m-lines in subsequent offer doesn't match`): every call now reserves its audio and video transceivers before the first offer and swaps the shared screen in with `replaceTrack` on a stable sender, so a share never appends an m-line to a live session; incoming tracks without msid are attached to a synthetic stream so the remote renders them. Verified with a real PC→Android video call: the share starts with no SDP error and the peer receives the screen track.
- Cut idle desktop CPU from roughly 29 % of a core to under 1 %: the selected rail button ran its particle animation forever, which kept the shell painting every frame on a static timeline. The field now plays three cycles when a section is selected and settles; the brand mark and status dot were already bounded.
- Stop the chat thread from repainting itself: the message poll moved from 5 s to 15 s, a poll that returns the same message snapshot no longer calls `setState`, reactions are fetched only for newly arrived messages, and the seen markers are throttled to one write per minute.
- Log frame timings above 120 ms (build, raster, total span) so a platform-thread stall can be told apart from a rendering problem on desktop.
- Add a desktop tray: closing the window moves Fedi3 into the system tray instead of quitting, so the core, the relay tunnel and an ongoing call keep running; the tray icon restores the window and its menu offers "Apri Fedi3"/"Chiudi Fedi3", with the quit path stopping the core first. The tray is created after the first frame and the window is minimised on Linux instead of hidden, because unmapping the GTK window on Wayland leaves the engine without a surface (black window on restore). Verified on KDE Plasma: close → tray, restore → UI intact, quit → process exits and port 8788 is released.
- Count chat and call envelope deliveries by route (`chat.direct_total`, `chat.relay_total`, `chat.queued_total` in `/_fedi3/net/metrics` and `fedi3_core_chat_*_total` in the Prometheus endpoint) so the relay-free share is measurable instead of estimated. Verified with the HTTP relay container stopped: a PC→Android call on the same LAN rings and connects with `chat.direct_total` rising while `chat.relay_total` stays flat; with the phone on mobile data and no direct libp2p path the invite is queued and the call does not ring, which documents the remaining relay dependency.
- Document the Linux/Wayland screen-sharing defect: `getDisplayMedia` returns black frames (cursor only) for both full-screen and window sources on KDE Plasma with Mesa/zink, while Spectacle captures the same screen through the same portal correctly, so the fault sits in the libwebrtc PipeWire capturer of `flutter_webrtc` 1.6.3. The stream is still sent; the limitation is recorded in the media codec docs instead of being reported as an app bug.
- Complete the two-device conference: the host now receives the guest's media through a poll-visible renegotiation offer, tiles are labelled with the participant actor, screen sharing replaces the camera on the conference sender, a failed camera switch is no longer reported for a successful switch, and a guest leaves the call when the host ends the room.
- Fix the conference client crashes found on Android: ICE candidates are now read and written with the camelCase keys of `RTCIceCandidateInit` (`sdpMid`, `sdpMLineIndex`), candidates without an m-line index are skipped, and the core normalizes both spellings before deserializing; conference mode is decided by the caller only, so a mesh group call is no longer promoted by the callee's flag.
- Scale the conference test to six participants and add host election: the SFU forwards 1500 packets (1.43 MiB) to five receivers in 920 ms with 100 % delivery and 0.43 s of CPU, hosts announce a `conference_host` heartbeat to connected participants only, and a guest that has not heard from the host for 15 s promotes the lowest remaining participant (generation bump, new SFU, self offer) while the app drops the dead connection and applies the new offer.
- Add the Flutter side of the conference: a "Scalable conferences (SFU)" setting sends `p2p.conference_enable` to the core, `CoreApi` exposes the conference endpoints, the call screen runs a host or guest conference (core offer/answer/ICE, roster, per-participant tiles from the forwarded track names) with the "Media routed by the host · not end-to-end encrypted" badge, and the thread screen offers the `conference_start` invite. Verified on the PC with a real group call: the core reports the host role, the Flutter/libwebrtc client reaches `connected` against the Rust SFU, the badge and roster render, and the call ends cleanly. The Android client still needs a rebuild to join.
- Add the conference signalling and host state machine (`crates/fedi3_core/src/conference.rs`): `conference_*` actions travel in the existing signed chat envelope, the local account either hosts the SFU (offers media, renegotiates on join, forwards candidates) or joins as a guest (relays its client's answer and candidates, exposes the host offer to the app), self-sync copies are ignored and the feature is gated by `p2p.conference_enable` (default off). The app drives it through `/_fedi3/conference/*` (internal token). Verified with a loopback test: host start, guest join through real signals, offer/answer/ICE through the state machine and 20 video packets forwarded to the guest.
- Add the SFU-lite forwarding core for group conferences (`crates/fedi3_core/src/sfu.rs`): one peer connection per participant, inbound RTP copied to the others through `TrackLocalStaticRTP` with per-leg SSRC/payload-type re-tagging (VP8/Opus only), periodic PLI for late joiners and renegotiation offers when someone joins, so the host never decodes or re-encodes media. Verified with loopback conferences: 3 participants forwarding a stream to both peers and 5 participants forwarding 1200 packets / 1.14 MiB with exactly one copy per receiver and 0.36 s of process CPU.
- Replace the platform video controls with an owned overlay: play/pause, seek, volume/mute, video-track (resolution) selection, fit mode and full-screen/minimise. Taps on the video surface are absorbed so pausing no longer opens the post thread; the first tap reveals the controls, they stay visible while paused, and a player pauses when it scrolls out of view.

## [0.12.7] - 2026-12-20

- Update JSON, URL, Noise and Ed25519 dependencies to address advisories published after 0.12.6; preserve existing signing-key encoding and account identity.

## [0.12.6] - 2026-11-16

- Populate Discover from both cached public P2P and federated posts, deduplicating before stable pagination and excluding private inbox/outbox history.

- Restore same-account attachments uploaded from another device when their local media metadata is missing; persist the downloaded MIME type, size and filename for subsequent offline reads.
- Restrict missing-metadata recovery to local clients in hybrid mode, avoiding relay forwarding loops and preserving P2P-only policy.

## [0.12.5] - 2026-11-16

- Recover profile posts, replies and media from the complete persisted history; paginate public posts before filtering out relationship activities.
- Exclude accepted and pending follows from suggestions and refresh discovery suggestions while the app remains open.
- Show available combined search results while the relay index is catching up, avoiding the interactive search coverage 503.
- Preserve media cache filenames across uploads/restores and atomically replace desktop core libraries during rebuilds.
- Add TLS WebSocket P2P circuits on HTTPS/443 for networks filtering raw libp2p ports; preserve TLS hostname verification and prefer the secure route advertised by infrastructure.
- Initialise the Android application context before either native Flutter runtime starts, keeping system DNS available to P2P.


## [0.12.4] - 2026-11-16

- Keep voice-note play available after loading failures, retry preparation and preserve the source for replay.
- Play received video notes with sound and open the selected attachment in fullscreen.
- Accept legacy attachment MIME fields and use canonical metadata when forwarding.
- Add media attachments and media-only replies to timeline and activity reply editors; preserve failed drafts and reuse successful uploads.
- Correct relay social/language metadata, public-site setup instructions, localization and privacy information, including the lack of end-to-end encryption for media attachment files.

- Redesign the relay landing page: the first screen names the product and shows the client at full size, every section fills one screen, screenshots carry no captions, links and buttons answer the pointer, the closing screen pairs the download action with a relay-mesh diagram, and stylesheet/script URLs carry a content hash so a relay upgrade busts caches without a version bump.
- Rebuild the landing page on the layout kit's contract: one fixed navigation bar on the page's container, the hero as a single text column and product visual on the first screen, every section and the closing footer exactly one screen with its heading first, the install steps beside a real Settings → Networking mock, FAQ answers open from the start, and a full-screen phone menu drawn with CSS only. The bar now marks the section in view, and the raw JSON link has a visible focus ring and a 44px target.
- Serve the landing HTML with `Cache-Control: public, max-age=0, must-revalidate`: the page embeds the user count and points at content-hashed assets, so a cached copy would keep the previous stylesheet after an upgrade.
## [0.12.3] - 2026-11-15

- Serve a bilingual public landing page from the relay binary (`/` in English, `/it` in Italian, `/en` redirect) with embedded stylesheet, banner, favicon and screenshots, so links shared in the fediverse no longer end on a 404. User subdomains keep forwarding their root to the local core in base-domain mode.
- Report `software.name = fedi3`, the release version and repository metadata in relay `nodeinfo/2.0`, so FediDB, fediverse.observer and other directories can classify the relay as Fedi3 instead of an unknown product.
- Align the Rust crate versions with the release version published by the client.
- Turn the relay landing page into a live view: an animated mesh of reachable and offline relays, connected peers and users, and real relay/federation traffic counters polled from the new public aggregate endpoint `/_fedi3/relay/live`. The animation pauses when hidden or off-screen and respects `prefers-reduced-motion`.
- Add the English and Italian promotion launch kit (`docs/promotion.md`, `docs/it/promotion.md`) with directory submissions, fediverse presence rules, ready-to-post texts and a first-month checklist.

## [0.12.2] - 2026-11-15

- Align project notices, contributor policies and Rust package metadata with the maintainer-selected AGPL-3.0-only license.

- Prevent the Android plaintext background credential cache from being created or used on desktop; remove legacy desktop caches only after successful keyring access.
- Preserve custom relay ports during quick login; keep startup, onboarding, settings and primary actions usable with large text on narrow screens and constrain desktop forms to the shared content width.
- Pass optional push hostnames to Caddy through Compose, document reproducible release gates in Italian/English and check documentation links in CI.

- Clarify QR export versus camera login, stop the pairing spinner on failure, explain rejected account credentials and retry without history only for payload rejection.

- Replicate only personal social notifications between paired devices, including existing history, without copying unrelated timeline activity.
- Persist device-local notification alert claims so startup, concurrent UI/background consumers, retries and replay cannot display the same alert twice. Historical imports restore the notification feed silently.
- Wake background Android sync when encrypted personal notifications change even without chat messages; acknowledge the wake cursor only after synchronization succeeds.
- Recover stale native core handles after Android UI/background engine handoff so notification wakes actually restart the local core.
- Retain all authenticated device tunnels and route to a surviving device when the most recent client goes idle; credential revocation closes every account tunnel.
- Negotiate notification replication with relay and peer endpoints so older clients can continue syncing supported account records.

## [0.12.1] - 2026-11-14

- Keep notification row identities stable when new events arrive; ignore stale profile lookups.
- Show only reactions/boosts to owned posts, addressed follows and explicit mentions/replies as personal notifications. Background activity notifications use the same classification.
- Repair recursively escaped profile markup, preserve line breaks and make profile URLs clickable. Profile synchronization no longer adds escaping on restart.
- Scope presence by full actor URL and hide unknown presence, so equal usernames across instances cannot share an online badge.
- Track relay liveness per authenticated device connection with heartbeat expiry, including multiple paired devices and reset phones.
- Commit outgoing chat and delivery intents atomically, acknowledge within a bounded local deadline, and retain request IDs on retries to prevent duplicate messages.

## [0.12.0] - 2026-11-14

- Bind accounts to the complete actor URL and existing RSA identity. Separate
  same-name accounts on different relays without replacing legacy data.
- Replicate encrypted profile fields, followers, following, owned posts and
  durable offline deletions between paired devices, through relay or peers.
- Require proof of the pinned account key before replacing a relay tunnel.
- Group peer devices by account and refresh replicated profiles in the UI.
- Preserve own posts during cache cleanup, isolate mobile push installations,
  and harden encrypted identity recovery and chat delivery handling.
- Prepare distribution recipes and packages for Arch/AUR, Debian/Ubuntu,
  Flatpak and F-Droid. F-Droid inclusion remains subject to native dependency
  source-build review; the F-Droid variant uses manual pairing without ML Kit.

## [0.11.11] - 2026-11-12

### Android client

- Add a push-only foreground service: while backgrounded it polls the relay
  chat spool over authenticated HTTPS every 15 seconds and starts the local core
  only when new items exist; the core stops after 30 seconds of quiet, calls
  keep it alive through a heartbeat marker, and a boot/adoption probe stops an
  orphan core left by a previous engine. Idle CPU is about 0.1-1 % of a core on
  a Xiaomi 2201123G (Android 15) with the core stopped.
- Add a process-wide core power profile (foreground/background/doze) and
  stretch network cadences instead of polling at foreground rates; suspend the
  P2P swarm while backgrounded when a relay tunnel can carry delivery, cap
  libp2p connections, skip IPv6 dials without a route and disable mDNS on
  mobile.
- Slow UI timers and stop tickers on hidden pages.

### Multi-device sync and QR login

- Relay identity blobs, QR pair sessions, chat spool and endpoints; core
  identity export, chat snapshot and spool polling.
- Invert the QR login direction: the already logged-in client exports its
  identity package (keys, account configuration, profile, moderation settings
  and chat snapshot), seals it with a short-lived code and shows the QR; the new
  device scans it from the login screen, imports the identity and snapshot and
  starts the core with the transferred configuration.
- Import chat snapshots in one transaction, drop pooled keep-alive sockets when
  the core stops, restart a core left with a stale configuration and allow
  large snapshots through the client timeout.

### Media

- Voice and video notes load and play on both sides: read the camelCase
  `mediaType`, fall back to the file name or URL extension, show a play control
  on the recipient bubble and keep the inline video player with its overlay; the
  video recorder now enables the audio track.

### Build and tooling

- Migrate the Flutter client to `material_ui`/`cupertino_ui` and Flutter 3.50,
  and cancel the SSE reconnect timer when the subscription is cancelled.
- Android: Gradle 9.5.0, AGP 9.3.1, Kotlin 2.4.20 and `desktop_drop` 0.8.4.
- Add the optional self-hosted push gateway (Web Push and ntfy) with per-relay
  configuration.
- CI: format checks, compose/OpenAPI contracts, `libmpv` for the media tests.

### Client

- Bump the client to 0.11.11 (build 4015).

## [0.11.10] - 2026-11-09

### Relay

- Raise the per-peer reservation budget to 8 (configurable up to 128) and
  replace the libp2p reservation limiter with token buckets that refill over
  time, so a reconnecting client is no longer rejected in a loop.

### Core and P2P

- Ask for a single reservation per relay peer: the reservation response already
  carries both TCP and QUIC addresses, so listening on both duplicated the
  request and exhausted the relay budget.
- Retry a closed reservation with exponential backoff (5 seconds up to 2
  minutes) and re-discover the relay P2P infrastructure periodically, so a
  phone that starts before its network is ready becomes reachable without an
  app restart.
- Keep P2P running on Android when the system DNS resolver panics because the
  NDK context is not initialised, falling back to IP multiaddresses; tolerate
  mDNS and listen failures instead of aborting the whole stack.
- Mirror core tracing output to Android logcat under the `fedi3-core` tag and
  report panics through tracing.

### Client

- Bump the client to 0.11.10 (build 2013).

## [0.11.9] - 2026-11-09

### Linux client

- Filter only the benign ATK critical about the missing plug ID in the Linux
  runner, so the startup log is clean while other accessibility diagnostics stay
  visible.
- Upgrade the SQLite binding used by the client.

## [0.11.8] - 2026-11-09

### Client

- Keep the navigation rail particle field and the brand mark animating
  continuously instead of stopping after a few turns; Flutter still mutes
  tickers while the app is not visible, so background battery use is unchanged.

## [0.11.7] - 2026-11-09

### Client and Android

- Remove the duplicate file picker and MFM cheatsheet actions from the
  composer on Android and desktop; the attachment action remains in the media
  area and toolbar.
- Keep the presence selector on one row on narrow phones.
- Android uses a single task and the keep-alive notification reuses it, so the
  recent-apps screen no longer shows a second offline Fedi3 session.
- Start the keep-alive foreground service in time during `onPause`, before the
  Android `startForeground` window can expire.

### Federation and relay

- Reserve a circuit on the relay P2P infrastructure and publish the relayed
  address in the actor document, so peers behind NAT can be dialled directly.
- Normalize migrated outbox activities to the current actor in the core and in
  the relay proxy, so classic instances see the right author.
- Poll public posts from accounts with a pending follow request into the
  federated timeline, and keep profile pages limited to the posts authored by
  that account.

## [0.11.6] - 2026-11-09

### Android

- Start the keep-alive foreground service from `onCreate` and while the app is
  still in the foreground, fixing slow Flutter engine teardown on Android 14+.

## [0.11.5] - 2026-11-09

### Client

- Render profile banners behind the avatar in the profile header, using the
  default gradient only when the account has no banner.
- Keep migrated accounts consistent: the outbox rewrites old activity
  authorship to the current actor and profiles merge only the posts authored by
  that account.

## [0.11.4] - 2026-11-09

### Client

- Adopt the neon retro F over an orbital globe as the Fedi3 mark on the welcome
  screen and in the shell, and as the launcher icon for desktop, Android, iOS,
  macOS and Windows (with an adaptive icon and monochrome notification icon on
  Android).

## [0.11.3] - 2026-11-09

### Client and calls

- Use Discord message, mention and call-ring tones for notification and call
  sounds.
- Keep the microphone and the PC system audio as separate tracks while sharing
  the screen, and show camera frames with their native aspect ratio.
- Add desktop **Settings > Audio** to choose and test the microphone and output
  used by calls.

## [0.11.2] - 2026-11-09

### Android and iOS

- Add a front/back camera switch to mobile video calls.

## [0.11.1] - 2026-11-08

### Android calls, notifications and chat

- Keep the bundled notification sounds in release APKs. Resource shrinking
  removed `res/raw`, so Android rejected every notification with
  `invalid_sound` and calls/messages never surfaced while the app was closed.
- Stop registering plugins twice in the keep-alive engine; the duplicate
  registration broke `flutter_secure_storage` and left the headless engine
  without a configuration. The engine now falls back to an app-private config
  cache when the Keystore is unavailable.
- Ring incoming calls reliably: poll every 3 s, retry invite/accept signals
  while connecting, and clear stale errors when a retry succeeds.
- Retry queued chat and call envelopes every 5 s with a one-minute backoff cap
  instead of waiting 20 s per attempt.
- Keep the chat composer and call controls above the Android navigation bar
  and system gestures.
- Avoid duplicate default Hero tags when pages with floating action buttons stay
  mounted in the shell.
- Remove the screen-share control from Android calls; audio/video calls no longer
  start the MediaProjection foreground service. Desktop calls keep screen sharing.
- Incoming-call prompts expire after 60 s and close when the caller hangs up, so
  an unanswered call no longer leaves a stale dialog on the callee.

## [0.11.0] - 2026-11-08

### Linux and Android client

- Combine the Android client work with all 0.10.1 AppImage runtime fixes.
- Android foreground notifications use a headless Flutter engine, separate sounds
  for activity/chat/calls, deduplication and Android 15-compatible service types.
- Improve phone navigation, profile/settings layout, media labels and backup sharing.
- Fix first-call crashes, background ringing, screen-sharing service startup and
  microphone cleanup when calls end.
- Deliver chat through relay HTTP when P2P is unavailable and retry offline peers;
  announce groups to new members and support edit/delete status.
- Send attachment-only messages, play audio/video inline, show video posters,
  reject empty recordings and allow realistic media-upload sizes.
- Backfill followed Fedi3 peers into the home timeline; display update notes as Markdown.
- Build Android APKs with freshly compiled Rust cores for ARM64 phones and x86_64
  emulators; constrain Flutter packaging to those supported ABIs.
- Android packages use the existing local debug signing key because no dedicated
  release key is configured. They are sideload builds, not Play Store packages.

## [0.10.1] - 2026-11-08

### Linux AppImage startup

- Fixed Linux AppImage startup on newer desktops: bundled Ubuntu 22.04
  `libmount`/`libsystemd` and PCRE2 libraries could shadow the host GLib's required
  ABI. Host GLib dependencies now remain on the host, including files already
  present in the Flutter bundle.
- Use the host Fontconfig, font libraries and configuration together, avoiding
  invalid-font-configuration errors on newer distributions.
- Keep Xlib/XCB on the host with its Mesa drivers; old bundled Xlib could prevent
  EGL context creation on Ubuntu 24.04 even after the GLib conflict was fixed.
- Added an actual versioned-library regression reproducing `MOUNT_2_40` and
  required GUI startup tests of the packaged AppImage on Ubuntu 22.04 and 24.04.
  Publication now requires a visible first Flutter frame on both systems.
- Profile databases, keyring credentials and cryptographic formats are unchanged.

## [0.10.0] - 2026-11-08

### Client updates and compatible security fixes

Published for Linux x86_64 and Windows x64 with verified package checksums.

- Added stable-release checks, update notifications, verified SHA256 downloads,
  atomic Linux x86_64 AppImage replacement with a previous-image backup, and a
  guided Windows x64 ZIP update path. Existing clients need a manual first upgrade.
- Added Linux/Windows draft-release packaging, exact-package checksums and a tag
  version contract; the RustSec audit remains mandatory on release tags.
- Replaced RustCrypto RSA with AWS-LC and upgraded the Rust WebRTC transport to
  0.21.1 with AWS-LC. Existing PKCS#8/SPKI keys, DIDs, RSA signatures, OAEP/AES-GCM
  envelopes, chat keys, signaling JSON and v1 data-channel frames stay compatible.
- Added old/new RSA interoperability, complete legacy encrypted-message fixtures,
  unchanged-profile/DID checks and WebRTC 0.12 interoperability in both SDP roles.
  The old test oracle is isolated from the release dependency graph.
- Removed the two remaining dependency vulnerabilities: the release workspace
  audit reports zero findings, no ignored advisories and five maintenance notices.
- Fixed corrupt/truncated diagnostic log reads, serialized writes and bounded log
  rotation. Clarified that client diagnostics are local and exported manually;
  no automatic GitHub telemetry transport was present.
- Fixed relay directory fallback, authentication error guidance, submillisecond
  RTT reporting and release-script failures; synchronized the Palermo relay entry.
- Verification: 304 standard Rust tests, 184 Flutter tests, strict Clippy/analyzer,
  Linux core/relay/client release builds and Android ARM64 core compilation check.
  GitHub CI, legacy interoperability checks and native Linux/Windows release builds passed.
  Apple/mobile packages remain outside this release pipeline.
- Updated English/Italian update guides, security documentation and verification
  reports. See [compatibility verification](docs/audit/crypto_compatibility_2026-11-08.md).

### Hardening — 2026-11-07

Security:
- Relay inbox binds the declared sender to the verified actor; forged `actor` and `object.id` are rejected.
- Outbound federation fetches re-validate every redirect, strip authorization/signature headers on cross-origin hops and stream bodies with hard caps.
- P2P frames are length-capped (4 MiB) before allocation; mailbox writes use `INSERT OR IGNORE` so a peer cannot overwrite another sender's message.
- Tunnel tokens travel in `Authorization` and no longer appear in logged URLs; `X-Forwarded-For` is trusted only from the authenticated relay tunnel.
- Chat edit/delete and receipts are bound to the thread and the original author; device signatures require target, host, date and digest.
- Media quota reservations are atomic (SQLite `IMMEDIATE`, PostgreSQL row lock) and account deletion removes blobs before metadata.
- Sensitive client settings live in the OS keyring; exports use encrypted backup v2 (AES-256-GCM, PBKDF2-SHA256 600k, AAD) with a recovery screen when the keyring is unavailable.

Reliability:
- Relay database access moved to `db.rs` with a bounded async `DbDispatch` (no global mutex); readiness uses a separate probe and timeout.
- Relay media is streamed with `Range`/`ETag`/`206`/`304`; graceful `SIGTERM` drains tunnels and in-flight requests.
- `markCoreDead` stops the core on a separate isolate, so the UI no longer freezes; startup waits for the cleanup future.
- Chat drafts survive send failures; stale search responses are discarded; translation and chat-status caches are bounded.
- Legacy sync caps actor/collection/page fetches before parsing; dead-letter classification uses typed HTTP/P2P status instead of string matching.
- CI adds ShellCheck, backup/deploy contract tests and an ephemeral PostgreSQL quota job.

Repository:
- Documentation is English-first, with Italian counterparts under `docs/it/`; README, CONTRIBUTING, SECURITY and templates were revised.
- Removed unused libp2p mesh prototypes (`relay_mesh.rs`, `relay_notes.rs`), `nat.rs`, the unused P2P entrypoint and the stale `docs/linux error` file.
- Runtime P2P identity/mailbox files and generated `AppDir` files are no longer tracked.

### Added
- Identity anchor (`anchor_actor_url`): the canonical actor id/key can live on a static domain while inbox/outbox stay on the relay; the relay redirects to the anchor and WebFinger resolves to it. Anchor documents are exported to `<data_dir>/anchor/` and `GET /_fedi3/anchor`.
- Blind spool: the relay encrypts pending activities with the user's public key (AES-256-GCM + RSA-OAEP) and forwards ciphertext envelopes to `POST /_fedi3/spool/envelope`, where the core decrypts and verifies the original signature.
- Relay mesh: peer relays exchange user directories (`GET /_fedi3/relay/users`) and forward requests for users hosted elsewhere, with an `X-Fedi3-Hops` loop budget.
- Relay moderation: admin blocklists (`/admin/blocks`, actor/domain with optional expiry) and per-user blocklists pushed by the core (`PUT /_fedi3/relay/user_blocks/<user>`), enforced on the inbox path with `202` for blocked senders.
- Core syncs its blocklist to the relay at startup and after every change.
- End-to-end tests for anchor identity, blind spool, relay mesh and moderation.
- Real interoperability verified against Mastodon 4.7.4 and Misskey 2026.10.1 (procedure and evidence in `docs/interop.md`).
- AP endpoint proxy on the identity host keeps the anchor/relay split while satisfying classic instances; photo, video and audio federation and timeline/thread consistency verified in both directions.
- End-to-end federation test: a real relay binary plus two real core runtimes (Follow, Accept, public note delivery, outbox).
- Outbound fetch policy with SSRF protection, bounded redirects and streamed body caps (`net_policy`).
- Pending follow requests for locked accounts, with internal endpoints and a Flutter screen to approve or reject them.
- Outbox visibility: direct messages never appear in the public outbox, followers-only notes are served only to followers.
- Chat membership enforcement on every inbound payload path.
- Chat message search inside a thread and message forwarding to another conversation, with widget tests.
- Shared pinned messages per chat (owner/admin only in groups), full-history search through the core, and group invite links with a join flow. Widget and core tests cover pinning and wildcard-safe search.
- Local, membership-scoped global chat search across every conversation, with debounced UI and indexes on chat ordering; searches message text only (JSON keys excluded) and never leaves the device.
- End-to-end WebRTC calls (1:1 and full-mesh groups) with audio/video, screen sharing and PC audio, signalled through encrypted chat envelopes; media never traverses the relay. Audio notes use the platform recorder; video notes use WebRTC recording with a file-picker fallback on Linux.
- Media upload limits: byte cap, magic-byte validation and bounded image decoding.
- Idempotent PostgreSQL `search_tsv` migration for existing databases.
- Test infrastructure for the core and the relay: in-process mock ActivityPub servers, request signers, ephemeral-port harnesses.
- CI pipeline: formatting, linting, build, tests, Flutter analyze/test, platform configuration checks.
- `scripts/verify_platform_config.sh` to catch release-breaking platform regressions.
- `SECURITY.md` with disclosure policy and the security model.
- Fixed hashtag cards/tags opening empty searches: tag counts now join stored objects (orphan tags excluded) and trending names are normalized, so clicking a tag always lists its posts.
- Right sidebar: live "Scopri" card with trending hashtags (new `/_fedi3/trending/hashtags` core endpoint), opening hashtag search on tap.
- Fixed hashtag search returning no results: the raw SQL `ESCAPE` literal used two backslashes, so SQLite rejected it and the handler silently returned an empty list.
- Chat: Telegram-style new chat screen with mutual-contact selection (interaction/A-Z sorting), group creation without a first message, direct navigation into the thread, group-only rename and member roles (owner/admin/member).
- Explore: the Discover feed now opens with trending hashtags and suggested accounts (new `/_fedi3/suggested/actors` endpoint, one-tap follow).
- Notifications: consecutive likes/boosts/reactions from the same actor are collapsed into an expandable group with a counter.
- Saved posts: bookmarking now stores a local AP snapshot, with a dedicated "Saved" screen (offline rendering, swipe-to-remove) reachable from Settings and the right sidebar.
- Notifications redesigned as compact actor rows with presence dots, type icons, excerpts and inline actions instead of full post cards.
- Composer media: real drag-and-drop upload zone, native file picker, multi-file selection and a Telegram-style rounded chat composer with gradient send button.
- Chat Telegram-style: gradient outgoing bubbles with tails, incoming avatars, member-aware delivery checks (sent, delivered, seen by all) and peer presence in the thread header.
- Presence network: Fedi3 peers exchange online/busy/afk/offline status through encrypted chat envelopes, with TTL expiry, relay online fallback and a status selector in Settings; avatars across the app show the matching coloured dot.
- Flutter client restyling: fixed aurora brand tile with drifting particles and rail ambient glow, mesh profile banner with overlapping avatar ring, card-based chat list, composer prompt card in the sidebar, search action in the timeline bar, compact post actions, branded empty states and actionable account/relay cards.
- Flutter client: animated Fedi3 logo in the navigation rail; clicking it opens an in-app announcements screen fed by `ANNOUNCEMENTS.md` in the Git repository, with a periodic check (every 6 hours), cached offline copy and a snackbar alert when new maintainer updates are published.
- Flutter client: removed the quick inline composer everywhere; the sidebar "Componi" card and the mobile FAB open the full rich composer directly. The active navigation item now has an animated rotating aurora border with orbiting particles and a click spark burst, plus a fade transition when switching sections. Motion respects the OS reduce-motion setting.
- Flutter client: WordPress-style composer with block styles (paragraph, headings, quote), font and size controls, alignment, undo/redo, inline formatting, lists, links, emoji/media insertion, live Markdown/MFM preview and document statistics. Keyboard shortcuts Ctrl+1..7 (sections), Ctrl+N (composer), Ctrl+F (search) and Esc; accessible rail labels with shortcut hints. Chat shows an E2E badge and image thumbnails for pending attachments.
- API: nuova specifica OpenAPI 3.1 (`docs/openapi.yaml`) con 66 path e 16 schemi per core, relay e admin, collegata nel README.
- Flutter client: cronologia delle ricerche persistente (max 10, dedupe) con chip richiamabili e cancellazione, più stati vuoti brandizzati nella ricerca.
- Flutter client: quick-connect login from instance URL and recovery code, profile pagination with a "load more" action, a media grid tab, and date-grouped notifications with branded empty states.
- Flutter client: new "Aurora" visual language (design tokens, dark/light palette, typography scale, animated brand mark, gradient CTAs, hover states), a custom navigation rail with selection indicator and live core status, pill timeline tabs, a restyled profile header with banner, a note-only profile feed, a grouped settings hub with icon tiles, and a guided onboarding surface with advanced options collapsed a recovery-code dialog after account creation, branded empty states, profile tabs (Post/Risposte/Media) and an edit-profile action for the signed-in user. The desktop default layout is now the tabbed single feed; the deck/columns mode remains available.
- Flutter client: followers/following list screens with per-actor follow/unfollow, tappable profile counters, a clickable Account card that opens the local profile, and a user-search fallback over actors already seen by the client and the local follow graph (the core index only stores activity objects).

### Changed
- The relay now verifies the HTTP signature on `/inbox` and requires a `Digest` bound to the signed headers.
- Inbound activities must be signed by the actor they claim to come from.
- `POST /users/{u}/outbox` requires the internal token or a valid signature.
- The tunnel reconnects with exponential backoff instead of dying on the first network error.
- `fedi3_core_start` returns success only after the local server is listening.
- The relay token is optional: local-only and P2P-only instances start without a relay.
- Outbound HTTP clients use `rustls-tls-native-roots`, so the system CA store is honoured (needed for enterprise/private CAs; public CAs keep working). The tunnel WebSocket client uses the same native-root trust store.
- Health and readiness endpoints are unauthenticated and side-effect free.
- Client IP is derived from the proxy-appended `X-Forwarded-For` entry; rate limits are per route.
- SQLite uses `busy_timeout`; delivery workers survive transient database errors.
- The app uses bounded HTTP timeouts, typed API errors, atomic configuration writes, and supervises the core with a health watchdog.
- Post text is always converted to escaped HTML before publishing.

### Fixed
- A duplicated `Content-Type` header in `Delivery::deliver_json` made the signed value differ from the value received by Mastodon, which rejected the HTTP signature (401). The header is now sent once, from the signed header set.
- Two real bugs found by the end-to-end test: the tunnel deadlocked on nested federation fetches (now dispatched concurrently), and the actor document advertised the relay shared inbox, which cannot expand `followers` collections, silently losing followers-only deliveries.
- The core now joins every background worker on shutdown and checkpoints the SQLite WAL.
- The key resolver cache evicts least-recently-used entries instead of arbitrary ones.
- Android release builds had no `INTERNET` permission.
- Android cleartext traffic to the loopback core was blocked on API 28+.
- macOS release entitlements granted no network or file access.
- iOS lacked the ATS exception for the local core.
- Editing the configuration stopped the core and never restarted it.
- Search was rejected with `503 search coverage incomplete` on standalone relays with no peer relays and on fresh relays with an empty user index, because a missing relay-sync timestamp was treated as stale. Coverage is now vacuously complete in those cases, with unit tests for the decision logic.
- The widget test asserted a string the app never rendered.
- `relay_diagnose.sh` used `wget`, which is not present in the relay image.
- Backup scripts ignored the configured PostgreSQL user/database and nested media archives incorrectly.
- PostgreSQL media quota queries read `SUM(size)` (numeric) as `i64`, causing a panic and a 502 on every media upload. The query now casts to `bigint`; the same fix covers spool bytes and tag counts, and move-notice `BOOLEAN` status is converted before reading.
- Added the production VPS deployment notes for `fedi3.redhunt07.ovh` in `docs/deploy_vps.md`.
- Chat list: direct chats can be deleted and groups can be left; group owners can delete the group for everyone. Leaving removes the local thread and notifies remaining members, promoting a new owner when needed.
- Chat unread indicators were shown for threads with no messages and could survive opening a thread. Empty threads are no longer marked unread, and opening a thread records the latest message timestamp before navigating.
- After an identity/relay move, old chat memberships and local sender ids are migrated to the current actor URL, so existing threads remain operable.
- Chat, presence and sidebar surfaces now share the Aurora panel language: compact grouped sidebar actions, one shared presence selector, a styled presence menu and shorter copy.

### Security
- SSRF guard on all peer-controlled fetches (core and relay), with body caps against memory exhaustion.
- SQLite database, WAL and SHM files are created with `0600` permissions.
- Panics no longer cross the FFI boundary.
- Actor impersonation through unbound HTTP signatures is rejected.
- Admin and user tokens are compared in constant time.
- Private key files are created with `0600` permissions on Unix.
- P2P frames are length-capped before allocation.
- Media identifiers received from the relay are sanitized before touching the filesystem.

## [0.1.0] - 2026-01-13

### Added
- Initial public snapshot: Flutter client, Rust core (ActivityPub, P2P, chat, media), public relay, Docker Compose deployment, operational documentation.

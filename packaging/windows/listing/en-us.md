# Store listing, English

**Name:** Fedi3
**Category:** Social
**Privacy policy:** https://github.com/redhunt07/Fedi3/blob/main/docs/privacy.md
**Website:** https://redhunt07.github.io/Fedi3
**Support:** https://github.com/redhunt07/Fedi3/issues
**License terms:** https://github.com/redhunt07/Fedi3/blob/main/LICENSE

## Short description

Your social network, on your device: posts, private chats and calls on the Fediverse, with no ads.

## Description

Fedi3 is a client for the Fediverse, the network of independent servers that also includes Mastodon and Misskey. Your account, its keys and your posts live on your computer. A relay that you choose passes the messages on when you are offline, and needs an internet connection.

- Read and publish posts, polls, stories and reels, and follow people on any server that speaks ActivityPub.
- Chat with one person or a group, with end-to-end encryption.
- Voice and video calls, with screen sharing.
- Use the same account on several devices, linked with a QR code.
- Choose who sees and who can reply to a post. Mute words, block people and servers, report content.
- Read your news sources in the same place.
- No ads, no analytics.

To start you need only a name: an e-mail address is not asked. Fedi3 is free software under the AGPL-3.0 license.

## Search terms

fediverse, activitypub, social network, private chat, decentralized, video calls, open source

## Notes for certification

Fedi3 is a desktop app. No test account is needed: choose "Create new account" on the first page and type any name.

Why the package asks for these capabilities:
- runFullTrust: it is a Win32 app (Flutter and a Rust library), not a UWP app.
- unvirtualizedResources: the account of Fedi3 exists only on the user's device. The app writes its keys and database in the normal AppData folders, the same as the version outside the Store, so that changing version does not lose the account and removing the package does not delete the only copy of its keys. How to delete those folders is explained at https://github.com/redhunt07/Fedi3/blob/main/docs/code_signing_policy.md
- microphone and webcam: voice notes, calls and live streams, only when the user starts them.

User-generated content: every post, profile, reel and direct message has Report, Block and Mute in its menu. The rules are in Settings, "Content rules", and at https://github.com/redhunt07/Fedi3/blob/main/docs/content_rules.md

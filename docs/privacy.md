# Privacy

Fedi3 is a social network client. It sends over the network what you publish or write, to the people
and servers it is meant for, and asks servers for what you want to see. It has no advertising, no
analytics, and no automatic upload of logs or usage data to the project.

## What stays on the device

- The private keys of the account. The relay you choose keeps only an encrypted copy, to recover the
  account on a new device: it opens with your recovery key, which the app never sends.
- The database with posts, chats and settings, and the cached pictures of other servers.
- The diagnostic logs. You can read, export or clear those of the app; nobody receives them unless you
  send them.

## What leaves the device, and to whom

| To | What | When |
| --- | --- | --- |
| The relay you choose | Your network address, account name, profile, public posts and their media, presence, encrypted chats and encrypted account data | While the account uses that relay. Without a relay, none of this |
| Other servers and people of the fediverse | What you publish for them, follows, reactions and replies, signed by your account | When you act |
| Servers of the posts you read | Your network address and the request for the post, picture, video or page preview | When the content is shown, if it is not already on the device |
| Other Fedi3 devices | Your network address, during direct delivery and calls | While the peer-to-peer network is in use |
| STUN servers of Cloudflare and Google, TURN of the relay | Your network address; TURN also carries the encrypted audio and video | During a call or a live. STUN also helps two devices find a direct path |
| GitHub, and jsDelivr as a spare copy | Your network address and a plain request for the relay list, announcements, starter packs and new versions | At start, every few hours, or when you open those pages |
| Google, or the UnifiedPush app you choose (Android) | An encrypted wakeup with no sender and no text | When something arrives and the app is closed. You can switch to the direct connection |
| People watching the same PeerTube video, its server, and the STUN servers that it names | Your network address and the parts of the video that you already have | While you watch the video. You can turn it off in the privacy settings. On a metered mobile connection you only receive |
| YouTube (Android, Windows, macOS, iOS) | Your network address and what its player, a web page, collects | After you tap a YouTube video in a post |
| Sites of your news sources | Your network address, as with a browser | While the app is open, if you add sources |
| GIF and translation services | The words you search or the text you ask to translate | Only if you set up the service with your own key or address |

Each of these services has its own privacy rules. Who runs a relay decides how long its logs are kept:
ask the operator of the one you use.

## Know the limits

- Public posts are public, and other servers keep their own copy. Deleting a post asks them to delete
  it; they may not.
- Chats are end-to-end encrypted. Photos and videos in posts are not. What is protected, and how, is in
  [Post-quantum encryption](post_quantum.md).
- The relay knows who delivers to whom and when, even where it cannot read the content: see
  [Decentralization](decentralization.md).

## Questions

Open an issue on [GitHub](https://github.com/redhunt07/Fedi3/issues), or write privately as described in
[SECURITY.md](../SECURITY.md) if the matter is confidential.

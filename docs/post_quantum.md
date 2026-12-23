# Post-quantum encryption and compression

A sufficiently large quantum computer would break RSA and elliptic curves. Data that
is recorded today could then be read later, so key exchange has to change before such a
computer exists. Fedi3 uses **hybrid** key exchange: X25519 together with ML-KEM-768
(FIPS 203). An attacker has to break both.

## What is protected

| Data | Protection |
| :--- | :--- |
| Chat messages, reactions, receipts, call signalling | X-Wing (X25519 + ML-KEM-768), AES-256-GCM, end to end |
| Account state on the relay (posts, follows, settings, blocks) | AES-256-GCM with a key shared only by the linked devices |
| Chat history between linked devices | the same shared key |
| Requests between Fedi3 peers over P2P | X-Wing with keys that live at most 12 hours |
| QUIC and HTTPS connections opened by the core and the relay | X25519MLKEM768 when the other side supports it |
| Identity package on the relay | recovery key that also depends on the chat identity |

## What is not

- ActivityPub signatures remain RSA because every other server requires it. A signature
  recorded today reveals nothing later; forging one needs the quantum computer now.
- Audio and video of calls and lives use WebRTC, whose DTLS handshake is not
  post-quantum. Requests that fall back to a WebRTC data channel have the same limit.
- The relay reads federated activities when they arrive, and keeps them for an offline
  core encrypted with RSA-OAEP. Media in posts is not end-to-end encrypted; files sent
  in chat are, and the relay sees only their size.
- HTTPS requests made by the Flutter app itself use the TLS library of the platform.
- Chat has no ratchet: whoever obtains the keys of a device can read the messages that
  were encrypted to them.
- A relay can claim that an old device is present and thereby keep an account on the
  previous chat format, which uses Kyber768 without X25519. It cannot read messages
  that way, and it cannot take account state back to the previous format.

An HTTPS server needs a proxy that offers X25519MLKEM768. Caddy 2.10 and later does by
default; nginx needs OpenSSL 3.5 or later.

## Keys

All linked devices already share a Kyber768 chat identity. Its secret contains 32
random bytes that no public data reveals, so the devices derive the new keys from it
with HKDF-SHA256 and agree on them without pairing again.

The public hybrid key is published in the chat bundle as `pq` (`alg`, `public_b64`,
`signature_b64`) with a signature of its own. The signature of the rest of the bundle is
computed without it, so older clients still verify it.

## Chat envelope, version 2

`v` is 2 and `kem_alg` is `x-wing-768`; the ciphertext of the KEM is 1120 bytes. The
other fields keep their meaning. The envelope header is authenticated. The plaintext is
compressed and then padded, so its length only reveals its order of magnitude.

A client uses version 2 only if the recipient's relay and all the devices of the
recipient can read it. Each device names its keys when it polls the relay; the relay
answers `pq.ready` when every client seen in the last 24 hours holds the same keys.
While one device is not updated, new messages use version 1. Contacts keep a profile for
up to one hour, so a device with an older version can miss messages sent in the hour
after it returns. It reads them from the spool once it is updated.

## Account state, version 2

The previous format derived its key from the RSA key. Once all devices are ready, the
records are uploaded again as version 2 and replace the previous ones on the relay. This
is final. A device that still runs an older version keeps its data and resumes
synchronising after the update.

## Identity recovery key

New accounts publish a version 3 package. An existing account keeps the saved recovery
key working until its owner chooses **Security → Show identity recovery key → Create a
new key**. The new key then has to be saved and the old one stops working. The relay
does not accept an older version over a newer one. If the package has to be published
again, for example on another relay, it keeps the version of the key the user has.

A device that holds other chat keys than the rest of the account, which could happen at
the first start of earlier versions, takes them from a version 2 package by itself.

## P2P requests

A peer hands out a temporary key at `/.fedi3/pq/key`; requests are then sealed to it and
sent to `/.fedi3/pq/request`. The libp2p connection authenticates the peer. A peer that
answers `404` is an older one and receives plain requests over the encrypted libp2p
connection, as before. Status `421` means that the key was replaced.

## Compression

Encrypted data does not compress, so compression happens before encryption. It is
lossless (DEFLATE) and skipped when it does not make the data smaller, as with photos
and video. It applies to chat, chat history, account state and P2P requests. HTTP
responses to the core and the relay use gzip. Compression of images, audio and video is
described in [media_codec.md](media_codec.md).

## Updating

1. Update the relay. Existing clients keep working.
2. Update the app on every device of the account.
3. The new formats start by themselves within a few minutes.
4. Create and save a new recovery key.

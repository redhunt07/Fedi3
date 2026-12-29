# Post-quantum encryption and compression

A sufficiently large quantum computer would break RSA and elliptic curves. Data that
is recorded today could then be read later, and signatures could be forged. Fedi3
therefore uses **hybrid** cryptography between its own peers: the classic algorithm
together with a post-quantum one, so that an attacker has to break both.

- Key exchange: X25519 + ML-KEM-768 (FIPS 203), combined as X-Wing.
- Signatures: RSA or Ed25519 + ML-DSA-65 (FIPS 204).

Hybrid, and not post-quantum alone, because the new algorithms and their libraries are
young: if a flaw is found in one of them, the classic algorithm still holds. Everything
that classic ActivityPub servers see is unchanged, and they notice nothing.

## What is protected

| Data | Protection |
| :--- | :--- |
| Chat messages, reactions, receipts, call signalling, posts for friends and private communities | X-Wing, AES-256-GCM, end to end; signed with RSA + ML-DSA-65 |
| Audio and video of calls between up to a few people | a second AES-GCM layer on every frame, with a key that travels in the call signals |
| Account state on the relay (posts, follows, settings, blocks) | AES-256-GCM with a key shared only by the linked devices |
| Chat history between linked devices | the same shared key |
| Activities the relay keeps for an offline core | X-Wing to the key of the account |
| Activities sent to a P2P mailbox or over the WebRTC data channel | X-Wing to the key of the recipient |
| Requests between Fedi3 peers over P2P | X-Wing with keys that live at most 12 hours |
| Posts that travel by gossip between devices | signed with RSA + ML-DSA-65 |
| Telemetry, move notices and transparency checkpoints of relays | signed with Ed25519 + ML-DSA-65 |
| QUIC and HTTPS connections opened by the core and the relay | X25519MLKEM768 when the other side supports it |
| Identity package on the relay | recovery key that also depends on the chat identity |

## What is not

- ActivityPub HTTP signatures remain RSA because every other server requires it. A
  signature recorded today reveals nothing later; forging one needs the quantum
  computer at that moment.
- The relay reads federated activities when they arrive: they come from servers that
  know nothing of this. Media in posts is not end-to-end encrypted; files sent in chat
  are, and the relay sees only their size.
- Conferences with many participants and lives pass through a core that forwards the
  media, and keep the DTLS encryption of WebRTC alone. Lives are public in any case.
  Calls with a contact on a version before 1.0 have the same limit.
- libp2p connections over TCP, WebSocket and relay circuits use Noise with X25519. The
  requests inside them are sealed as described below; public posts by gossip are not
  secret. The identity of a libp2p peer and the discovery records are Ed25519 and RSA.
- HTTPS requests made by the Flutter app itself use the TLS library of the platform.
- Updates of the app are signed with Ed25519.
- Chat has no ratchet: whoever obtains the keys of a device can read the messages that
  were encrypted to them.

An HTTPS server needs a proxy that offers X25519MLKEM768. Caddy 2.10 and later does by
default; nginx needs OpenSSL 3.5 or later.

## Keys

All linked devices share the chat identity, 2400 random bytes that no public data
reveals. They derive every other key from it with HKDF-SHA256, and so agree on them
without pairing again: the X-Wing key, the key of the account state and the ML-DSA-65
signing key.

The chat bundle of an account publishes them as `pq`: `alg` and `public_b64` for the
X-Wing key, `sig_alg` and `sig_public_b64` for the signing key, with `signature_b64`
(RSA) and `pq_signature_b64` (ML-DSA-65) that bind both to the account. A contact pins
the two keys together: the safety number covers both, and a contact that suddenly shows
another signing key, or none, is treated as a contact whose key changed.

A relay derives its ML-DSA-65 key from its Ed25519 seed, so it has nothing new to store
or back up. Other relays pin it at the first contact and from then on refuse telemetry
and move notices from that relay without its signature.

## Chat envelope

`v` is 2 and `kem_alg` is `x-wing-768`; the ciphertext of the KEM is 1120 bytes. The
envelope header is authenticated. The plaintext is compressed and then padded, so its
length only reveals its order of magnitude. `signature_b64` is the RSA signature and
`pq_signature_b64` the ML-DSA-65 one, on the same bytes; once the sender publishes a
signing key, an envelope without the second signature is refused.

The formats before 1.0 (Kyber768 alone for chat, a key derived from RSA for the account
state, RSA-OAEP for P2P deliveries) are no longer written. A 1.0 relay still uses
RSA-OAEP for the spool of an account whose core has not published a hybrid key. Account
state in the old format is still read once and uploaded again in the new one.

## Network posts

A post that reaches other devices by gossip carries `fedi3Proof` with the RSA signature
of the author and, as `pqAlg` and `pqSignature`, the ML-DSA-65 one. A device that knows
the signing key of the author requires both.

## Identity recovery key

New accounts publish a version 3 package. An account made before it keeps the saved
recovery key working until its owner creates a new one: the app says so at start and
leads to **Security → Show recovery key → Create a new key**. The new key then has to
be saved and the old one stops working. Nobody else can do this, the relay operator
included: the package is encrypted with a key that only the devices hold. The relay
does not accept an older version over a newer one.

## Calls

Each connection of a call gets a random 256-bit key, sent with the offer inside the
call signals, which are chat messages. Both sides then encrypt every audio and video
frame with AES-GCM before WebRTC adds its own encryption. If one side cannot, the call
goes on as before.

## P2P requests

A peer hands out a temporary key at `/.fedi3/pq/key`; requests are then sealed to it and
sent to `/.fedi3/pq/request`. The libp2p connection authenticates the peer. Status
`421` means that the key was replaced.

## Compression

Encrypted data does not compress, so compression happens before encryption. It is
lossless (DEFLATE) and skipped when it does not make the data smaller, as with photos
and video. It applies to chat, chat history, account state and P2P requests. HTTP
responses to the core and the relay use gzip. Compression of images, audio and video is
described in [media_codec.md](media_codec.md).

## Updating to 1.0

1. Update the relay first. Clients on 0.20 keep working with it.
2. Update the app on every device of the account. A device left on an older version
   can no longer read new chat messages, nor what the relay kept for it while it was
   offline, until it is updated.
3. Create and save a new recovery key if the app asks for it.

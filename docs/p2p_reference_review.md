# P2P stack review: calls, video calls, screen sharing and chat

**Status:** architecture review, November 2026. No code changes.
**Scope:** Rust core, relay, Flutter client, TURN infrastructure; comparison
with a multi-platform open-source P2P suite used as a reference.

**Update, 17 November 2026:** the implementation plan is approved and phase F1
is in progress. Shared static TURN credentials have already been replaced by
per-user expiring credentials and Android screen sharing is enabled;
real-device verification is still pending. The rest of the document remains the
analysis snapshot.

## 0. Scope and method

The question was whether another stack for calls, video calls, screen sharing
and chat is worth adopting, and under which conditions.

Method:

1. reading Fedi3 code (core, relay, client) with file:line references;
2. reading the technical documentation and code of the reference suite
   (daemon, signalling, conference, swarm, naming, clients);
3. comparing per subsystem, not per slogan.

To avoid tying the project to someone else's name, the suite is called the
**"reference suite"** in the text; URLs appear only in Sources, because they
are the only way to verify the claims.

Not verified here: real end-to-end latency, battery drain on devices,
perceived quality on difficult networks. Neither side publishes independent
benchmarks; quoted figures are vendor statements or internal measurements.

## 1. Short verdict

- **Replacing the core with the reference suite is not worth it.** It is not a
  calling library: it is a complete platform with its own identity, chat
  modelled as Git repositories and SIP signalling. Adopting it wholesale means
  losing ActivityPub federation (Mastodon/Misskey), the relay as a replaceable
  transport, and the existing distributed identity model.
- **Adopting its architecture is worth it** where we are weakest: conference
  with a mixer instead of a mesh, direct signalling over P2P instead of relay
  polling, call continuity across network changes, Android screen sharing,
  per-user TURN credentials.
- **For 1:1 media our stack is stronger, not weaker**: we use standard WebRTC
  (libwebrtc) with hardware codecs, echo cancellation and browser
  interoperability. Theirs is a custom native engine on top of FFmpeg and
  pjproject: powerful, but more expensive to maintain.
- **Their stack is stronger on group calls and network continuity**, not on
  1:1 quality or message cryptography: our chat is post-quantum (Kyber768),
  theirs is RSA with transport-only PFS.
- **"When is it easy":** it is easy as an architectural reference (weeks, no
  identity risk). It is hard as a dependency replacing the core (months, dual
  identity or loss of federation).

## 2. Fedi3 today (with evidence)

### 2.1 Call signalling

Calls have no dedicated signalling channel: they use chat.

- `crates/fedi3_core/src/chat.rs:409-431` handles `op == "call"` and stores
  invites, offers, answers and ICE candidates in the call-signal table, with a
  60 s expiry for invites and 600 s for the rest.
- Delivery follows `first_chat_route` (`chat.rs:618`): direct P2P first
  (`p2p_request`, `chat.rs:578`), then HTTP to the relay, with mailboxes as a
  durability fallback (`chat.rs:608`).
- The envelope is encrypted and signed: `kyber768` KEM + AEAD, RSA actor
  signature (`crates/fedi3_relay/src/main.rs:4110`; schema in
  `crates/fedi3_protocol/src/chat.rs:1-20`). The relay sees thread, sender,
  timestamps and sizes, not the content.
- The client polls signals every **400 ms**
  (`app/lib/ui/screens/call_screen.dart:254`), retransmits invite/accept every
  3 s up to 20 times (`call_screen.dart:271-300`) and runs a 25 s watchdog
  with at most 2 ICE restarts (`call_screen.dart:103, 545-564`).
- Background call notifications poll every 5 s
  (`app/lib/services/incoming_call_notifications.dart:30-35`).

Consequence: a call depends on relay reachability or an already open P2P
connection; setup delay includes a polling cycle.

### 2.2 Media

- Media runs in Dart via `flutter_webrtc` (`app/pubspec.yaml:26`), hence
  platform libwebrtc: DTLS-SRTP, echo cancellation, hardware codecs,
  simulcast available but unused.
- Policy in `app/lib/services/call_media_policy.dart`: Opus 48 kHz mono with
  FEC, 32 kbps for 1:1, 24 kbps per peer in groups; video 720p30 at 1.5 Mbps
  for 1:1, 500 kbps and 1.5× downscale per peer in groups; screen share
  2.5 Mbps.
- ICE: public Cloudflare/Google STUN plus TURN derived from the relay
  (`app/lib/services/call_ice_config.dart:6-20`); the relay publishes a TURN
  pool with **shared static credentials** from environment variables
  (`crates/fedi3_relay/src/operations.rs:420-480`).
- The core WebRTC transport (`crates/fedi3_core/src/webrtc_p2p.rs`) is a data
  channel for HTTP requests between cores, not call media; it is disabled by
  default (`crates/fedi3_core/src/p2p.rs:161-162`).

### 2.3 Group calls

- Explicit mesh: one `RTCPeerConnection` per participant
  (`call_screen.dart:62, 432-530`), roster exchanged through signals
  (`call_screen.dart:370-390`).
- With N participants each client encodes and sends N-1 video and N-1 audio
  streams: at 5 participants that is ~2 Mbps upload and 4 video encoders; at
  8 participants ~3.5 Mbps upload and 7 encoders. On mobile this is the
  practical limit, not server bandwidth.
- There is no mixer and no SFU: no aggregated stream to receive.

### 2.4 Screen sharing

- `getDisplayMedia` with video and audio, camera track replacement and a
  separate audio track so the microphone stays on
  (`call_screen.dart:837-900`).
- Desktop-only by choice: the button is hidden on Android
  (`call_screen.dart:1151-1158`), even though the MediaProjection foreground
  service already exists (`app/lib/services/screen_share_service.dart`).
- iOS/Windows rely on the platform plugin; system-audio switching is handled
  by the app, not the core.

### 2.5 Chat

- DMs and groups on local SQLite, threads with roles, pins, edits, reactions.
- Delivery over P2P or relay, encrypted relay spool, multi-device self-sync
  (`chat.rs:662-723`), post-quantum encryption per account.
- This is the strongest part of the project compared with the reference
  suite: a simple model, more modern encryption, and a relay that stores
  messages for offline recipients.

### 2.6 Identity, discovery and P2P

- ActivityPub identity with RSA key, optional static anchor, separate chat
  identity, multi-device synchronisation (`docs/decentralization.md`,
  `docs/multi_device_sync.md`).
- Full libp2p P2P: Noise, Yamux, QUIC/TCP/WebSocket, private Kademlia
  `/fedi3/kad/1`, provider records on the public IPFS DHT, gossipsub, DCUtR,
  circuit relay v2, AutoNAT, mDNS, PEX with signed contacts
  (`crates/fedi3_core/src/p2p.rs:20-30, 100-190`,
  `crates/fedi3_core/src/p2p/discovery.rs:1-60`).
- Account resolution is still HTTP against the origin or the relay: the DHT
  helps peers meet, it does not resolve a name (`docs/p2p_network.md:110-120`).

### 2.7 Structural limits

| Limit | Evidence | Effect |
| --- | --- | --- |
| Group mesh | `call_screen.dart:62, 432-530` | upload and encoders grow with N; beyond 5-6 participants it becomes fragile on mobile |
| Chat-based signalling + 400 ms polling | `call_screen.dart:254` | setup depends on the relay; delay and frequent wake-ups |
| TURN with shared static credentials | `operations.rs:450-480` | anyone with the relay token can use TURN; revocation is hard |
| No Android screen sharing | `call_screen.dart:1151` | incomplete feature parity with competitors |
| No call continuity across network change | ICE restart only, `call_screen.dart:561-602` | call lost on Wi-Fi↔LTE or public IP change |
| Media outside the core | `flutter_webrtc` in Dart | less control over simulcast/SVC, mixer, core-side recording |

## 3. The reference suite

### 3.1 Architecture

- C++20 daemon (~188k lines excluding third-party dependencies) with a client
  library, D-Bus bindings, JNI for Android and SWIG/N-API for Node. UIs are
  separate processes.
- SIP (RFC 3261) signalling on pjproject, with non-upstream patches for ICE
  over TCP; the control channel is an ICE socket wrapped in TLS 1.3 or DTLS,
  carrying INVITE, messages and vCard.
- Public Kademlia DHT (OpenDHT) for presence and distribution; every account
  runs a node. Default bootstrap is run by the maintainer.
- Naming: HTTP REST lookup on a name server, registration on an Ethereum
  blockchain; declared **experimental**.
- NAT: ICE host/srflx/relay, TCP preferred and UDP fallback, UPnP, NAT-PMP,
  configurable TURN (maintainer default). Media is **UDP only**: behind Tor or
  on UDP-blocking networks calls do not work.
- Cryptography: CA/account/device certificate chain, RSA, CRL revocation,
  TLS 1.3 on control, SRTP with HMAC-SHA1 on media. PFS is declared on the
  transport only, not on storage.

### 3.2 Calls, conference, screen

- Media: own engine on FFmpeg (H.264/VP8/VP9/Opus/Speex/G.722), video and
  audio mixer, internal congestion control and jitter buffer, hardware
  encoding, AEC via webrtc-audio-processing.
- Conference: **host mixing**, not an SFU. One participant mixes audio and
  video, the others have 1:1 relations to the host; layouts GRID /
  ONE_BIG_WITH_SMALL / ONE_BIG, hierarchical mute, raise hand, moderators.
  Stated limit: ~25 video participants recommended, ~2 Mbps per peer. The
  host is a single point of failure and a bottleneck.
- Screen sharing: desktop X11/Wayland and Android; window sharing X11 only;
  none on iOS or web.
- Continuity: explicit handover with monotonic generations and numbered
  probes, recovery within 20 s on network change; this is the feature we lack.

### 3.3 Chat

- Each conversation is a replicated Git repository: signed commits,
  `/admins`, `/members`, `/devices`, `/invited`, `/banned`, `/CRLs`; four modes
  (1:1, admin-only, invite-only, public).
- History synchronised between devices over a dedicated P2P channel; new
  commits routed over a dedicated routing table with mobile nodes via push.
- Consequences: strong offline resilience and non-repudiation, but **history
  cannot be deleted** and an offline peer recovers only if another device or
  an acquaintance is online (no central store-and-forward).
- Attachments via `data-transfer` with hashes, on-demand download from any
  peer holding the file.

### 3.4 Clients, licence, maturity

- Very complete Qt/QML desktop, Kotlin/JNI Android with screen sharing, Swift
  iOS without screen sharing, **experimental chat-only web** (the core runs
  server-side as a native addon, the browser is a WebSocket UI).
- GPLv3+ for daemon and clients, AGPL for the web package. Strong copyleft;
  branding is replaceable but trademarks remain with the maintainer.
- Mature, active project (over 20 years), Gerrit code review, tests,
  reproducible builds. Declared technical debt: RSA instead of ECC, residual
  SHA-1, no per-message ratchet, documentation sections marked incomplete.

## 4. Subsystem comparison

| Subsystem | Fedi3 today | Reference suite | Stronger |
| --- | --- | --- | --- |
| 1:1 signalling | PQ chat envelope + P2P/relay | SIP over TLS/DTLS on ICE | equal; ours simpler to integrate, theirs more standard with handover |
| 1:1 media | libwebrtc, hardware codecs, AEC | custom FFmpeg/pjproject engine | **ours** for quality, hardware and interoperability; theirs for control |
| Group calls | N-1 stream mesh | host mixer | **theirs** for scale and upload; ours for true E2E and simplicity |
| Call continuity | ICE restart, max 2 attempts | generation-based handover, 20 s | **theirs** |
| Screen sharing | desktop, separate audio | desktop + Android | **theirs** for coverage; ours for simplicity |
| E2E chat | Kyber768 + AEAD + RSA signature | TLS 1.3 on transport, RSA, no ratchet | **ours** for cryptography |
| Offline chat | encrypted relay spool | needs another online device | **ours** for the offline-recipient case |
| Groups | SQLite + threads | replicated Git DAG | **theirs** for offline merge and non-repudiation; ours for deletion and simplicity |
| Identity/naming | ActivityPub + anchor + DHT | fingerprint + name server + blockchain | **ours** for federation; theirs for relay independence |
| Discovery | libp2p DHT, PEX, mDNS | OpenDHT, DHT proxy | equal; theirs more battle-tested on mobile |
| NAT/TURN | public STUN + relay static TURN | ICE TCP/UDP, UPnP/NAT-PMP, own TURN | **theirs** for NAT coverage; ours for relay integration |
| Multi-device | chat identity + self-sync | device certificates + CRL | equal; theirs has formal revocation |
| Platforms | Flutter (Android/iOS/desktop) | Qt, Kotlin, Swift, experimental web | equal; ours one UI codebase |
| Licence | AGPL-3.0 | GPLv3/AGPL | compatible |
| Maintenance | modern Rust/Flutter | C++20 + Qt + pjproject patches | **ours** for maintenance cost |

## 5. Pros and cons of adoption

### 5.1 Pros

- Conference that scales without an upload explosion: one stream per peer
  instead of N-1.
- Call continuity across network changes, with explicit semantics.
- Mature Android screen sharing.
- Native media engine with full control over mixer, recording, multistream,
  codecs and AEC.
- Offline-first chat with merge and non-repudiation (Git DAG).
- Formal device revocation (CRL).
- SIP interoperability with Asterisk and SIP providers.
- Replaceable branding: suitable for an "anonymous" adoption.

### 5.2 Cons

- It is not a library: it is a platform with its own identity, chat and
  signalling. Integrating it means either replacing the core or running two
  systems.
- No ActivityPub federation: interoperability with Mastodon/Misskey, a stated
  project goal, is lost.
- Chat as Git: powerful but complex, history not deletable, no central
  store-and-forward.
- Older cryptography: RSA, SRTP HMAC-SHA1, no per-message ratchet.
- UDP-only media: no calls behind Tor or on UDP-blocking networks.
- Host-centric conference: the host is a single point of failure and pays CPU
  and bandwidth; the mixer decrypts media, so group calls are not pure E2E.
- C++20/Qt/pjproject stack with non-upstream patches: skills and maintenance
  costlier than our Rust/Flutter.
- Dependency on the maintainer's infrastructure by default (bootstrap, TURN,
  name server, push): replaceable, not out of the box.
- Experimental web client without calls: the browser case is not covered.
- GPLv3 licence: compatible with our AGPL, but copying code keeps copyright
  headers and puts the name in the sources.

### 5.3 Three adoption options

**Option A — replace the core with the suite daemon.**
Gains media, conference, handover, swarm chat. Loses AP federation, relay
mesh, current identity, PQ encryption, spool. Cost: rewrite FFI and bindings,
map two identity models, package C++ on five platforms. Estimate: 6-12
months. **Not recommended now.**

**Option B — sidecar: the daemon for calls only.**
Keep core and app, add the daemon as a media engine. Gains conference and
Android screen sharing immediately. Cost: two identities (AP actor vs
fingerprint), two NAT/ICE stacks, signalling bridge, extra binary and
dependencies, debugging across two processes. Estimate: 3-6 months.
**Reasonable only if calls become the product priority.**

**Option C — adopt the architecture, not the dependency.**
Reimplement the mechanisms we lack on our stack. No identity risk, no loss of
federation, no GPL code to attribute. Estimate: 2-4 months for the priority
set. **Recommended.**

## 6. When it is easy to adopt in place of the current model

"Easy" has three different answers depending on what "adopt" means.

### 6.1 Easy (days) — isolated mechanisms

- **Per-user, expiring TURN credentials** (coturn REST/HMAC) instead of shared
  static credentials: relay + client, 2-4 days. Removes TURN abuse and the
  impossible revocation.
- **Android screen sharing**: the foreground service already exists
  (`screen_share_service.dart`); expose the button and handle MediaProjection,
  3-5 days plus real-device testing.
- **ICE/handover tuning**: watchdog, restart count, timeouts and TCP/UDP
  priority, 1-2 weeks. Not full handover, but fewer dropped calls.
- **Media policy**: simulcast/SVC and mobile-network adaptation, 1 week.

### 6.2 Medium (weeks) — architectural components

- **Conference with a mixer** instead of a mesh: one participant (or the
  relay) mixes, the others receive one aggregated stream. SFrame or
  insertable streams can preserve group E2E. 6-8 weeks; the biggest functional
  gain.
- **Presence and direct signalling over libp2p**: a dedicated stream between
  cores, no 400 ms polling, no relay dependency for setup. 3-4 weeks.
- **Signed DHT actor→peer record**: first contact without a relay. 2-3 weeks.
- **Handover semantics** (generations, probes, 20 s timeout) on top of our ICE
  restart. 1-2 weeks.
- **Device revocation** in CRL style on the current multi-device model.
  2-3 weeks.

### 6.3 Hard (months) — replacement or sidecar

It becomes easy only if all of these hold:

1. group calls and conference become the product's centre, not an accessory;
2. ActivityPub federation is considered secondary or expendable;
3. the team accepts maintaining C++20, Qt, pjproject with non-upstream
   patches;
4. losing post-quantum chat encryption and the central spool for offline
   recipients is acceptable;
5. dual identity during the transition is acceptable.

If even one condition fails, Option C remains better.

## 7. Operational recommendation

Priority, with impact and risk:

| Priority | Action | Impact | Risk | Estimate |
| --- | --- | --- | --- | --- |
| P0 | Per-user TURN with expiring credentials | call security and reliability | low | 2-4 days |
| P0 | Android screen sharing | feature parity | low | 3-5 days |
| P1 | Conference with mixer (+ SFrame for E2E) | group-call scale | medium | 6-8 weeks |
| P1 | Presence and signalling over libp2p | latency and relay independence | medium | 3-4 weeks |
| P1 | Call handover | continuity on network change | medium | 1-2 weeks |
| P2 | Signed DHT actor→peer record | first contact without relay | medium | 2-3 weeks |
| P2 | Device revocation | multi-device security | low | 2-3 weeks |
| P3 | Evaluate a sidecar for advanced conference | conference quality | high | 3-6 months |

What **not** to do now: replace the core, migrate chat to Git, adopt SIP as
internal signalling, depend on someone else's name server or blockchain.

## 8. Risks and what not to copy

- **Do not copy the Git chat model** without a strong reason: our relay spool
  solves the offline-recipient case they do not solve, and history deletion is
  a real requirement.
- **Do not adopt SIP as internal signalling**: it adds a stack and vocabulary
  we do not need, unless we want SIP-provider interoperability.
- **Do not adopt UDP-only media**: a limitation we do not have, because
  libwebrtc also supports TCP and relay.
- **Do not sell a host-mixed conference as E2E**: the mixer sees the media.
  Say so, or compensate with SFrame.
- **Mind anonymity and licensing**: if we copy GPLv3 files, copyright headers
  stay and the project name appears in the sources. Reimplementing the
  mechanisms (Option C) puts no name anywhere: the most consistent path with
  the anonymity request.
- **Mind trademarks**: the licence covers code, not name and logo; remove or
  attribute them, do not inherit them.

## 9. Sources

Documentation and code of the reference suite (URLs contain the project name,
the text does not):

- Call architecture: `docs.jami.net/developer/jami-concepts/calls.html`
- Conference: `docs.jami.net/developer/jami-concepts/conference-protocol.html`
- Calls in groups: `docs.jami.net/developer/jami-concepts/calls-in-swarm.html`
- Swarm (chat): `docs.jami.net/developer/jami-concepts/swarm.html`
- Routing table: `docs.jami.net/developer/jami-concepts/drt.html`
- Naming: `docs.jami.net/developer/jami-concepts/name-server-protocol.html`
- Distributed network: `docs.jami.net/user/jami-distributed-network.html`
- Features per client: `docs.jami.net/user/all-features-by-client.html`
- TURN: `docs.jami.net/developer/going-further/setting-up-your-own-turn-server.html`
- Daemon: `github.com/savoirfairelinux/jami-daemon` (README, BUILD.md)
- Desktop client: `github.com/savoirfairelinux/jami-client-qt`
- Licence: GPLv3+ (daemon and clients), AGPL for the web package

Fedi3 code cited: `crates/fedi3_core/src/chat.rs`,
`crates/fedi3_core/src/p2p.rs`, `crates/fedi3_core/src/webrtc_p2p.rs`,
`crates/fedi3_relay/src/main.rs`, `crates/fedi3_relay/src/operations.rs`,
`app/lib/ui/screens/call_screen.dart`,
`app/lib/services/call_media_policy.dart`,
`app/lib/services/call_ice_config.dart`,
`app/lib/services/incoming_call_notifications.dart`,
`app/lib/services/screen_share_service.dart`, `docs/p2p_network.md`,
`docs/decentralization.md`.

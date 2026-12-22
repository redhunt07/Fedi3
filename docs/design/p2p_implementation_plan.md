# Implementation plan — P2P stack evolution

**Reference:** `docs/design/p2p_reference_review.md` (architecture review).
**Status:** plan approved on 17 November 2026. F1 is complete in code: 3.1,
3.2 and 3.3 implemented with tests (79 relay tests and 302 app tests green).
Real-device verification is complete for TURN, screen sharing and event-driven
signalling. Time-limited TURN credentials are active in production and verified
(allocation, real call, rejection after expiry). F2 is complete in code (18
November 2026): call signals reuse the signed chat envelope and the
direct-first/relay-fallback delivery path, presence records are signed with a
short TTL, and delivery routes are counted in the metrics endpoint. Section 4.3
records the verification and the protocol actually implemented.
**Goal:** close the gaps in calls, video calls, screen sharing and chat without
replacing the core, without losing ActivityPub federation and without putting
the reference suite's name in code, docs or commits.

## 0. Executive summary

The plan has six phases. The first two are low-risk and verifiable in a few
weeks; the others close the structural gaps.

| Phase | Content | Duration | Depends on | Risk |
| --- | --- | --- | --- | --- |
| F0 | Baseline, metrics, feature flags, test harness | 1 week | — | low |
| F1 | Quick wins: per-user TURN, Android screen sharing, event-driven signalling, call metrics | 2 weeks | F0 | low |
| F2 | Direct libp2p signalling + presence, remove relay dependency from setup | 5 weeks | F1 | medium |
| F3 | Scalable conference (SFU) with an explicit E2E decision | 8 weeks | F2 | high |
| F4 | Call continuity across network changes (handover) | 2 weeks | F2 | medium |
| F5 | Device revocation and multi-device security | 3 weeks | F2 | low |
| F6 | Decision gate on sidecar adoption | 2 weeks (spike) | F3, F4 | high |

Status as of 17 November 2026: F1.1, F1.2 and F1.3 implemented with automated
tests; real-device verification is running.

Indicative total: **4-5 months** for one full-time person. With two people in
parallel F1+F2 and F4+F5 can overlap and the total drops to about 3 months.
Estimates are estimates, not commitments: revise them after F0 with real
numbers.

Value order: F1 removes two concrete problems (shared TURN, no Android screen
sharing); F2 removes the relay dependency from call setup; F3 is the biggest
functional gain but the only one touching E2E policy; F4 and F5 are security
and continuity.

## 1. Principles and constraints

1. **No regressions**: 1:1 calls, chat, federation and relay keep working at
   every phase; every phase is releasable on its own.
2. **Feature flags**: anything changing behaviour goes through core
   configuration (`p2p.*`) or relay variables, with conservative defaults.
3. **Compatibility**: an old client must keep working with new core and relay.
   New call signals are additive and ignorable.
4. **Anonymity**: no reference suite name in code, comments, docs, commits or
   changelog. Documents say "reference suite".
5. **Explicit E2E**: if media passes through a mixer or SFU, it is no longer
   end-to-end. Say so in the UI and docs, do not hide it.
6. **Real verification**: no phase is "done" without tests on real devices and
   networks (see §6), not unit tests alone.
7. **No unnecessary new dependencies**: the `webrtc` crate is already in the
   core; the SFU needs no GStreamer or external media server.

## 2. Phase 0 — Baseline and instrumentation (1 week)

Before changing anything we need starting numbers, otherwise improvements
cannot be proven.

Activities:

- measure call setup (p50/p95) on LAN, home NAT, mobile CGNAT, VPN and blocked
  UDP, with and without TURN;
- classify the actual ICE path (host, srflx, relay) and the share of calls
  that go through the relay;
- measure client wake-ups during a call (400 ms timer and 3 s spool polling)
  and Android battery drain on a 10-minute call;
- record the baseline for group calls at 3, 5 and 8 participants (upload,
  encoders, frame drop) on desktop and mobile;
- build the harness: a script that starts two cores, a local relay and a local
  coturn, runs a call and collects logs.

Files:

- `crates/fedi3_core/src/net_metrics.rs`: add call counters
  (`call_setup_ms`, `ice_path`, `relayed_calls`, `failed_calls`, `group_size`);
- `crates/fedi3_core/src/ap.rs`: expose the new fields in
  `/_fedi3/net/metrics`;
- `scripts/` (new `scripts/call_baseline.sh`): local harness;
- `docs/it/test_plan.md` and `docs/test_plan.md`: call section with the matrix
  in §6.

Acceptance criteria: baseline numbers are versioned in `docs/it/audit/` (new
report) and reproducible with the script.

## 3. Phase 1 — Quick wins (2 weeks)

### 3.1 Per-user TURN with expiring credentials (P0)

**Problem:** today the relay publishes a single `IceServer` with shared static
username and credential (`crates/fedi3_relay/src/operations.rs:420-480`).
Anyone with a valid relay token can use TURN; revocation is impossible and
usage is attributable only by IP.

**Design:**

- new env `FEDI3_RELAY_TURN_SECRET` (shared secret with coturn,
  `static-auth-secret` + `use-auth-secret`);
- new env `FEDI3_RELAY_TURN_TTL_SECS` (default 3600);
- the `/_fedi3/relay/turn/:user` endpoint generates:
  `username = "<expiry_unix>:<user>"`,
  `credential = base64(HMAC-SHA1(secret, username))`;
- if `FEDI3_RELAY_TURN_SECRET` is absent, keep using
  `FEDI3_RELAY_TURN_USERNAME/CREDENTIAL` (backward compatibility);
- dedicated `turn` rate limit per IP and per user;
- `Cache-Control: no-store` already present, keep it;
- the client refreshes the pool at the start of every call and does not cache
  it beyond expiry.

**Files:**

- `crates/fedi3_relay/src/operations.rs`: `build_turn_pool`,
  `turn_pool_from_env`, `turn_pool`;
- `crates/fedi3_relay/src/main.rs`: route, env, limiter;
- `.env.example`: new keys (`TURN_SECRET`, `FEDI3_RELAY_TURN_SECRET`,
  `FEDI3_RELAY_TURN_TTL_SECS`) and a coturn comment;
- `deploy/turn/docker-compose.yml`: when `TURN_SECRET` is set the compose
  switches to `--use-auth-secret`/`--static-auth-secret`; otherwise it stays on
  `--lt-cred-mech --user`. coturn accepts one mechanism at a time, so static
  accounts are ignored when the secret is active;
- `docs/deploy_relay.md` + `docs/it/deploy_relay.md`;
- `app/lib/services/relay_capabilities.dart`: parsing and refresh;
- `app/test/unit/call_ice_config_test.dart`: cases with temporary
  credentials;
- `scripts/relay_smoke_test.sh`: verify credential shape.

**Tests:** Rust unit tests on HMAC and expiry; integration with real coturn; a
call forced through TURN (direct UDP blocked) with allocation verification in
coturn logs; expired credential rejected.

**Acceptance criteria:** no static credential in new deployments; a call goes
through TURN with a temporary credential; the old deployment keeps working
unchanged.

**Status (17 November 2026):** implemented in the relay and compose, unit
tests green; verification with real coturn and a call forced through TURN has
not been run yet.

**Release order:** coturn and relay switch to time-limited credentials
together, because coturn accepts one mechanism only. Clients that fetch the
pool from the relay get temporary credentials immediately; clients with a
manually configured TURN (`TURN_USER`/`TURN_PASS`) must be updated in the same
release. If everything cannot be updated together, leave the secret empty and
stay in static mode.

**Risk and rollback:** wrong coturn configuration → the client falls back to
the existing static credentials; env vars removable without migration.

### 3.2 Android screen sharing (P0)

**Actual state:** the infrastructure already exists — `ScreenShareService.kt`,
`MainActivity.kt` (`startScreenShare`/`stopScreenShare`), manifest with
`FOREGROUND_SERVICE_MEDIA_PROJECTION` and a `mediaProjection` service. Only the
button exposure is missing: today it is hidden on Android
(`app/lib/ui/screens/call_screen.dart:1151-1158`).

**Design:**

- show the button on Android too;
- handle cancellation of the system dialog (`getDisplayMedia` can fail): no
  crash, clear message;
- keep system audio as a separate track if the plugin exposes it
  (AudioPlaybackCapture, API 29+, only apps that allow it); otherwise the
  microphone remains the only source and the limit must be documented;
- no core changes.

**Files:**

- `app/lib/ui/screens/call_screen.dart`: remove the platform gate;
- `app/lib/services/screen_share_service.dart`: error handling;
- `app/android/app/src/main/kotlin/org/fedi3/client/ScreenShareService.kt`:
  only if lifecycle issues appear;
- `app/test/widget/call_screen_test.dart`: button visible on Android;
- `docs/it/app_guide.md` and `docs/app_guide.md`: mobile screen-share note.

**Status (17 November 2026):** button enabled, foreground service stopped at
call end and on dispose, widget tests green; verification on Android 12/13/14
devices has not been run yet.

**Tests:** real Android 12, 13 and 14 devices; 1:1 call with video and screen;
repeated start/stop; rotation; call interrupted while sharing.

**Acceptance criteria:** sharing can start and stop from Android without
crashes; the peer receives screen video and microphone audio; the foreground
service is visible and closes at the end of sharing.

### 3.3 Event-driven signalling instead of 400 ms polling (P1 brought forward)

**Problem:** the client polls signals every 400 ms (`call_screen.dart:254`);
the core already emits SSE events (`/_fedi3/stream`) for chat, so polling is
redundant. The relay spool is polled every 3 s
(`crates/fedi3_core/src/chat.rs:740`), which is the real latency floor for
relay-delivered calls.

**Design:**

- the call screen updates on the SSE `call` event (already emitted by
  `chat.rs:874`) with a 2 s fallback only while ringing/setting up;
- once connected, the fallback rises to 5 s;
- no protocol change.

**Files:** `app/lib/ui/screens/call_screen.dart`,
`app/lib/services/incoming_call_notifications.dart` (verify the event fires
immediately), `app/test/widget/call_screen_test.dart`.

**Status (18 November 2026):** the 400 ms polling is replaced by the core SSE
stream plus a 2 s fallback while ringing and 5 s once connected; dedicated
widget test green. Verified on real PC and Android: the incoming-call prompt
appears within about 2 s of the invite, the call connects and RTP flows both
ways.

**Tests:** measure invite→ring latency with relay and direct P2P; verify a lost
event does not block the call (fallback).

**Acceptance criteria:** ring latency not worse than baseline; measured
reduction in wake-ups; no call lost to a missed event.

## 4. Phase 2 — Direct signalling and presence (5 weeks)

**Goal:** call setup no longer depends on the relay when both peers are
reachable, and presence is resolvable without HTTP to the origin.

### 4.1 Direct signalling protocol

**Design:**

- new libp2p request/response protocol `/fedi3/call/1` in the behaviour
  (`crates/fedi3_core/src/p2p.rs`), messages signed with the account chat key
  and encrypted with the existing envelope;
- the core tries direct first, then relay (as for chat), with a short timeout
  and explicit fallback;
- signals are still stored in the local table, so the UI contract does not
  change;
- the relay is unchanged: it remains the fallback and store-and-forward.

**Files:**

- `crates/fedi3_core/src/p2p.rs`: protocol registration and handler;
- `crates/fedi3_core/src/chat.rs`: direct route for `op == "call"`;
- `crates/fedi3_core/src/crypto_envelope.rs`: reuse the envelope;
- `crates/fedi3_core/src/webrtc_p2p.rs`: decide whether the data channel is a
  useful second path or stays as is (default off);
- tests: extend `crates/fedi3_core/tests/p2p_chat.rs` to calls.

### 4.2 Presence and actor→peer record

**Design:**

- signed record `{actor, peer_id, addrs, issued_at, expires_at}` published on
  the private DHT `/fedi3/kad/1`, short TTL (10 minutes) and republished;
- lookup at call start and contact resolution;
- the record contains no personal data beyond actor URL, peer ID and
  addresses, like the existing PEX contacts.

**Files:** `crates/fedi3_core/src/p2p/discovery.rs`,
`crates/fedi3_core/src/p2p.rs`, `docs/it/p2p_network.md` and
`docs/p2p_network.md`.

**Acceptance criteria:** with the relay off and the peer online, a 1:1 call
starts and rings within the timeout; the share of calls requiring the relay
drops below 10% under normal conditions (measured in F0).

**Risks:** expired or forged records → signature and TTL verified; no implicit
trust in announced addresses.

### 4.3 Status and verification (18 November 2026)

**Design note.** The plan proposed a separate `/fedi3/call/1` request/response
protocol. The implementation reuses the existing signed chat envelope and its
delivery path (`crates/fedi3_core/src/chat.rs`): a call signal (`op == "call"`)
is sent as a direct libp2p request first, the relay is the fallback after a
300 ms head start, and the mailbox store is the durability fallback. The UI
contract does not change. A separate protocol would have duplicated signing,
encryption and retry logic without adding reachability.

- direct delivery: `send_envelope_to_peer` → `p2p_request` over the peer's
  libp2p connection;
- relay fallback: HTTP POST to the relay inbox, unchanged;
- presence: `crates/fedi3_core/src/p2p/discovery.rs` publishes and verifies a
  signed `{actor, peer_id, addrs, issued_at, expires_at}` record with a short
  TTL;
- measurement: `/_fedi3/net/metrics` reports `chat.direct_total`,
  `chat.relay_total` and `chat.queued_total`; `/_fedi3/net/metrics.prom`
  exports `fedi3_core_chat_direct_total`, `fedi3_core_chat_relay_total` and
  `fedi3_core_chat_queued_total`.

**Acceptance criterion:** with the relay off and the peer online, a 1:1 call
rings and connects within the timeout, and the share of envelopes that need the
relay stays below 10% in normal conditions. Verification on 18 November 2026,
PC (`e2epc`) ↔ Android (`redhunt07`, Xiaomi 2201123G, device `faac8ac`):

| Scenario | Result |
| --- | --- |
| Relay container stopped, both peers online on the same LAN, audio call from the PC | PASS: the phone rings, accepts and connects; the PC reports `RTCPeerConnectionStateConnected` with RTP flowing both ways; `chat.direct_total` rose from 2 to 31 while `chat.relay_total` stayed at 1 |
| Relay container stopped, phone on mobile data (different network) | documented limitation: with no direct libp2p path the invite is stored in the mailbox (`chat.queued_total` rises) and the call does not ring within the timeout; the relay remains the fallback for that case |
| Relay restarted, both peers back on the LAN, second call | PASS: rings and connects; `chat.direct_total` 37 → 71 with `chat.relay_total` +1, i.e. about 97% of envelopes delivered without the relay |

**Conclusion:** the F2 code closes the relay dependency for call setup whenever a
direct libp2p path exists, and the metric makes the remaining share visible
instead of guessed.

## 5. Phase 3 — Scalable conference (8 weeks)

**Problem:** the mesh (`call_screen.dart:62, 432-530`) multiplies upload and
encoders by N-1. At 5 participants that is ~2 Mbps upload; at 8 about 3.5 Mbps,
unsustainable on mobile.

**Decision needed before starting (see §11):** must group media stay E2E, or
may it pass through a forwarding node?

**Proposed design:**

- **Threshold**: E2E mesh up to 4 participants (default, no change).
- **Above the threshold**: conference with a node doing RTP forwarding without
  transcoding (SFU-lite), implemented in the Rust core with the existing
  `webrtc` crate:
  - one `RTCPeerConnection` per participant to the host;
  - `TrackRemote` → `TrackLocalStaticRTP` to forward audio and video;
  - SSRC/sequence rewriting, PLI/NACK handling, one upload stream per
    participant and N-1 down;
  - no decode/encode: better CPU and quality than a mixer.
- **Host**: the core of the participant starting the conference, with election
  and fallback to another participant if the host fails (`conference_host`
  signal with generation). Alternatively, host on the relay for public
  conferences: evaluate in F3, not earlier.
- **New signals** (additive): `conference_start`, `conference_join`,
  `conference_roster`, `conference_host`, `conference_end`.
- **E2E**: with an SFU media is decrypted and re-encrypted per leg, so it is
  not E2E. Show it in the UI ("media routed by the host") and document it. If
  the plugin ever exposes insertable streams/SFrame, E2E can be restored
  without changing the architecture.

**Files:**

- new `crates/fedi3_core/src/sfu.rs` (or `sfu/` module with forwarding, RTP,
  RTCP);
- `crates/fedi3_core/src/p2p.rs`: conference signals;
- `app/lib/ui/screens/call_screen.dart`: conference mode, roster, E2E/non-E2E
  badge;
- `app/lib/services/call_media_policy.dart`: per-stream bitrate in conference
  (no longer per-peer mesh);
- `app/lib/services/call_ice_config.dart`: ICE for the host;
- Rust tests with 4-8 loopback peers; widget tests for the threshold;
- `docs/it/media_codec.md` and `docs/media_codec.md`: conference policy.

**Acceptance criteria:** 6-participant conference with one upload stream per
peer, frame drop < 5% on desktop, < 10% on mobile; host CPU sustainable; host
failure handled with re-election or clean shutdown.

**Risks:** RTP/RTCP complexity; that is why the phase sits behind the
`p2p.conference_enable` flag and the mesh remains the default.
### 5.1 Spike results (18 November 2026)

The forwarding core is implemented as `crates/fedi3_core/src/sfu.rs` and
verified with loopback conferences before any UI work:

- one peer connection per participant, the host is the offerer;
- inbound `TrackRemote` packets are copied to the other participants through
  `TrackLocalStaticRTP`, re-tagged per leg with the SSRC and payload type that
  leg negotiated (VP8 = 96, Opus = 111), never decoded or re-encoded;
- PLI every 2 s on video sources so a late joiner receives a keyframe;
- only VP8 and Opus are offered, so every leg uses a payload type the host
  controls;
- participants joining later trigger renegotiation offers for the peers already
  in the room, returned by `SfuHost::join`.

Measured with `cargo test -p fedi3_core sfu -- --nocapture` (debug build, five
loopback participants, one video stream):

| Test | Result |
| --- | --- |
| `forwards_video_to_every_other_participant` | PASS: 3 participants, 30 packets from one peer, each of the other two received all 30 |
| `forwards_at_conference_scale` | PASS: 5 participants, 1200 forwarded packets / 1.14 MiB in 930 ms (600 ms of that is the sender's pacing), process CPU 0.36 s, every receiver got 300 packets, exactly one copy per receiver |

The spike proves the forwarding path and its cost; the remaining F3 work is the
integration: `conference_*` signals, host election, the conference mode in the
call screen with the "media routed by the host" badge, per-stream bitrate and
the real 6-participant test.
### 5.2 Conference signalling and host state machine (18 November 2026)

`crates/fedi3_core/src/conference.rs` adds the signalling layer the spike
lacked:

- the `conference_*` actions (`start`, `join`, `offer`, `answer`, `candidate`,
  `roster`, `host`, `end`) travel in the existing signed chat envelope
  (`op == "call"`), so no new wire protocol and no new client polling endpoint;
- the local account is either the host (it runs the `SfuHost`, offers media to
  every participant and renegotiates when someone joins) or a guest (it relays
  its client's answer and candidates to the host and exposes the host's offer
  and candidates to the app);
- self-sync copies of our own signals are ignored, so a host does not reprocess
  its own offers;
- the feature sits behind `p2p.conference_enable` (default off): with the flag
  off, `start` and `join` fail cleanly and the E2E mesh stays the default;
- the local app drives its client through `GET /_fedi3/conference/state`,
  `GET /_fedi3/conference/poll`, `POST /_fedi3/conference/start`,
  `POST /_fedi3/conference/join`, `POST /_fedi3/conference/answer`,
  `POST /_fedi3/conference/candidate` and `POST /_fedi3/conference/leave`
  (all internal-token protected).

Verified with a loopback test (`cargo test -p fedi3_core conference`): the host
starts, the guest joins through the real signals, the offer/answer/ICE exchange
runs through the state machine, and 20 video packets sent by the host client are
forwarded to the guest client (PASS). Remaining F3 work: the Flutter conference
mode (roster, "media routed by the host" badge, per-stream bitrate) and the real
6-participant test on PC and Android.
### 5.3 App integration and real verification (18 November 2026)

The Flutter client now drives the conference through the core:

- `p2p.conference_enable` is exposed as a setting ("Scalable conferences
  (SFU)") and sent to the core; the flag gates **hosting**: with it off every
  group call started on that device stays the E2E mesh, so the mesh remains the
  default. Joining a room is not gated, because a guest only has to accept an
  invite and connect to the host SFU;
- `CoreApi` gained the conference calls (`startConference`, `joinConference`,
  `answerConference`, `addConferenceCandidate`, `pollConference`,
  `conferenceState`, `leaveConference`);
- the call screen has a conference mode: the host starts the room, applies the
  core offer, answers through the core and polls for roster and ICE; a guest
  joins when the thread screen shows the `conference_start` invite, applies the
  host offer and answers the same way; the grid labels each forwarded tile with
  the participant it belongs to (the SFU names tracks `<actor>-Video`/`-Audio`)
  and the call bar shows "Media routed by the host · not end-to-end encrypted".

Real verification on the PC (account `e2epc`, group thread with
`redhunt07`, flag on, release build):

| Check | Result |
| --- | --- |
| Start a video call in the group | PASS: the core reports `role: host`, an active room and the two participants |
| Host client to SFU | PASS: `connected: ["…/users/e2epc"]`, i.e. the Flutter/libwebrtc client completed ICE and DTLS with the Rust SFU |
| UI | PASS: title, "2 · 00:00", roster tile for `redhunt07`, the non-E2E badge and the local preview |
| End call | PASS: the room becomes inactive, no error in the app log |

### 5.4 Conference scale and host election (18 November 2026)

- the six-participant forwarding test is now the scale case: 1500 packets
  (1.43 MiB) forwarded to five receivers in 920 ms with 0.43 s of process CPU,
  exactly one copy per receiver and **100 % delivery** (300/300 packets for every
  receiver) on loopback;
- hosts announce themselves with a `conference_host` heartbeat (only to
  participants whose peer connection is actually connected, so an idle
  conference does not flood the mailbox);
- a guest that has not heard from the host for 15 s promotes itself when it is
  the lowest participant in the roster excluding the dead host, bumps the
  generation, creates the SFU and offers media to its own client; the app
  detects the role change in its poll, drops the connection to the dead host and
  applies the new offer. Verified with a Rust test: the guest announces itself
  with generation 2, the state flips to `host` and a self offer is produced.

The Android APK (`app-arm64-v8a-release.apk`) is rebuilt with this client code
and is ready to install; the real guest test is still pending because the test
device was disconnected from USB during the session.
### 5.5 Android client fixes found by the real test (19 November 2026)

Testing the guest path on the phone exposed two client bugs, both fixed:

- **Crash when answering.** The Rust SFU serializes ICE candidates as
  `RTCIceCandidateInit`, whose serde model is camelCase (`sdpMid`,
  `sdpMLineIndex`), while the Flutter client read `sdp_mid` /
  `sdp_mline_index`. Every candidate therefore reached libwebrtc with a null
  m-line index and `nativeAddIceCandidate` aborted the process (SIGABRT in
  `libjingle_peerconnection_so.so`). The client now reads both spellings and
  skips a candidate without an index, and the core normalizes the candidate
  JSON to the camelCase names before deserializing it; a unit test pins both
  spellings.
- **Conference promotion on the callee.** A group call started by a device
  with the flag off is a mesh call, but a callee with the flag on used to
  promote itself to a conference. Conference mode is now decided by the caller
  only: an incoming call follows the invite, and the flag gates only calls
  started on that device.

After the candidate fix, subsequent accepted test calls did not reproduce the
Android candidate abort. See the two-device evidence below; absence of that
crash does not prove all native resource problems are resolved.

### 5.6 First real two-device conference (19 November 2026)

The conference was then run for real between the PC (host) and the Android
phone (guest) and the media path was verified in both directions: the phone
rendered the PC camera and the PC rendered the phone camera, with the
"media routed by the host" badge on both clients. The test exposed five more
defects, all fixed:

- **The host never received the new participant's media.** The SFU creates a
  forwarding leg for the guest's tracks on every existing participant,
  including the host's own client, and signals it as a renegotiation offer.
  The host's client cannot receive that offer through the chat envelope it
  sends to itself, so the offer now lands in the poll state and the host's
  client applies and answers it. Without this the host saw the guest's tile
  but no video.
- **Tile labels.** The forwarded stream is named `conference-<actor>`; the
  receiving plugin may hand an opaque track id, so the client now derives the
  participant from the stream id and the tiles show the actor name instead of
  `sfu-<uuid>`.
- **Screen sharing inside a conference.** The conference upload is a single
  sender towards the host; the screen track now replaces the camera on that
  sender and the camera is restored when the share stops, so the host's SFU
  forwards the screen like any other media. Previously the share only touched
  the mesh senders and the conference kept sending the camera.
- **Camera switch message.** The Android plugin returns `false` even when the
  camera did switch, so the client no longer reports a failure for a
  successful switch; only an exception is treated as an error.
- **Guest left on a dead call.** When the host ends the room the guest's poll
  sees the room inactive and now closes the call screen instead of leaving a
  frozen call with no media.

Two Linux limits remain and are documented in `docs/media_codec.md`: the
portal may ask twice for the source (the native plugin opens two sessions),
and the captured frames are black on KDE Plasma Wayland (a pre-existing
capture-path failure, reproduced even with `GDK_BACKEND=x11`; that variable is
not a verified workaround). Source inspection identified two separate native
capturers, one for enumeration and one for actual capture, rather than one
portal per requested audio/video track. Disabling Linux system audio did not
fix it and has been reverted. Repeated taps are now guarded independently.

A PC run also aborted with `FD_SETSIZE` on 19 November at 02:13. The cause is
not established: another run measured 186 descriptors before a call, 222 during
it, and 186 afterwards. Native conference peers are now disposed on all teardown
paths, including close failures; this is resource hygiene, not proof of fixing
the abort. The SFU's periodic PLI task is now owned alongside its forwarding
task and aborted when its participant leaves, including a concurrent track
callback. A loopback regression checks both tasks have finished after leave.
F3 remains open for Linux capture and repeated-call validation.

Native follow-up must be reproducible: pin the libwebrtc commit, keep the patch
and build recipe under version control, and consume the resulting artifact
without editing the shared pub cache. The candidate design is a Wayland screen
source list that does not start an enumeration capturer, leaving consent and
selection to the actual capturer. Placeholder source compatibility still needs
verification against the pinned PipeWire implementation; this is not yet an
implemented fix. Acceptance requires one consent dialog on fresh launch,
nonblack frames at the remote device, cancellation/retry, repeated start/stop,
and an X11 regression check. A returned video track alone is not evidence that
frames were captured.

## 6. Phase 4 — Call continuity (2 weeks)

**Problem:** today only ICE restart, at most 2 attempts
(`call_screen.dart:103, 545-564`). The call drops on network change.

**Design:**

- add a monotonic `generation` to call signals;
- on ICE failure, the client sends `renegotiate` with a higher generation;
- the peer accepts only newer generations, ignores stale ones;
- 20 s recovery window, then clean shutdown;
- UI: "reconnecting" state with countdown, not an immediate error.

**Files:** `crates/fedi3_core/src/chat.rs` (generation validation),
`app/lib/ui/screens/call_screen.dart` (state and timer),
`app/test/widget/call_screen_test.dart`.

**Real test:** Wi-Fi↔LTE switch during a call; public IP change; 10 s network
loss and return.

**Acceptance criteria:** call maintained in ≥80% of network changes in the test
matrix; no zombie calls after the 20 s window.

## 7. Phase 5 — Device revocation (3 weeks)

**Problem:** multi-device identity is solid, but there is no formal revocation.

**Design:**

- `devices` table with device certificate and state;
- revocation record signed by the account key, distributed via spool and DHT;
- devices reject messages signed by revoked devices;
- UI: device list, revocation with confirmation.

**Files:** `crates/fedi3_core/src/social_db.rs`,
`crates/fedi3_core/src/device_sync.rs`, `crates/fedi3_core/src/chat.rs`,
`app/lib/ui/screens/` (security section), `docs/it/multi_device_sync.md` and
`docs/multi_device_sync.md`.

**Acceptance criteria:** a revoked device neither sends nor receives messages
and does not join calls; revocation propagates to other devices within one
sync cycle.

## 8. Phase 6 — Sidecar gate (2 weeks, decision only)

Nothing is implemented: with the numbers from F0-F4 we decide whether an
external media engine is needed for very large conferences (>16 participants)
or for recording/multistream. If F3 numbers suffice, the gate closes without a
sidecar and the plan ends.

## 9. Compatibility and rollout

| Component | Old client | New client | Notes |
| --- | --- | --- | --- |
| Relay without new env | works | works | static TURN unchanged |
| Relay with `TURN_SECRET` | works (temporary credentials accepted by coturn) | works | coturn switches to `use-auth-secret`: static `--user` accounts are ignored |
| Core with direct signalling | works via relay | works | direct is an optimisation, not a requirement |
| Conference SFU | mesh, ignores new signals | conference | new signals are additive |
| Handover | ICE restart as today | handover | generation ignored by old clients |

Release rules: one phase per release, feature flag off by default where
behaviour changes (conference, handover), EN/IT release notes and CHANGELOG.
No reference suite name in commit messages.

## 10. Test and real verification plan

### 10.1 Network matrix

| Scenario | Expected |
| --- | --- |
| LAN | direct call, host ICE |
| Home NAT | direct or srflx |
| Mobile CGNAT | TURN with temporary credentials |
| VPN | TURN TCP |
| UDP blocked | TURN TCP, no crash |
| IPv6-only | direct IPv6 |
| Wi-Fi↔LTE switch | handover within 20 s |
| Relay off, peer online | direct call (F2) |
| Relay off, peer offline | message spooled, call when back online |

### 10.2 Devices

Android 12/13/14 (screen share, call, conference), iOS (call, conference),
Linux desktop (X11 and Wayland screen share, conference), Windows (call,
screen share), two desktops on a LAN.

### 10.3 Commands and harness

```bash
cargo test -p fedi3_core --lib p2p
cargo test -p fedi3_core --test p2p_chat
cargo test -p fedi3_relay --lib turn
cd app && flutter test test/unit/call_ice_config_test.dart
cd app && flutter test test/widget/call_screen_test.dart
scripts/relay_smoke_test.sh https://relay.example.com "$ADMIN_TOKEN"
scripts/call_baseline.sh   # new F0 harness
```

### 10.4 Evidence required per phase

Relay and coturn logs, `/_fedi3/net/metrics`, client screenshots, a recording
of a real call, a PASS/FAIL/NOT RUN table. No phase closes on unit tests
alone.

## 11. Decisions

### 11.1 Recorded on 17 November 2026

- **Group E2E:** E2E mesh up to 4 participants; above 4 the SFU is used with an
  explicit UI notice that media is routed by a node.
- **Starting point:** F1, i.e. per-user TURN (3.1) and Android screen sharing
  (3.2) before everything else.

### 11.2 Still open before F3

1. **Group E2E**: accept that above 4 participants media passes through a
   forwarding node (not E2E, declared), or cap the mesh at 4 and defer the
   conference?
2. **Conference host**: participant (decentralised, no new infrastructure) or
   relay (reliable, requires one more UDP port)?
3. **TURN**: can coturn be updated with `use-auth-secret` on existing servers
   without interrupting ongoing calls?
4. **Android screen sharing**: enable for all supported versions or only API
   29+ for system audio?
5. **Device revocation**: needed now or can it wait after F4?

The answers change only F3 and the order of F5, not F1 and F2. The decisions
recorded above close points 1 and 2 of this list.

## 12. Definition of Done

A phase is complete when:

- behaviour is implemented behind a flag and documented EN/IT;
- unit and integration tests pass, with no disabled tests;
- the real verification of §10 is recorded with evidence;
- no regression in 1:1 calls, chat, federation and relay;
- F0 metrics show the expected improvement, or the gap is explained;
- no occurrence of the reference suite name in code, docs, commits or
  changelog;
- the diff is reviewed by a second person and rollback is documented.

## 13. What we do not do in this plan

- We do not replace the core with the reference suite daemon.
- We do not migrate chat to Git: the relay spool stays.
- We do not adopt SIP as internal signalling.
- We do not depend on someone else's name server or blockchain.
- We do not add an external media server: the SFU, if needed, lives in the
  Rust core.

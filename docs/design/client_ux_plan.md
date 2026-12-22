# Fedi3 — Client relaunch plan (UX/IA)

Date: 2026-11-01. Last status update: 2026-11-09, client 0.11.9+2012.
Status: adopted; steps 0–7 are implemented in the 0.11.x client, step 8 is in
progress. Sections 1–9 describe the plan; sections 10–12 track the current
client and the remaining work.

## 1. Starting point

This section describes the client at the start of the relaunch (2026-11-01).

The client was **not yet appealing**. The problem was not Flutter: it was the
product.

Defects observed in the live verification:

- onboarding was an administrator panel (bind, internal token, relay WS,
  domain) instead of a "choose a name and start" flow;
- the desktop timeline opened four columns with misleading labels: the "Local"
  column actually showed the follow feed, "Social" was empty without P2P;
- the profile showed raw activities (`EmojiReact`, `Like`, `Follow`) mixed with
  notes, without Post/Replies/Media tabs;
- follower/following lists were missing, as were pagination and useful empty
  states;
- settings were present but hard to discover, without internal search or a clear
  hierarchy;
- no visual identity, no guided onboarding, no account recovery path explained
  to the user;
- chat was technically E2E but incomplete: attachments, reactions, threads and
  read status were missing.

The problem was **information architecture, flows and finish**, not the language.
Rewriting without solving these points would produce the same product at a
higher cost.

## 2. Design principles

The target is a structured, readable client, not a dense one.

Adopt:

- settings taxonomy (Account, Profile, Follow requests, Saved, Privacy, Security,
  Moderation, Networking, Relays, UI, Translation, Audio, Backup, Advanced,
  Updates) with subpages;
- profile with tabs (Posts, Replies, Media) and clickable counters;
- optional multi-column layout, not the default layout;
- composer always reachable, with visibility, attachments, emoji and an MFM toolbar;
- unified search with filters and history;
- grouped and filterable notifications;
- chat with attachments, reactions, threads and read status.

Avoid:

- visual density and too many options at first sight: a new user gets lost;
- dependence on a centralized multi-user server: Fedi3 is single-user per core,
  so "login/registration" must be redefined (see §4);
- the all-web model: Fedi3 has a local core and a relay; the desktop client is an
  advantage, not a limit.

Target positioning: structured information architecture, simple initial flows and
optional advanced layout. Fedi3's advantage remains P2P/relay: the client must
feel normal before explaining it.

## 3. Language and platform: proposal

Do not rewrite now. Reasons:

- Flutter covers desktop, mobile and (with limits) web with a single codebase; the bottleneck
  is the product, not the runtime;
- the Rust core and the protocol are the asset: they must be stabilized with a documented client
  API, not rewritten;
- a complete rewrite would cost 2–3 months and freeze UX fixes.

Two-track proposal:

- **Track A (now)**: redesign of IA and flows in the existing Flutter client, step by step
  (§6). Every step is releasable and testable.
- **Track B (later)**: if web distribution is needed, a separate web client
  (React/TS or Svelte) that consumes the same API, sharing design tokens and not
  code. It is not a rewrite of the desktop: it is a second client.

If another language were chosen in the future, the condition is to have first
a stable and documented API: without that, every client stays coupled to the internal
endpoints.

## 4. Authentication: the architectural point to clarify

Today Fedi3 is **single-user per core**: the identity is a key, not an account with
a password. The app and the core run on the same machine and share an internal
token. This is not a multi-user web session model.

Three options, in order of cost:

1. **Local profile (recommended now)**: "registration" = identity creation
   (username + relay, advanced options hidden); "login" = import a backup or
   connect to an existing instance (URL + token). One local profile is stored per
   installation; a profile switcher is not exposed yet. No changes to the core.
2. **Remote access to the core**: the core exposes a client API authenticated with a bearer
   token over TLS, so a web client can connect to a remote instance. It requires
   CORS, dedicated tokens, OpenAPI and revocation.
3. **Multi-user in the core**: a multi-user backend change
   (multiple identities, sessions, permissions). Deferrable.

Recommendation: start from (1), design the API to make (2) possible, do not
promise (3) until there is real demand.

## 5. Target information architecture

Routes and screens, in implementation order:

- `/welcome` — choice: create identity, import backup, connect instance.
- `/signup` — username, recommended relay, collapsed advanced options, mandatory and
  downloadable recovery code.
- `/login` — import backup, connect URL+token, recovery code.
- `/home` — single feed with Home/Following/Discover/Federated tabs, persistent
  composer, infinite scroll, filters, media.
- `/explore` — unified search (posts, users, hashtags), filters, history.
- `/notifications` — groups by type, filters, mark as read, real-time.
- `/messages` — conversation list, threads, attachments, reactions, read status.
- `/@user` — public profile with Post/Replies/Media tabs, follow, mute, block,
  report.
- `/me` — personal profile with tabs and editing, paginated follower/following lists.
- `/settings` — hub with subsections: Account, Profile, Follow requests, Saved,
  Privacy, Security, Moderation, Networking, Relays, UI, Translation, Audio,
  Backup, Advanced, Updates.
- `/settings/*` — one page per category, with explicit save and core restart
  where needed.

Cross-cutting rules: no token/bind at first sight; every screen has an empty
state, an actionable error and a loading state; no raw activity shown
to the user except in "Show raw".

## 6. Step plan

Every step is a verifiable release; estimates are indicative (1 developer).

| Step | Content | Dependencies | Estimate | Acceptance criterion |
|---|---|---|---|---|
| 0 | UX audit, design tokens, navigation and route skeleton, startup gate | — | 2 d | routes and empty states present; no functional regression |
| 1 | Guided registration, recovery code, login (backup/connect), profile switcher | current config API | 3 d | new user publishes within 5 minutes without touching tokens |
| 2 | Single home with tabs, persistent composer, infinite scroll, media | core timeline | 4 d | usable feed on desktop and mobile; no misleading column |
| 3 | Own and other users' profiles with tabs, paginated lists, profile editing | relationships | 4 d | correct tabs and lists; consistent follow/unfollow |
| 4 | Settings with complete taxonomy, internal search, safe saves | existing screens | 3 d | all categories reachable in ≤2 taps |
| 5 | Unified search with filters, history, remote lookup | search API | 3 d | post/user/hashtag results; local fallback |
| 6 | Grouped notifications, filters, mark-read, real-time | event stream | 3 d | correct groups and filters; consistent badge |
| 7 | Complete chat: attachments, reactions, threads, read state | chat API | 3 d | conversation with media and read status |
| 8 | Finish: onboarding tour, accessibility, themes, i18n, shortcuts | — | 3 d | basic accessibility audit passed |

Total ≈ 28 days; the first three steps (0–2) already give a presentable client.

## 7. Backend work needed in parallel

| Item | Status | Notes |
|---|---|---|
| Stable and documented client API (OpenAPI) | delivered | [`openapi.yaml`](../openapi.yaml) (1.1.0) documents every core and relay route, marks the client-token operations with `x-fedi3-client-scope` and validates as OpenAPI 3.1; CI checks the markers against the core allowlist. Typed per-endpoint error schemas are still generic. |
| Auth for remote access | delivered | Scoped, expiring client tokens with revocation, rotation, self-logout and a CORS allowlist; see [remote_access.md](../remote_access.md). An app screen to manage tokens is still missing. |
| Pagination for followers/following and notifications | delivered | Profile outbox and relations are paginated; notifications use a server cursor. |
| Filtered profile feed | delivered | Notes, replies and media tabs. |
| Grouped notifications and mark-read | delivered | Grouping by actor/type and date, mark-all-read. |
| Chat attachments and read status | delivered | Attachments with preview, reactions and read state. |
| Moderation | partial | Blocked actors/domains are configurable; mute/block/report per actor are not yet uniform in the UI. |

## 8. Risks and metrics

Risks: redoing the IA without user testing; introducing multi-user too early;
duplicating clients (desktop + web) without a shared API; regressions in P2P
functions during the restyling.

Metrics to measure: time to first post, success of the main tasks
(post, follow, reply, search), crash-free sessions, D1/D7 retention,
average time to find a setting.

## 9. Delivered entry gate

Steps 0–2 were delivered: navigation skeleton, guided registration/login and the
tabbed home. They were the entry gate and the most visible defect. The OpenAPI
specification was started in parallel; client-specific endpoints still need work
before the client is fully decoupled from internal endpoints.

The sequence remains valid: keep the taxonomy and the flows, not the density, and
keep Flutter until the IA is stable.

## 10. Current client (0.11.9+2012)

The shipped client is a desktop and mobile app with a structured, tabbed
interface built on the Aurora design system: deep neutral surfaces, violet/cyan
accents, an overlaid profile header and a navigation rail with Timeline, Search,
Chat, Notifications, Relays, Settings and Account. It is no longer the
administrator panel described in §1.

| Desktop | Android |
|---|---|
| ![Fedi3 desktop timeline](../assets/screenshots/desktop-timeline.png) | ![Fedi3 Android timeline](../assets/screenshots/android-timeline.png) |
| ![Fedi3 desktop end-to-end encrypted chat](../assets/screenshots/desktop-chat.png) | ![Fedi3 Android chat](../assets/screenshots/android-chat.png) |

Current behaviour by area:

| Area | Behaviour |
|---|---|
| Timeline | Home, Following, Discover and Federated tabs; filters; infinite scroll; federated media; composer with visibility, attachments and MFM toolbar. |
| Profiles | Banner behind the avatar, clickable counters, Posts/Replies/Media tabs, paginated outbox and follower/following lists with follow/unfollow. |
| Chat | Chat bubbles with delivery/read check marks, E2E badge, recipient picker from mutual followers, group creation from the same screen, owner/admin/member roles, rename only for groups, message deletion, attachments, reactions, replies, forwarding, pinned messages, invite links, typing and presence. |
| Calls | E2E 1:1 and group audio/video calls over WebRTC, automatic TURN from the relay, screen sharing with microphone and PC system audio as separate tracks, selectable audio devices, ICE restart and a manual Retry action. Android/iOS switch between front and back camera; the Linux bridge reports `NotImplemented` for that switch. |
| Notifications | Grouped and filterable notifications, mark-as-read, real-time updates and three bundled sounds: timeline activity, chat and incoming call. Android uses a keep-alive foreground service with Android 15-compatible types. |
| Settings | Hub with Account, Profile, Follow requests, Saved, Privacy, Security, Moderation, Networking, Relays, UI, Translation, Audio, Backup, Advanced and Updates; push is under Security on mobile. Announcements open from the app bar. |
| Search | Posts, users and hashtags; all/local/relay source filter; persistent history with chips and clearing; global chat search. |
| Mobile | Android and iOS builds, UnifiedPush/APNs provisioning, notification sounds, single-task navigation, camera switching in video calls. |
| Updates | Verified client updates (SHA256) for the Linux AppImage, Windows ZIP and Android APK. |
| Accessibility | Keyboard shortcuts (Ctrl+1…7, Ctrl+N, Ctrl+F, Esc), accessible rail labels and empty/error states. |
| Localization | Bilingual English/Italian UI with ARB parity. |

More screens:

| | |
|---|---|
| ![Fedi3 desktop notifications](../assets/screenshots/desktop-notifications.png) | ![Fedi3 desktop settings](../assets/screenshots/desktop-settings.png) |
| ![Fedi3 composer](../assets/screenshots/desktop-composer.png) | ![Fedi3 Android profile](../assets/screenshots/android-profile.png) |

![Fedi3 desktop tour](../assets/screenshots/fedi3-desktop-tour.gif)

## 11. Progress status (2026-11-09)

| Step | Status | Notes |
|---|---|---|
| 0 — Audit, design tokens, skeleton, startup gate | completed | Aurora theme, custom rail, routes, empty states; a declarative router is still missing. |
| 1 — Guided registration/login, recovery | completed | identity/relay in the foreground, quick login from URL+token, collapsed advanced options and recovery code dialog. |
| 2 — Single home with tabs | completed | Home/Following/Discover/Federated, full-screen composer from the rail and mobile FAB. |
| 3 — Own/other profiles | completed (base) | banner overlay, counters, Posts/Replies/Media tabs, media grid, outbox pagination; advanced media filters are missing. |
| 4 — Settings | completed (visual) | grouped hub with icons and subpages; internal settings search is missing. |
| 5 — Search | completed (base) | posts/users/hashtags, source filter, persistent history; time filters are missing. |
| 6 — Notifications | completed | filters, mark-all-read, grouping by actor/type and date, real-time badge. |
| 7 — Chat | completed | threads, attachments with preview, reactions, read state, E2E badge, E2E calls, audio/video notes, search, forwarding, pinned messages, invite links, chat bubbles with check marks, group roles and deletion. |
| 8 — Finish | partial | shortcuts, accessible rail, particles, announcements, compact notifications, saved offline posts, drag-and-drop composer and presence; a full contrast audit and complete keyboard navigation remain. |

The 0.11.x cycle also delivered: neon logo and launcher icons,
continuous particle effects in the navigation rail, federation consistency for
pending follows and profile pages, migrated outbox normalization and relayed P2P
addresses.

## 12. Next steps

- Build the web client against the OpenAPI specification and keep it a second
  client, not a rewrite of the desktop.
- Run a full contrast/accessibility audit and complete keyboard navigation.
- Add internal settings search, advanced media filters and time filters in search.
- Verify external TURN bridges and 1:1/group calls on real networks and devices.
- Keep Android battery and background-notification work measurable (CPU, GPU, RAM)
  without weakening the P2P/relay security model.


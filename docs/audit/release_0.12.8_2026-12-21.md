# Fedi3 0.12.8 release verification — 2026-12-21

## Published source and packages

Stable/latest [v0.12.8](https://github.com/redhunt07/Fedi3/releases/tag/v0.12.8)
was published at 2026-12-21T00:05:10Z from
`bb55b4964ca0e73d0b4c85df9fb5ca38d18a8e67`.
Flutter version is 0.12.8+6043; Android arm64 code 8043, x86_64 code 10043.
[Release pipeline](https://github.com/redhunt07/Fedi3/actions/runs/50694165866):
all 14 jobs passed, including AppImage startup on Ubuntu 22.04 and 24.04.
Android required a retry after Maven Central HTTP 429; the retry succeeded.
The earlier release run was cancelled before publication to fix native assets.
Published assets and the shared checksum file were downloaded and all five
package SHA256 checksums matched, including the Debian package used on this PC.
Windows ZIP contains the UI, core DLL and cnativeapi DLL; both APKs contain the
core for their advertised ABI. No published tag or asset was overwritten.

## Desktop recovery and upgrade

CMake tested whether Flutter native assets existed at configure time, before
flutter_assemble produced them. This omitted libcnativeapi.so/cnativeapi.dll.
Linux and Windows now install the native-assets directory unconditionally,
matching the Flutter template; packaging checks require the native API library.

The first local Flatpak was incomplete. A later local source package also
crashed in the LuaJIT media dependency. Several local full builds terminated
with exit 137; their exact cause was not established. The installed package
was therefore assembled from the verified CI Debian bundle at bb55b49, using
its coherent core, UI, native API and media dependency closure (mpv/Lua 5.2).
The matching Flatpak NVIDIA 620.85.02 runtime was installed. User data and
keyring scope remain org.fedi3.client. The launcher opened a rendered timeline;
the window was outside the reported monitor area and was moved into view.
A window capture confirmed real UI and media, not merely a running core.
The unsupported C locale prevented tray initialization in the CLI launch;
this falls back to normal window-close behavior.

The installed 0.12.8 core passed database integrity, identity/private-key and
P2P-key preservation checks. All 6 following records and 7 followers matched
the pre-upgrade backup. Actual profile results:

| Actor | Posts | Replies | Items with media |
| --- | ---: | ---: | ---: |
| redhunt07 | 4 | 1 | 3 |
| peppenamir | 1 | 2 | 0 |
| panormus on Fedi3 Palermo | 1 | 3 | 1 |
| panormus on Sharkey Palermo | 9 | 114 | 36 |

The user's Ciao mondo is present. Discovery returned three pages of 50 unique
items (150 total); suggestions excluded self and all followed accounts.
Combined search returned HTTP 200. Existing PNG and voice-note bytes matched
pre-upgrade SHA256 digests.

## Physical Android device

The existing 0.12.6/8041 installation was upgraded in place with adb install -r
first to the candidate and then to the exact published arm64 APK 0.12.8/8043.
No uninstall, profile reset or key rotation occurred. The published APK SHA256
is fcf05f1328f16f39dba326c4fd78854851faa8f4d150e4b675190c86232dbe03.
The installed certificate matches the previous channel: SHA256
8c5edc19a0015c1a7eebce7a1565a3e4f28b6d900cdd53c77a281d67b3a8471b.
This is an Android Debug certificate, not a production signing identity.
Actor, DID and P2P peer ID were preserved; the running core reports 0.12.8
and the local outbox contains Ciao mondo. A screenshot confirmed the Panormus
image in the timeline. The user opened Search and entered s: UI hierarchy and
screenshot confirmed Tutti selected, matching results and no network/503 error.
ADB input taps did not navigate the device; this UI step was performed by the
user rather than claimed as successful automation.

Forced WSS/TCP443 P2P requests to the physical phone succeeded for its outbox,
PNG (65,681 bytes) and voice note (108,820 bytes), with exact expected hashes.
Immediately after Wi-Fi loss, a probe failed during reservation retry backoff;
after reservation recovery the same probe passed. Cellular testing was NOT
possible: both SIM slots reported OUT_OF_SERVICE and no default network existed
with Wi-Fi disabled. Wi-Fi was restored to its original enabled state.
This verifies P2P through a relay, not a direct NAT hole-punch cellular path.

## Relay deployments and backups

Both fedi3.redhunt07.ovh and fedi3.palermo.nohost.me now run relay, P2P infra
and push gateway 0.12.8 images tagged v0.12.8-61e1f22. The Rust source trees
are identical between 61e1f22 and published bb55b49; subsequent commits concern
packaging, CI and documentation. Both server checkouts were aligned to bb55b49,
preserving private configuration and unrelated local customizations.

Fresh database/media/config/key backups were made before deployment. Each
PostgreSQL dump was restored into an isolated database (33 tables each).
Candidate services against restored data preserved all original accounts and
signing identity, passed image upload/preview and invalid-poster rejection.
Readiness, authenticated metrics, push health, NodeInfo version and WSS passed
on both production servers. P2P peer IDs and identity files were unchanged.
Bidirectional forced WSS fixtures passed on both relays. Real desktop P2P
outbox/image/voice retrieval also passed with original bytes.

The first VPS rollout rolled back because the script checked a Docker-only
push port on the host. The check was corrected to run inside the container;
the second rollout passed. The YunoHost reverse SSH tunnel and public-key login
work. Password authentication was not enabled and access protections were not
weakened.

## Source checks and update visibility

Local Rust suite: 405 passed, plus four normally ignored tests explicitly
executed (two legacy interoperability, one PostgreSQL quota and one IPFS
bootstrap), all passed. Flutter: 304 passed; analysis and formatting passed.
Audit: zero vulnerabilities, 11 disclosed maintenance/yanked warnings.
The aggregate local gate stopped at a transient crates.io DNS failure in its
legacy step; remaining checks were rerun individually, including the offline
legacy tests. The final published commit passed the full CI graph.

Actual ClientUpdateService checks against live GitHub latest metadata offered
0.12.8 to 0.12.6 Linux, Windows and Android clients with the expected assets;
Android correctly uses the release page and user-confirmed installation.
Announcements EN/IT, website download version/build/feed and Flatpak source
pin/metainfo were aligned after publication. Source metadata/site checks passed.

## Limits

Physical camera/microphone calls, SFU conferences and screen capture were not
end-to-end tested on two physical devices in this pass; widget, protocol and
loopback tests do not establish that coverage. Optional SFU media are accessible
to the host and are not E2EE. Black screen capture remains a known issue on
some Linux/Wayland setups. Android retains the existing debug signing channel.
Cellular transport testing remains pending a working mobile network.
Updates are available to all clients through stable/latest and announcements;
installation on other people's devices still follows their platform's consent
and package-management rules.

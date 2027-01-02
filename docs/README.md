# Fedi3 documentation

Guides for people who use Fedi3, run a relay or work on the code. Every guide has an
[Italian edition](it/README.md). New here? Start with
[Getting started](getting_started.md).

## Use Fedi3

| Guide | What it covers |
| --- | --- |
| [Getting started](getting_started.md) | Install a package, create an account, choose a relay |
| [App guide](app_guide.md) | Every screen of the client, with screenshots |
| [FAQ](faq.md) | Short answers about privacy, platforms and compatibility |
| [Privacy](privacy.md) | What leaves the device, towards whom and when |
| [Content rules](content_rules.md) | What may not be published, how to report it, who decides |
| [Code signing policy](code_signing_policy.md) | What is signed on Windows, by whom, and how to check it |
| [Client updates](updates.md) | How updates are checked, verified and installed |
| [Older Android phones](android_legacy.md) | 32-bit ARM devices and older Android versions |
| [Troubleshooting](troubleshooting.md) | Known problems and how to fix them |

## Run a relay

| Guide | What it covers |
| --- | --- |
| [Server installation](deploy_server.md) | Automatic installation on Debian and Arch |
| [Relay deployment](deploy_relay.md) | Full configuration, TLS, media and monitoring |
| [VPS deployment](deploy_vps.md) | Step by step on a rented server |
| [YunoHost](deploy_yunohost.md) | Relay behind the YunoHost web server |
| [Backup and restore](ops_backup_restore.md) | What to save and how to restore it |
| [Relay directory](relay_directory.md) | How relays are listed, measured and discovered |
| [Relay sync API](relay_sync_api.md) | HTTP exchange between relays |
| [Relay administration](relay_admin.md) | Web panel and the relayctl command-line tool |

## Understand the design

| Guide | What it covers |
| --- | --- |
| [Decentralization model](decentralization.md) | What lives on the device and what the relay sees |
| [P2P network](p2p_network.md) | Discovery, transport and mailbox |
| [Network resilience](network_resilience.md) | Behaviour when relays or peers fail |
| [Post-quantum encryption](post_quantum.md) | Hybrid encryption and signatures: what they cover, formats and limits |
| [Order of the feed](feed_ranking.md) | Highlights and Most recent, the formula, what is never used |
| [Multi-device accounts](multi_device_sync.md) | Linking devices and synchronization |
| [Push-forward receipts](push_forward_receipts.md) | Delivery receipts and mobile wakeups |
| [Media codec](media_codec.md) | Compression, previews and call profiles |
| [Interoperability](interop.md) | Test with Mastodon and Misskey |
| [Protocol compatibility](../PROTOCOL_COMPATIBILITY.md) | Supported ActivityPub behaviour |

## Develop

| Guide | What it covers |
| --- | --- |
| [Contributing](../CONTRIBUTING.md) | Workflow, style and pull requests |
| [Linux build](build_linux.md) | Dependencies and packages |
| [Local core](deploy_core.md) | Run the core, health endpoints, P2P mode |
| [Remote access](remote_access.md) | Client tokens, scopes and CORS |
| [OpenAPI specification](openapi.yaml) | Core and relay HTTP API |
| [Test plan](test_plan.md) | Manual and automatic tests |
| [Release checklist](release_checklist.md) | Gates before publication |
| [Distribution](distribution.md) | F-Droid, AUR, Debian and Flatpak packages |
| [Public website](website.md) | Site, screenshots and deployment |

## Design notes

| Guide | What it covers |
| --- | --- |
| [Client UX plan](design/client_ux_plan.md) | Interface goals and decisions |
| [P2P implementation plan](design/p2p_implementation_plan.md) | Phases for calls and direct links |
| [P2P stack review](design/p2p_reference_review.md) | Comparison with a reference P2P suite |

## Project

| Guide | What it covers |
| --- | --- |
| [Governance](../GOVERNANCE.md) | How decisions are made |
| [Security policy](../SECURITY.md) | Supported versions and private reports |
| [Ethics](../ETHICS.md) | Principles of the project |
| [Code of conduct](../CODE_OF_CONDUCT.md) | Rules of the community |
| [Promotion](promotion.md) | Launch kit and post templates |
| [Changelog](../CHANGELOG.md) | Changes by version |
| [Release notes](releases/) | Text published with each release |
| [Verification reports](audit/README.md) | Dated audits and release evidence |

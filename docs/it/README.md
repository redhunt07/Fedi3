# Documentazione FEDI3

Le guide mantenute sono disponibili in italiano qui e in inglese in
[`docs/`](../README.md). Commenti e docstring del codice sono in inglese.
I rapporti storici in [`audit/`](audit/) possono conservare solo la lingua originale.

## Da qui

- [Primi passi](getting_started.md)
- [FAQ](faq.md)
- [Guida dell'app](app_guide.md)
- [Diagnostica](troubleshooting.md)
- [Screenshot](../../README.it.md#screenshot) del client desktop e Android

## Progetto e comunità

- [Promozione e kit di lancio](promotion.md)
- [Governance](../../GOVERNANCE.md)
- [Etica](../../ETHICS.md)
- [Contribuire](../../CONTRIBUTING.md)
- [Codice di condotta](../../CODE_OF_CONDUCT.md)

## Deploy e operazioni

- [Installazione del server, Debian e Arch](deploy_server.md)
- [Relay Fedi3 su YunoHost](deploy_yunohost.md)
- [Deploy del relay](deploy_relay.md)
- [Deploy su VPS](deploy_vps.md)
- [Core locale e modalità P2P](deploy_core.md)
- [Backup e ripristino](ops_backup_restore.md)
- [API di sync del relay](relay_sync_api.md)
- [Directory dei relay](relay_directory.md)
- [Specifica OpenAPI](../openapi.yaml)
- [Accesso remoto all'API client](remote_access.md)

## Architettura e protocollo

- [Identità e sincronizzazione multi-dispositivo](multi_device_sync.md)
- [Crittografia post-quantum e compressione](post_quantum.md)
- [Modello di decentralizzazione](decentralization.md)
- [Rete P2P](p2p_network.md)
- [Resilienza della rete](network_resilience.md)
- [Revisione dello stack P2P: chiamate, chat, condivisione schermo](p2p_reference_review.md)
- [Piano di implementazione P2P](p2p_implementation_plan.md)
- [Push-forward receipts](push_forward_receipts.md)
- [Interoperabilità](interop.md)
- [Codec e compressione dei media](media_codec.md)
- [Compatibilità di protocollo](../../PROTOCOL_COMPATIBILITY.md)

## Client

- [Build Linux](build_linux.md)
- [Guida dell'app](app_guide.md)
- [Aggiornamenti del client](updates.md)
- [Piano UX del client](client_ux_plan.md)

## Qualità e verifiche

- [Verifica locale per il rilascio, 15 novembre 2026](audit/release_readiness_2026-11-15.md)
- [Procedura di rilascio](release_checklist.md)
- [Piano dei test](test_plan.md)
- [Verifica della release 0.11.10](audit/release_0.11.10_2026-11-09.md)
- [Verifica della resilienza di rete, 7 novembre 2026](network_resilience_verification_2026-11-07.md)
- [Verifica dei push-forward receipts, 7 novembre 2026](push_forward_receipts_verification_2026-11-07.md)

## Audit storici

- [Audit di production readiness](audit/production_readiness_audit.md)
- [Piano di rimedio](audit/remediation_plan.md)
- [Follow-up dell'audit, 6 novembre 2026](audit/audit_followup_2026-11-06.md)
- [Deploy P1, 7 novembre 2026](audit/audit_p1_deployment_2026-11-07.md)
- [Correzioni residue, 7 novembre 2026](audit/audit_remaining_fixes_2026-11-07.md)
- [Test di rete, 4 novembre 2026](audit/network-test-2026-11-04.md)
- [Report di compatibilità ActivityPub](audit/activitypub_compat_report.md)
- [Matrice di compatibilità ActivityPub](audit/activitypub_compatibility_matrix.md)
- [Compatibilità crittografica, 8 novembre 2026](audit/crypto_compatibility_2026-11-08.md)
- [Aggiornamenti del client, 7 novembre 2026](audit/client_updates_2026-11-07.md)
- [Verifica della release 0.10.0](audit/release_0.10.0_2026-11-08.md)
- [Verifica della release 0.10.1](audit/release_0.10.1_2026-11-08.md)
- [Verifica della release 0.11.0](audit/release_0.11.0_2026-11-08.md)
- [Verifica della release 0.11.1](audit/release_0.11.1_2026-11-08.md)
- [Verifica della release 0.11.10](audit/release_0.11.10_2026-11-09.md)

## Inglese

- [English documentation](../README.md)
- [English README](../../README.md)

## Aggiornamenti e verifiche correnti

- [Aggiornamenti del client](updates.md): download verificati, installazione e procedure CI.
- [Compatibilità e sicurezza RSA/WebRTC — 8 novembre 2026](audit/crypto_compatibility_2026-11-08.md).
- [Annunci](../../ANNOUNCEMENTS.it.md) e [changelog](../../CHANGELOG.md).

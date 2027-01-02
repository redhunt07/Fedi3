# Documentazione di Fedi3

Guide per chi usa Fedi3, gestisce un relay o lavora sul codice. Ogni guida ha
un'[edizione inglese](../README.md). Se è la prima volta, comincia dai
[primi passi](getting_started.md).

## Usare Fedi3

| Guida | Contenuto |
| --- | --- |
| [Primi passi](getting_started.md) | Installa un pacchetto, crea un account, scegli un relay |
| [Guida dell'app](app_guide.md) | Tutte le schermate del client, con immagini |
| [FAQ](faq.md) | Risposte brevi su privacy, piattaforme e compatibilità |
| [Privacy](privacy.md) | Che cosa esce dal dispositivo, verso chi e quando |
| [Regole sui contenuti](content_rules.md) | Che cosa non si può pubblicare, come segnalarlo, chi decide |
| [Politica di firma del codice](code_signing_policy.md) | Che cosa è firmato su Windows, da chi e come controllarlo |
| [Aggiornamenti del client](updates.md) | Come gli aggiornamenti sono controllati, verificati e installati |
| [Vecchi telefoni Android](android_legacy.md) | Dispositivi ARM a 32 bit e versioni precedenti di Android |
| [Diagnostica](troubleshooting.md) | Problemi noti e soluzioni |

## Gestire un relay

| Guida | Contenuto |
| --- | --- |
| [Installazione del server](deploy_server.md) | Installazione automatica su Debian e Arch |
| [Deploy del relay](deploy_relay.md) | Configurazione completa, TLS, media e monitoraggio |
| [Deploy su VPS](deploy_vps.md) | Passo per passo su un server a noleggio |
| [YunoHost](deploy_yunohost.md) | Relay dietro il server web di YunoHost |
| [Backup e ripristino](ops_backup_restore.md) | Che cosa salvare e come ripristinarlo |
| [Directory dei relay](relay_directory.md) | Come i relay sono elencati, misurati e scoperti |
| [API di sync del relay](relay_sync_api.md) | Scambio HTTP tra relay |
| [Amministrazione del relay](relay_admin.md) | Pannello web e strumento relayctl da riga di comando |

## Capire l'architettura

| Guida | Contenuto |
| --- | --- |
| [Modello di decentralizzazione](decentralization.md) | Che cosa resta sul dispositivo e che cosa vede il relay |
| [Rete P2P](p2p_network.md) | Scoperta, trasporto e mailbox |
| [Resilienza della rete](network_resilience.md) | Comportamento quando relay o peer non rispondono |
| [Crittografia post-quantum](post_quantum.md) | Cifratura e firme ibride: che cosa coprono, formati e limiti |
| [Ordine del feed](feed_ranking.md) | In evidenza e Più recenti, la formula, cosa non si usa mai |
| [Account multi-dispositivo](multi_device_sync.md) | Collegamento dei dispositivi e sincronizzazione |
| [Ricevute push-forward](push_forward_receipts.md) | Ricevute di consegna e risveglio dei telefoni |
| [Codec dei media](media_codec.md) | Compressione, anteprime e profili di chiamata |
| [Interoperabilità](interop.md) | Prova con Mastodon e Misskey |
| [Compatibilità di protocollo](../../PROTOCOL_COMPATIBILITY.md) | Comportamento ActivityPub supportato |

## Sviluppare

| Guida | Contenuto |
| --- | --- |
| [Contribuire](../../CONTRIBUTING.md) | Flusso di lavoro, stile e pull request |
| [Build Linux](build_linux.md) | Dipendenze e pacchetti |
| [Core locale](deploy_core.md) | Avvio del core, endpoint di stato, modalità P2P |
| [Accesso remoto](remote_access.md) | Token client, permessi e CORS |
| [Specifica OpenAPI](../openapi.yaml) | API HTTP di core e relay |
| [Piano dei test](test_plan.md) | Prove manuali e automatiche |
| [Procedura di rilascio](release_checklist.md) | Controlli prima della pubblicazione |
| [Distribuzione](distribution.md) | Pacchetti F-Droid, AUR, Debian e Flatpak |
| [Sito pubblico](website.md) | Sito, screenshot e pubblicazione |

## Note di progetto

| Guida | Contenuto |
| --- | --- |
| [Piano UX del client](design/client_ux_plan.md) | Obiettivi e decisioni sull'interfaccia |
| [Piano di implementazione P2P](design/p2p_implementation_plan.md) | Fasi per chiamate e collegamenti diretti |
| [Revisione dello stack P2P](design/p2p_reference_review.md) | Confronto con una suite P2P di riferimento |

## Progetto

| Guida | Contenuto |
| --- | --- |
| [Governance](../../GOVERNANCE.md) | Come si prendono le decisioni |
| [Politica di sicurezza](../../SECURITY.md) | Versioni supportate e segnalazioni private |
| [Etica](../../ETHICS.md) | Principi del progetto |
| [Codice di condotta](../../CODE_OF_CONDUCT.md) | Regole della comunità |
| [Promozione](promotion.md) | Kit di lancio e modelli di post |
| [Changelog](../../CHANGELOG.md) | Modifiche per versione |
| [Note di rilascio](../releases/) | Testo pubblicato con ogni release |
| [Rapporti di verifica](audit/README.md) | Audit datati e prove dei rilasci |

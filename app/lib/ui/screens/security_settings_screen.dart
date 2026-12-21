/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../state/app_state.dart';
import '../../services/background_service.dart';
import '../../services/identity_sync.dart';
import '../../services/mobile_push_service.dart';
import '../widgets/background_service_settings.dart';
import '../widgets/mobile_push_settings.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';

class SecuritySettingsScreen extends StatefulWidget {
  const SecuritySettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<SecuritySettingsScreen> createState() => _SecuritySettingsScreenState();
}

class _SecuritySettingsScreenState extends State<SecuritySettingsScreen> {
  late CoreConfig _cfg;
  late final TextEditingController _internalToken;
  bool _saving = false;
  String? _status;

  @override
  void initState() {
    super.initState();
    _cfg = widget.appState.config!;
    _internalToken = TextEditingController(text: _cfg.internalToken);
  }

  @override
  void dispose() {
    _internalToken.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(context.l10n.securityTitle),
        actions: [
          TextButton(
              onPressed: _saving ? null : _save,
              child: Text(context.l10n.save)),
        ],
      ),
      body: ListView(
        padding: const EdgeInsets.all(UiTokens.padScreen),
        children: [
          if (MobilePushService.supported) const MobilePushSettings(),
          if (BackgroundService.supported) const BackgroundServiceSettings(),
          if (_status != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 12),
              child: Text(
                _status!,
                style: TextStyle(
                    color: _status!.startsWith('OK')
                        ? null
                        : Theme.of(context).colorScheme.error),
              ),
            ),
          OutlinedButton.icon(
            icon: const Icon(Icons.key),
            label: Text(Localizations.localeOf(context).languageCode == 'it'
                ? 'Mostra chiave di recupero identità'
                : 'Show identity recovery key'),
            onPressed: _showRecoveryKey,
          ),
          _section(context, context.l10n.securityInternalToken),
          GlassPanel(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                TextField(
                  controller: _internalToken,
                  decoration: InputDecoration(
                      hintText: context.l10n.securityInternalTokenHint),
                ),
                const SizedBox(height: 12),
                Wrap(
                  spacing: 10,
                  runSpacing: 10,
                  children: [
                    OutlinedButton.icon(
                      onPressed: _saving
                          ? null
                          : () {
                              setState(() => _internalToken.text =
                                  CoreConfig.randomToken());
                            },
                      icon: const Icon(Icons.autorenew),
                      label: Text(context.l10n.securityRegenerate),
                    ),
                    OutlinedButton.icon(
                      onPressed: _saving
                          ? null
                          : () async {
                              final messenger = ScaffoldMessenger.of(context);
                              final msg = context.l10n.copied;
                              final text = _internalToken.text.trim();
                              await Clipboard.setData(
                                  ClipboardData(text: text));
                              if (!mounted) return;
                              messenger
                                  .showSnackBar(SnackBar(content: Text(msg)));
                            },
                      icon: const Icon(Icons.copy),
                      label: Text(context.l10n.copy),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 16),
          Text(
            context.l10n.securityHintInternalEndpoints,
            style: TextStyle(
                color: Theme.of(context).colorScheme.onSurface.withAlpha(160)),
          ),
        ],
      ),
    );
  }

  String _text(String it, String en) =>
      Localizations.localeOf(context).languageCode == 'it' ? it : en;

  Future<void> _showRecoveryKey() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final recovery = await IdentitySync.localRecovery(cfg);
      if (!mounted) return;
      final upgrade = await showDialog<bool>(
        context: context,
        builder: (ctx) => AlertDialog(
          title: Text(
              _text('Chiave di recupero identità', 'Identity recovery key')),
          content: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SelectableText(recovery.secret),
                if (recovery.upgradable) ...[
                  const SizedBox(height: 16),
                  Text(_text(
                    'Questa chiave non resiste ai computer quantistici. Puoi '
                        'crearne una nuova: quella attuale smetterà di '
                        'funzionare e dovrai conservare la nuova. Aggiorna '
                        'prima l\'app sugli altri dispositivi.',
                    'This key does not resist quantum computers. You can create '
                        'a new one: the current key will stop working and you '
                        'will have to keep the new one. Update the app on your '
                        'other devices first.',
                  )),
                ],
              ],
            ),
          ),
          actions: [
            if (recovery.upgradable)
              TextButton(
                onPressed: () => Navigator.pop(ctx, true),
                child: Text(_text('Crea una nuova chiave', 'Create a new key')),
              ),
            TextButton(
              onPressed: () => Navigator.pop(ctx, false),
              child: const Text('OK'),
            ),
          ],
        ),
      );
      if (upgrade != true) return;
      await IdentitySync.upgradeRecovery(cfg);
      if (!mounted) return;
      await _showRecoveryKey();
    } catch (_) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
        content: Text(_text(
          'Operazione non riuscita: servono il core avviato e il relay '
              'raggiungibile e aggiornato.',
          'This did not work: the core must be running and the relay must be '
              'reachable and up to date.',
        )),
      ));
    }
  }

  Widget _section(BuildContext context, String title) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(4, 18, 4, 8),
      child: Text(
        title.toUpperCase(),
        style: Theme.of(context).textTheme.labelSmall?.copyWith(
              letterSpacing: 1.1,
              fontWeight: FontWeight.w800,
              color: Theme.of(context).colorScheme.onSurfaceVariant,
            ),
      ),
    );
  }

  Future<void> _save() async {
    setState(() {
      _saving = true;
      _status = null;
    });
    try {
      final token = _internalToken.text.trim();
      if (token.isEmpty) throw StateError('missing internal token');
      final c = _cfg;
      final updated = CoreConfig(
        username: c.username,
        domain: c.domain,
        publicBaseUrl: c.publicBaseUrl,
        relayWs: c.relayWs,
        relayToken: c.relayToken,
        bind: c.bind,
        internalToken: token,
        p2pEnable: c.p2pEnable,
        p2pRelayReserve: c.p2pRelayReserve,
        p2pBootstrap: c.p2pBootstrap,
        p2pPublicDiscovery: c.p2pPublicDiscovery,
        p2pPeerExchange: c.p2pPeerExchange,
        webrtcEnable: c.webrtcEnable,
        webrtcIceUrls: c.webrtcIceUrls,
        webrtcIceUsername: c.webrtcIceUsername,
        webrtcIceCredential: c.webrtcIceCredential,
        apRelays: c.apRelays,
        displayName: c.displayName,
        summary: c.summary,
        iconUrl: c.iconUrl,
        iconMediaType: c.iconMediaType,
        imageUrl: c.imageUrl,
        imageMediaType: c.imageMediaType,
        profileFields: c.profileFields,
        manuallyApprovesFollowers: c.manuallyApprovesFollowers,
        blockedDomains: c.blockedDomains,
        blockedActors: c.blockedActors,
        postDeliveryMode: c.postDeliveryMode,
        p2pCacheTtlSecs: c.p2pCacheTtlSecs,
        previousPublicBaseUrl: c.previousPublicBaseUrl,
        previousRelayToken: c.previousRelayToken,
        anchorActorUrl: c.anchorActorUrl,
      );
      await widget.appState.replaceConfig(updated);
      if (!mounted) return;
      setState(() => _status = context.l10n.ok);
    } catch (e) {
      setState(() => _status = context.l10n.err(e.toString()));
    } finally {
      setState(() => _saving = false);
    }
  }
}

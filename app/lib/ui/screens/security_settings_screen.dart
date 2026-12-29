/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../state/app_state.dart';
import '../../services/app_lock.dart';
import '../../services/background_service.dart';
import '../../services/identity_sync.dart';
import '../../services/mobile_push_service.dart';
import '../widgets/recovery_key_text.dart';
import '../widgets/app_lock_settings.dart';
import '../widgets/background_service_settings.dart';
import '../widgets/mobile_push_settings.dart';
import '../widgets/settings_group.dart';

class SecuritySettingsScreen extends StatefulWidget {
  const SecuritySettingsScreen({
    super.key,
    required this.appState,
    this.openRecoveryKey = false,
  });

  final AppState appState;

  /// Opens the recovery key at once: the way in from the notice that asks to
  /// replace a key made before the post-quantum one.
  final bool openRecoveryKey;

  @override
  State<SecuritySettingsScreen> createState() => _SecuritySettingsScreenState();
}

class _SecuritySettingsScreenState extends State<SecuritySettingsScreen> {
  late final TextEditingController _internalToken;
  bool _saving = false;
  bool _showInternal = false;

  @override
  void initState() {
    super.initState();
    _internalToken =
        TextEditingController(text: widget.appState.config!.internalToken);
    if (widget.openRecoveryKey) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _showRecoveryKey();
      });
    }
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
      body: SettingsPage(
        children: [
          AppLockSettings(lock: AppLock.instance),
          if (MobilePushService.supported || BackgroundService.supported)
            SettingsGroup(
              children: [
                if (MobilePushService.supported) const MobilePushSettings(),
                if (BackgroundService.supported)
                  const BackgroundServiceSettings(),
              ],
            ),
          SettingsGroup(
            children: [
              SettingsRow(
                icon: Icons.key_rounded,
                title: context.l10n.securityShowRecoveryKey,
                onTap: _showRecoveryKey,
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.settingsAdvanced,
            hint: _showInternal
                ? context.l10n.securityHintInternalEndpoints
                : null,
            children: [
              SettingsRow(
                icon: Icons.developer_mode_rounded,
                title: context.l10n.securityInternalToken,
                subtitle: context.l10n.securityInternalTokenDev,
                trailing: Icon(_showInternal
                    ? Icons.expand_less_rounded
                    : Icons.expand_more_rounded),
                onTap: () => setState(() => _showInternal = !_showInternal),
              ),
              if (_showInternal)
                SettingsBody(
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
                                : () => setState(() => _internalToken.text =
                                    CoreConfig.randomToken()),
                            icon: const Icon(Icons.autorenew_rounded),
                            label: Text(context.l10n.securityRegenerate),
                          ),
                          OutlinedButton.icon(
                            onPressed: _saving ? null : _copyToken,
                            icon: const Icon(Icons.copy_rounded),
                            label: Text(context.l10n.copy),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }

  Future<void> _copyToken() async {
    final messenger = ScaffoldMessenger.of(context);
    final copied = context.l10n.copied;
    await Clipboard.setData(ClipboardData(text: _internalToken.text.trim()));
    messenger.showSnackBar(SnackBar(content: Text(copied)));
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
          title: Text(context.l10n.onboardingRecoveryTitle),
          content: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(context.l10n.onboardingRecoveryHint),
                const SizedBox(height: 14),
                RecoveryKeyText(
                  IdentitySync.recoveryCode(recovery.secret, cfg.relayToken),
                ),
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

  Future<void> _save() async {
    final messenger = ScaffoldMessenger.of(context);
    final l10n = context.l10n;
    setState(() => _saving = true);
    try {
      final token = _internalToken.text.trim();
      if (token.isEmpty) throw StateError('missing internal token');
      final updated = widget.appState.config!.copyWith(internalToken: token);
      await widget.appState.replaceConfig(updated);
      messenger.showSnackBar(SnackBar(content: Text(l10n.settingsSaved)));
    } catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(l10n.err(e.toString()))));
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }
}

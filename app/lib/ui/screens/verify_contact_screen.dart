/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io' show Platform;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/contact_key.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/pairing_scanner.dart';

/// Shows the safety number shared with a contact, as digits and as a QR code,
/// and lets the user mark the contact as verified.
class VerifyContactScreen extends StatefulWidget {
  const VerifyContactScreen({
    super.key,
    required this.appState,
    required this.actor,
    required this.name,
  });

  final AppState appState;
  final String actor;
  final String name;

  @override
  State<VerifyContactScreen> createState() => _VerifyContactScreenState();
}

class _VerifyContactScreenState extends State<VerifyContactScreen> {
  ContactKey? _key;
  bool _loading = true;
  bool _busy = false;
  bool _failed = false;
  bool _scanning = false;
  SafetyCodeResult? _scan;

  bool get _canScan => Platform.isAndroid || Platform.isIOS;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    setState(() {
      _loading = true;
      _failed = false;
    });
    try {
      final keys =
          await CoreApi(config: cfg).fetchContactKeys(actor: widget.actor);
      if (!mounted) return;
      setState(() {
        _key = keys.isEmpty ? null : keys.first;
        _failed = keys.isEmpty;
      });
    } catch (_) {
      if (mounted) setState(() => _failed = _key == null);
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _decide(ContactKeyAction action) async {
    final cfg = widget.appState.config;
    final key = _key;
    if (cfg == null || key == null || _busy) return;
    final messenger = ScaffoldMessenger.of(context);
    final failed = context.l10n.verifyFailed;
    setState(() => _busy = true);
    try {
      await CoreApi(config: cfg).decideContactKey(key, action);
    } catch (_) {
      messenger.showSnackBar(SnackBar(content: Text(failed)));
    }
    if (!mounted) return;
    setState(() => _busy = false);
    await _load();
  }

  void _onCode(String raw) {
    final key = _key;
    if (!_scanning || key == null) return;
    final result = SafetyCode.check(raw, key);
    setState(() {
      _scan = result;
      _scanning = false;
    });
    if (result == SafetyCodeResult.match) {
      unawaited(_decide(ContactKeyAction.verify));
    }
  }

  Future<void> _acceptWithoutChecking() async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.verifyAcceptTitle),
        content: Text(context.l10n.verifyAcceptBody(widget.name)),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.verifyAccept),
          ),
        ],
      ),
    );
    if (ok == true) await _decide(ContactKeyAction.accept);
  }

  @override
  Widget build(BuildContext context) {
    final key = _key;
    return Scaffold(
      appBar: AppBar(title: Text(context.l10n.verifyTitle)),
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 520),
          child: _scanning
              ? _scanner(context)
              : key != null
                  ? _details(context, key)
                  : _loading
                      ? const CircularProgressIndicator()
                      : _failed
                          ? _unavailable(context)
                          : const SizedBox.shrink(),
        ),
      ),
    );
  }

  Widget _unavailable(BuildContext context) => Padding(
        padding: const EdgeInsets.all(UiTokens.padScreen),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(context.l10n.verifyUnavailable, textAlign: TextAlign.center),
            const SizedBox(height: 12),
            OutlinedButton(onPressed: _load, child: Text(context.l10n.retry)),
          ],
        ),
      );

  Widget _scanner(BuildContext context) => Column(
        children: [
          Padding(
            padding: const EdgeInsets.all(UiTokens.padScreen),
            child: Text(
              context.l10n.verifyScanHint(widget.name),
              textAlign: TextAlign.center,
            ),
          ),
          Expanded(child: PairingScanner(enabled: true, onCode: _onCode)),
          SafeArea(
            top: false,
            child: TextButton(
              onPressed: () => setState(() => _scanning = false),
              child: Text(context.l10n.cancel),
            ),
          ),
        ],
      );

  Widget _details(BuildContext context, ContactKey key) {
    final scheme = Theme.of(context).colorScheme;
    return ListView(
      padding: const EdgeInsets.all(UiTokens.padScreen),
      children: [
        if (_scan != null && _scan != SafetyCodeResult.match)
          _notice(
            context,
            icon: Icons.gpp_bad_outlined,
            color: scheme.error,
            text: switch (_scan!) {
              SafetyCodeResult.mismatch =>
                context.l10n.verifyMismatch(widget.name),
              SafetyCodeResult.otherContact =>
                context.l10n.verifyOtherContact(widget.name),
              _ => context.l10n.verifyUnknownCode,
            },
          )
        else if (key.changed)
          _notice(
            context,
            icon: Icons.gpp_maybe_outlined,
            color: scheme.error,
            text: key.wasVerified
                ? context.l10n.verifyChangedHeld(widget.name)
                : context.l10n.verifyChanged(widget.name),
          )
        else if (key.verified)
          _notice(
            context,
            icon: Icons.verified_user_outlined,
            color: scheme.primary,
            text: context.l10n.verifyDone(widget.name),
          ),
        GlassPanel(
          child: Column(
            children: [
              Semantics(
                label: context.l10n.verifyTitle,
                image: true,
                child: Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: Colors.white,
                    borderRadius: BorderRadius.circular(UiTokens.radiusInput),
                  ),
                  child: QrImageView(
                    data: SafetyCode.encode(
                      number: key.safetyNumber,
                      selfActor: _selfActor,
                    ),
                    size: 200,
                    backgroundColor: Colors.white,
                  ),
                ),
              ),
              const SizedBox(height: 16),
              Semantics(
                label: key.groups.join(' '),
                excludeSemantics: true,
                child: Wrap(
                  alignment: WrapAlignment.center,
                  spacing: 14,
                  runSpacing: 6,
                  children: [
                    for (final group in key.groups)
                      Text(
                        group,
                        style:
                            Theme.of(context).textTheme.titleMedium?.copyWith(
                          fontFeatures: const [FontFeature.tabularFigures()],
                        ),
                      ),
                  ],
                ),
              ),
              TextButton.icon(
                onPressed: () async {
                  final messenger = ScaffoldMessenger.of(context);
                  final copied = context.l10n.copied;
                  await Clipboard.setData(
                      ClipboardData(text: key.groups.join(' ')));
                  messenger.showSnackBar(SnackBar(content: Text(copied)));
                },
                icon: const Icon(Icons.copy_rounded, size: 18),
                label: Text(context.l10n.copy),
              ),
            ],
          ),
        ),
        const SizedBox(height: 14),
        Text(
          context.l10n.verifyExplain(widget.name),
          style: TextStyle(color: scheme.onSurfaceVariant),
        ),
        const SizedBox(height: 18),
        if (_canScan)
          FilledButton.icon(
            onPressed: _busy
                ? null
                : () => setState(() {
                      _scan = null;
                      _scanning = true;
                    }),
            icon: const Icon(Icons.qr_code_scanner_rounded),
            label: Text(context.l10n.verifyScan),
          ),
        const SizedBox(height: 8),
        if (key.verified)
          OutlinedButton(
            onPressed: _busy ? null : () => _decide(ContactKeyAction.unverify),
            child: Text(context.l10n.verifyRemove),
          )
        else
          OutlinedButton.icon(
            onPressed: _busy ? null : () => _decide(ContactKeyAction.verify),
            icon: const Icon(Icons.verified_user_outlined),
            label: Text(context.l10n.verifyMark),
          ),
        if (key.changed) ...[
          const SizedBox(height: 8),
          TextButton(
            onPressed: _busy ? null : _acceptWithoutChecking,
            child: Text(context.l10n.verifyAccept),
          ),
        ],
      ],
    );
  }

  String get _selfActor {
    final cfg = widget.appState.config!;
    final base = cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '');
    return '$base/users/${cfg.username}';
  }

  Widget _notice(
    BuildContext context, {
    required IconData icon,
    required Color color,
    required String text,
  }) =>
      Container(
        margin: const EdgeInsets.only(bottom: 14),
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(
          color: color.withAlpha(28),
          borderRadius: BorderRadius.circular(UiTokens.radiusInput),
          border: Border.all(color: color.withAlpha(90)),
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Icon(icon, color: color),
            const SizedBox(width: 10),
            Expanded(child: Text(text)),
          ],
        ),
      );
}

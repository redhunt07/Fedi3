/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform;
import 'package:material_ui/material_ui.dart';
import '../widgets/pairing_scanner.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/identity_sync.dart';
import '../../services/pairing_links.dart';
import '../../services/relay_directory_service.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/pairing_qr.dart';

/// Target side of the QR login flow, on the device that is not logged in yet.
/// A phone scans the QR shown by a logged-in client. A computer, which may have
/// no camera, shows a QR for the logged-in phone instead, or takes a pasted
/// code. Either way it downloads the sealed identity package from the relay,
/// starts the core with that account and imports the chat snapshot.
class LinkDeviceScreen extends StatefulWidget {
  const LinkDeviceScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<LinkDeviceScreen> createState() => _LinkDeviceScreenState();
}

class _LinkDeviceScreenState extends State<LinkDeviceScreen> {
  static const _askEvery = Duration(seconds: 3);
  static const _requestLasts = Duration(minutes: 10);

  bool _busy = false;
  bool _done = false;
  String? _status;
  String? _error;
  String? _lastInvalidCode;

  /// Secret of the QR shown by a computer, null once it is over.
  String? _request;
  Timer? _requestExpiry;

  /// The computer does not know which relay the account uses, so it asks each
  /// of them for the package. They only see the hash of the secret.
  final _polls = <String, Timer>{};
  final _pasted = TextEditingController();
  final _relay = TextEditingController();

  bool get _scannerSupported =>
      defaultTargetPlatform == TargetPlatform.android ||
      defaultTargetPlatform == TargetPlatform.iOS;

  @override
  void initState() {
    super.initState();
    if (!_scannerSupported) _newRequest();
  }

  @override
  void dispose() {
    _stopRequest();
    _pasted.dispose();
    _relay.dispose();
    super.dispose();
  }

  void _newRequest() {
    _stopRequest();
    final code = PairingLinks.newCode();
    _request = code;
    _requestExpiry = Timer(_requestLasts, () {
      if (!mounted || _busy || _done) return;
      setState(() {
        _stopRequest();
        _error = context.l10n.pairingExpired;
      });
    });
    unawaited(_askDirectory(code));
    final own = _ownRelay();
    if (own != null) _ask(own, code);
  }

  void _stopRequest() {
    _request = null;
    _requestExpiry?.cancel();
    for (final poll in _polls.values) {
      poll.cancel();
    }
    _polls.clear();
  }

  Future<void> _askDirectory(String code) async {
    // The bundled list is there at once, the published one may know more.
    for (final read in [
      RelayDirectoryService.cachedOrBundled,
      RelayDirectoryService.refreshOrFallback,
    ]) {
      try {
        final directory = await read();
        for (final entry in directory?.entries ?? const []) {
          _ask(IdentitySync.relayHttpBaseFromWs(entry.ws), code);
        }
      } catch (_) {
        // The address of the relay can still be typed.
      }
    }
  }

  void _ask(String relayBase, String code) {
    if (!mounted ||
        code != _request ||
        relayBase.isEmpty ||
        _polls.containsKey(relayBase)) {
      return;
    }
    var asking = false;
    _polls[relayBase] = Timer.periodic(_askEvery, (_) async {
      if (asking || _busy) return;
      asking = true;
      try {
        final sealed = await IdentitySync.fetchPairingPackage(
            relayBase: relayBase, code: code);
        if (sealed == null) return;
        // Only the phone that scanned this QR can seal a package that opens.
        final package = await IdentitySync.open(sealed, code);
        if (!mounted || _busy || code != _request) return;
        setState(_stopRequest);
        await _signIn(() async => package);
      } catch (_) {
        // This relay is unreachable or not the right one: the others go on.
      } finally {
        asking = false;
      }
    });
  }

  String? _ownRelay() {
    final typed = _relay.text.trim();
    if (typed.isEmpty) return null;
    final base = IdentitySync.relayHttpBaseFromWs(
        typed.contains('://') ? typed : 'https://$typed');
    return base.isEmpty ? null : base;
  }

  void _addRelay() {
    final code = _request;
    final base = _ownRelay();
    if (code == null || _relay.text.trim().isEmpty) return;
    if (base != null) _ask(base, code);
    setState(() {
      _error = base == null ? context.l10n.onboardingErrPublicUrl : null;
      _status = base == null ? null : context.l10n.linkDeviceRelayAdded(base);
    });
  }

  Future<void> _onCode(String codeValue, {bool pasted = false}) async {
    if (_busy || _done) return;
    final raw = codeValue.trim();
    if (raw.isEmpty || (!pasted && !PairingLinks.isOffer(raw))) return;
    final offer = PairingLinks.parseOffer(raw);
    if (offer == null) {
      if (pasted || _lastInvalidCode != raw) {
        _lastInvalidCode = raw;
        if (mounted) {
          setState(() => _error = context.l10n.linkDeviceInvalidCode);
        }
      }
      return;
    }
    await _signIn(() => _fetch(offer.relayBase, offer.code));
  }

  /// Null when the code expired.
  Future<Map<String, dynamic>?> _fetch(String relayBase, String code) async {
    // The QR appears only after the source uploaded its package, but a scan
    // can still race the upload. Retry briefly before giving up.
    Map<String, dynamic>? sealed;
    for (var attempt = 0; attempt < 5; attempt++) {
      sealed = await IdentitySync.fetchPairingPackage(
        relayBase: relayBase,
        code: code,
      );
      if (sealed != null) break;
      await Future<void>.delayed(const Duration(seconds: 1));
    }
    return sealed == null ? null : IdentitySync.open(sealed, code);
  }

  Future<void> _signIn(Future<Map<String, dynamic>?> Function() receive) async {
    setState(() {
      _busy = true;
      _error = null;
      _status = null;
    });
    try {
      final package = await receive();
      if (!mounted) return;
      if (package == null) {
        setState(() {
          _busy = false;
          _error = context.l10n.linkDeviceExpired;
        });
        return;
      }
      final config = IdentitySync.configFromPackage(package);
      // replaceConfig stops a running core first, so this also works when the
      // device already has a local profile and the user logs in again.
      await widget.appState.replaceConfig(config);
      if (!mounted) return;
      if (!widget.appState.isRunning) {
        throw StateError(
            widget.appState.lastError ?? context.l10n.networkErrorTitle);
      }
      // The snapshot is only carried by the pairing package: it is not part of
      // CoreConfig. Importing it is best-effort, login still succeeds.
      final rawSnapshot = package['chat_snapshot'];
      final chatSnapshot =
          rawSnapshot is Map ? rawSnapshot.cast<String, dynamic>() : null;
      if (chatSnapshot != null && chatSnapshot.isNotEmpty) {
        try {
          await CoreApi(
            config: config,
            totalTimeout: const Duration(seconds: 120),
          ).importChatSnapshot(chatSnapshot);
        } catch (e) {
          // Identity login already succeeded; history can be rebuilt from the
          // relay spool later.
          debugPrint('Fedi3 pairing: chat snapshot import failed: $e');
        }
      }
      if (!mounted) return;
      setState(() {
        _stopRequest();
        _done = true;
        _busy = false;
        _status = context.l10n.linkDeviceSuccess;
      });
      await Future<void>.delayed(const Duration(milliseconds: 400));
      if (mounted) Navigator.of(context).pop(true);
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _busy = false;
        _status = null;
        _error = context.l10n.linkDeviceError(e.toString());
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(context.l10n.linkDeviceTitle)),
      body: _scannerSupported ? _scanner(context) : _computer(context),
    );
  }

  Widget _scanner(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.all(UiTokens.padScreen),
          child: Text(
            context.l10n.linkDeviceIntro,
            textAlign: TextAlign.center,
            style: TextStyle(color: scheme.onSurfaceVariant),
          ),
        ),
        Expanded(
          child: Stack(
            fit: StackFit.expand,
            children: [
              PairingScanner(
                enabled: !_busy && !_done,
                onCode: (value) => unawaited(_onCode(value)),
              ),
              if (_busy)
                Container(
                  color: Colors.black.withAlpha(80),
                  alignment: Alignment.center,
                  child: const CircularProgressIndicator(),
                ),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.all(16),
          child: Column(children: [..._messages(context), _cancel(context)]),
        ),
      ],
    );
  }

  Widget _computer(BuildContext context) {
    final l10n = context.l10n;
    final theme = Theme.of(context);
    final request = _request;
    return Center(
      child: SizedBox(
        width: UiTokens.contentMaxWidth,
        child: ListView(
          padding: const EdgeInsets.all(UiTokens.padScreen),
          children: [
            Text(l10n.linkDeviceScanTitle,
                textAlign: TextAlign.center,
                style: theme.textTheme.titleMedium
                    ?.copyWith(fontWeight: FontWeight.w700)),
            const SizedBox(height: 6),
            Text(
              l10n.linkDeviceScanSteps,
              textAlign: TextAlign.center,
              style: TextStyle(color: theme.colorScheme.onSurfaceVariant),
            ),
            const SizedBox(height: 18),
            if (_busy)
              const SizedBox(
                height: PairingQr.extent,
                child: Center(child: CircularProgressIndicator()),
              )
            else if (request != null)
              PairingQr(data: PairingLinks.request(request).toString())
            else if (!_done)
              Center(
                child: FilledButton.icon(
                  onPressed: () => setState(() {
                    _error = null;
                    _newRequest();
                  }),
                  icon: const Icon(Icons.refresh_rounded),
                  label: Text(l10n.pairingRegenerate),
                ),
              ),
            const SizedBox(height: 14),
            ..._messages(context),
            ExpansionTile(
              shape: const Border(),
              title: Text(l10n.linkDeviceOtherRelay),
              childrenPadding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
              children: [
                TextField(
                  controller: _relay,
                  enabled: !_busy && !_done,
                  onSubmitted: (_) => _addRelay(),
                  decoration: InputDecoration(
                    labelText: l10n.onboardingInstanceUrl,
                    helperText: l10n.linkDeviceOtherRelayHint,
                    helperMaxLines: 3,
                    suffixIcon: IconButton(
                      tooltip: l10n.settingsOk,
                      onPressed: _addRelay,
                      icon: const Icon(Icons.check_rounded),
                    ),
                  ),
                ),
              ],
            ),
            const Divider(height: 32),
            Text(l10n.linkDevicePasteTitle,
                textAlign: TextAlign.center,
                style: theme.textTheme.titleMedium
                    ?.copyWith(fontWeight: FontWeight.w700)),
            const SizedBox(height: 6),
            Text(
              l10n.linkDevicePasteHint,
              textAlign: TextAlign.center,
              style: TextStyle(color: theme.colorScheme.onSurfaceVariant),
            ),
            const SizedBox(height: 12),
            TextField(
              controller: _pasted,
              enabled: !_busy && !_done,
              onChanged: (_) => setState(() {}),
              onSubmitted: (value) => unawaited(_onCode(value, pasted: true)),
              decoration: InputDecoration(labelText: l10n.linkDevicePasteField),
            ),
            const SizedBox(height: 12),
            FilledButton(
              onPressed: _busy || _done || _pasted.text.trim().isEmpty
                  ? null
                  : () => unawaited(_onCode(_pasted.text, pasted: true)),
              child: Text(l10n.onboardingConnect),
            ),
            const SizedBox(height: 8),
            _cancel(context),
          ],
        ),
      ),
    );
  }

  List<Widget> _messages(BuildContext context) => [
        if (_status != null)
          Padding(
            padding: const EdgeInsets.only(bottom: 10),
            child: Text(_status!, textAlign: TextAlign.center),
          ),
        if (_error != null)
          Padding(
            padding: const EdgeInsets.only(bottom: 10),
            child: Text(
              _error!,
              textAlign: TextAlign.center,
              style: TextStyle(color: Theme.of(context).colorScheme.error),
            ),
          ),
      ];

  Widget _cancel(BuildContext context) => OutlinedButton.icon(
        onPressed: _done ? null : () => Navigator.of(context).pop(false),
        icon: const Icon(Icons.close_rounded),
        label: Text(context.l10n.cancel),
      );
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/identity_sync.dart';
import '../../services/pairing_links.dart';
import '../../services/initial_sync.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/pairing_qr.dart';
import '../widgets/pairing_scanner.dart';

/// Source side of the QR login flow: the already logged-in client shows a QR
/// with a short-lived code, exports its account identity (and a chat snapshot),
/// seals the package with that code and uploads it to the relay. The device that
/// scans the QR fetches the package and starts with the same account.
///
/// A computer without a camera shows its own QR instead: this phone scans it and
/// seals the package with that code.
class PairingScreen extends StatefulWidget {
  const PairingScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<PairingScreen> createState() => _PairingScreenState();
}

class _PairingScreenState extends State<PairingScreen> {
  static const Duration _sessionDuration = Duration(minutes: 10);

  String? _code;
  String? _relayBase;
  Timer? _expiryTimer;
  Timer? _scanPoll;
  bool _scanned = false;

  /// The package answers the QR of a computer, so there is no QR to show here.
  bool _forComputer = false;
  bool _busy = false;
  bool _ready = false;
  String? _error;
  String? _status;
  int _generation = 0;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) unawaited(_startPairing());
    });
  }

  @override
  void dispose() {
    _expiryTimer?.cancel();
    _scanPoll?.cancel();
    super.dispose();
  }

  /// Exports this client's identity and publishes the sealed package under a
  /// fresh code, then reveals the QR. The QR is shown only after the upload
  /// succeeded, so a scan always finds the package on the relay.
  Future<void> _startPairing({String? computerCode}) async {
    final config = widget.appState.config;
    if (config == null || !widget.appState.isRunning) {
      setState(() {
        _code = null;
        _ready = false;
        _busy = false;
        _status = null;
        _error = context.l10n.pairingLoginFirst;
      });
      return;
    }
    final relayBase = IdentitySync.relayHttpBaseFromWs(config.relayWs);
    if (relayBase.isEmpty) {
      setState(() {
        _code = null;
        _ready = false;
        _busy = false;
        _status = null;
        _error = context.l10n.pairingInvalidUrl;
      });
      return;
    }
    _expiryTimer?.cancel();
    _scanPoll?.cancel();
    _generation++;
    final generation = _generation;
    final code = computerCode ?? PairingLinks.newCode();
    setState(() {
      _forComputer = computerCode != null;
      _code = code;
      _relayBase = relayBase;
      _ready = false;
      _scanned = false;
      _busy = true;
      _error = null;
      _status = computerCode == null
          ? context.l10n.pairingPreparing
          : context.l10n.pairingSending;
    });
    _expiryTimer = Timer(_sessionDuration, () {
      if (!mounted || generation != _generation) return;
      setState(() {
        _ready = false;
        _status = null;
        _scanPoll?.cancel();
        _error = context.l10n.pairingExpired;
      });
    });
    try {
      final api = CoreApi(
        config: config,
        totalTimeout: const Duration(seconds: 120),
      );
      final exported = await api.exportIdentity();
      // History is a best-effort extra: the pairing must succeed even when the
      // snapshot endpoint is unavailable or the account has no chat yet.
      Map<String, dynamic>? chatSnapshot;
      try {
        chatSnapshot = await api.exportChatSnapshot();
      } catch (_) {
        chatSnapshot = null;
      }
      final chatsRead = InitialSync.chatsRead(widget.appState.prefs);
      final package = IdentitySync.buildPackage(
        config,
        exported,
        chatSnapshot: chatSnapshot,
        chatsRead: chatsRead,
      );
      final envelope = await IdentitySync.seal(package, code);
      try {
        await IdentitySync.uploadPairingPackage(
          relayBase: relayBase,
          code: code,
          user: config.username,
          token: config.relayToken,
          envelope: envelope,
        );
      } on PairingUploadException catch (e) {
        // The relay may reject a large snapshot envelope (e.g. 400): retry
        // once without it so the identity pairing still succeeds.
        if (!e.canRetryWithoutHistory ||
            chatSnapshot == null ||
            chatSnapshot.isEmpty) {
          rethrow;
        }
        final stories = chatSnapshot['stories_seen'];
        final fallbackPackage = IdentitySync.buildPackage(
          config,
          exported,
          chatSnapshot: stories is List && stories.isNotEmpty
              ? {'v': chatSnapshot['v'], 'stories_seen': stories}
              : null,
          chatsRead: chatsRead,
        );
        final fallbackEnvelope = await IdentitySync.seal(fallbackPackage, code);
        await IdentitySync.uploadPairingPackage(
          relayBase: relayBase,
          code: code,
          user: config.username,
          token: config.relayToken,
          envelope: fallbackEnvelope,
        );
      }
      if (!mounted || generation != _generation) return;

      setState(() {
        _ready = true;
        _busy = false;
        _status = computerCode == null
            ? context.l10n.pairingWaiting
            : context.l10n.pairingWaitingComputer;
      });
      _watchScan(relayBase, code);
    } catch (e) {
      if (!mounted || generation != _generation) return;
      setState(() {
        _ready = false;
        _busy = false;
        _status = null;
        _error = e is PairingUploadException && e.authenticationRejected
            ? context.l10n.pairingAuthenticationRejected
            : context.l10n.pairingError(e.toString());
      });
    }
  }

  /// The other device does the rest by itself: say so as soon as it has
  /// scanned, instead of showing a QR that waits forever.
  void _watchScan(String relayBase, String code) {
    var asking = false;
    _scanPoll = Timer.periodic(const Duration(seconds: 3), (timer) async {
      if (asking) return;
      asking = true;
      try {
        final scanned =
            await IdentitySync.pairingScanned(relayBase: relayBase, code: code);
        if (!mounted || !scanned || !timer.isActive) return;
        timer.cancel();
        _expiryTimer?.cancel();
        setState(() {
          _scanned = true;
          _ready = false;
          _status = null;
        });
      } catch (_) {
        // The QR stays usable without this answer.
      } finally {
        asking = false;
      }
    });
  }

  bool get _hasScanner =>
      defaultTargetPlatform == TargetPlatform.android ||
      defaultTargetPlatform == TargetPlatform.iOS;

  Future<void> _scanComputer() async {
    final code = await Navigator.of(context).push<String>(
        MaterialPageRoute(builder: (_) => const _ComputerScanner()));
    if (code == null || !mounted) return;
    // Whoever shows the QR gets the whole account: a stranger could have sent
    // the picture of theirs.
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.pairingComputerConfirmTitle),
        content: Text(context.l10n.pairingComputerConfirmBody),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.pairingComputerConfirm),
          ),
        ],
      ),
    );
    if (confirmed == true && mounted) await _startPairing(computerCode: code);
  }

  Future<void> _copyCode() async {
    final text =
        PairingLinks.offer(relayBase: _relayBase!, code: _code!).toString();
    await Clipboard.setData(ClipboardData(text: text));
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(context.l10n.pairingCodeCopied)),
    );
  }

  void _cancel() {
    _expiryTimer?.cancel();
    Navigator.of(context).pop(false);
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Scaffold(
      appBar: AppBar(title: Text(context.l10n.pairingTitle)),
      body: Center(
        child: SizedBox(
          width: UiTokens.contentMaxWidth,
          child: ListView(
            padding: const EdgeInsets.all(UiTokens.padScreen),
            children: [
              const Center(child: BrandMark(size: 56)),
              const SizedBox(height: 14),
              Text(
                context.l10n.pairingIntro,
                textAlign: TextAlign.center,
                style: TextStyle(color: scheme.onSurfaceVariant),
              ),
              const SizedBox(height: 18),
              if (_hasScanner && !_scanned) ...[
                FilledButton.tonalIcon(
                  onPressed: _scanComputer,
                  icon: const Icon(Icons.qr_code_scanner_rounded),
                  label: Text(context.l10n.pairingScanComputer),
                ),
                const SizedBox(height: 18),
              ],
              if (_scanned) ...[
                const Icon(Icons.check_circle_rounded,
                    size: 72, color: Color(UiTokens.online)),
                const SizedBox(height: 14),
                Text(
                  context.l10n.pairingScanned,
                  textAlign: TextAlign.center,
                  style: Theme.of(context)
                      .textTheme
                      .titleMedium
                      ?.copyWith(fontWeight: FontWeight.w700),
                ),
                const SizedBox(height: 6),
                Text(
                  context.l10n.pairingScannedHint,
                  textAlign: TextAlign.center,
                  style: TextStyle(color: scheme.onSurfaceVariant),
                ),
              ] else if (_ready && _forComputer)
                Icon(Icons.computer_rounded, size: 72, color: scheme.primary)
              else if (_ready && _code != null && _relayBase != null)
                PairingQr(
                  data: PairingLinks.offer(relayBase: _relayBase!, code: _code!)
                      .toString(),
                )
              else if (_busy)
                const Center(
                  child: SizedBox(
                    width: 240,
                    height: 240,
                    child: Center(child: CircularProgressIndicator()),
                  ),
                ),
              if (_ready && !_forComputer && _code != null) ...[
                const SizedBox(height: 12),
                Center(
                  child: TextButton.icon(
                    onPressed: _copyCode,
                    icon: const Icon(Icons.copy_rounded, size: 18),
                    label: Text(context.l10n.pairingCopyCode),
                  ),
                ),
                Text(
                  context.l10n.pairingCopyCodeHint,
                  textAlign: TextAlign.center,
                  style: Theme.of(context)
                      .textTheme
                      .bodySmall
                      ?.copyWith(color: scheme.onSurfaceVariant),
                ),
              ],
              if (_ready && _relayBase != null) ...[
                const SizedBox(height: 12),
                if (_forComputer)
                  Text(
                    context.l10n.pairingComputerRelay,
                    textAlign: TextAlign.center,
                    style: TextStyle(color: scheme.onSurfaceVariant),
                  ),
                Center(
                  child: Text(
                    _relayBase!,
                    style: TextStyle(
                      fontSize: UiTokens.textCaption,
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                ),
              ],
              if (_status != null) ...[
                const SizedBox(height: 14),
                Center(
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (_busy)
                        const SizedBox(
                          width: 14,
                          height: 14,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        ),
                      if (_busy) const SizedBox(width: 8),
                      Flexible(child: Text(_status!)),
                    ],
                  ),
                ),
              ],
              if (_error != null) ...[
                const SizedBox(height: 12),
                Text(
                  _error!,
                  textAlign: TextAlign.center,
                  style: TextStyle(color: scheme.error),
                ),
              ],
              const SizedBox(height: 18),
              AuroraButton(
                label: context.l10n.pairingRegenerate,
                onPressed: _busy ? null : _startPairing,
                icon: Icons.refresh_rounded,
                expand: true,
              ),
              const SizedBox(height: 8),
              OutlinedButton.icon(
                onPressed: _cancel,
                icon:
                    Icon(_scanned ? Icons.check_rounded : Icons.close_rounded),
                label:
                    Text(_scanned ? context.l10n.close : context.l10n.cancel),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Scans the QR that a computer shows on its sign-in page.
class _ComputerScanner extends StatefulWidget {
  const _ComputerScanner();

  @override
  State<_ComputerScanner> createState() => _ComputerScannerState();
}

class _ComputerScannerState extends State<_ComputerScanner> {
  bool _found = false;
  bool _wrongCode = false;

  void _onCode(String raw) {
    if (_found) return;
    final code = PairingLinks.parseRequest(raw);
    if (code == null) {
      // Silence would look like a camera that does not read.
      if (!_wrongCode) setState(() => _wrongCode = true);
      return;
    }
    setState(() => _found = true);
    Navigator.of(context).pop(code);
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(context.l10n.pairingScanComputer)),
      body: Column(
        children: [
          Padding(
            padding: const EdgeInsets.all(UiTokens.padScreen),
            child: Text(
              _wrongCode
                  ? context.l10n.pairingScanWrongCode
                  : context.l10n.pairingScanComputerHint,
              textAlign: TextAlign.center,
              style: TextStyle(
                  color: _wrongCode
                      ? Theme.of(context).colorScheme.error
                      : Theme.of(context).colorScheme.onSurfaceVariant),
            ),
          ),
          Expanded(child: PairingScanner(enabled: !_found, onCode: _onCode)),
        ],
      ),
    );
  }
}

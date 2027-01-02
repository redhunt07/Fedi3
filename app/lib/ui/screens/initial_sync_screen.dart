/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/initial_sync.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';

/// Shown in place of the home on a device that was just linked, until the account
/// is copied: how far it is, how long it takes and what is being copied.
class InitialSyncScreen extends StatefulWidget {
  const InitialSyncScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<InitialSyncScreen> createState() => _InitialSyncScreenState();
}

class _InitialSyncScreenState extends State<InitialSyncScreen> {
  static const _every = Duration(milliseconds: 700);

  /// Then the app can be opened anyway: a network that is down must not lock it.
  static const _patience = Duration(seconds: 15);

  /// Before this the speed says nothing about the time left.
  static const _firstEstimate = Duration(seconds: 3);

  Timer? _timer;
  bool _asking = false;
  bool _begun = false;
  bool _leaving = false;
  bool _failed = false;
  int _percent = 0;
  SyncStatus? _status;

  /// Time spent on this page. It stops with the app, like the copy.
  Duration get _elapsed => _every * (_timer?.tick ?? 0);

  @override
  void initState() {
    super.initState();
    _timer = Timer.periodic(_every, (_) => unawaited(_refresh()));
    unawaited(_refresh());
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  Future<void> _refresh() async {
    final cfg = widget.appState.config;
    if (_asking || _leaving || cfg == null || !widget.appState.isRunning) {
      // The clock moves on: after a while the app can be opened anyway.
      if (mounted) setState(() {});
      return;
    }
    _asking = true;
    try {
      final json = await CoreApi(config: cfg).initialSync(begin: !_begun);
      _begun = true;
      if (!mounted) return;
      final status = SyncStatus.fromJson(json);
      final done = status.done && !InitialSync.importing;
      setState(() {
        _status = status;
        _failed = status.failed;
        // A restart of the core counts again from what is left.
        final percent = done ? 100 : status.percent.clamp(0, 99);
        if (percent > _percent) _percent = percent;
      });
      if (done) await _open();
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    } finally {
      _asking = false;
    }
  }

  Future<void> _open() async {
    if (_leaving) return;
    _leaving = true;
    try {
      await InitialSync.end(widget.appState);
    } catch (_) {
      // Not written: the next answer tries again.
      _leaving = false;
    }
  }

  String? _timeLeft(BuildContext context) {
    final elapsed = _elapsed;
    if (_failed || _percent < 5 || _percent > 98 || elapsed < _firstEstimate) {
      return null;
    }
    final seconds =
        (elapsed.inMilliseconds * (100 - _percent) / _percent / 1000).ceil();
    return seconds < 60
        ? context.l10n.syncSecondsLeft(((seconds + 4) ~/ 5) * 5)
        : context.l10n.syncMinutesLeft((seconds / 60).ceil());
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final muted = TextStyle(color: scheme.onSurfaceVariant);
    final late = _elapsed >= _patience;
    final left = _timeLeft(context);
    return Scaffold(
      body: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(UiTokens.padScreen),
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 420),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  const Center(child: BrandMark(size: 72)),
                  const SizedBox(height: 28),
                  Text(
                    l10n.syncTitle,
                    textAlign: TextAlign.center,
                    style: theme.textTheme.titleLarge
                        ?.copyWith(fontWeight: FontWeight.w700),
                  ),
                  const SizedBox(height: 8),
                  Text(l10n.syncIntro,
                      textAlign: TextAlign.center, style: muted),
                  const SizedBox(height: 28),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: [
                      Text(
                        '$_percent%',
                        style: theme.textTheme.headlineMedium
                            ?.copyWith(fontWeight: FontWeight.w700),
                      ),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Padding(
                          padding: const EdgeInsets.only(bottom: 5),
                          child: Text(left ?? '',
                              textAlign: TextAlign.end, style: muted),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 10),
                  ClipRRect(
                    borderRadius: BorderRadius.circular(UiTokens.radiusSm),
                    child: TweenAnimationBuilder<double>(
                      tween: Tween(begin: 0, end: _percent / 100),
                      duration: const Duration(milliseconds: 500),
                      builder: (_, value, __) => LinearProgressIndicator(
                        value: value,
                        minHeight: 10,
                        semanticsLabel: l10n.syncTitle,
                      ),
                    ),
                  ),
                  const SizedBox(height: 24),
                  for (final step in _status?.steps ?? const <SyncStep>[])
                    _StepRow(step: step),
                  if (_failed) ...[
                    const SizedBox(height: 12),
                    Text(l10n.syncRelayUnreachable,
                        textAlign: TextAlign.center,
                        style: TextStyle(color: scheme.error)),
                  ],
                  if (late) ...[
                    const SizedBox(height: 20),
                    OutlinedButton(
                      onPressed: () => unawaited(_open()),
                      child: Text(l10n.syncOpenNow),
                    ),
                    const SizedBox(height: 8),
                    Text(l10n.syncOpenNowHint,
                        textAlign: TextAlign.center,
                        style: theme.textTheme.bodySmall?.merge(muted)),
                  ],
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _StepRow extends StatelessWidget {
  const _StepRow({required this.step});

  final SyncStep step;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 7),
      child: Row(
        children: [
          SizedBox.square(
            dimension: 22,
            child: step.done
                ? const Icon(Icons.check_circle_rounded,
                    size: 22, color: Color(UiTokens.online))
                : const Padding(
                    padding: EdgeInsets.all(3),
                    child: CircularProgressIndicator(strokeWidth: 2),
                  ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Text(switch (step.name) {
              'account' => l10n.syncStepAccount,
              'chat' => l10n.syncStepChat,
              _ => l10n.syncStepHistory,
            }),
          ),
          if (step.items > 0)
            Text('${step.items}',
                style: TextStyle(color: scheme.onSurfaceVariant)),
        ],
      ),
    );
  }
}

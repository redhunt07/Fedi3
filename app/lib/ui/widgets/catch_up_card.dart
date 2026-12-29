/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../screens/catch_up_screen.dart';
import '../theme/ui_tokens.dart';

/// What the core found worth reading again after the time away.
class CatchUp {
  const CatchUp({this.quiet = const [], this.shared = const []});

  factory CatchUp.fromJson(Map<String, dynamic> json) {
    List<Map<String, dynamic>> posts(Object? raw) => [
          if (raw is List)
            for (final item in raw)
              if (item is Map) item.cast<String, dynamic>(),
        ];
    return CatchUp(quiet: posts(json['quiet']), shared: posts(json['shared']));
  }

  /// Posts of followed accounts that publish rarely.
  final List<Map<String, dynamic>> quiet;

  /// Posts boosted by several followed accounts, each one once.
  final List<Map<String, dynamic>> shared;

  bool get isEmpty => quiet.isEmpty && shared.isEmpty;
}

/// "What I missed", on top of Home after some hours away. It takes no room
/// when there is nothing to find again.
class CatchUpCard extends StatefulWidget {
  const CatchUpCard({super.key, required this.appState});

  final AppState appState;

  @override
  State<CatchUpCard> createState() => _CatchUpCardState();
}

class _CatchUpCardState extends State<CatchUpCard> {
  CatchUp _catchUp = const CatchUp();
  late final AppLifecycleListener _lifecycle;
  late bool _running;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  @override
  void initState() {
    super.initState();
    _running = widget.appState.isRunning;
    widget.appState.addListener(_onAppState);
    // Coming back to the app is what "away" ends with.
    _lifecycle = AppLifecycleListener(onResume: _load);
    _load();
  }

  @override
  void dispose() {
    widget.appState.removeListener(_onAppState);
    _lifecycle.dispose();
    super.dispose();
  }

  void _onAppState() {
    final running = widget.appState.isRunning;
    if (running == _running) return;
    _running = running;
    if (running) _load();
  }

  Future<void> _load() async {
    if (!widget.appState.isRunning || widget.appState.config == null) return;
    try {
      final catchUp = CatchUp.fromJson(await _api.fetchCatchUp());
      if (mounted) setState(() => _catchUp = catchUp);
    } catch (_) {
      // Not worth an error: the feed below is all there.
    }
  }

  Future<void> _close() async {
    setState(() => _catchUp = const CatchUp());
    try {
      await _api.closeCatchUp();
    } catch (_) {
      // It comes back at the next start, and can be closed again.
    }
  }

  Future<void> _open() async {
    final done = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) =>
            CatchUpScreen(appState: widget.appState, catchUp: _catchUp),
      ),
    );
    if (done == true && mounted) await _close();
  }

  @override
  Widget build(BuildContext context) {
    final catchUp = _catchUp;
    if (catchUp.isEmpty) return const SizedBox.shrink();
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final muted =
        TextStyle(color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta);
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 4, 12, 10),
      child: Material(
        color: scheme.primaryContainer.withAlpha(90),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: _open,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(14, 10, 4, 10),
            child: Row(
              children: [
                Icon(Icons.history_rounded, color: scheme.primary),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(l.catchUpTitle,
                          style: const TextStyle(fontWeight: FontWeight.w700)),
                      const SizedBox(height: 2),
                      if (catchUp.quiet.isNotEmpty)
                        Text(l.catchUpQuietCount(catchUp.quiet.length),
                            style: muted),
                      if (catchUp.shared.isNotEmpty)
                        Text(l.catchUpSharedCount(catchUp.shared.length),
                            style: muted),
                    ],
                  ),
                ),
                IconButton(
                  tooltip: l.catchUpDismiss,
                  onPressed: _close,
                  icon: const Icon(Icons.close_rounded, size: 20),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/background_service.dart';
import '../theme/ui_tokens.dart';

/// What calls and messages need from Android while the app is closed, on one
/// page: one button gives everything in turn, a smaller one skips it.
///
/// It is the first page after the setup and after an update, while something
/// is missing. **Settings → Security** has the same choices.
class BackgroundSetupScreen extends StatefulWidget {
  const BackgroundSetupScreen({
    super.key,
    required this.limits,
    this.read = BackgroundService.limits,
    this.lift = BackgroundService.liftLimit,
  });

  /// What is missing now, see [BackgroundService.limits].
  final Set<String> limits;
  final Future<Set<String>> Function() read;
  final Future<bool> Function(String limit) lift;

  @override
  State<BackgroundSetupScreen> createState() => _BackgroundSetupScreenState();
}

class _BackgroundSetupScreenState extends State<BackgroundSetupScreen> {
  static const _order = BackgroundService.allLimits;

  late final AppLifecycleListener _lifecycle;
  late Set<String> _limits = widget.limits;

  /// The step the user is at after the large button, or null.
  String? _step;

  /// The answer to a step is on its way: coming back to the app is part of it.
  bool _lifting = false;

  @override
  void initState() {
    super.initState();
    _lifecycle = AppLifecycleListener(onResume: () {
      if (!_lifting) unawaited(_goOn());
    });
  }

  @override
  void dispose() {
    _lifecycle.dispose();
    super.dispose();
  }

  Future<void> _start(String limit, {required bool goOn}) async {
    _step = goOn ? limit : null;
    setState(() => _lifting = true);
    final answered = await widget.lift(limit);
    if (!mounted) return;
    setState(() => _lifting = false);
    // Otherwise the user is on a page of the system and comes back later.
    if (answered) await _goOn();
  }

  /// Reads what is still missing and asks for the next one. What the user
  /// refused is not asked twice.
  Future<void> _goOn() async {
    final step = _step;
    _step = null;
    final limits = await widget.read();
    if (!mounted) return;
    if (limits.isEmpty) return Navigator.of(context).pop();
    setState(() => _limits = limits);
    if (step == null) return;
    final next = _order.skip(_order.indexOf(step) + 1).where(limits.contains);
    if (next.isNotEmpty) await _start(next.first, goOn: true);
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final missing = _order.where(_limits.contains);
    return PopScope(
      // Skipping it is a choice, not a slip.
      canPop: false,
      child: Scaffold(
        body: SafeArea(
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 520),
              child: Column(
                children: [
                  Expanded(
                    child: ListView(
                      padding: const EdgeInsets.fromLTRB(16, 32, 16, 16),
                      children: [
                        Icon(Icons.notifications_active_rounded,
                            size: 56, color: scheme.primary),
                        const SizedBox(height: 16),
                        Text(
                          l10n.backgroundSetupTitle,
                          textAlign: TextAlign.center,
                          style: const TextStyle(
                              fontSize: UiTokens.textDisplay,
                              fontWeight: FontWeight.w700),
                        ),
                        const SizedBox(height: 8),
                        Text(
                          l10n.backgroundSetupBody,
                          textAlign: TextAlign.center,
                          style: TextStyle(color: scheme.onSurfaceVariant),
                        ),
                        const SizedBox(height: 20),
                        for (final limit in _order)
                          _row(context, limit, _limits.contains(limit)),
                      ],
                    ),
                  ),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(24, 8, 24, 0),
                    child: SizedBox(
                      width: double.infinity,
                      height: 52,
                      child: FilledButton(
                        onPressed: _lifting
                            ? null
                            : () => _start(missing.first, goOn: true),
                        child: Text(l10n.backgroundSetupAllow),
                      ),
                    ),
                  ),
                  TextButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: Text(
                      l10n.starterSkip,
                      style: TextStyle(
                        fontSize: UiTokens.textMeta,
                        fontWeight: FontWeight.w400,
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ),
                  const SizedBox(height: 8),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _row(BuildContext context, String limit, bool missing) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final (icon, title, hint) = switch (limit) {
      'notifications' => (
          Icons.notifications_rounded,
          l10n.backgroundSetupNotifications,
          l10n.backgroundSetupNotificationsHint
        ),
      'service' => (
          Icons.sync_rounded,
          l10n.backgroundServiceTitle,
          l10n.backgroundSetupServiceHint
        ),
      'battery' => (
          Icons.battery_charging_full_rounded,
          l10n.backgroundSetupBattery,
          l10n.backgroundSetupBatteryHint
        ),
      _ => (
          Icons.phone_locked_rounded,
          l10n.backgroundSetupFullScreen,
          l10n.backgroundSetupFullScreenHint
        ),
    };
    return ListTile(
      leading: Icon(icon, color: scheme.onSurfaceVariant),
      title: Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
      subtitle: Text(hint),
      trailing: Icon(
        missing ? Icons.chevron_right_rounded : Icons.check_circle_rounded,
        color: missing ? scheme.onSurfaceVariant : scheme.primary,
        semanticLabel: missing ? null : l10n.backgroundSetupDone,
      ),
      onTap: missing && !_lifting ? () => _start(limit, goOn: false) : null,
    );
  }
}

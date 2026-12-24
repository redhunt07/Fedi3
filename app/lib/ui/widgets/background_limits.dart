/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/background_service.dart';
import 'settings_group.dart';

/// What Android holds back while the screen is off: a tap opens the page of
/// the system where the user lifts it.
class BackgroundLimitRows extends StatelessWidget {
  const BackgroundLimitRows({super.key, required this.limits});

  final Set<String> limits;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (limits.contains('battery'))
          SettingsRow(
            icon: Icons.battery_alert_rounded,
            title: l10n.backgroundBatteryTitle,
            subtitle: l10n.backgroundBatteryHint,
            onTap: () => BackgroundService.liftLimit('battery'),
          ),
        if (limits.contains('fullScreen'))
          SettingsRow(
            icon: Icons.phone_locked_rounded,
            title: l10n.backgroundFullScreenTitle,
            subtitle: l10n.backgroundFullScreenHint,
            onTap: () => BackgroundService.liftLimit('fullScreen'),
          ),
      ],
    );
  }
}

/// Tells of the [limits] when the app opens, and closes once all are lifted.
class BackgroundLimitsDialog extends StatefulWidget {
  const BackgroundLimitsDialog({
    super.key,
    required this.limits,
    this.read = BackgroundService.limits,
  });

  final Set<String> limits;
  final Future<Set<String>> Function() read;

  @override
  State<BackgroundLimitsDialog> createState() => _BackgroundLimitsDialogState();
}

class _BackgroundLimitsDialogState extends State<BackgroundLimitsDialog> {
  late Set<String> _limits = widget.limits;

  /// The user comes back from the page of the system.
  late final AppLifecycleListener _lifecycle =
      AppLifecycleListener(onResume: () => unawaited(_reload()));

  @override
  void initState() {
    super.initState();
    _lifecycle;
  }

  @override
  void dispose() {
    _lifecycle.dispose();
    super.dispose();
  }

  Future<void> _reload() async {
    final limits = await widget.read();
    if (!mounted) return;
    if (limits.isEmpty) return Navigator.of(context).pop();
    setState(() => _limits = limits);
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(context.l10n.backgroundLimitsTitle),
        contentPadding: const EdgeInsets.fromLTRB(8, 12, 8, 0),
        content:
            SingleChildScrollView(child: BackgroundLimitRows(limits: _limits)),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(context.l10n.starterSkip),
          ),
        ],
      );
}

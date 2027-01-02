/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import 'settings_group.dart';
import '../../services/android_push.dart';
import '../../services/background_service.dart';
import '../../services/limits_notice.dart';
import '../theme/ui_tokens.dart';

/// Android-only toggle for the foreground keep-alive service that keeps
/// notifications flowing while the app is in the background.
class BackgroundServiceSettings extends StatefulWidget {
  const BackgroundServiceSettings({super.key});

  @override
  State<BackgroundServiceSettings> createState() =>
      _BackgroundServiceSettingsState();
}

class _BackgroundServiceSettingsState extends State<BackgroundServiceSettings> {
  bool _enabled = true;
  bool _running = false;
  bool _busy = false;
  Set<String> _limits = const {};
  late final AppLifecycleListener _lifecycle;

  @override
  void initState() {
    super.initState();
    // The user may come back from the settings of the system.
    _lifecycle = AppLifecycleListener(onResume: _load);
    _load();
  }

  @override
  void dispose() {
    _lifecycle.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final enabled = await BackgroundService.isEnabled();
    final running = await BackgroundService.isRunning();
    final limits = await BackgroundService.limits();
    if (!mounted) return;
    setState(() {
      _enabled = enabled;
      _running = running;
      _limits = limits;
    });
  }

  /// Stands for UnifiedPush on a phone without an app of it.
  static const _noApp = 'none';

  Future<void> _choose(String value) async {
    if (value == _noApp) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(context.l10n.pushNeedsApp)));
      return;
    }
    await AndroidPush.instance.choose(value);
  }

  Widget _source(BuildContext context) {
    final push = AndroidPush.instance;
    final l10n = context.l10n;
    return ListenableBuilder(
      listenable: push,
      builder: (context, _) => SettingsChoice<String>(
        icon: Icons.bolt_rounded,
        title: l10n.pushSourceTitle,
        subtitle: switch (push.source) {
          PushSource.push => l10n.pushWorks,
          PushSource.starting => l10n.pushStarting,
          PushSource.service => l10n.pushDirect,
          PushSource.noGoogle => l10n.pushNoGoogle,
          PushSource.noApp => l10n.pushNoApp,
          PushSource.noAccountRelay => l10n.pushNoAccountRelay,
          PushSource.noRelay => l10n.pushNoRelay,
          PushSource.refused => l10n.pushRefused,
        },
        value: push.choice,
        options: {
          AndroidPush.google: l10n.pushSourceGoogle,
          for (final app in push.apps.entries)
            app.key: l10n.pushSourceApp(app.value),
          if (push.apps.isEmpty) _noApp: 'UnifiedPush',
          AndroidPush.service: l10n.pushSourceDirect,
        },
        onChanged: _choose,
      ),
    );
  }

  Future<void> _change(bool value) async {
    setState(() => _busy = true);
    final enabled = await BackgroundService.setEnabled(
      value,
      statusText: context.l10n.backgroundServiceNotificationBody,
    );
    await AndroidPush.instance.sync();
    // Who turns it off here knows it: no page has to tell.
    await LimitsNotice.due(await BackgroundService.limits());
    final running = await BackgroundService.isRunning();
    if (!mounted) return;
    setState(() {
      _enabled = enabled;
      _running = running;
      _busy = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Column(
      children: [
        SettingsSwitch(
          icon: Icons.sync_rounded,
          title: context.l10n.backgroundServiceTitle,
          subtitle: context.l10n.backgroundServiceHint,
          value: _enabled,
          onChanged: _busy ? null : _change,
        ),
        if (_enabled) _source(context),
        for (final (limit, icon, title, hint) in [
          (
            'notifications',
            Icons.notifications_off_rounded,
            context.l10n.backgroundNotificationsTitle,
            context.l10n.backgroundNotificationsHint
          ),
          (
            'battery',
            Icons.battery_alert_rounded,
            context.l10n.backgroundBatteryTitle,
            context.l10n.backgroundBatteryHint
          ),
          (
            'fullScreen',
            Icons.phone_locked_rounded,
            context.l10n.backgroundFullScreenTitle,
            context.l10n.backgroundFullScreenHint
          ),
        ])
          if (_enabled && _limits.contains(limit))
            SettingsRow(
              icon: icon,
              title: title,
              subtitle: hint,
              onTap: () async {
                if (await BackgroundService.liftLimit(limit)) await _load();
              },
            ),
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
          child: Row(
            children: [
              Icon(
                _running ? Icons.sync_rounded : Icons.pause_circle_outline,
                size: 16,
                color: _running ? scheme.primary : scheme.onSurfaceVariant,
              ),
              const SizedBox(width: 6),
              Text(
                _running
                    ? context.l10n.backgroundServiceRunning
                    : context.l10n.backgroundServiceIdle,
                style: TextStyle(
                  fontSize: UiTokens.textCaption,
                  color: _running ? scheme.primary : scheme.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

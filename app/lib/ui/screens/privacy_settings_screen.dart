/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:flutter/foundation.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/ui_prefs.dart';
import '../../state/app_state.dart';
import '../widgets/settings_group.dart';
import 'telemetry_screen.dart';

class PrivacySettingsScreen extends StatefulWidget {
  const PrivacySettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<PrivacySettingsScreen> createState() => _PrivacySettingsScreenState();
}

class _PrivacySettingsScreenState extends State<PrivacySettingsScreen> {
  bool _locked = false;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    _locked = widget.appState.config!.manuallyApprovesFollowers;
  }

  @override
  Widget build(BuildContext context) {
    final prefs = widget.appState.prefs;
    return Scaffold(
      appBar: AppBar(
        title: Text(context.l10n.privacyTitle),
        actions: [
          TextButton(
            onPressed: _saving ? null : _save,
            child: Text(context.l10n.save),
          ),
        ],
      ),
      body: SettingsPage(
        children: [
          SettingsGroup(
            children: [
              SettingsSwitch(
                icon: Icons.lock_outline_rounded,
                title: context.l10n.privacyLockedAccount,
                subtitle: context.l10n.privacyLockedAccountHint,
                value: _locked,
                onChanged: (v) => setState(() => _locked = v),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.telemetrySectionTitle,
            children: [
              SettingsSwitch(
                title: context.l10n.telemetryEnabled,
                subtitle: context.l10n.telemetryEnabledHint,
                value: prefs.telemetryEnabled,
                onChanged: (v) =>
                    _update((current) => current.copyWith(telemetryEnabled: v)),
              ),
              SettingsSwitch(
                title: context.l10n.telemetryMonitoringEnabled,
                subtitle: context.l10n.telemetryMonitoringHint,
                value: prefs.clientMonitoringEnabled,
                onChanged: (v) => _update(
                    (current) => current.copyWith(clientMonitoringEnabled: v)),
              ),
              if (kDebugMode || prefs.clientMonitoringEnabled)
                SettingsRow(
                  title: context.l10n.telemetryOpen,
                  onTap: () => Navigator.of(context).push(MaterialPageRoute(
                      builder: (_) => const TelemetryScreen())),
                ),
            ],
          ),
        ],
      ),
    );
  }

  Future<void> _update(UiPrefs Function(UiPrefs current) change) async {
    await widget.appState.updatePrefs(change);
    if (mounted) setState(() {});
  }

  Future<void> _save() async {
    final messenger = ScaffoldMessenger.of(context);
    final l10n = context.l10n;
    setState(() => _saving = true);
    try {
      final updated =
          widget.appState.config!.copyWith(manuallyApprovesFollowers: _locked);
      await widget.appState.replaceConfig(updated);
      messenger.showSnackBar(SnackBar(content: Text(l10n.settingsSaved)));
    } catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(l10n.err(e.toString()))));
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }
}

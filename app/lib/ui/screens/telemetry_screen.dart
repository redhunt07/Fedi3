/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/telemetry_service.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/settings_group.dart';

class TelemetryScreen extends StatefulWidget {
  const TelemetryScreen({super.key});

  @override
  State<TelemetryScreen> createState() => _TelemetryScreenState();
}

class _TelemetryScreenState extends State<TelemetryScreen> {
  bool _loading = true;
  List<TelemetryEvent> _events = const [];

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() => _loading = true);
    final items = await TelemetryService.loadRecent(limit: 200);
    if (!mounted) return;
    setState(() {
      _events = items;
      _loading = false;
    });
  }

  Future<void> _clear() async {
    await TelemetryService.clear();
    await _load();
  }

  Future<void> _export() async {
    final l10n = context.l10n;
    final file = await TelemetryService.exportLog();
    if (file == null) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(l10n.telemetryExportEmpty)),
      );
      return;
    }
    if (!context.mounted) return;
    await SharePlus.instance.share(
        ShareParams(files: [XFile(file.path)], subject: l10n.telemetryTitle));
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: Text(context.l10n.telemetryTitle),
        actions: [
          IconButton(
            tooltip: context.l10n.telemetryRefresh,
            onPressed: _loading ? null : _load,
            icon: const Icon(Icons.refresh),
          ),
          IconButton(
            tooltip: context.l10n.telemetryExport,
            onPressed: _loading ? null : _export,
            icon: const Icon(Icons.upload_file_outlined),
          ),
          IconButton(
            tooltip: context.l10n.telemetryClear,
            onPressed: _loading ? null : _clear,
            icon: const Icon(Icons.delete_outline),
          ),
        ],
      ),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : _events.isEmpty
              ? EmptyState(
                  icon: Icons.monitor_heart_outlined,
                  title: context.l10n.telemetryEmpty,
                )
              : SettingsPage(
                  children: [
                    SettingsGroup(
                      children: [
                        for (final ev in _events)
                          Padding(
                            padding: const EdgeInsets.all(14),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Row(
                                  children: [
                                    PillTag(label: ev.type),
                                    const SizedBox(width: 8),
                                    Expanded(
                                      child: Text(
                                        _when(ev.ts.toLocal()),
                                        style: TextStyle(
                                          fontSize: UiTokens.textCaption,
                                          color: Theme.of(context)
                                              .colorScheme
                                              .onSurfaceVariant,
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                                const SizedBox(height: 8),
                                SelectableText(ev.message),
                                if (ev.data != null && ev.data!.isNotEmpty) ...[
                                  const SizedBox(height: 6),
                                  SelectableText(
                                    ev.data.toString(),
                                    style: TextStyle(
                                      fontSize: UiTokens.textMeta,
                                      color: Theme.of(context)
                                          .colorScheme
                                          .onSurfaceVariant,
                                    ),
                                  ),
                                ],
                              ],
                            ),
                          ),
                      ],
                    ),
                  ],
                ),
    );
  }

  static String _when(DateTime t) {
    String two(int v) => v.toString().padLeft(2, '0');
    return '${t.year}-${two(t.month)}-${two(t.day)} '
        '${two(t.hour)}:${two(t.minute)}:${two(t.second)}';
  }
}

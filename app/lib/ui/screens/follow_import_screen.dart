/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/follow_import.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/settings_group.dart';

/// Follows the accounts of a list exported by Mastodon or another server.
/// The work itself is in [FollowImport] and goes on when this page closes.
class FollowImportScreen extends StatefulWidget {
  const FollowImportScreen({super.key, required this.appState, this.job});

  final AppState appState;

  /// Tests pass their own; the app has one.
  final FollowImport? job;

  @override
  State<FollowImportScreen> createState() => _FollowImportScreenState();
}

class _FollowImportScreenState extends State<FollowImportScreen> {
  final _pasted = TextEditingController();
  List<String> _accounts = const [];
  String? _error;

  FollowImport get _job => widget.job ?? FollowImport.instance;

  @override
  void initState() {
    super.initState();
    _pasted.addListener(_readPasted);
  }

  @override
  void dispose() {
    _pasted.dispose();
    super.dispose();
  }

  void _readPasted() {
    final accounts = FollowList.parse(_pasted.text);
    setState(() {
      _accounts = accounts;
      _error = null;
    });
  }

  Future<void> _pickFile() async {
    final l10n = context.l10n;
    String? error;
    var accounts = const <String>[];
    try {
      // No filter: Android knows a CSV that arrived by mail or chat as a
      // generic file and would grey it out.
      final file = await openFile();
      if (file == null) return;
      if (await file.length() > FollowList.maxBytes) {
        error = l10n.followImportTooBig;
      } else {
        final text =
            utf8.decode(await file.readAsBytes(), allowMalformed: true);
        accounts = FollowList.parse(text);
        if (accounts.isEmpty) error = l10n.followImportEmpty;
      }
    } catch (_) {
      error = l10n.followImportUnreadable;
    }
    if (!mounted) return;
    setState(() {
      _accounts = accounts;
      _error = error;
    });
  }

  void _start() {
    if (!widget.appState.isRunning) {
      setState(() => _error = context.l10n.followImportCoreOff);
      return;
    }
    _job.start(widget.appState, _accounts);
    _pasted.clear();
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return Scaffold(
      appBar: AppBar(title: Text(l10n.followImportTitle)),
      body: ListenableBuilder(
        listenable: Listenable.merge([_job, widget.appState]),
        builder: (context, _) {
          final mine = _job.hasList && _job.belongsTo(widget.appState.config);
          return SettingsPage(
            children: mine ? _progress(context) : _choose(context),
          );
        },
      ),
    );
  }

  List<Widget> _choose(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final muted = TextStyle(color: scheme.onSurfaceVariant);
    final pastedSomething = _pasted.text.trim().isNotEmpty;
    return [
      Text(l10n.followImportHint, style: muted),
      const SizedBox(height: 18),
      SettingsGroup(
        title: l10n.followImportStepsTitle,
        children: [
          Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(l10n.followImportSteps,
                    style: const TextStyle(height: 1.5)),
                const SizedBox(height: 16),
                FilledButton.icon(
                  onPressed: _pickFile,
                  icon: const Icon(Icons.upload_file_rounded),
                  label: Text(l10n.followImportPick),
                ),
              ],
            ),
          ),
        ],
      ),
      SettingsGroup(
        title: l10n.followImportPasteLabel,
        children: [
          Padding(
            padding: const EdgeInsets.all(16),
            child: TextField(
              controller: _pasted,
              minLines: 3,
              maxLines: 8,
              autocorrect: false,
              enableSuggestions: false,
              keyboardType: TextInputType.multiline,
              decoration: InputDecoration(hintText: l10n.followImportPasteHint),
            ),
          ),
        ],
      ),
      if (_error != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 16),
          child: Text(_error!, style: TextStyle(color: scheme.error)),
        )
      else if (_accounts.isNotEmpty || pastedSomething)
        Padding(
          padding: const EdgeInsets.only(bottom: 16),
          child: Text(l10n.followImportFound(_accounts.length), style: muted),
        ),
      if (_accounts.isNotEmpty)
        FilledButton(
          onPressed: _start,
          style: FilledButton.styleFrom(minimumSize: const Size.fromHeight(52)),
          child: Text(l10n.followImportStart(_accounts.length)),
        ),
    ];
  }

  List<Widget> _progress(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final muted =
        TextStyle(color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta);
    final job = _job;
    final title = job.running
        ? l10n.followImportRunning(job.done, job.total)
        : job.finished
            ? l10n.followImportDone
            : l10n.followImportPaused(job.remaining);
    final failed = job.failed;
    return [
      SettingsGroup(
        children: [
          Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    if (job.finished) ...[
                      Icon(Icons.check_circle_rounded, color: scheme.primary),
                      const SizedBox(width: 10),
                    ],
                    Expanded(
                      child: Text(title,
                          style: Theme.of(context).textTheme.titleMedium),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                ClipRRect(
                  borderRadius: BorderRadius.circular(4),
                  child: LinearProgressIndicator(
                    minHeight: 6,
                    value: job.total == 0 ? 0 : job.done / job.total,
                  ),
                ),
                if (job.running) ...[
                  const SizedBox(height: 12),
                  Text(l10n.followImportRunningHint, style: muted),
                ],
              ],
            ),
          ),
          SettingsRow(
            icon: Icons.person_add_alt_1_outlined,
            title: l10n.followImportFollowed,
            trailing: _count(context, job.followed),
          ),
          SettingsRow(
            icon: Icons.how_to_reg_outlined,
            title: l10n.followImportAlready,
            trailing: _count(context, job.already),
          ),
          if (failed.isNotEmpty)
            SettingsRow(
              icon: Icons.cloud_off_outlined,
              title: l10n.followImportFailed,
              subtitle: l10n.followImportFailedHint,
              trailing: _count(context, failed.length),
            ),
        ],
      ),
      if (failed.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(bottom: 18),
          child: SelectableText(
            failed.map((account) => '@$account').join('\n'),
            style: muted,
          ),
        ),
      if (job.running)
        OutlinedButton(onPressed: job.stop, child: Text(l10n.followImportStop))
      else ...[
        if (job.remaining > 0)
          FilledButton(
            onPressed: widget.appState.isRunning ? job.resume : null,
            child: Text(l10n.followImportResume),
          )
        else if (failed.isNotEmpty)
          FilledButton(
            onPressed: widget.appState.isRunning ? job.retryFailed : null,
            child: Text(l10n.followImportRetry),
          ),
        const SizedBox(height: 8),
        TextButton(onPressed: job.clear, child: Text(l10n.followImportAgain)),
      ],
    ];
  }

  Widget _count(BuildContext context, int value) => Text(
        '$value',
        style: Theme.of(context)
            .textTheme
            .titleMedium
            ?.copyWith(fontFeatures: const [FontFeature.tabularFigures()]),
      );
}

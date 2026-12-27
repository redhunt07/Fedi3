/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../utils/app_sheet.dart';

/// What the user can do about an account. The same three choices, with the
/// same words, wherever the account appears.
enum AccountAction { mute, block, report }

/// The account and, for a report, the posts it is about.
class ModerationTarget {
  const ModerationTarget({
    required this.actor,
    required this.name,
    this.posts = const [],
  });

  final String actor;
  final String name;
  final List<String> posts;
}

String accountActionLabel(
    BuildContext context, AccountAction action, ModerationTarget target) {
  final l = context.l10n;
  final store = ModerationStore.instance;
  return switch (action) {
    AccountAction.mute => store.isMuted(target.actor)
        ? l.accountUnmute(target.name)
        : l.accountMute(target.name),
    AccountAction.block => store.isBlocked(target.actor)
        ? l.accountUnblock(target.name)
        : l.accountBlock(target.name),
    AccountAction.report => l.accountReport,
  };
}

IconData accountActionIcon(AccountAction action) => switch (action) {
      AccountAction.mute => Icons.volume_off_outlined,
      AccountAction.block => Icons.block_rounded,
      AccountAction.report => Icons.flag_outlined,
    };

/// Entries for a [PopupMenuButton] whose value type is [Object].
List<PopupMenuEntry<Object>> accountMenuEntries(
    BuildContext context, ModerationTarget target) {
  final error = Theme.of(context).colorScheme.error;
  return [
    for (final action in AccountAction.values)
      PopupMenuItem<Object>(
        value: action,
        child: Row(
          children: [
            Icon(accountActionIcon(action),
                size: 20, color: action == AccountAction.mute ? null : error),
            const SizedBox(width: 12),
            Flexible(
              child: Text(
                accountActionLabel(context, action, target),
                overflow: TextOverflow.ellipsis,
                style: action == AccountAction.mute
                    ? null
                    : TextStyle(color: error),
              ),
            ),
          ],
        ),
      ),
  ];
}

/// The same entries for a bottom sheet that returns the chosen value.
List<Widget> accountSheetTiles(BuildContext context, ModerationTarget target) {
  final error = Theme.of(context).colorScheme.error;
  return [
    for (final action in AccountAction.values)
      ListTile(
        leading: Icon(accountActionIcon(action),
            color: action == AccountAction.mute ? null : error),
        title: Text(
          accountActionLabel(context, action, target),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: action == AccountAction.mute ? null : TextStyle(color: error),
        ),
        onTap: () => Navigator.of(context).pop(action),
      ),
  ];
}

/// Runs the choice. Returns whether something changed.
Future<bool> runAccountAction(
  BuildContext context,
  AppState appState,
  AccountAction action,
  ModerationTarget target,
) async {
  final config = appState.config;
  if (config == null) return false;
  final api = CoreApi(config: config);
  final store = ModerationStore.instance;
  final l = context.l10n;
  final messenger = ScaffoldMessenger.of(context);
  void say(String text, {VoidCallback? undo}) {
    messenger.hideCurrentSnackBar();
    messenger.showSnackBar(SnackBar(
      content: Text(text),
      action:
          undo == null ? null : SnackBarAction(label: l.undo, onPressed: undo),
    ));
  }

  try {
    switch (action) {
      case AccountAction.mute:
        final mute = !store.isMuted(target.actor);
        await store.setMuted(api, target.actor, mute);
        say(
          mute
              ? l.accountMutedDone(target.name)
              : l.accountUnmutedDone(target.name),
          undo: () async {
            try {
              await store.setMuted(api, target.actor, !mute);
            } catch (e) {
              say(l.err(e.toString()));
            }
          },
        );
      case AccountAction.block:
        if (store.isBlocked(target.actor)) {
          await store.setBlocked(api, target.actor, false);
          say(l.accountUnblockedDone(target.name));
          return true;
        }
        if (await _confirmBlock(context, target.name) != true) return false;
        await store.setBlocked(api, target.actor, true);
        say(l.accountBlockedDone(target.name));
      case AccountAction.report:
        final report = await showAppSheet<_Report>(
          context: context,
          isScrollControlled: true,
          showDragHandle: true,
          builder: (_) => _ReportSheet(
            name: target.name,
            canBlock: !store.isBlocked(target.actor),
          ),
        );
        if (report == null) return false;
        await api.report(
          actor: target.actor,
          objects: target.posts,
          comment: report.comment,
        );
        if (report.block) {
          await store.setBlocked(api, target.actor, true);
        }
        say(l.reportSent);
    }
    return true;
  } catch (e) {
    say(l.err(e.toString()));
    return false;
  }
}

Future<bool?> _confirmBlock(BuildContext context, String name) =>
    showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.accountBlockConfirm(name)),
        content: Text(context.l10n.accountBlockHint),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.cancel),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: Theme.of(context).colorScheme.error,
              foregroundColor: Theme.of(context).colorScheme.onError,
            ),
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.accountBlockAction),
          ),
        ],
      ),
    );

class _Report {
  const _Report(this.comment, this.block);

  final String comment;
  final bool block;
}

class _ReportSheet extends StatefulWidget {
  const _ReportSheet({required this.name, required this.canBlock});

  final String name;
  final bool canBlock;

  @override
  State<_ReportSheet> createState() => _ReportSheetState();
}

class _ReportSheetState extends State<_ReportSheet> {
  final _details = TextEditingController();
  int? _reason;
  bool _block = false;

  @override
  void dispose() {
    _details.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final reasons = [
      l.reportReasonSpam,
      l.reportReasonHarassment,
      l.reportReasonViolence,
      l.reportReasonNudity,
      l.reportReasonFalse,
      l.reportReasonOther,
    ];
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: EdgeInsets.fromLTRB(
          20, 0, 20, 16 + MediaQuery.viewInsetsOf(context).bottom),
      child: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(l.reportTitle(widget.name),
                style: Theme.of(context)
                    .textTheme
                    .titleLarge
                    ?.copyWith(fontWeight: FontWeight.w800)),
            const SizedBox(height: 4),
            Text(l.reportHint,
                style: TextStyle(color: scheme.onSurfaceVariant)),
            const SizedBox(height: 14),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final (index, reason) in reasons.indexed)
                  ChoiceChip(
                    label: Text(reason),
                    selected: _reason == index,
                    onSelected: (_) => setState(() => _reason = index),
                  ),
              ],
            ),
            const SizedBox(height: 14),
            TextField(
              controller: _details,
              maxLength: 1000,
              minLines: 2,
              maxLines: 5,
              decoration: InputDecoration(hintText: l.reportDetailsHint),
            ),
            if (widget.canBlock)
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(l.reportAlsoBlock),
                value: _block,
                onChanged: (value) => setState(() => _block = value),
              ),
            const SizedBox(height: 8),
            FilledButton(
              onPressed: _reason == null
                  ? null
                  : () {
                      final details = _details.text.trim();
                      final reason = reasons[_reason!];
                      Navigator.of(context).pop(_Report(
                        details.isEmpty ? reason : '$reason: $details',
                        _block,
                      ));
                    },
              child: Text(l.reportSend),
            ),
          ],
        ),
      ),
    );
  }
}

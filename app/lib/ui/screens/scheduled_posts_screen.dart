/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/scheduled_post.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/note_text.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/skeleton.dart';
import 'compose_screen.dart';

/// The posts waiting on this device for their time, soonest first.
class ScheduledPostsScreen extends StatefulWidget {
  const ScheduledPostsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<ScheduledPostsScreen> createState() => _ScheduledPostsScreenState();
}

class _ScheduledPostsScreenState extends State<ScheduledPostsScreen> {
  List<ScheduledPost> _posts = const [];
  bool _loading = true;
  String? _error;
  StreamSubscription<CoreEvent>? _events;

  CoreApi? get _api {
    final cfg = widget.appState.config;
    return cfg == null || !widget.appState.isRunning
        ? null
        : CoreApi(config: cfg);
  }

  @override
  void initState() {
    super.initState();
    _load();
    // The core publishes a post while this page is open.
    final cfg = widget.appState.config;
    if (cfg != null) {
      _events = CoreEventStream(config: cfg)
          .stream(kind: 'scheduled')
          .listen((_) => _load(), onError: (_) {});
    }
  }

  @override
  void dispose() {
    _events?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    final api = _api;
    if (api == null) {
      if (mounted) setState(() => _loading = false);
      return;
    }
    try {
      final posts = await api.fetchScheduled();
      if (!mounted) return;
      setState(() {
        _posts = posts;
        _error = null;
        _loading = false;
      });
    } on CoreApiException catch (e) {
      if (!mounted) return;
      setState(() {
        _error = e.message;
        _loading = false;
      });
    }
  }

  Future<void> _act(Future<void> Function(CoreApi api) action) async {
    final api = _api;
    if (api == null) return;
    final l10n = context.l10n;
    final messenger = ScaffoldMessenger.of(context);
    try {
      await action(api);
    } on CoreApiException {
      messenger
          .showSnackBar(SnackBar(content: Text(l10n.scheduledActionFailed)));
    }
    await _load();
  }

  Future<void> _edit(ScheduledPost post) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(
      fullscreenDialog: true,
      builder: (_) => ComposeScreen(appState: widget.appState, scheduled: post),
    ));
    await _load();
  }

  Future<void> _delete(ScheduledPost post) async {
    final l10n = context.l10n;
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l10n.scheduledDeleteTitle),
        content: Text(l10n.scheduledDeleteHint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l10n.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: MenuRow(
                  icon: Icons.delete_outline_rounded,
                  label: l10n.noteDelete,
                  danger: true)),
        ],
      ),
    );
    if (sure == true) await _act((api) => api.deleteScheduled(post.id));
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final Widget body;
    if (_loading) {
      body = Skeleton.posts();
    } else if (_error != null) {
      body = EmptyState(
        icon: Icons.error_outline_rounded,
        title: l10n.scheduledLoadFailed,
        action:
            OutlinedButton(onPressed: _load, child: Text(l10n.savedRefresh)),
      );
    } else if (_posts.isEmpty) {
      body = EmptyState(
        icon: Icons.event_note_outlined,
        title: l10n.scheduledEmptyTitle,
        message: l10n.scheduledEmptyHint,
      );
    } else {
      body = RefreshIndicator(
        onRefresh: _load,
        child: ListView(
          padding: const EdgeInsets.fromLTRB(16, 12, 16, 24),
          children: [
            Padding(
              padding: const EdgeInsets.only(bottom: 12),
              child: Text(l10n.scheduleHint,
                  style: TextStyle(
                      fontSize: UiTokens.textMeta,
                      color: scheme.onSurfaceVariant)),
            ),
            for (final post in _posts)
              Padding(
                padding: const EdgeInsets.only(bottom: 10),
                child: _ScheduledTile(
                  post: post,
                  onEdit: () => _edit(post),
                  onPublish: () => _act((api) => api.publishScheduled(post.id)),
                  onDelete: () => _delete(post),
                ),
              ),
          ],
        ),
      );
    }
    return Scaffold(
      appBar: AppBar(title: Text(l10n.scheduledTitle)),
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
          child: body,
        ),
      ),
    );
  }
}

class _ScheduledTile extends StatelessWidget {
  const _ScheduledTile({
    required this.post,
    required this.onEdit,
    required this.onPublish,
    required this.onDelete,
  });

  final ScheduledPost post;
  final VoidCallback onEdit;
  final VoidCallback onPublish;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final locale = MaterialLocalizations.of(context);
    final when = l10n.scheduleAt(
      locale.formatMediumDate(post.publishAt),
      locale.formatTimeOfDay(TimeOfDay.fromDateTime(post.publishAt),
          alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context)),
    );
    final text = noteHtmlToPlainText(post.contentHtml).trim();
    final files = post.attachments.length;
    final late = !post.failed && post.publishAt.isBefore(DateTime.now());
    return Card(
      margin: EdgeInsets.zero,
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onEdit,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 4, 14),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Icon(
                      post.failed
                          ? Icons.error_outline_rounded
                          : Icons.schedule_rounded,
                      size: 18,
                      color: post.failed ? scheme.error : scheme.primary),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      when,
                      style: TextStyle(
                          fontWeight: FontWeight.w700,
                          color: post.failed ? scheme.error : scheme.primary),
                    ),
                  ),
                  PopupMenuButton<VoidCallback>(
                    tooltip: l10n.scheduledActions,
                    onSelected: (action) => action(),
                    itemBuilder: (context) => [
                      PopupMenuItem(
                          value: onEdit,
                          child: MenuRow(
                              icon: Icons.edit_outlined,
                              label: l10n.scheduledEdit)),
                      PopupMenuItem(
                          value: onPublish,
                          child: MenuRow(
                              icon: Icons.send_rounded,
                              label: l10n.scheduledPublishNow)),
                      PopupMenuItem(
                          value: onDelete,
                          child: MenuRow(
                              icon: Icons.delete_outline_rounded,
                              label: l10n.noteDelete,
                              danger: true)),
                    ],
                  ),
                ],
              ),
              if (post.summary.trim().isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(right: 12, bottom: 4),
                  child: Text(post.summary.trim(),
                      style: TextStyle(
                          fontSize: UiTokens.textMeta,
                          color: scheme.onSurfaceVariant)),
                ),
              Padding(
                padding: const EdgeInsets.only(right: 12),
                child: Text(text,
                    maxLines: 4,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: UiTokens.textBody)),
              ),
              if (post.poll != null || files > 0)
                Padding(
                  padding: const EdgeInsets.only(top: 8, right: 12),
                  child: Wrap(spacing: 12, runSpacing: 4, children: [
                    if (post.poll case final poll?)
                      _Detail(Icons.poll_outlined,
                          l10n.scheduledPollOptions(poll.cleaned.length)),
                    if (files > 0)
                      _Detail(Icons.attach_file_rounded,
                          l10n.scheduledAttachments(files)),
                  ]),
                ),
              if (post.failed || late)
                Padding(
                  padding: const EdgeInsets.only(top: 8, right: 12),
                  child: Text(
                    post.failed ? l10n.scheduledFailed : l10n.scheduledLate,
                    style: TextStyle(
                        fontSize: UiTokens.textMeta,
                        color: post.failed
                            ? scheme.error
                            : scheme.onSurfaceVariant),
                  ),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

class _Detail extends StatelessWidget {
  const _Detail(this.icon, this.label);

  final IconData icon;
  final String label;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.onSurfaceVariant;
    return Row(mainAxisSize: MainAxisSize.min, children: [
      Icon(icon, size: 16, color: color),
      const SizedBox(width: 4),
      Text(label, style: TextStyle(fontSize: UiTokens.textMeta, color: color)),
    ]);
  }
}

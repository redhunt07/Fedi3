/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Posts around a post: quoted, before and after it.
part of '../note_card.dart';

class _QuotedPreview extends StatelessWidget {
  const _QuotedPreview({
    required this.appState,
    required this.label,
    required this.inReplyTo,
    required this.replyPreview,
    required this.quotePreview,
  });

  final AppState appState;
  final String label;
  final String inReplyTo;
  final Map<String, dynamic>? replyPreview;
  final Map<String, dynamic>? quotePreview;

  @override
  Widget build(BuildContext context) {
    final prev = replyPreview ?? quotePreview;
    if (prev == null) return const SizedBox.shrink();
    final inner = (prev['content'] as String?)?.trim() ??
        (prev['name'] as String?)?.trim() ??
        '';
    if (inner.isEmpty) return const SizedBox.shrink();

    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: InkWell(
        borderRadius: BorderRadius.circular(12),
        onTap: () async {
          if (inReplyTo.isEmpty) return;
          final obj = await ObjectRepository.instance.fetchObject(inReplyTo);
          if (!context.mounted || obj == null) return;
          final note = Note.tryParse(obj);
          if (note == null) return;
          final activity = {
            'id': note.id,
            'type': 'Create',
            'actor': note.attributedTo,
            'object': obj,
          };
          Navigator.of(context).push(
            MaterialPageRoute(
                builder: (_) =>
                    NoteDetailScreen(appState: appState, activity: activity)),
          );
        },
        child: Container(
          decoration: BoxDecoration(
            color: Theme.of(context)
                .colorScheme
                .surfaceContainerHighest
                .withAlpha(130),
            borderRadius: BorderRadius.circular(12),
          ),
          padding: const EdgeInsets.all(10),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(label,
                  style: TextStyle(
                      color: Theme.of(context)
                          .colorScheme
                          .onSurface
                          .withAlpha(179),
                      fontSize: 12)),
              const SizedBox(height: 6),
              HtmlWidget(inner,
                  customStylesBuilder: htmlLinkStyles(context),
                  onTapUrl: UrlPolicy.handleTap),
              if (inReplyTo.isNotEmpty) ...[
                const SizedBox(height: 6),
                Text(
                  replyTargetLabel(inReplyTo),
                  style: TextStyle(
                      color: Theme.of(context)
                          .colorScheme
                          .onSurface
                          .withAlpha(128),
                      fontSize: 12),
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _InlineThread extends StatelessWidget {
  const _InlineThread({
    required this.appState,
    required this.note,
    required this.show,
    required this.loading,
    required this.error,
    required this.parents,
    required this.onToggle,
  });

  final AppState appState;
  final Note note;
  final bool show;
  final bool loading;
  final String? error;
  final List<Note> parents;
  final VoidCallback onToggle;

  @override
  Widget build(BuildContext context) {
    final line = Theme.of(context).dividerColor.withAlpha(120);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Icon(Icons.reply_rounded,
                size: 16,
                color: Theme.of(context).colorScheme.onSurfaceVariant),
            const SizedBox(width: 6),
            Expanded(
              // "In reply to @bob@host" instead of the raw object URL.
              child: Text(
                '${context.l10n.noteInReplyTo} ${replyTargetLabel(note.inReplyTo)}',
                style: TextStyle(
                    color: Theme.of(context).colorScheme.onSurfaceVariant,
                    fontWeight: FontWeight.w500,
                    fontSize: 12.5),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            TextButton(
              onPressed: onToggle,
              child: Text(show
                  ? context.l10n.noteHideThread
                  : context.l10n.noteShowThread),
            ),
          ],
        ),
        if (show) ...[
          if (loading)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(context.l10n.noteLoadingThread),
            ),
          if (error != null)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                error!,
                style: TextStyle(
                    color: Theme.of(context).colorScheme.error, fontSize: 12),
              ),
            ),
          if (!loading && parents.isEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 6, left: 10),
              child: Text(
                note.inReplyTo,
                style: TextStyle(
                    color:
                        Theme.of(context).colorScheme.onSurface.withAlpha(128),
                    fontSize: 12),
                overflow: TextOverflow.ellipsis,
              ),
            ),
          if (parents.isNotEmpty) ...[
            const SizedBox(height: 6),
            for (final p in parents.reversed)
              _Nest(
                lineColor: line,
                child: _ThreadNotePreview(appState: appState, note: p),
              ),
          ],
        ],
      ],
    );
  }
}

class _ThreadNotePreview extends StatefulWidget {
  const _ThreadNotePreview({required this.appState, required this.note});

  final AppState appState;
  final Note note;

  @override
  State<_ThreadNotePreview> createState() => _ThreadNotePreviewState();
}

class _ThreadNotePreviewState extends State<_ThreadNotePreview> {
  ActorProfile? _actor;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final url = widget.note.attributedTo.trim();
    if (url.isEmpty) return;
    final p = await ActorRepository.instance.getActor(url);
    if (!mounted) return;
    setState(() => _actor = p);
  }

  @override
  Widget build(BuildContext context) {
    final name = _actor?.displayName ?? widget.note.attributedTo;
    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          _Avatar(
            url: _actor?.iconUrl ?? '',
            size: 28,
            showStatus: true,
            statusKey: _actor?.statusKey,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name,
                    style: const TextStyle(
                        fontWeight: FontWeight.w700, fontSize: 12),
                    overflow: TextOverflow.ellipsis),
                const SizedBox(height: 2),
                _NoteContent(
                  appState: widget.appState,
                  html: widget.note.contentHtml,
                  onTapUrl: (url) async {
                    final tag = hashtagFromUrl(url);
                    if (tag != null) {
                      Navigator.of(context).push(MaterialPageRoute(
                          builder: (_) => SearchScreen(
                                appState: widget.appState,
                                initialQuery: '#$tag',
                                initialTab: SearchTab.posts,
                              )));
                      return true;
                    }
                    if (looksLikeActorUrl(url)) {
                      Navigator.of(context).push(MaterialPageRoute(
                          builder: (_) => ProfileScreen(
                              appState: widget.appState, actorUrl: url)));
                      return true;
                    }
                    return UrlPolicy.handleTap(url);
                  },
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _InlineReplies extends StatelessWidget {
  const _InlineReplies({
    required this.appState,
    required this.noteId,
    required this.show,
    required this.loading,
    required this.error,
    required this.replies,
    required this.onToggle,
    required this.onLoadMore,
  });

  final AppState appState;
  final String noteId;
  final bool show;
  final bool loading;
  final String? error;
  final List<Map<String, dynamic>> replies;
  final VoidCallback onToggle;
  final VoidCallback? onLoadMore;

  @override
  Widget build(BuildContext context) {
    final line = Theme.of(context).dividerColor.withAlpha(120);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        // The toggle is the only control: the old duplicated label rendered the
        // same string twice side by side.
        TextButton(
          onPressed: onToggle,
          style: TextButton.styleFrom(
            padding: EdgeInsets.zero,
            minimumSize: const Size(0, 28),
            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
            foregroundColor: Theme.of(context).colorScheme.onSurfaceVariant,
            textStyle: Theme.of(context)
                .textTheme
                .labelMedium
                ?.copyWith(fontWeight: FontWeight.w600),
          ),
          child: Text(show
              ? context.l10n.noteHideReplies
              : context.l10n.noteShowReplies),
        ),
        if (show) ...[
          if (loading)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(context.l10n.noteLoadingReplies),
            ),
          if (error != null)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                error!,
                style: TextStyle(
                    color: Theme.of(context).colorScheme.error, fontSize: 12),
              ),
            ),
          if (!loading && replies.isEmpty && error == null)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                context.l10n.listNoItems,
                style: TextStyle(
                    color:
                        Theme.of(context).colorScheme.onSurface.withAlpha(128),
                    fontSize: 12),
              ),
            ),
          if (replies.isNotEmpty) ...[
            for (final a in replies.take(10))
              _Nest(
                lineColor: line,
                child: Padding(
                  padding: const EdgeInsets.only(top: 8),
                  child: NoteCard(
                    appState: appState,
                    item: TimelineItem.tryFromActivity(a) ??
                        TimelineItem(
                          activityId: (a['id'] as String?)?.trim() ?? '',
                          activityType: (a['type'] as String?)?.trim() ?? '',
                          actor: (a['actor'] as String?)?.trim() ?? '',
                          note: Note(
                            id: noteId,
                            attributedTo: '',
                            contentHtml: '',
                            summary: '',
                            sensitive: false,
                            published: '',
                            inReplyTo: '',
                            attachments: const [],
                            emojis: const [],
                            hashtags: const [],
                          ),
                          boostedBy: '',
                          inReplyToPreview: null,
                          quotePreview: null,
                        ),
                    showRawFallback: true,
                    rawActivity: a,
                  ),
                ),
              ),
            if (onLoadMore != null)
              Align(
                alignment: Alignment.centerRight,
                child: TextButton(
                  onPressed: onLoadMore,
                  child: Text(context.l10n.listLoadMore),
                ),
              ),
          ],
        ],
      ],
    );
  }
}

class _Nest extends StatelessWidget {
  const _Nest({required this.child, required this.lineColor});

  final Widget child;
  final Color lineColor;

  @override
  Widget build(BuildContext context) {
    return IntrinsicHeight(
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(width: 10),
          VerticalDivider(width: 2, thickness: 2, color: lineColor),
          const SizedBox(width: 10),
          Expanded(child: child),
        ],
      ),
    );
  }
}

/// Short, human label for the target of a reply: `@user@host` when the object
/// URL names its author (Mastodon, Misskey, Fedi3 layouts), else the host.
@visibleForTesting
String replyTargetLabel(String url) {
  final uri = Uri.tryParse(url.trim());
  if (uri == null || uri.host.isEmpty) return url;
  final segments = uri.pathSegments.where((s) => s.isNotEmpty).toList();
  for (var i = 0; i < segments.length; i++) {
    final seg = segments[i];
    if (seg.startsWith('@') && seg.length > 1) {
      return '@${seg.substring(1)}@${uri.host}';
    }
    if ((seg == 'users' || seg == 'u') && i + 1 < segments.length) {
      return '@${segments[i + 1]}@${uri.host}';
    }
  }
  return uri.host;
}

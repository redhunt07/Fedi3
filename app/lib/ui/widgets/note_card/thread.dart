/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Posts around a post: quoted, before and after it.
part of '../note_card.dart';

/// The post that a reply answers, above the reply. Opens the conversation.
/// Without the post, which may not have reached this device, it names whom the
/// reply answers.
class _ReplyContext extends StatelessWidget {
  const _ReplyContext({
    required this.inReplyTo,
    required this.parent,
    required this.onOpen,
  });

  final String inReplyTo;
  final Note? parent;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    if (parent case final parent?) {
      return QuotedPostCard(
          note: parent, label: l.noteInReplyTo, onTap: onOpen);
    }
    final color = Theme.of(context).colorScheme.onSurfaceVariant;
    return InkWell(
      borderRadius: BorderRadius.circular(UiTokens.radiusInput),
      onTap: onOpen,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 6),
        child: Row(
          children: [
            Icon(Icons.reply_rounded, size: 16, color: color),
            const SizedBox(width: 6),
            Flexible(
              child: Text(
                '${l.noteInReplyTo} ${replyTargetLabel(inReplyTo)}',
                style: TextStyle(
                    color: color,
                    fontWeight: FontWeight.w500,
                    fontSize: UiTokens.textMeta),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            Icon(Icons.chevron_right_rounded, size: 18, color: color),
          ],
        ),
      ),
    );
  }
}

/// The first replies under a post of a feed, and the way to all of them.
class _InlineReplies extends StatelessWidget {
  const _InlineReplies({
    required this.appState,
    required this.count,
    required this.show,
    required this.loading,
    required this.error,
    required this.replies,
    required this.onToggle,
    required this.onOpen,
  });

  /// Replies shown under the post: the others are in the conversation.
  static const shown = 3;

  final AppState appState;
  final int count;
  final bool show;
  final bool loading;
  final String? error;

  /// Oldest first.
  final List<TimelineItem> replies;
  final VoidCallback onToggle;

  /// Opens the whole conversation.
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final line = Theme.of(context).dividerColor.withAlpha(120);
    final quiet = TextButton.styleFrom(
      padding: EdgeInsets.zero,
      minimumSize: const Size(0, 32),
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      foregroundColor: scheme.onSurfaceVariant,
      textStyle: Theme.of(context)
          .textTheme
          .labelMedium
          ?.copyWith(fontWeight: FontWeight.w600),
    );
    final caption =
        TextStyle(color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        TextButton.icon(
          onPressed: onToggle,
          style: quiet,
          icon: Icon(
              show ? Icons.expand_less_rounded : Icons.expand_more_rounded,
              size: 18),
          label: Text(show ? l.noteHideReplies : l.noteRepliesShow(count)),
        ),
        if (show) ...[
          if (error case final error?)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(error,
                  style: TextStyle(
                      color: scheme.error, fontSize: UiTokens.textCaption)),
            )
          else if (loading && replies.isEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(l.noteLoadingReplies, style: caption),
            )
          else if (replies.isEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(l.noteRepliesNone, style: caption),
            ),
          for (final reply in replies.take(shown))
            _Nest(
              lineColor: line,
              child: Padding(
                padding: const EdgeInsets.only(top: 8),
                child: NoteCard(
                  key: ValueKey(reply.note.id),
                  appState: appState,
                  item: reply,
                  inThread: true,
                ),
              ),
            ),
          if (replies.isNotEmpty)
            TextButton.icon(
              onPressed: onOpen,
              style: quiet.copyWith(
                  foregroundColor: WidgetStatePropertyAll(scheme.primary)),
              icon: const Icon(Icons.forum_outlined, size: 18),
              label: Text(l.noteOpenConversation),
            ),
        ],
      ],
    );
  }
}

/// A post under the post it answers, with the line that ties the two.
class _Nest extends StatelessWidget {
  const _Nest({required this.child, required this.lineColor});

  final Widget child;
  final Color lineColor;

  @override
  Widget build(BuildContext context) {
    // A border, not a divider between two columns: a post lays itself out on
    // the width it gets and cannot say its height before.
    return Container(
      margin: const EdgeInsets.only(left: 10),
      padding: const EdgeInsets.only(left: 10),
      decoration: BoxDecoration(
        border: Border(left: BorderSide(color: lineColor, width: 2)),
      ),
      child: child,
    );
  }
}

/// Short, human label for the target of a reply: `@user@host` when the object
/// URL names its author (Mastodon, Misskey, Fedi3 layouts), else the host.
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

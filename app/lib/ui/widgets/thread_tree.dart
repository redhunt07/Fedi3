/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/conversation.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/open_url.dart';
import '../utils/post_layout.dart';
import 'note_card.dart';

/// Colour of the lines between posts.
Color threadLineColor(BuildContext context) => Color.alphaBlend(
    Theme.of(context).colorScheme.onSurface.withAlpha(52),
    Theme.of(context).colorScheme.surface);

/// Draws the lines of one post of a conversation: each post draws its piece,
/// from its top to its bottom, and the pieces meet.
class ThreadLinePainter extends CustomPainter {
  const ThreadLinePainter({
    required this.color,
    required this.x,
    required this.avatarTop,
    required this.avatarSize,
    this.link = ThreadLink.none,
    this.parentX = 0,
    this.through = const [],
    this.below = false,
  });

  final Color color;

  /// Middle of the picture of the post.
  final double x;
  final double avatarTop;
  final double avatarSize;
  final ThreadLink link;

  /// Middle of the picture of the post answered, for a branch.
  final double parentX;

  /// Lines that pass beside the post.
  final List<double> through;
  final bool below;

  static const _gap = 4.0;
  static const _bend = 10.0;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    for (final x in through) {
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), paint);
    }
    final middle = avatarTop + avatarSize / 2;
    switch (link) {
      case ThreadLink.none:
        break;
      case ThreadLink.straight:
        canvas.drawLine(Offset(x, 0), Offset(x, avatarTop - _gap), paint);
      case ThreadLink.branch:
        canvas.drawPath(
            Path()
              ..moveTo(parentX, 0)
              ..lineTo(parentX, middle - _bend)
              ..quadraticBezierTo(parentX, middle, parentX + _bend, middle)
              ..lineTo(x - avatarSize / 2 - _gap, middle),
            paint);
    }
    if (below) {
      canvas.drawLine(Offset(x, avatarTop + avatarSize + _gap),
          Offset(x, size.height), paint);
    }
  }

  @override
  bool shouldRepaint(ThreadLinePainter old) =>
      color != old.color ||
      x != old.x ||
      link != old.link ||
      parentX != old.parentX ||
      below != old.below ||
      avatarTop != old.avatarTop ||
      avatarSize != old.avatarSize ||
      through.length != old.through.length ||
      [for (final (i, x) in through.indexed) x != old.through[i]]
          .contains(true);
}

/// A reply in the tree of a conversation, with its lines.
class ThreadRow extends StatelessWidget {
  const ThreadRow({
    super.key,
    required this.appState,
    required this.entry,
    required this.side,
    required this.onFold,
    this.author,
    this.answered = '',
  });

  final AppState appState;
  final ThreadEntry entry;

  /// Space on the left of the first level.
  final double side;
  final VoidCallback onFold;

  /// Who wrote the first post, pointed out among the replies.
  final String? author;

  /// Address of whom the post answers, for where the lines do not say it.
  final String answered;

  static double _step(BuildContext context) =>
      postsEdgeToEdge(context) ? 26 : 30;

  /// Further in, a phone would have no room left for the words.
  static int maxLevel(BuildContext context) => postsEdgeToEdge(context) ? 3 : 6;

  @override
  Widget build(BuildContext context) {
    final step = _step(context);
    const avatar = NoteCard.replyAvatar;
    double middle(int level) => side + level * step + avatar / 2;
    final l = context.l10n;
    final left = side + entry.level * step;
    final item = entry.item;
    final Widget post = item != null
        ? NoteCard(
            appState: appState,
            item: item,
            style: PostStyle.reply,
            leading: left,
            answered: entry.named ? replyTargetLabel(answered) : null,
            isAuthor: item.note.attributedTo == author,
          )
        : _MissingRow(reply: entry.missing, left: left);
    final folded = entry.hidden > 0;
    return CustomPaint(
      painter: ThreadLinePainter(
        color: threadLineColor(context),
        x: middle(entry.level),
        avatarTop: NoteCard.replyTop,
        avatarSize: avatar,
        link: entry.link,
        parentX: middle(entry.level - 1),
        through: [for (final level in entry.through) middle(level)],
        below: entry.below,
      ),
      child: Stack(
        children: [
          Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              post,
              if (folded)
                Padding(
                  padding: EdgeInsets.only(left: left + avatar + 2, bottom: 6),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: TextButton.icon(
                      style: TextButton.styleFrom(
                          visualDensity: VisualDensity.compact,
                          padding: const EdgeInsets.symmetric(horizontal: 8)),
                      onPressed: onFold,
                      icon: const Icon(Icons.add_circle_outline_rounded,
                          size: 18),
                      label: Text(l.noteRepliesShow(entry.hidden)),
                    ),
                  ),
                ),
            ],
          ),
          // On the line that it folds.
          if (!folded && entry.replies > 0)
            Positioned(
              left: middle(entry.level) - 18,
              bottom: 4,
              child: Semantics(
                button: true,
                child: Tooltip(
                  message: l.noteHideReplies,
                  child: InkResponse(
                    radius: 18,
                    onTap: onFold,
                    child: SizedBox.square(
                      dimension: 36,
                      child: Center(
                        child: Container(
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: conversationBackground(context),
                          ),
                          child: Icon(Icons.remove_circle_outline_rounded,
                              size: 18,
                              color: Theme.of(context)
                                  .colorScheme
                                  .onSurfaceVariant),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Behind the posts of a conversation, which share one surface.
Color conversationBackground(BuildContext context) => postsEdgeToEdge(context)
    ? postBackground(context)
    : Theme.of(context).colorScheme.surface;

/// The place of a reply that its server keeps for itself: without it, the
/// conversation would seem to have fewer voices than it has.
class _MissingRow extends StatelessWidget {
  const _MissingRow({required this.reply, required this.left});

  final MissingReply? reply;
  final double left;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final color = scheme.onSurfaceVariant;
    final author = reply?.author ?? '';
    return Padding(
      padding: EdgeInsets.fromLTRB(
          left, NoteCard.replyTop, 14, NoteCard.replyTop + 2),
      child: Row(
        children: [
          Container(
            width: NoteCard.replyAvatar,
            height: NoteCard.replyAvatar,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              border: Border.all(color: scheme.outlineVariant),
            ),
            child: Icon(Icons.visibility_off_outlined, size: 16, color: color),
          ),
          const SizedBox(width: NoteCard.replyGap),
          Expanded(
            child: Text(
              author.isEmpty
                  ? l.threadReplyMissing
                  : l.threadReplyMissingFrom(author),
              style: TextStyle(color: color, fontSize: UiTokens.textMeta),
            ),
          ),
          if (reply case final reply? when isAllowedExternalUrl(reply.page))
            IconButton(
              tooltip: l.threadOpenInBrowser,
              visualDensity: VisualDensity.compact,
              icon: Icon(Icons.open_in_new_rounded, size: 18, color: color),
              onPressed: () => openUrlExternal(reply.page),
            ),
        ],
      ),
    );
  }
}

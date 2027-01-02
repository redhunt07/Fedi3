/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/actor_repository.dart';
import '../theme/ui_tokens.dart';
import '../utils/note_text.dart';
import 'status_avatar.dart';
import 'thread_tree.dart';

/// A post inside another: who wrote it and the start of its text. Shown under
/// a post that quotes it, in the editor while quoting, and above a reply as the
/// post it answers (then with its [label]).
class QuotedPostCard extends StatefulWidget {
  const QuotedPostCard({
    super.key,
    required this.note,
    this.label,
    this.onTap,
    this.onRemove,
  }) : above = false;

  /// The post that a reply answers, over the reply: without a card, and with a
  /// line from its author down to the one of the reply.
  const QuotedPostCard.above({
    super.key,
    required this.note,
    required this.label,
    required this.onTap,
  })  : above = true,
        onRemove = null;

  final bool above;

  final Note note;

  /// Says what the post is to the one around it, such as "In reply to".
  final String? label;

  /// Opens the quoted post.
  final VoidCallback? onTap;

  /// Shown as a close button: the editor uses it to stop quoting.
  final VoidCallback? onRemove;

  @override
  State<QuotedPostCard> createState() => _QuotedPostCardState();
}

class _QuotedPostCardState extends State<QuotedPostCard> {
  ActorProfile? _author;

  @override
  void initState() {
    super.initState();
    _loadAuthor();
  }

  @override
  void didUpdateWidget(QuotedPostCard old) {
    super.didUpdateWidget(old);
    if (old.note.attributedTo != widget.note.attributedTo) {
      _author = null;
      _loadAuthor();
    }
  }

  Future<void> _loadAuthor() async {
    final actor = widget.note.attributedTo;
    if (actor.isEmpty) return;
    final profile = await ActorRepository.instance.getActor(actor);
    if (mounted && actor == widget.note.attributedTo) {
      setState(() => _author = profile);
    }
  }

  /// `@user@host` of an account, from its profile or from its address.
  String get _handle {
    final uri = Uri.tryParse(widget.note.attributedTo);
    final host = uri?.host ?? '';
    final segments = uri?.pathSegments ?? const <String>[];
    final user = _author?.preferredUsername.trim().isNotEmpty ?? false
        ? _author!.preferredUsername.trim()
        : (segments.length >= 2 && segments.first == 'users'
            ? segments[1]
            : '');
    if (user.isEmpty) return host;
    return host.isEmpty ? '@$user' : '@$user@$host';
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final note = widget.note;
    final warning = noteHtmlToPlainText(note.summary).trim();
    final hidden = note.sensitive || warning.isNotEmpty;
    final text = hidden
        ? (warning.isEmpty ? context.l10n.noteContentWarning : warning)
        : noteHtmlToPlainText(note.contentHtml).trim();
    final media = note.attachments.length;
    final name = _author?.displayName ?? '';
    final words = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text.rich(
          TextSpan(children: [
            if (widget.label case final label?)
              TextSpan(
                  text: '$label ',
                  style: TextStyle(color: scheme.onSurfaceVariant)),
            if (name.isNotEmpty)
              TextSpan(
                  text: '$name ',
                  style: const TextStyle(fontWeight: FontWeight.w700)),
            TextSpan(
                text: _handle,
                style: TextStyle(color: scheme.onSurfaceVariant)),
          ]),
          style: const TextStyle(fontSize: UiTokens.textMeta),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
        ),
        if (text.isNotEmpty) ...[
          const SizedBox(height: 3),
          Text(
            text,
            style: TextStyle(
              fontSize: UiTokens.textLabel,
              height: 1.35,
              fontStyle: hidden ? FontStyle.italic : null,
              color: hidden ? scheme.onSurfaceVariant : null,
            ),
            maxLines: widget.above ? 3 : 4,
            overflow: TextOverflow.ellipsis,
          ),
        ],
        if (media > 0 && !hidden) ...[
          const SizedBox(height: 4),
          Row(
            children: [
              Icon(Icons.perm_media_outlined,
                  size: 14, color: scheme.onSurfaceVariant),
              const SizedBox(width: 4),
              Text(
                context.l10n.quoteMediaCount(media),
                style: TextStyle(
                    fontSize: UiTokens.textCaption,
                    color: scheme.onSurfaceVariant),
              ),
            ],
          ),
        ],
      ],
    );
    if (widget.above) {
      return InkWell(
        borderRadius: BorderRadius.circular(UiTokens.radiusInput),
        onTap: widget.onTap,
        child: CustomPaint(
          painter: ThreadLinePainter(
            color: threadLineColor(context),
            x: 20,
            avatarTop: 0,
            avatarSize: 28,
            below: true,
          ),
          child: Padding(
            padding: const EdgeInsets.only(left: 6, bottom: 12),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                StatusAvatar(imageUrl: _author?.iconUrl ?? '', size: 28),
                const SizedBox(width: 18),
                Expanded(child: words),
              ],
            ),
          ),
        ),
      );
    }
    final radius = BorderRadius.circular(UiTokens.radiusCardSm);
    return Material(
      color: scheme.surfaceContainerHighest.withAlpha(90),
      shape: RoundedRectangleBorder(
        borderRadius: radius,
        side: BorderSide(color: scheme.outlineVariant.withAlpha(150)),
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: widget.onTap,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(12, 10, 6, 10),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.only(top: 1),
                child: StatusAvatar(imageUrl: _author?.iconUrl ?? '', size: 22),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: words,
              ),
              if (widget.onRemove != null)
                IconButton(
                  tooltip: context.l10n.quoteRemove,
                  visualDensity: VisualDensity.compact,
                  icon: const Icon(Icons.close_rounded, size: 18),
                  onPressed: widget.onRemove,
                )
              else
                const SizedBox(width: 6),
            ],
          ),
        ),
      ),
    );
  }
}

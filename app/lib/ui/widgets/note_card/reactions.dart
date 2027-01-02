/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Counts and reactions of a post.
part of '../note_card.dart';

class _ReactionStats {
  const _ReactionStats({
    this.likeCount = 0,
    this.boostCount = 0,
    this.emojis = const [],
  });

  final int likeCount;
  final int boostCount;

  /// The most used first.
  final List<_EmojiCount> emojis;

  /// From the counts of the core: `{type, content, count, icon}`.
  static _ReactionStats read(List<dynamic> counts) {
    var likes = 0;
    var boosts = 0;
    final emojis = <_EmojiCount>[];
    for (final entry in counts) {
      if (entry is! Map) continue;
      final count = switch (entry['count']) {
        final num n => n.toInt(),
        final other => int.tryParse('$other') ?? 0,
      };
      if (count <= 0) continue;
      switch (entry['type']) {
        case 'Like':
          likes += count;
        case 'Announce':
          boosts += count;
        case 'EmojiReact':
          final emoji = '${entry['content'] ?? ''}'.trim();
          if (emoji.isEmpty) continue;
          emojis.add(_EmojiCount(
              emoji: emoji, count: count, icon: '${entry['icon'] ?? ''}'));
      }
    }
    return _ReactionStats(likeCount: likes, boostCount: boosts, emojis: emojis);
  }

  List<dynamic> toJson() => [
        {'type': 'Like', 'count': likeCount},
        {'type': 'Announce', 'count': boostCount},
        for (final e in emojis)
          {
            'type': 'EmojiReact',
            'content': e.emoji,
            'count': e.count,
            if (e.icon.isNotEmpty) 'icon': e.icon,
          },
      ];

  /// After something given or taken back here. The emoji keep their places, so
  /// that they do not move under the finger.
  _ReactionStats changed(
      {int likes = 0,
      int boosts = 0,
      String? emoji,
      String? icon,
      int emojis = 0}) {
    final next = [
      for (final e in this.emojis)
        if (e.emoji != emoji)
          e
        else if (e.count + emojis > 0)
          _EmojiCount(
              emoji: e.emoji, count: e.count + emojis, icon: icon ?? e.icon),
      if (emoji != null &&
          emojis > 0 &&
          !this.emojis.any((e) => e.emoji == emoji))
        _EmojiCount(emoji: emoji, count: emojis, icon: icon ?? ''),
    ];
    return _ReactionStats(
      likeCount: (likeCount + likes).clamp(0, 1 << 40),
      boostCount: (boostCount + boosts).clamp(0, 1 << 40),
      emojis: next,
    );
  }
}

class _EmojiCount {
  const _EmojiCount({required this.emoji, required this.count, this.icon = ''});
  final String emoji;
  final int count;

  /// Picture of a custom emoji.
  final String icon;
}

/// The emoji under a post with how many people gave each. A tap adds the same
/// one or takes it back; a long press or a right click shows who gave it.
class _ReactionRow extends StatefulWidget {
  const _ReactionRow({
    required this.reactions,
    required this.pictures,
    required this.mine,
    required this.small,
    required this.onToggle,
    required this.onWho,
    required this.onAdd,
  });

  final List<_EmojiCount> reactions;

  /// Pictures of the custom emoji used in the post.
  final Map<String, String> pictures;
  final Set<String> mine;
  final bool small;
  final void Function(String emoji)? onToggle;
  final void Function(String emoji)? onWho;
  final VoidCallback? onAdd;

  @override
  State<_ReactionRow> createState() => _ReactionRowState();
}

class _ReactionRowState extends State<_ReactionRow> {
  /// Some posts of Misskey have dozens of them.
  static const _shown = 8;
  bool _all = false;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final all = widget.reactions;
    final few = all.length <= _shown + 1 || _all;
    final height = widget.small ? 28.0 : 32.0;

    Widget chip({
      required Widget child,
      required VoidCallback? onTap,
      VoidCallback? onWho,
      bool mine = false,
      String? tooltip,
      String? label,
    }) {
      final chip = Material(
        color: mine
            ? scheme.primary.withAlpha(38)
            : scheme.surfaceContainerHighest.withAlpha(150),
        shape: StadiumBorder(
            side: BorderSide(
                color:
                    mine ? scheme.primary.withAlpha(170) : Colors.transparent)),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onTap,
          onLongPress: onWho,
          onSecondaryTap: onWho,
          child: ConstrainedBox(
            constraints: BoxConstraints(minHeight: height),
            child: Padding(
              padding: EdgeInsets.symmetric(horizontal: widget.small ? 8 : 10),
              child: Center(widthFactor: 1, heightFactor: 1, child: child),
            ),
          ),
        ),
      );
      return Semantics(
        button: onTap != null,
        selected: mine,
        label: label,
        child: tooltip == null
            ? chip
            : Tooltip(
                message: tooltip,
                triggerMode: TooltipTriggerMode.manual,
                child: chip),
      );
    }

    return Wrap(
      spacing: 6,
      runSpacing: 6,
      children: [
        for (final e in few ? all : all.take(_shown))
          chip(
            mine: widget.mine.contains(e.emoji),
            tooltip: e.emoji,
            onTap: widget.onToggle == null
                ? null
                : () {
                    HapticFeedback.selectionClick();
                    widget.onToggle!(e.emoji);
                  },
            onWho: widget.onWho == null ? null : () => widget.onWho!(e.emoji),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Flexible(
                    child: _EmojiOrImage(
                  code: e.emoji,
                  url: e.icon.isNotEmpty
                      ? e.icon
                      : widget.pictures[e.emoji] ?? '',
                  size: widget.small ? 16 : 18,
                )),
                const SizedBox(width: 6),
                Text(
                  compactCount(e.count),
                  style: TextStyle(
                    fontSize: UiTokens.textCaption,
                    fontWeight: FontWeight.w700,
                    fontFeatures: const [FontFeature.tabularFigures()],
                    color: widget.mine.contains(e.emoji)
                        ? scheme.primary
                        : scheme.onSurfaceVariant,
                  ),
                ),
              ],
            ),
          ),
        if (!few)
          chip(
            tooltip: l.noteMoreReactions,
            onTap: () => setState(() => _all = true),
            child: Text(
              '+${all.length - _shown}',
              style: TextStyle(
                  fontSize: UiTokens.textCaption,
                  fontWeight: FontWeight.w700,
                  color: scheme.onSurfaceVariant),
            ),
          ),
        if (widget.onAdd != null)
          chip(
            tooltip: l.noteReactionAdd,
            label: l.noteReactionAdd,
            onTap: widget.onAdd,
            child: Icon(Icons.add_rounded,
                size: 18, color: scheme.onSurfaceVariant),
          ),
      ],
    );
  }
}

class _EmojiOrImage extends StatelessWidget {
  const _EmojiOrImage(
      {required this.code, required this.url, required this.size});

  final String code;
  final String url;
  final double size;

  @override
  Widget build(BuildContext context) {
    // A name without its picture still has to fit in a chip.
    final text = ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 120),
      child: Text(
        code.startsWith(':') ? code.replaceAll(':', '') : code,
        style: TextStyle(fontSize: code.startsWith(':') ? size - 4 : size - 2),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
      ),
    );
    if (url.isEmpty) return text;
    return ConstrainedBox(
      // Some are wide: a word, not a face.
      constraints: BoxConstraints(maxWidth: size * 4),
      child: networkPicture(
        url,
        semanticLabel: code,
        cacheHeight: (size * MediaQuery.devicePixelRatioOf(context)).round(),
        height: size,
        fit: BoxFit.contain,
        errorBuilder: (_, __, ___) => text,
      ),
    );
  }
}

/// Points out who started the conversation.
class _AuthorTag extends StatelessWidget {
  const _AuthorTag({required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.primary;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: color.withAlpha(34),
        borderRadius: BorderRadius.circular(UiTokens.radiusPill),
      ),
      child: Text(text,
          style: TextStyle(
              color: color,
              fontSize: UiTokens.textBadge,
              height: 1.2,
              fontWeight: FontWeight.w700)),
    );
  }
}

/// 999 -> "999", 1234 -> "1.2K", 2500000 -> "2.5M".
String compactCount(int n) {
  String trim(double v) {
    final s = v.toStringAsFixed(1);
    return s.endsWith('.0') ? s.substring(0, s.length - 2) : s;
  }

  if (n < 1000) return '$n';
  if (n < 1000000) return '${trim(n / 1000)}K';
  return '${trim(n / 1000000)}M';
}

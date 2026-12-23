/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Counts and reactions of a post.
part of '../note_card.dart';

class _ReactionStats {
  const _ReactionStats({
    required this.likeCount,
    required this.boostCount,
    required this.emojis,
  });

  final int likeCount;
  final int boostCount;
  final List<_EmojiCount> emojis;
}

class _EmojiCount {
  const _EmojiCount({required this.emoji, required this.count});
  final String emoji;
  final int count;
}

_ReactionStats? _statsFromRaw(Map<String, dynamic>? activity) {
  final a = activity;
  if (a == null) return null;
  final list = a['fedi3ReactionCounts'];
  if (list is! List) return null;

  var likes = 0;
  var boosts = 0;
  final emojis = <_EmojiCount>[];

  for (final it in list) {
    if (it is! Map) continue;
    final m = it.cast<String, dynamic>();
    final ty = (m['type'] as String?)?.trim() ?? '';
    final count = (m['count'] is num)
        ? (m['count'] as num).toInt()
        : int.tryParse(m['count']?.toString() ?? '') ?? 0;
    if (count <= 0) continue;

    if (ty == 'Like') {
      likes += count;
      continue;
    }
    if (ty == 'Announce') {
      boosts += count;
      continue;
    }
    if (ty == 'EmojiReact') {
      final e = (m['content'] as String?)?.trim() ?? '';
      if (e.isEmpty) continue;
      emojis.add(_EmojiCount(emoji: e, count: count));
    }
  }

  if (likes == 0 && boosts == 0 && emojis.isEmpty) return null;
  return _ReactionStats(likeCount: likes, boostCount: boosts, emojis: emojis);
}

class _StatsRow extends StatelessWidget {
  const _StatsRow(
      {required this.stats, required this.noteEmojis, required this.onTap});

  final _ReactionStats stats;
  final List<NoteEmoji> noteEmojis;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final fg = theme.colorScheme.onSurface.withAlpha(179);

    final emojiChips = stats.emojis.take(6).toList(growable: false);
    // Like and boost counts sit next to their buttons; this row only shows
    // emoji reactions.
    if (emojiChips.isEmpty) return const SizedBox.shrink();
    final emojiMap = <String, String>{
      for (final e in noteEmojis) e.name.trim(): e.iconUrl.trim(),
    };

    final row = Wrap(
      spacing: 10,
      runSpacing: 8,
      children: [
        for (final e in emojiChips)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: theme.colorScheme.surfaceContainerHighest.withAlpha(150),
              borderRadius: BorderRadius.circular(999),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                _EmojiOrImage(code: e.emoji, emojiMap: emojiMap),
                const SizedBox(width: 6),
                Text('${e.count}',
                    style: TextStyle(
                        color: fg, fontSize: 12, fontWeight: FontWeight.w700)),
              ],
            ),
          ),
      ],
    );
    if (onTap == null) return row;
    return InkWell(
      borderRadius: BorderRadius.circular(10),
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: row,
      ),
    );
  }
}

class _EmojiOrImage extends StatelessWidget {
  const _EmojiOrImage({required this.code, required this.emojiMap});

  final String code;
  final Map<String, String> emojiMap;

  @override
  Widget build(BuildContext context) {
    final c = code.trim();
    final url = emojiMap[c];
    if (url == null || url.isEmpty) {
      return Text(c, style: const TextStyle(fontSize: 14));
    }
    return Image.network(
      url,
      semanticLabel: code,
      cacheWidth: 48,
      width: 16,
      height: 16,
      fit: BoxFit.contain,
      errorBuilder: (_, __, ___) =>
          Text(c, style: const TextStyle(fontSize: 14)),
    );
  }
}

class _ReactionsPanel extends StatelessWidget {
  const _ReactionsPanel({
    required this.loading,
    required this.error,
    required this.counts,
    required this.onAdd,
    required this.myEmojis,
    required this.onToggle,
  });

  final bool loading;
  final String? error;
  final List<Map<String, dynamic>> counts;
  final VoidCallback? onAdd;
  final Set<String> myEmojis;
  final void Function(String emoji)? onToggle;

  @override
  Widget build(BuildContext context) {
    if (loading) {
      return Text(context.l10n.noteReactionLoading);
    }
    if (error != null) {
      return Text(error!,
          style: TextStyle(color: Theme.of(context).colorScheme.error));
    }
    return Row(
      children: [
        Expanded(
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (final r in counts.take(16))
                _ReactionChip(
                  emoji: (r['content'] as String?)?.trim().isNotEmpty == true
                      ? (r['content'] as String)
                      : _emojiOfReaction(r['type']?.toString() ?? ''),
                  count: (r['count'] is num)
                      ? (r['count'] as num).toInt()
                      : int.tryParse(r['count']?.toString() ?? '') ?? 0,
                  selected: myEmojis
                      .contains((r['content'] as String?)?.trim() ?? ''),
                  onTap:
                      (r['type']?.toString() == 'EmojiReact') ? onToggle : null,
                ),
            ],
          ),
        ),
        const SizedBox(width: 10),
        FilledButton(
          onPressed: onAdd,
          child: Text(context.l10n.noteReactionAdd),
        ),
      ],
    );
  }
}

class _ReactionChip extends StatelessWidget {
  const _ReactionChip({
    required this.emoji,
    required this.count,
    required this.selected,
    required this.onTap,
  });

  final String emoji;
  final int count;
  final bool selected;
  final void Function(String emoji)? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Container(
      decoration: BoxDecoration(
        color: selected
            ? theme.colorScheme.primary.withAlpha(30)
            : theme.colorScheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(999),
        border: selected
            ? Border.all(color: theme.colorScheme.primary.withAlpha(120))
            : null,
      ),
      child: InkWell(
        borderRadius: BorderRadius.circular(999),
        onTap: onTap == null ? null : () => onTap!(emoji),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(emoji),
              const SizedBox(width: 6),
              Text('$count',
                  style: const TextStyle(fontWeight: FontWeight.w700)),
            ],
          ),
        ),
      ),
    );
  }
}

/// Action icon with its count beside it, as in the big social apps.
class _CountedIcon extends StatelessWidget {
  const _CountedIcon({required this.count, required this.child, this.color});

  final int count;
  final Widget child;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    if (count <= 0) return child;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        child,
        const SizedBox(width: 4),
        Text(
          compactCount(count),
          style: TextStyle(
            fontSize: 13,
            fontWeight: FontWeight.w600,
            color: color ?? Theme.of(context).colorScheme.onSurfaceVariant,
          ),
        ),
      ],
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

/// What to show for a reaction without an emoji of its own.
String _emojiOfReaction(String type) => switch (type) {
      'Like' => '❤️',
      'Announce' => '🔁',
      _ => '⭐',
    };

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// What surrounds a post: its surface and the row of buttons.
part of '../note_card.dart';

/// Card on a computer; on a phone the whole width and a thin line below.
class _PostFrame extends StatefulWidget {
  const _PostFrame({
    required this.edge,
    this.flat = false,
    required this.onTap,
    required this.child,
  });

  final bool edge;

  /// Part of a conversation, whose posts share one surface.
  final bool flat;
  final VoidCallback? onTap;
  final Widget child;

  @override
  State<_PostFrame> createState() => _PostFrameState();
}

class _PostFrameState extends State<_PostFrame> {
  /// Kept here, so that the pointer does not rebuild the post.
  bool _hovered = false;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    if (widget.flat) {
      return Material(
        type: MaterialType.transparency,
        child: InkWell(onTap: widget.onTap, child: widget.child),
      );
    }
    if (widget.edge) {
      return Material(
        color: Colors.transparent,
        shape: Border(bottom: BorderSide(color: scheme.outlineVariant)),
        child: InkWell(onTap: widget.onTap, child: widget.child),
      );
    }
    return MouseRegion(
      cursor: widget.onTap == null
          ? SystemMouseCursors.basic
          : SystemMouseCursors.click,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: Card(
        color: _hovered ? scheme.surfaceContainerHigh : null,
        elevation: 0,
        child: InkWell(
          borderRadius: BorderRadius.circular(UiTokens.radiusCard),
          onTap: widget.onTap,
          child: widget.child,
        ),
      ),
    );
  }
}

class _PostActions extends StatelessWidget {
  const _PostActions({
    required this.compact,
    required this.liked,
    required this.likeCount,
    required this.onLike,
    required this.reacted,
    required this.onReact,
    required this.onReply,
    this.replyCount = 0,
    this.onLikes,
    this.onBoosts,
    this.quoteCount = 0,
    this.onQuotes,
    this.replyLimit,
    this.onQuote,
    required this.boosted,
    required this.boostCount,
    required this.onBoost,
    required this.saved,
    required this.onSave,
  });

  /// Smaller, and without what a reply keeps in its menu.
  final bool compact;
  final bool liked;
  final int likeCount;
  final VoidCallback? onLike;
  final bool reacted;
  final VoidCallback? onReact;
  final VoidCallback? onReply;

  /// Replies listed on this device.
  final int replyCount;

  /// A tap on a number shows who is behind it, under the post.
  final VoidCallback? onLikes;
  final VoidCallback? onBoosts;
  final int quoteCount;
  final VoidCallback? onQuotes;

  /// Whom the author lets reply, when not everybody.
  final String? replyLimit;

  /// Not offered for a post that cannot be quoted.
  final VoidCallback? onQuote;
  final bool boosted;
  final int boostCount;
  final VoidCallback? onBoost;
  final bool saved;
  final VoidCallback onSave;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    // The icons line up with the text above, their touch area does not.
    return Transform.translate(
      offset: const Offset(-10, 0),
      child: SizedBox(
        width: double.infinity,
        child: Row(
          children: [
            Expanded(
              child: Wrap(
                children: [
                  _ActionButton(
                    compact: compact,
                    tooltip: l.activityLike,
                    icon: Icons.favorite_border_rounded,
                    activeIcon: Icons.favorite_rounded,
                    active: liked,
                    activeColor: const Color(UiTokens.like),
                    count: likeCount,
                    onCountTap: onLikes,
                    onTap: onLike,
                    onLongPress: onReact,
                  ),
                  _ActionButton(
                    compact: compact,
                    tooltip: replyLimit ?? l.activityReply,
                    icon: replyLimit != null && onReply == null
                        ? Icons.comments_disabled_outlined
                        : Icons.mode_comment_outlined,
                    count: replyCount,
                    onTap: onReply,
                  ),
                  _ActionButton(
                    compact: compact,
                    tooltip: l.activityBoost,
                    icon: Icons.repeat_rounded,
                    active: boosted,
                    activeColor: const Color(UiTokens.boost),
                    count: boostCount,
                    onCountTap: onBoosts,
                    onTap: onBoost,
                  ),
                  if (compact
                      ? quoteCount > 0
                      : onQuote != null || quoteCount > 0)
                    _ActionButton(
                      compact: compact,
                      tooltip: l.quoteAction,
                      icon: Icons.format_quote_rounded,
                      count: quoteCount,
                      onCountTap: onQuotes,
                      onTap: onQuote,
                    ),
                  _ActionButton(
                    compact: compact,
                    tooltip: l.activityReact,
                    icon: Icons.add_reaction_outlined,
                    active: reacted,
                    activeColor: scheme.primary,
                    onTap: onReact,
                  ),
                ],
              ),
            ),
            if (!compact)
              Transform.translate(
                offset: const Offset(20, 0),
                child: _ActionButton(
                  tooltip: saved ? l.noteUnbookmark : l.noteBookmark,
                  icon: Icons.bookmark_border_rounded,
                  activeIcon: Icons.bookmark_rounded,
                  active: saved,
                  activeColor: scheme.onSurface,
                  onTap: onSave,
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// Icon with its count. It pops and ticks when it turns on.
class _ActionButton extends StatelessWidget {
  const _ActionButton({
    required this.tooltip,
    required this.icon,
    required this.onTap,
    this.activeIcon,
    this.active = false,
    this.activeColor,
    this.count = 0,
    this.onCountTap,
    this.onLongPress,
    this.compact = false,
  });

  final String tooltip;
  final IconData icon;
  final IconData? activeIcon;
  final bool active;
  final Color? activeColor;
  final int count;

  /// The number is a button of its own: the icon acts, the number shows who.
  final VoidCallback? onCountTap;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final height = compact ? 38.0 : 44.0;
    final scheme = Theme.of(context).colorScheme;
    final color = active
        ? activeColor ?? scheme.primary
        : (onTap == null
            ? scheme.onSurfaceVariant.withAlpha(110)
            : scheme.onSurfaceVariant);
    final number = count > 0
        ? Text(
            compactCount(count),
            style: TextStyle(
              fontSize: UiTokens.textMeta,
              fontWeight: FontWeight.w600,
              fontFeatures: const [FontFeature.tabularFigures()],
              color: color,
            ),
          )
        : null;
    final apart = number != null && onCountTap != null;
    final button = Semantics(
      button: true,
      enabled: onTap != null,
      selected: active,
      child: InkResponse(
        radius: 24,
        onTap: onTap == null
            ? null
            : () {
                if (!active) HapticFeedback.selectionClick();
                onTap!();
              },
        onLongPress: onLongPress,
        child: Container(
          constraints: BoxConstraints(
              minWidth: apart ? height - 5 : height, minHeight: height),
          padding: EdgeInsets.only(left: 10, right: apart ? 5 : 10),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              AnimatedSwitcher(
                duration: UiTokens.motionBase,
                transitionBuilder: (child, animation) => ScaleTransition(
                  scale: Tween<double>(begin: 0.6, end: 1)
                      .chain(CurveTween(curve: Curves.easeOutBack))
                      .animate(animation),
                  child: child,
                ),
                child: Icon(
                  active ? activeIcon ?? icon : icon,
                  key: ValueKey(active),
                  size: compact ? 19 : 24,
                  color: color,
                ),
              ),
              if (number != null && !apart) ...[
                const SizedBox(width: 5),
                number,
              ],
            ],
          ),
        ),
      ),
    );
    if (apart) {
      return Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Tooltip(
            message: tooltip,
            triggerMode: onLongPress == null ? null : TooltipTriggerMode.manual,
            child: button,
          ),
          Tooltip(
            message: context.l10n.noteInteractionsShow,
            child: InkResponse(
              radius: 22,
              onTap: onCountTap,
              child: Container(
                constraints: BoxConstraints(minWidth: 28, minHeight: height),
                padding: const EdgeInsets.only(right: 10),
                alignment: Alignment.centerLeft,
                child: number,
              ),
            ),
          ),
        ],
      );
    }
    // A long press opens the reactions instead of the tooltip, which stays for
    // the mouse and for screen readers.
    return Tooltip(
      message: tooltip,
      triggerMode: onLongPress == null ? null : TooltipTriggerMode.manual,
      child: button,
    );
  }
}

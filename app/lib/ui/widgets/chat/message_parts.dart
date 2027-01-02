/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../model/chat_models.dart';
import '../../theme/ui_tokens.dart';
import '../skeleton.dart';

/// Place of a message among the ones of the same person sent close together.
class MessagePlace {
  const MessagePlace(
      {required this.first, required this.last, required this.day});

  /// Messages further apart than this are read as two thoughts.
  static const _together = Duration(minutes: 5);

  /// The place of `messages[index]`, with the newest message first.
  factory MessagePlace.of(List<ChatMessageItem> messages, int index) {
    final message = messages[index];
    final older = index + 1 < messages.length ? messages[index + 1] : null;
    final newer = index > 0 ? messages[index - 1] : null;
    return MessagePlace(
      first: older == null || !_joined(older, message),
      last: newer == null || !_joined(message, newer),
      day: older == null || !DateUtils.isSameDay(_time(older), _time(message))
          ? _time(message)
          : null,
    );
  }

  static DateTime _time(ChatMessageItem message) =>
      DateTime.fromMillisecondsSinceEpoch(message.createdAtMs);

  static bool _joined(ChatMessageItem older, ChatMessageItem newer) =>
      older.senderActor == newer.senderActor &&
      older.payload?.op != 'system' &&
      newer.payload?.op != 'system' &&
      newer.createdAtMs - older.createdAtMs < _together.inMilliseconds &&
      DateUtils.isSameDay(_time(older), _time(newer));

  final bool first;
  final bool last;

  /// Set on the first message of a day.
  final DateTime? day;
}

/// The day the messages below it were sent.
class DaySeparator extends StatelessWidget {
  const DaySeparator(this.day, {super.key});

  final DateTime day;

  static String label(BuildContext context, DateTime day, {DateTime? now}) {
    final today = DateUtils.dateOnly(now ?? DateTime.now());
    final days = today.difference(DateUtils.dateOnly(day)).inHours / 24;
    if (days.round() == 0) return context.l10n.notificationsToday;
    if (days.round() == 1) return context.l10n.notificationsYesterday;
    final locale = Localizations.localeOf(context).toLanguageTag();
    if (days > 0 && days < 7) return DateFormat.EEEE(locale).format(day);
    return day.year == today.year
        ? DateFormat.MMMMd(locale).format(day)
        : DateFormat.yMMMMd(locale).format(day);
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 14),
      child: Center(
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 5),
          decoration: BoxDecoration(
            color: scheme.surfaceContainerHigh,
            borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
          ),
          child: Text(
            label(context, day),
            style: Theme.of(context).textTheme.labelSmall?.copyWith(
                  color: scheme.onSurfaceVariant,
                  fontWeight: FontWeight.w600,
                ),
          ),
        ),
      ),
    );
  }
}

/// The coloured shape around a message.
class MessageBubble extends StatelessWidget {
  const MessageBubble({
    super.key,
    required this.mine,
    required this.place,
    required this.child,
    this.media = false,
  });

  final bool mine;
  final MessagePlace place;

  /// Less space around photos and videos.
  final bool media;
  final Widget child;

  static const _mine = LinearGradient(
    begin: Alignment.topLeft,
    end: Alignment.bottomRight,
    colors: [Color(0xFF6D5DF5), Color(0xFF4C7BF4)],
  );

  @override
  Widget build(BuildContext context) {
    // The corners towards the next message of the same person are tighter.
    const round = Radius.circular(UiTokens.radiusCard);
    const joined = Radius.circular(UiTokens.radiusSm);
    return Container(
      padding: media
          ? const EdgeInsets.fromLTRB(5, 5, 5, 6)
          : const EdgeInsets.fromLTRB(13, 8, 13, 8),
      decoration: BoxDecoration(
        gradient: mine ? _mine : null,
        color:
            mine ? null : Theme.of(context).colorScheme.surfaceContainerHighest,
        borderRadius: BorderRadius.only(
          topLeft: mine || place.first ? round : joined,
          bottomLeft: mine || place.last ? round : joined,
          topRight: !mine || place.first ? round : joined,
          bottomRight: !mine || place.last ? round : joined,
        ),
      ),
      child: child,
    );
  }
}

/// The message another one answers.
class QuotedMessage extends StatelessWidget {
  const QuotedMessage({
    super.key,
    required this.author,
    required this.preview,
    this.onDark = false,
  });

  final String author;
  final String preview;

  /// Inside one of the coloured bubbles.
  final bool onDark;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final accent = onDark ? Colors.white : scheme.primary;
    return Container(
      padding: const EdgeInsets.fromLTRB(9, 5, 10, 6),
      decoration: BoxDecoration(
        color: accent.withAlpha(onDark ? 38 : 26),
        borderRadius: BorderRadius.circular(UiTokens.radiusSm),
        border: BorderDirectional(start: BorderSide(color: accent, width: 3)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (author.isNotEmpty)
            Text(
              author,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                  fontSize: UiTokens.textCaption,
                  fontWeight: FontWeight.w700,
                  color: accent),
            ),
          Text(
            preview,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
                fontSize: UiTokens.textMeta,
                color: onDark
                    ? Colors.white.withAlpha(215)
                    : scheme.onSurfaceVariant),
          ),
        ],
      ),
    );
  }
}

/// Lets a message that has just arrived grow into its place, once.
class MessageArrival extends StatefulWidget {
  const MessageArrival({
    super.key,
    required this.animate,
    required this.mine,
    required this.child,
  });

  /// Read when the message is first drawn.
  final bool animate;
  final bool mine;
  final Widget child;

  @override
  State<MessageArrival> createState() => _MessageArrivalState();
}

class _MessageArrivalState extends State<MessageArrival>
    with SingleTickerProviderStateMixin {
  AnimationController? _controller;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_controller != null ||
        !widget.animate ||
        MediaQuery.disableAnimationsOf(context)) {
      return;
    }
    _controller = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 240),
    )..forward();
  }

  @override
  void dispose() {
    _controller?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ScaleTransition(
        alignment: widget.mine ? Alignment.bottomRight : Alignment.bottomLeft,
        scale: _controller?.drive(Tween(begin: 0.7, end: 1.0)
                .chain(CurveTween(curve: Curves.easeOutBack))) ??
            kAlwaysCompleteAnimation,
        child: widget.child,
      );
}

/// Buttons beside a message while the mouse is on it.
class MessageHover extends StatefulWidget {
  const MessageHover({
    super.key,
    required this.actionsFirst,
    required this.actions,
    required this.child,
  });

  final bool actionsFirst;
  final List<Widget> actions;
  final Widget child;

  @override
  State<MessageHover> createState() => _MessageHoverState();
}

class _MessageHoverState extends State<MessageHover> {
  bool _over = false;

  @override
  Widget build(BuildContext context) {
    // The place is always there, so that the message does not move.
    final actions = Visibility.maintain(
      visible: _over,
      child: Row(mainAxisSize: MainAxisSize.min, children: widget.actions),
    );
    return MouseRegion(
      onEnter: (_) => setState(() => _over = true),
      onExit: (_) => setState(() => _over = false),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (widget.actionsFirst) actions,
          Flexible(child: widget.child),
          if (!widget.actionsFirst) actions,
        ],
      ),
    );
  }
}

/// Three dots that move while somebody writes.
class TypingDots extends StatefulWidget {
  const TypingDots({super.key, this.color, this.size = 7});

  final Color? color;
  final double size;

  @override
  State<TypingDots> createState() => _TypingDotsState();
}

class _TypingDotsState extends State<TypingDots>
    with SingleTickerProviderStateMixin {
  late final AnimationController _loop = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1100),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _loop.stop();
    } else if (!_loop.isAnimating) {
      _loop.repeat();
    }
  }

  @override
  void dispose() {
    _loop.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final color =
        widget.color ?? Theme.of(context).colorScheme.onSurfaceVariant;
    return RepaintBoundary(
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (var i = 0; i < 3; i++)
            Padding(
              padding: const EdgeInsets.only(right: 3),
              child: ScaleTransition(
                scale: _loop.drive(TweenSequence([
                  TweenSequenceItem(
                      tween: ConstantTween(0.6), weight: 1 + i * 2),
                  TweenSequenceItem(
                      tween: Tween(begin: 0.6, end: 1.0), weight: 2),
                  TweenSequenceItem(
                      tween: Tween(begin: 1.0, end: 0.6), weight: 2),
                  TweenSequenceItem(
                      tween: ConstantTween(0.6), weight: 6 - i * 2),
                ])),
                child: Container(
                  width: widget.size,
                  height: widget.size,
                  decoration:
                      BoxDecoration(color: color, shape: BoxShape.circle),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// A conversation while it loads.
class ConversationSkeleton extends StatelessWidget {
  const ConversationSkeleton({super.key});

  static const _widths = [180.0, 230.0, 120.0, 210.0, 150.0, 240.0, 110.0];

  @override
  Widget build(BuildContext context) => ClipRect(
        child: OverflowBox(
          alignment: Alignment.bottomCenter,
          maxHeight: double.infinity,
          child: Skeleton(
            child: Padding(
              padding: const EdgeInsets.all(UiTokens.gapMd),
              child: Column(
                children: [
                  for (final (i, width) in _widths.indexed)
                    Align(
                      alignment: i % 3 == 0
                          ? Alignment.centerRight
                          : Alignment.centerLeft,
                      child: Padding(
                        padding: const EdgeInsets.only(top: 10),
                        child:
                            SkeletonBlock(width: width, height: 38, radius: 20),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ),
      );
}

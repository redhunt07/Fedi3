/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../../utils/app_sheet.dart';
import '../../utils/media_url.dart';
import 'dart:async';
import 'dart:math';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/scheduler.dart' show Ticker;

import '../../../l10n/l10n_ext.dart';
import '../../theme/ui_tokens.dart';

/// Emoji offered in the live reaction bar.
const liveReactionEmoji = ['❤️', '🔥', '😂', '😮', '👏', '🎉'];

/// Feeds [FloatingReactions]: call [add] for every local or remote reaction.
class FloatingReactionsController extends ChangeNotifier {
  final List<_Bubble> _bubbles = [];
  final Random _random = Random();

  /// Hard cap so a reaction storm cannot flood the frame.
  static const maxOnScreen = 40;

  void add(String emoji) {
    if (_bubbles.length >= maxOnScreen) _bubbles.removeAt(0);
    _bubbles.add(_Bubble(
      emoji: emoji,
      x: 0.62 + _random.nextDouble() * 0.3,
      drift: (_random.nextDouble() - 0.5) * 0.18,
      speed: 0.28 + _random.nextDouble() * 0.16,
      size: 30 + _random.nextDouble() * 16,
      // The overlay stamps the bubble with its own clock (see _onAdd), so
      // reactions arriving from the network outside a frame are fine.
      born: Duration.zero,
    ));
    notifyListeners();
  }
}

class _Bubble {
  _Bubble({
    required this.emoji,
    required this.x,
    required this.drift,
    required this.speed,
    required this.size,
    required this.born,
  });

  final String emoji;
  final double x;
  final double drift;
  final double speed;
  final double size;
  Duration born;
}

/// Emoji that rise and fade on the right side of the video during a live.
/// One ticker drives every bubble and stops when none is left.
class FloatingReactions extends StatefulWidget {
  const FloatingReactions({super.key, required this.controller});

  final FloatingReactionsController controller;

  @override
  State<FloatingReactions> createState() => _FloatingReactionsState();
}

class _FloatingReactionsState extends State<FloatingReactions>
    with SingleTickerProviderStateMixin {
  static const _life = Duration(milliseconds: 2600);
  late final Ticker _ticker = createTicker(_onTick);
  Duration _now = Duration.zero;

  @override
  void initState() {
    super.initState();
    widget.controller.addListener(_onAdd);
  }

  @override
  void dispose() {
    widget.controller.removeListener(_onAdd);
    _ticker.dispose();
    super.dispose();
  }

  void _onAdd() {
    if (!_ticker.isActive) {
      // Bubbles added while idle start from the ticker's own clock.
      for (final b in widget.controller._bubbles) {
        b.born = Duration.zero;
      }
      _now = Duration.zero;
      _ticker.start();
    } else {
      widget.controller._bubbles.last.born = _now;
    }
  }

  void _onTick(Duration elapsed) {
    _now = elapsed;
    widget.controller._bubbles.removeWhere((b) => elapsed - b.born > _life);
    if (widget.controller._bubbles.isEmpty) _ticker.stop();
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      child: LayoutBuilder(
        builder: (context, box) => Stack(
          children: [
            for (final b in widget.controller._bubbles)
              _place(b, box, (_now - b.born).inMilliseconds / 1000.0),
          ],
        ),
      ),
    );
  }

  Widget _place(_Bubble b, BoxConstraints box, double age) {
    final life = _life.inMilliseconds / 1000.0;
    final t = (age / life).clamp(0.0, 1.0);
    final opacity = age < 0.15 ? age / 0.15 : (1 - t).clamp(0.0, 1.0);
    final y = box.maxHeight * (0.92 - b.speed * age);
    final x = box.maxWidth * (b.x + b.drift * sin(age * 3));
    final scale = age < 0.2 ? 0.6 + age * 2 : 1.0;
    return Positioned(
      left: x - b.size / 2,
      top: y,
      child: Opacity(
        opacity: opacity.toDouble(),
        child: Transform.scale(
          scale: scale,
          child: Text(b.emoji, style: TextStyle(fontSize: b.size)),
        ),
      ),
    );
  }
}

/// A chat line shown over the video.
class LiveChatLine {
  LiveChatLine({required this.author, required this.text, this.self = false})
      : at = DateTime.now();

  final String author;
  final String text;
  final bool self;
  final DateTime at;

  /// Still shown over the video.
  bool floating = true;
}

/// Keeps the live chat: the full history for the expanded panel and the
/// recent lines that float over the video and fade after a few seconds.
class LiveChatController extends ChangeNotifier {
  static const visibleFor = Duration(seconds: 5);
  static const maxHistory = 300;

  final List<LiveChatLine> history = [];
  Timer? _sweep;

  void add(LiveChatLine line) {
    history.add(line);
    if (history.length > maxHistory) history.removeAt(0);
    // The floating lines stay while the chat is active and all fade
    // together a few seconds after the last message.
    _sweep?.cancel();
    _sweep = Timer(visibleFor, () {
      for (final l in history) {
        l.floating = false;
      }
      notifyListeners();
    });
    notifyListeners();
  }

  /// Forgets every line (a replay that jumps to another segment).
  void clear() {
    _sweep?.cancel();
    history.clear();
    notifyListeners();
  }

  /// Lines still floating over the video.
  List<LiveChatLine> get recent => history.where((l) => l.floating).toList();

  @override
  void dispose() {
    _sweep?.cancel();
    super.dispose();
  }
}

/// Floating chat over the bottom-left of the video. Lines fade out a few
/// seconds after the last message.
class LiveChatOverlay extends StatelessWidget {
  const LiveChatOverlay({super.key, required this.controller});

  final LiveChatController controller;

  @override
  Widget build(BuildContext context) {
    return IgnorePointer(
      child: ListenableBuilder(
        listenable: controller,
        builder: (context, _) {
          final lines = controller.recent.reversed.take(6).toList();
          return Column(
            mainAxisAlignment: MainAxisAlignment.end,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final line in lines.reversed)
                TweenAnimationBuilder<double>(
                  key: ObjectKey(line),
                  tween: Tween(begin: 0, end: 1),
                  duration: const Duration(milliseconds: 220),
                  builder: (context, v, child) => Opacity(
                    opacity: v,
                    child: Transform.translate(
                        offset: Offset(0, (1 - v) * 12), child: child),
                  ),
                  child: _ChatBubble(line: line),
                ),
            ],
          );
        },
      ),
    );
  }
}

class _ChatBubble extends StatelessWidget {
  const _ChatBubble({required this.line});

  final LiveChatLine line;

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.only(top: 6),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
      constraints: const BoxConstraints(maxWidth: 320),
      decoration: BoxDecoration(
        color: Colors.black.withAlpha(110),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(line.author,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(
                  color: Colors.white70,
                  fontSize: UiTokens.textCaption,
                  fontWeight: FontWeight.w600)),
          Text(line.text,
              style: const TextStyle(
                  color: Colors.white,
                  fontSize: UiTokens.textBody,
                  height: 1.25)),
        ],
      ),
    );
  }
}

/// Someone watching a live.
class LiveViewer {
  const LiveViewer({required this.actor, required this.name, this.avatarUrl});

  final String actor;
  final String name;
  final String? avatarUrl;
}

/// "👁 12" pill; tapping it lists who is watching.
class LiveViewersPill extends StatelessWidget {
  const LiveViewersPill({super.key, required this.viewers, this.count});

  final List<LiveViewer> viewers;

  /// Audience size when the list itself is not known (a viewer only gets the
  /// count from the broadcaster).
  final int? count;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.black.withAlpha(110),
      shape: const StadiumBorder(),
      child: InkWell(
        customBorder: const StadiumBorder(),
        onTap: viewers.isEmpty && count != null
            ? null
            : () => showLiveViewers(context, viewers),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.visibility_outlined,
                  size: 16, color: Colors.white),
              const SizedBox(width: 5),
              Text('${count ?? viewers.length}',
                  style: const TextStyle(
                      color: Colors.white, fontWeight: FontWeight.w700)),
            ],
          ),
        ),
      ),
    );
  }
}

Future<void> showLiveViewers(BuildContext context, List<LiveViewer> viewers) {
  return showAppSheet<void>(
    context: context,
    showDragHandle: true,
    builder: (context) => SafeArea(
      child: viewers.isEmpty
          ? Padding(
              padding: const EdgeInsets.all(24),
              child: Text(context.l10n.liveNoViewers),
            )
          : ListView(
              shrinkWrap: true,
              children: [
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                  child: Text(context.l10n.liveViewersTitle(viewers.length),
                      style: Theme.of(context).textTheme.titleMedium),
                ),
                for (final v in viewers)
                  ListTile(
                    leading: CircleAvatar(
                      foregroundImage: (v.avatarUrl ?? '').isEmpty
                          ? null
                          : sizedNetworkImage(context, v.avatarUrl!, 40),
                      child: Text(v.name.isEmpty
                          ? '?'
                          : v.name.characters.first.toUpperCase()),
                    ),
                    title: Text(v.name),
                    subtitle: Text(v.actor,
                        maxLines: 1, overflow: TextOverflow.ellipsis),
                  ),
              ],
            ),
    ),
  );
}

/// Row of quick reactions under the live chat input.
class LiveReactionBar extends StatelessWidget {
  const LiveReactionBar({super.key, required this.onReact});

  final ValueChanged<String> onReact;

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (final e in liveReactionEmoji)
          IconButton(
            tooltip: e,
            onPressed: () => onReact(e),
            icon: Text(e, style: const TextStyle(fontSize: 24)),
          ),
      ],
    );
  }
}

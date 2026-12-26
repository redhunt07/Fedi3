/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
import 'package:visibility_detector/visibility_detector.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/app_activity.dart';
import '../../services/busy_activity.dart';
import '../../services/network_cost.dart';
import '../../services/video_player.dart';

/// Chooses which video of the feed plays: the one most in view, one at a time.
class FeedVideoStage {
  FeedVideoStage._();

  /// A video starts when this much of it is on screen, and stops below half.
  static const _enter = 0.7;
  static const _leave = 0.5;

  static final Map<Object, double> _visible = {};
  static final ValueNotifier<Object?> _current = ValueNotifier(null);

  /// The feed starts videos on phones only. A libmpv instance created together
  /// with the first posts made the Linux package crash.
  static bool get supported =>
      defaultTargetPlatform == TargetPlatform.android ||
      defaultTargetPlatform == TargetPlatform.iOS;

  static ValueListenable<Object?> get current => _current;

  static void report(Object spot, double fraction) {
    if (fraction <= 0) {
      _visible.remove(spot);
    } else {
      _visible[spot] = fraction;
    }
    final now = _current.value;
    if (now != null && (_visible[now] ?? 0) >= _leave) return;
    Object? best;
    for (final entry in _visible.entries) {
      if (entry.value < _enter) continue;
      if (best == null || entry.value > _visible[best]!) best = entry.key;
    }
    _current.value = best;
  }
}

/// A muted video that plays by itself while it is the one in view, over its
/// [poster]. There is no player at all in the other posts.
class FeedVideo extends StatefulWidget {
  const FeedVideo({
    super.key,
    required this.url,
    required this.poster,
    this.onTap,
  });

  final String url;
  final Widget poster;
  final VoidCallback? onTap;

  @override
  State<FeedVideo> createState() => _FeedVideoState();
}

class _FeedVideoState extends State<FeedVideo> {
  final Object _spot = Object();
  late final Key _detector = ValueKey(_spot);
  StreamSubscription<bool>? _foreground;
  StreamSubscription<int?>? _width;
  Timer? _settle;
  Player? _player;
  VideoController? _controller;
  bool _hasFrame = false;
  bool _muted = true;
  bool _shown = true;

  @override
  void initState() {
    super.initState();
    FeedVideoStage.current.addListener(_sync);
    BusyActivity.depth.addListener(_sync);
    _foreground = AppActivity.changes.listen((_) => _sync());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // False in the hidden sections of the shell and under another page.
    _shown = TickerMode.valuesOf(context).enabled &&
        (ModalRoute.isCurrentOf(context) ?? true);
    _sync();
  }

  bool get _wanted =>
      mounted &&
      _shown &&
      AppActivity.foreground &&
      !BusyActivity.busy &&
      FeedVideoStage.current.value == _spot;

  void _sync() {
    if (!_wanted) {
      _settle?.cancel();
      _settle = null;
      _close();
      return;
    }
    if (_player != null || _settle != null) return;
    _openSoon();
  }

  /// A post that only passes by does not open a player, and opening one takes
  /// long enough to be seen as a jerk while the list moves.
  void _openSoon() {
    _settle = Timer(const Duration(milliseconds: 250), () async {
      if (_scrolling) {
        _openSoon();
        return;
      }
      final metered = await NetworkCost.isMetered();
      _settle = null;
      if (!metered && _wanted && _player == null) _open();
    });
  }

  /// Whether the feed, or a gallery inside of it, is moving.
  bool get _scrolling {
    var list = context.findAncestorStateOfType<ScrollableState>();
    while (list != null) {
      if (list.position.isScrollingNotifier.value) return true;
      list = list.context.findAncestorStateOfType<ScrollableState>();
    }
    return false;
  }

  void _open() {
    final player = createVideoPlayer(
      configuration: const PlayerConfiguration(bufferSize: 4 * 1024 * 1024),
    );
    _width = player.stream.width.listen((width) {
      if (mounted && !_hasFrame && (width ?? 0) > 0) {
        setState(() => _hasFrame = true);
      }
    });
    setState(() {
      _player = player;
      _controller = VideoController(player);
    });
    unawaited(() async {
      try {
        await player.setPlaylistMode(PlaylistMode.single);
        await player.setVolume(0);
        await player.open(Media(widget.url));
      } catch (_) {
        // The poster stays.
      }
    }());
  }

  void _close() {
    final player = _player;
    if (player == null) return;
    _width?.cancel();
    _player = null;
    _controller = null;
    _hasFrame = false;
    _muted = true;
    unawaited(player.dispose());
    // Dependencies can change while the tree is being built.
    scheduleMicrotask(() {
      if (mounted) setState(() {});
    });
  }

  void _toggleSound() {
    setState(() => _muted = !_muted);
    unawaited(_player?.setVolume(_muted ? 0 : 100));
  }

  @override
  void dispose() {
    FeedVideoStage.current.removeListener(_sync);
    BusyActivity.depth.removeListener(_sync);
    _foreground?.cancel();
    _settle?.cancel();
    _width?.cancel();
    unawaited(_player?.dispose());
    VisibilityDetectorController.instance.forget(_detector);
    scheduleMicrotask(() => FeedVideoStage.report(_spot, 0));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final controller = _controller;
    return VisibilityDetector(
      key: _detector,
      onVisibilityChanged: (info) =>
          FeedVideoStage.report(_spot, info.visibleFraction),
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (controller != null)
            Video(
              controller: controller,
              fit: BoxFit.cover,
              fill: Colors.black,
              controls: NoVideoControls,
              // It loops: the screen has to turn off by itself.
              wakelock: false,
            ),
          if (!_hasFrame) widget.poster,
          if (widget.onTap != null)
            Material(
              type: MaterialType.transparency,
              child: InkWell(onTap: widget.onTap),
            ),
          if (_hasFrame)
            Positioned(
              right: 4,
              bottom: 4,
              child: IconButton(
                tooltip: _muted
                    ? context.l10n.mediaMuted
                    : context.l10n.mediaSoundOn,
                onPressed: _toggleSound,
                style: IconButton.styleFrom(
                  backgroundColor: Colors.black54,
                  foregroundColor: Colors.white,
                ),
                icon: Icon(
                  _muted ? Icons.volume_off_rounded : Icons.volume_up_rounded,
                  size: 18,
                ),
              ),
            ),
        ],
      ),
    );
  }
}

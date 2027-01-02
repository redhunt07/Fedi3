/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';

import '../../l10n/l10n_ext.dart';
import '../theme/ui_tokens.dart';

/// Line along the bottom of a reel, which can be dragged to move in the video.
///
/// The position changes many times a second: only the line is painted again.
class ReelProgress extends StatefulWidget {
  const ReelProgress({super.key, required this.player});

  final Player player;

  @override
  State<ReelProgress> createState() => _ReelProgressState();
}

class _ReelProgressState extends State<ReelProgress> {
  final _value = ValueNotifier<double>(0);
  late final StreamSubscription<Duration> _position;
  bool _dragging = false;

  Duration get _length => widget.player.state.duration;

  @override
  void initState() {
    super.initState();
    _position = widget.player.stream.position.listen((position) {
      if (_dragging || _length <= Duration.zero) return;
      _value.value =
          (position.inMilliseconds / _length.inMilliseconds).clamp(0.0, 1.0);
    });
  }

  @override
  void dispose() {
    unawaited(_position.cancel());
    _value.dispose();
    super.dispose();
  }

  void _drag(bool dragging) {
    if (dragging == _dragging) return;
    setState(() => _dragging = dragging);
  }

  void _seek(double value) {
    _value.value = value.clamp(0.0, 1.0);
    unawaited(widget.player.seek(_length * _value.value));
  }

  static String _clock(Duration d) =>
      '${d.inMinutes}:${(d.inSeconds % 60).toString().padLeft(2, '0')}';

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, constraints) => Semantics(
          slider: true,
          label: context.l10n.reelsPosition,
          onIncrease: () => _seek(_value.value + 0.1),
          onDecrease: () => _seek(_value.value - 0.1),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onHorizontalDragStart: (_) => _drag(true),
            onHorizontalDragUpdate: (d) => _value.value =
                (_value.value + d.delta.dx / constraints.maxWidth)
                    .clamp(0.0, 1.0),
            onHorizontalDragEnd: (_) {
              _seek(_value.value);
              _drag(false);
            },
            onHorizontalDragCancel: () => _drag(false),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (_dragging)
                  ValueListenableBuilder<double>(
                    valueListenable: _value,
                    builder: (context, value, _) => Text(
                      '${_clock(_length * value)} / ${_clock(_length)}',
                      style: const TextStyle(
                        color: Colors.white,
                        fontSize: UiTokens.textHeading,
                        fontWeight: FontWeight.w700,
                        fontFeatures: [FontFeature.tabularFigures()],
                        shadows: [Shadow(blurRadius: 8)],
                      ),
                    ),
                  ),
                // Easy to catch with a finger, although the line is thin.
                SizedBox(
                  height: 18,
                  width: double.infinity,
                  child: TweenAnimationBuilder<double>(
                    tween: Tween(end: _dragging ? 6 : 2),
                    duration: UiTokens.motionFast,
                    builder: (context, thickness, _) => CustomPaint(
                      painter: _Line(_value, thickness),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
}

class _Line extends CustomPainter {
  _Line(this.value, this.thickness) : super(repaint: value);

  final ValueNotifier<double> value;
  final double thickness;

  @override
  void paint(Canvas canvas, Size size) {
    final top = size.height - thickness;
    final paint = Paint()..color = Colors.white24;
    canvas.drawRect(Rect.fromLTWH(0, top, size.width, thickness), paint);
    paint.color = Colors.white;
    canvas.drawRect(
        Rect.fromLTWH(0, top, size.width * value.value, thickness), paint);
  }

  @override
  bool shouldRepaint(_Line oldDelegate) => thickness != oldDelegate.thickness;
}

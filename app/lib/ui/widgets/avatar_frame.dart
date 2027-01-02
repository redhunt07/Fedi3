/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../model/profile_style.dart';
import '../theme/accent.dart';
import '../utils/visible_polling.dart';

/// The frame that an account chose, around its round picture. It is drawn
/// outside of [child] and takes no room.
class AvatarFrameView extends StatefulWidget {
  const AvatarFrameView({
    super.key,
    required this.style,
    required this.size,
    required this.child,
    this.animate = false,
  });

  final ProfileStyle style;

  /// Diameter of the picture.
  final double size;
  final Widget child;

  /// Only on the page of the account: in a list nothing moves.
  final bool animate;

  static const _moving = {
    AvatarFrame.aurora,
    AvatarFrame.neon,
    AvatarFrame.orbit,
  };

  static bool moves(AvatarFrame frame) => _moving.contains(frame);

  @override
  State<AvatarFrameView> createState() => _AvatarFrameViewState();
}

class _AvatarFrameViewState extends State<AvatarFrameView> with VisiblePolling {
  /// Enough for a slow movement, at a fraction of the work of a ticker.
  static const _step = Duration(milliseconds: 50);
  static const _turn = Duration(seconds: 8);

  final _phase = ValueNotifier<double>(0);
  Timer? _timer;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _follow();
  }

  @override
  void didUpdateWidget(AvatarFrameView oldWidget) {
    super.didUpdateWidget(oldWidget);
    _follow();
  }

  void _follow() {
    final move = widget.animate &&
        AvatarFrameView.moves(widget.style.frame) &&
        !MediaQuery.disableAnimationsOf(context);
    if (move == (_timer != null)) return;
    _timer?.cancel();
    _timer = move
        ? visiblePeriodic(_step, () {
            _phase.value =
                (_phase.value + _step.inMilliseconds / _turn.inMilliseconds) %
                    1;
          })
        : null;
  }

  @override
  void dispose() {
    _timer?.cancel();
    _phase.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (widget.style.frame == AvatarFrame.none) {
      return SizedBox.square(dimension: widget.size, child: widget.child);
    }
    final scheme = Theme.of(context).colorScheme;
    final accent = widget.style.accent;
    final frame = CustomPaint(
      painter: _FramePainter(
        frame: widget.style.frame,
        color: accent == null
            ? scheme.primary
            : readableOn(scheme.surfaceContainerHighest, Color(accent),
                ratio: 3),
        phase: _phase,
      ),
    );
    return SizedBox.square(
      dimension: widget.size,
      child: Stack(
        clipBehavior: Clip.none,
        fit: StackFit.expand,
        children: [
          // Alone in its layer, so that it does not draw the page again.
          _timer == null ? frame : RepaintBoundary(child: frame),
          widget.child,
        ],
      ),
    );
  }
}

class _FramePainter extends CustomPainter {
  _FramePainter({required this.frame, required this.color, required this.phase})
      : super(repaint: phase);

  final AvatarFrame frame;
  final Color color;
  final ValueNotifier<double> phase;

  static const _aurora = [
    Color(0xFF7C6CF6),
    Color(0xFF22D3EE),
    Color(0xFF34D399),
    Color(0xFFF471B5),
    Color(0xFF7C6CF6),
  ];
  static const _rainbow = [
    Color(0xFFFF5C5C),
    Color(0xFFFFA63D),
    Color(0xFFFFE14D),
    Color(0xFF4ADE80),
    Color(0xFF38BDF8),
    Color(0xFFA78BFA),
    Color(0xFFFF5C5C),
  ];

  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero);
    final edge = size.shortestSide / 2;
    // As wide as 4 points around the picture of the profile.
    final unit = edge / 48;
    final angle = phase.value * 2 * math.pi;

    void ring(double width, {Color? color, List<Color>? colors, double? at}) {
      final radius = at ?? edge + width / 2;
      final paint = Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = width;
      if (colors != null) {
        paint.shader =
            SweepGradient(colors: colors, transform: GradientRotation(angle))
                .createShader(Rect.fromCircle(center: center, radius: radius));
      } else {
        paint.color = color!;
      }
      canvas.drawCircle(center, radius, paint);
    }

    Offset around(double turn, double radius) =>
        center + Offset.fromDirection(turn * 2 * math.pi - math.pi / 2, radius);

    switch (frame) {
      case AvatarFrame.none:
        break;
      case AvatarFrame.ring:
        ring(5 * unit, color: color);
      case AvatarFrame.rainbow:
        ring(5 * unit, colors: _rainbow);
      case AvatarFrame.aurora:
        ring(5 * unit, colors: _aurora);
      case AvatarFrame.neon:
        // The glow is made of rings: it costs less than a blur.
        final glow = 0.75 + 0.25 * math.sin(angle * 2);
        for (var i = 5; i > 0; i--) {
          ring((3 + i * 2.2) * unit,
              color: color.withValues(alpha: 0.13 * glow));
        }
        ring(3.5 * unit, color: color);
        ring(1.2 * unit,
            at: edge + 1.75 * unit,
            color: Color.lerp(color, Colors.white, 0.75)!);
      case AvatarFrame.orbit:
        final radius = edge + 4 * unit;
        ring(1.5 * unit, at: radius, color: color.withValues(alpha: 0.45));
        for (var i = 0; i < 3; i++) {
          // Each one with a tail.
          for (var tail = 5; tail >= 0; tail--) {
            canvas.drawCircle(
              around(phase.value + i / 3 - tail * 0.012, radius),
              (4.6 - tail * 0.55) * unit,
              Paint()
                ..color = color.withValues(alpha: tail == 0 ? 1 : 0.35 / tail),
            );
          }
        }
      case AvatarFrame.stars:
        ring(2.5 * unit, color: const Color(0xFFF5B82E));
        for (final (turn, scale) in const [
          (0.06, 1.0),
          (0.14, 0.65),
          (0.56, 1.0),
          (0.64, 0.65),
          (0.84, 0.8),
          (0.34, 0.55),
        ]) {
          final at = around(turn, edge + 3 * unit);
          final star = _star(at, 11 * unit * scale, turn);
          canvas.drawPath(star, Paint()..color = const Color(0xFFFFCE4A));
          canvas.drawPath(
              star,
              Paint()
                ..style = PaintingStyle.stroke
                ..strokeWidth = unit
                ..strokeJoin = StrokeJoin.round
                ..color = const Color(0xFFB97A08));
        }
      case AvatarFrame.petals:
        const petals = 14;
        for (var i = 0; i < petals; i++) {
          final turn = i / petals;
          canvas.save();
          final at = around(turn, edge - unit);
          canvas.translate(at.dx, at.dy);
          canvas.rotate(turn * 2 * math.pi);
          canvas.drawOval(
            Rect.fromCenter(
                center: Offset.zero, width: 19 * unit, height: 20 * unit),
            Paint()
              ..color =
                  i.isEven ? const Color(0xFFF9A8D4) : const Color(0xFFF472B6),
          );
          canvas.restore();
        }
    }
  }

  static Path _star(Offset at, double radius, double turn) {
    final path = Path();
    for (var i = 0; i < 10; i++) {
      final point = at +
          Offset.fromDirection(i * math.pi / 5 + (turn - 0.25) * 2 * math.pi,
              i.isEven ? radius : radius * 0.48);
      i == 0
          ? path.moveTo(point.dx, point.dy)
          : path.lineTo(point.dx, point.dy);
    }
    return path..close();
  }

  @override
  bool shouldRepaint(_FramePainter oldDelegate) =>
      oldDelegate.frame != frame || oldDelegate.color != color;
}

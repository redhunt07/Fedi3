/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

/// Bars of a voice message; the part already heard has its own color.
class WaveformView extends StatelessWidget {
  const WaveformView({
    super.key,
    required this.levels,
    required this.color,
    this.progress = 1,
    this.onSeek,
  });

  /// From 0 to 1.
  final List<double> levels;
  final Color color;
  final double progress;

  /// Called with the point that the user touches, from 0 to 1.
  final ValueChanged<double>? onSeek;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, box) {
          void seek(Offset at) => onSeek?.call(at.dx / box.maxWidth);
          return GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTapDown:
                onSeek == null ? null : (event) => seek(event.localPosition),
            onHorizontalDragUpdate:
                onSeek == null ? null : (event) => seek(event.localPosition),
            child: CustomPaint(
              size: Size(box.maxWidth, box.maxHeight),
              painter: _Bars(levels, color, progress),
            ),
          );
        },
      );
}

class _Bars extends CustomPainter {
  _Bars(this.levels, this.color, this.progress);

  final List<double> levels;
  final Color color;
  final double progress;

  @override
  void paint(Canvas canvas, Size size) {
    if (levels.isEmpty) return;
    final step = size.width / levels.length;
    final width = (step * 0.6).clamp(1.0, 4.0);
    final heard = Paint()..color = color;
    final ahead = Paint()..color = color.withAlpha(80);
    for (var i = 0; i < levels.length; i++) {
      // Silence is still a dot, so that the length stays visible.
      final height = (levels[i] * size.height).clamp(width, size.height);
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromCenter(
              center: Offset((i + 0.5) * step, size.height / 2),
              width: width,
              height: height),
          Radius.circular(width / 2),
        ),
        (i + 0.5) / levels.length <= progress ? heard : ahead,
      );
    }
  }

  @override
  bool shouldRepaint(_Bars old) =>
      old.levels != levels || old.progress != progress || old.color != color;
}

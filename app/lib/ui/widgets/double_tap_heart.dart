/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import '../theme/ui_tokens.dart';

/// Hearts that rise where the user taps twice.
///
/// Each heart owns its controller only while it is on screen.
class DoubleTapHeart extends StatefulWidget {
  const DoubleTapHeart({
    super.key,
    required this.onLike,
    required this.child,
    this.size = 110,
  });

  /// Null while a like is not possible: the gesture is then left out, and a
  /// single tap answers at once.
  final VoidCallback? onLike;
  final Widget child;
  final double size;

  @override
  State<DoubleTapHeart> createState() => _DoubleTapHeartState();
}

class _DoubleTapHeartState extends State<DoubleTapHeart>
    with TickerProviderStateMixin {
  final _hearts = <_Heart>[];
  Offset _at = Offset.zero;

  @override
  void dispose() {
    for (final heart in _hearts) {
      heart.controller.dispose();
    }
    super.dispose();
  }

  void _burst() {
    HapticFeedback.lightImpact();
    widget.onLike?.call();
    if (MediaQuery.disableAnimationsOf(context)) return;
    final heart = _Heart(
      position: _at,
      angle: (math.Random().nextDouble() - 0.5) * 0.6,
      controller: AnimationController(
        vsync: this,
        duration: const Duration(milliseconds: 850),
      ),
    );
    setState(() => _hearts.add(heart));
    heart.controller.forward().whenComplete(() {
      if (!mounted) return;
      setState(() => _hearts.remove(heart));
      heart.controller.dispose();
    });
  }

  @override
  Widget build(BuildContext context) {
    if (widget.onLike == null) return widget.child;
    return GestureDetector(
      onDoubleTapDown: (d) => _at = d.localPosition,
      onDoubleTap: _burst,
      child: Stack(
        clipBehavior: Clip.none,
        children: [
          widget.child,
          for (final heart in _hearts)
            _HeartBurst(heart: heart, size: widget.size),
        ],
      ),
    );
  }
}

class _Heart {
  _Heart({
    required this.position,
    required this.angle,
    required this.controller,
  });

  final Offset position;
  final double angle;
  final AnimationController controller;
}

/// Pops in with a bounce, rises and fades.
class _HeartBurst extends StatelessWidget {
  const _HeartBurst({required this.heart, required this.size});

  final _Heart heart;
  final double size;

  static final _scale = TweenSequence<double>([
    TweenSequenceItem(
        tween: Tween(begin: 0.2, end: 1.25)
            .chain(CurveTween(curve: Curves.easeOutBack)),
        weight: 30),
    TweenSequenceItem(tween: Tween(begin: 1.25, end: 1.0), weight: 15),
    TweenSequenceItem(tween: ConstantTween(1.0), weight: 30),
    TweenSequenceItem(tween: Tween(begin: 1.0, end: 1.4), weight: 25),
  ]);

  @override
  Widget build(BuildContext context) => AnimatedBuilder(
        animation: heart.controller,
        builder: (context, child) {
          final t = heart.controller.value;
          final leaving = t < 0.75 ? 0.0 : (t - 0.75) / 0.25;
          return Positioned(
            left: heart.position.dx - size / 2,
            top: heart.position.dy - size / 2 - leaving * 60,
            child: IgnorePointer(
              child: Opacity(
                opacity: 1 - leaving,
                child: Transform.rotate(
                  angle: heart.angle,
                  child:
                      Transform.scale(scale: _scale.transform(t), child: child),
                ),
              ),
            ),
          );
        },
        child: Icon(
          Icons.favorite_rounded,
          size: size,
          color: const Color(UiTokens.like),
          shadows: const [Shadow(blurRadius: 24, color: Color(0x66000000))],
        ),
      );
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../theme/ui_tokens.dart';

/// Opens a page from the round picture it belongs to and closes it back there.
///
/// Only position, scale and the rounded edge change: the page is laid out once
/// at its full size.
class ExpandRoute<T> extends PageRouteBuilder<T> {
  ExpandRoute({
    required WidgetBuilder builder,
    required Rect? Function() origin,
  }) : super(
          transitionDuration: const Duration(milliseconds: 300),
          reverseTransitionDuration: UiTokens.motionBase,
          pageBuilder: (context, _, __) => builder(context),
          transitionsBuilder: (context, animation, _, child) =>
              MediaQuery.disableAnimationsOf(context)
                  ? child
                  : _Expand(animation: animation, origin: origin, child: child),
        );

  /// Shows the page below while this one is dragged away.
  static void seeThrough(BuildContext context, bool value) {
    final route = ModalRoute.of(context);
    if (route is! ExpandRoute || !route.isActive) return;
    if (route.animation?.status != AnimationStatus.completed) return;
    route.overlayEntries.first.opaque = !value;
  }
}

/// Position on screen of the widget with this [key], if it is there.
Rect? rectOf(GlobalKey key) {
  final box = key.currentContext?.findRenderObject();
  if (box is! RenderBox || !box.attached || !box.hasSize) return null;
  return box.localToGlobal(Offset.zero) & box.size;
}

class _Expand extends StatefulWidget {
  const _Expand({
    required this.animation,
    required this.origin,
    required this.child,
  });

  final Animation<double> animation;

  /// Asked again when it closes: the picture may be another one by then.
  final Rect? Function() origin;
  final Widget child;

  @override
  State<_Expand> createState() => _ExpandState();
}

class _ExpandState extends State<_Expand> {
  late Rect? _origin = widget.origin();

  @override
  void initState() {
    super.initState();
    widget.animation.addStatusListener(_onStatus);
  }

  void _onStatus(AnimationStatus status) {
    if (status == AnimationStatus.reverse) _origin = widget.origin();
  }

  @override
  void dispose() {
    widget.animation.removeStatusListener(_onStatus);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, constraints) {
          final page = Offset.zero & constraints.biggest;
          return AnimatedBuilder(
            animation: widget.animation,
            child: widget.child,
            builder: (context, child) {
              final t = Curves.easeOutCubic.transform(widget.animation.value);
              // Without a picture to go to, it shrinks in the middle.
              final from = _origin ??
                  Rect.fromCenter(
                      center: page.center,
                      width: page.width * 0.7,
                      height: page.height * 0.7);
              final rect = Rect.lerp(from, page, t)!;
              final scale = rect.width / page.width;
              return Opacity(
                // Quick at the small end only, where it covers little.
                opacity: (widget.animation.value * 5).clamp(0, 1),
                child: Transform(
                  transform: Matrix4.translationValues(rect.left, rect.top, 0)
                    ..scaleByDouble(scale, scale, 1, 1),
                  child: ClipRRect(
                    clipBehavior: t == 1 ? Clip.none : Clip.antiAlias,
                    clipper: _Window(
                      Size(page.width, rect.height / scale),
                      radius: (1 - t) * page.width / 2,
                    ),
                    child: child,
                  ),
                ),
              );
            },
          );
        },
      );
}

class _Window extends CustomClipper<RRect> {
  const _Window(this.size, {required this.radius});

  final Size size;
  final double radius;

  @override
  RRect getClip(Size _) =>
      RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(radius));

  @override
  bool shouldReclip(_Window oldClipper) =>
      size != oldClipper.size || radius != oldClipper.radius;
}

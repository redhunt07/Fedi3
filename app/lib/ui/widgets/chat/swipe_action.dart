/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

/// Runs [onTriggered] when [child] is dragged towards the end of the line far
/// enough, showing [icon] behind it. The child always comes back to its place.
///
/// Only for fingers: a mouse has the menu and the buttons. It must not be the
/// only way to do something, screen readers cannot drag.
class SwipeAction extends StatefulWidget {
  const SwipeAction({
    super.key,
    required this.icon,
    required this.onTriggered,
    required this.child,
  });

  final IconData icon;

  /// No drag when null.
  final VoidCallback? onTriggered;
  final Widget child;

  @override
  State<SwipeAction> createState() => _SwipeActionState();
}

class _SwipeActionState extends State<SwipeAction>
    with SingleTickerProviderStateMixin {
  /// Distance that triggers the action; past it the child follows less.
  static const double _trigger = 64;

  /// 1 is the trigger distance.
  late final AnimationController _drag = AnimationController(
    vsync: this,
    upperBound: 1.4,
    duration: const Duration(milliseconds: 220),
  );
  bool _armed = false;

  void _update(DragUpdateDetails details) {
    final rtl = Directionality.of(context) == TextDirection.rtl;
    final delta = (details.primaryDelta ?? 0) * (rtl ? -1 : 1) / _trigger;
    _drag.value += _drag.value > 1 ? delta * 0.3 : delta;
    final armed = _drag.value >= 1;
    if (armed && !_armed) HapticFeedback.lightImpact();
    _armed = armed;
  }

  void _end() {
    final run = _armed;
    _armed = false;
    _drag.animateTo(0, curve: Curves.easeOutCubic);
    if (run) widget.onTriggered?.call();
  }

  @override
  void dispose() {
    _drag.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final rtl = Directionality.of(context) == TextDirection.rtl;
    final enabled = widget.onTriggered != null;
    return GestureDetector(
      supportedDevices: const {
        PointerDeviceKind.touch,
        PointerDeviceKind.stylus,
      },
      onHorizontalDragUpdate: enabled ? _update : null,
      onHorizontalDragEnd: enabled ? (_) => _end() : null,
      onHorizontalDragCancel: enabled ? _end : null,
      child: AnimatedBuilder(
        animation: _drag,
        child: widget.child,
        builder: (context, child) => Stack(
          children: [
            Transform.translate(
              offset: Offset(_drag.value * _trigger * (rtl ? -1 : 1), 0),
              child: child,
            ),
            if (_drag.value > 0)
              PositionedDirectional(
                start: 14,
                top: 0,
                bottom: 0,
                child: Transform.scale(
                  scale: _drag.value.clamp(0.0, 1.0),
                  child: Icon(widget.icon, size: 24, color: scheme.primary),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

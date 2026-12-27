/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

/// Header as tall as its content, which scrolls away except for its lowest
/// [collapsed] part. It is laid out once: scrolling only moves it.
class SliverCollapsingHeader extends SingleChildRenderObjectWidget {
  const SliverCollapsingHeader({
    super.key,
    required this.collapsed,
    required Widget super.child,
  });

  final double collapsed;

  @override
  RenderSliverCollapsingHeader createRenderObject(BuildContext context) =>
      RenderSliverCollapsingHeader(collapsed);

  @override
  void updateRenderObject(
          BuildContext context, RenderSliverCollapsingHeader renderObject) =>
      renderObject.collapsed = collapsed;
}

class RenderSliverCollapsingHeader extends RenderSliverSingleBoxAdapter {
  RenderSliverCollapsingHeader(this._collapsed);

  double _collapsed;
  set collapsed(double value) {
    if (value == _collapsed) return;
    _collapsed = value;
    markNeedsLayout();
  }

  double _hidden = 0;

  @override
  void performLayout() {
    child!.layout(constraints.asBoxConstraints(), parentUsesSize: true);
    final height = child!.size.height;
    final pinned = math.min(_collapsed, height);
    _hidden = math.min(constraints.scrollOffset, height - pinned);
    final paint = math.min(height - _hidden, constraints.remainingPaintExtent);
    geometry = SliverGeometry(
      scrollExtent: height,
      paintOrigin: math.min(constraints.overlap, 0),
      paintExtent: paint,
      layoutExtent: (height - constraints.scrollOffset).clamp(0, paint),
      maxPaintExtent: height,
      maxScrollObstructionExtent: pinned,
      hitTestExtent: paint,
      hasVisualOverflow: true,
    );
    (child!.parentData! as SliverPhysicalParentData).paintOffset =
        Offset(0, -_hidden);
  }

  @override
  double childMainAxisPosition(RenderBox child) => -_hidden;
}

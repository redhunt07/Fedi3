/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

/// Keeps [child] in a corner of the space it is given. It can be dragged, and
/// goes to the corner it is thrown at.
class CornerTile extends StatefulWidget {
  const CornerTile({super.key, required this.margin, required this.child});

  /// Space kept free at the edges, such as the one of the buttons.
  final EdgeInsets margin;
  final Widget child;

  @override
  State<CornerTile> createState() => _CornerTileState();
}

class _CornerTileState extends State<CornerTile> {
  Alignment _corner = Alignment.bottomRight;
  Offset _drag = Offset.zero;
  bool _dragging = false;

  /// Centre of the tile when the drag began.
  Offset _start = Offset.zero;
  final _tile = GlobalKey();

  void _begin() {
    final tile = _tile.currentContext!.findRenderObject()! as RenderBox;
    _start = tile.localToGlobal(tile.size.center(Offset.zero),
        ancestor: context.findRenderObject());
    setState(() => _dragging = true);
  }

  void _release(DragEndDetails details, Size area) {
    // Where it would stop, a moment later.
    final centre = _start + _drag + details.velocity.pixelsPerSecond * 0.12;
    setState(() {
      _dragging = false;
      _drag = Offset.zero;
      _corner = Alignment(centre.dx < area.width / 2 ? -1 : 1,
          centre.dy < area.height / 2 ? -1 : 1);
    });
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, box) => AnimatedPadding(
          duration: const Duration(milliseconds: 220),
          curve: Curves.easeOutCubic,
          padding: widget.margin,
          child: AnimatedAlign(
            duration: const Duration(milliseconds: 260),
            curve: Curves.easeOutCubic,
            alignment: _corner,
            child: AnimatedContainer(
              duration:
                  _dragging ? Duration.zero : const Duration(milliseconds: 260),
              curve: Curves.easeOutCubic,
              transform: Matrix4.translationValues(_drag.dx, _drag.dy, 0),
              child: GestureDetector(
                key: _tile,
                behavior: HitTestBehavior.opaque,
                onPanStart: (_) => _begin(),
                onPanUpdate: (details) =>
                    setState(() => _drag += details.delta),
                onPanEnd: (details) => _release(details, box.biggest),
                onPanCancel: () => setState(() {
                  _dragging = false;
                  _drag = Offset.zero;
                }),
                child: widget.child,
              ),
            ),
          ),
        ),
      );
}

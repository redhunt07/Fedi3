/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

/// Keeps text and icons readable over a photo or a video with a shadow around
/// each of them, so that nothing covers the picture itself.
class OverMedia extends StatelessWidget {
  const OverMedia({super.key, required this.child});

  final Widget child;

  static const shadows = [
    Shadow(blurRadius: 3, color: Color(0xB3000000)),
    Shadow(blurRadius: 10, color: Color(0x80000000)),
  ];

  @override
  Widget build(BuildContext context) => DefaultTextStyle.merge(
        style: const TextStyle(shadows: shadows),
        child: IconTheme.merge(
          data: const IconThemeData(shadows: shadows),
          child: child,
        ),
      );
}

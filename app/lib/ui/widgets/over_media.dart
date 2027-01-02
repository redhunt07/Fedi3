/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../theme/ui_tokens.dart';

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

/// A field written in white over a photo or a video. It brings its own dark
/// fill: the one of the light theme would hide the text, and a bright picture
/// would too.
InputDecoration overMediaField(String hint) {
  OutlineInputBorder border(Color color) => OutlineInputBorder(
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        borderSide: BorderSide(color: color),
      );
  return InputDecoration(
    counterText: '',
    isDense: true,
    hintText: hint,
    hintMaxLines: 1,
    hintStyle: TextStyle(color: Colors.white.withValues(alpha: 0.85)),
    filled: true,
    fillColor: Colors.black.withValues(alpha: 0.6),
    hoverColor: Colors.transparent,
    contentPadding: const EdgeInsets.symmetric(horizontal: 18, vertical: 14),
    border: border(Colors.white54),
    enabledBorder: border(Colors.white54),
    focusedBorder: border(Colors.white),
  );
}

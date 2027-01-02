/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../model/profile_style.dart';
import '../theme/accent.dart';
import '../theme/ui_tokens.dart';

/// The name of an account in the typeface and the colors that it chose.
class ProfileName extends StatelessWidget {
  const ProfileName(
    this.name, {
    super.key,
    required this.look,
    this.style,
    this.maxLines,
  });

  final String name;
  final ProfileStyle look;
  final TextStyle? style;
  final int? maxLines;

  static const _violet = Color(UiTokens.brandViolet);
  static const _cyan = Color(UiTokens.brandCyan);
  static const _pink = Color(UiTokens.brandPink);

  List<Color> _colors(Color accent) => switch (look.effect) {
        NameEffect.plain => const [],
        NameEffect.accent => [accent],
        NameEffect.gradient => [accent, _pink],
        NameEffect.sunset => const [
            Color(0xFFFFB02E),
            Color(0xFFFF6B4A),
            Color(0xFFD946A6)
          ],
        NameEffect.aurora => const [_violet, _cyan, Color(0xFF34D399)],
        NameEffect.rainbow => const [
            Color(0xFFFF5C5C),
            Color(0xFFFFA63D),
            Color(0xFF4ADE80),
            Color(0xFF38BDF8),
            Color(0xFFA78BFA)
          ],
      };

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final family = look.font.family;
    final style = family == null
        ? this.style
        : (this.style ?? const TextStyle()).copyWith(
            fontFamily: family,
            fontFamilyFallback: const [UiTokens.fontFamily],
            // The only weight of these files: no false bold.
            fontWeight: FontWeight.w400,
            letterSpacing: 0,
          );
    final accent = look.accent;
    final colors = [
      for (final color
          in _colors(accent == null ? scheme.primary : Color(accent)))
        readableOn(scheme.surfaceContainerHighest, color, ratio: 3),
    ];
    final overflow = maxLines == null ? null : TextOverflow.ellipsis;
    if (colors.length < 2) {
      return Text(
        name,
        maxLines: maxLines,
        overflow: overflow,
        style: colors.isEmpty ? style : style?.copyWith(color: colors.single),
      );
    }
    // A color for each letter: a gradient over the text would paint the emoji
    // too.
    final letters = name.characters.toList();
    return Text.rich(
      TextSpan(children: [
        for (final (index, letter) in letters.indexed)
          TextSpan(
            text: letter,
            style: TextStyle(
                color: _at(colors,
                    letters.length < 2 ? 0 : index / (letters.length - 1))),
          ),
      ]),
      semanticsLabel: name,
      maxLines: maxLines,
      overflow: overflow,
      style: style,
    );
  }

  static Color _at(List<Color> colors, double position) {
    final place = position * (colors.length - 1);
    final first = place.floor().clamp(0, colors.length - 2);
    return Color.lerp(colors[first], colors[first + 1], place - first)!;
  }
}

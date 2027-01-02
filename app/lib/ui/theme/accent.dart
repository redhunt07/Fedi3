/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'misskey_theme.dart';

double contrast(Color a, Color b) {
  final x = a.computeLuminance(), y = b.computeLuminance();
  return (math.max(x, y) + 0.05) / (math.min(x, y) + 0.05);
}

/// [color] moved towards white or black until it can be read on [background].
/// Big letters and shapes need less [ratio] than text.
Color readableOn(Color background, Color color, {double ratio = 4.5}) {
  final target =
      background.computeLuminance() < 0.18 ? Colors.white : Colors.black;
  for (var step = 0; step <= 20; step++) {
    final shade = Color.lerp(color, target, step / 20)!;
    if (contrast(shade, background) >= ratio) return shade;
  }
  return target;
}

/// Black or white, what is read better on [color].
Color onColor(Color color) =>
    contrast(color, Colors.white) >= 4.5 ? Colors.white : Colors.black;

/// The theme in use, with the color that an account chose for its page.
ThemeData accentTheme(ThemeData theme, int accent) {
  final color =
      readableOn(theme.colorScheme.surfaceContainerHighest, Color(accent));
  final make = theme.brightness == Brightness.dark
      ? MisskeyTheme.dark
      : MisskeyTheme.light;
  return make(
      accent: color, onAccent: onColor(color), density: theme.visualDensity);
}

/// A page in the color that its account chose, if any.
class AccentTheme extends StatefulWidget {
  const AccentTheme({super.key, required this.accent, required this.builder});

  final int? accent;
  final WidgetBuilder builder;

  @override
  State<AccentTheme> createState() => _AccentThemeState();
}

class _AccentThemeState extends State<AccentTheme> {
  ThemeData? _outer;
  int? _accent;
  ThemeData? _theme;

  @override
  Widget build(BuildContext context) {
    final outer = Theme.of(context);
    final accent = widget.accent;
    // A theme is long to make: not again at each build of the page.
    if (!identical(outer, _outer) || accent != _accent || _theme == null) {
      _outer = outer;
      _accent = accent;
      _theme = accent == null ? outer : accentTheme(outer, accent);
    }
    return Theme(
      data: _theme!,
      child: Builder(builder: widget.builder),
    );
  }
}

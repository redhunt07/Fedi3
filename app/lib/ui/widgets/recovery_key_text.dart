/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

/// A recovery key written so that it can be copied by hand: digits in the
/// accent colour and capital letters in bold, so that `0` and `O`, `1`, `l`
/// and `I` cannot be taken for one another whatever font the system has.
class RecoveryKeyText extends StatelessWidget {
  const RecoveryKeyText(this.value, {super.key, this.fontSize = 13});

  final String value;
  final double fontSize;

  static final _digit = RegExp(r'[0-9]');
  static final _capital = RegExp(r'[A-Z]');
  static final _small = RegExp(r'[a-z]');

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    TextStyle? style(String char) {
      if (_digit.hasMatch(char)) return TextStyle(color: scheme.primary);
      if (_capital.hasMatch(char)) {
        return const TextStyle(fontWeight: FontWeight.w800);
      }
      if (_small.hasMatch(char)) return null;
      return TextStyle(color: scheme.onSurfaceVariant);
    }

    // Consecutive characters of one kind share a span.
    final spans = <TextSpan>[];
    final run = StringBuffer();
    TextStyle? current;
    for (final rune in value.runes) {
      final char = String.fromCharCode(rune);
      final next = style(char);
      if (run.isNotEmpty && next != current) {
        spans.add(TextSpan(text: run.toString(), style: current));
        run.clear();
      }
      current = next;
      run.write(char);
    }
    if (run.isNotEmpty) {
      spans.add(TextSpan(text: run.toString(), style: current));
    }

    return SelectableText.rich(
      TextSpan(children: spans),
      style: TextStyle(
        fontFamily: 'monospace',
        // Fonts of each system that tell these characters apart.
        fontFamilyFallback: const [
          'Consolas',
          'Menlo',
          'Roboto Mono',
          'DejaVu Sans Mono',
        ],
        fontSize: fontSize,
        height: 1.5,
        letterSpacing: 0.4,
      ),
    );
  }
}

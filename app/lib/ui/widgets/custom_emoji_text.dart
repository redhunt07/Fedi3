/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'network_picture.dart';

/// Plain text where custom `:shortcode:` emoji are drawn as small inline
/// images. Standard (unicode) emoji and unknown shortcodes stay as text, so a
/// message is never worse off than before when an emoji cannot be resolved.
class CustomEmojiText extends StatelessWidget {
  const CustomEmojiText(
    this.text, {
    super.key,
    required this.emojis,
    this.style,
    this.emojiSize,
    this.maxLines,
    this.overflow,
  });

  final String text;

  /// `:shortcode:` (with the colons) to image URL.
  final Map<String, String> emojis;
  final TextStyle? style;

  /// Height of an inline emoji; defaults to a little above the line.
  final double? emojiSize;
  final int? maxLines;
  final TextOverflow? overflow;

  static final RegExp _shortcode = RegExp(r':[A-Za-z0-9_+-]+:');

  /// Whether [text] holds a `:shortcode:` that [emojis] can draw.
  static bool has(String text, Map<String, String> emojis) =>
      resolved(text, emojis).isNotEmpty;

  /// The `:shortcode:` to URL entries of [emojis] that [text] actually uses.
  static Map<String, String> resolved(String text, Map<String, String> emojis) {
    if (emojis.isEmpty || !text.contains(':')) return const {};
    final out = <String, String>{};
    for (final m in _shortcode.allMatches(text)) {
      final code = m.group(0)!;
      final url = emojis[code];
      if (url != null && url.isNotEmpty) out[code] = url;
    }
    return out;
  }

  @override
  Widget build(BuildContext context) {
    if (!has(text, emojis)) {
      return Text(text, style: style, maxLines: maxLines, overflow: overflow);
    }
    return Text.rich(
      TextSpan(
          style: style,
          children: spans(context, text,
              emojis: emojis, style: style, emojiSize: emojiSize)),
      maxLines: maxLines,
      overflow: overflow,
    );
  }

  /// The pieces of [text], to put in a longer one.
  static List<InlineSpan> spans(
    BuildContext context,
    String text, {
    required Map<String, String> emojis,
    TextStyle? style,
    double? emojiSize,
  }) {
    if (!has(text, emojis)) return [TextSpan(text: text)];
    final size = emojiSize ?? ((style?.fontSize ?? 15.5) * 1.3);
    final spans = <InlineSpan>[];
    var last = 0;
    for (final m in _shortcode.allMatches(text)) {
      final url = emojis[m.group(0)];
      if (url == null || url.isEmpty) continue;
      if (m.start > last) {
        spans.add(TextSpan(text: text.substring(last, m.start)));
      }
      spans.add(WidgetSpan(
        alignment: PlaceholderAlignment.middle,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 1),
          child: networkPicture(
            url,
            height: size,
            width: size,
            cacheHeight:
                (size * MediaQuery.devicePixelRatioOf(context)).round(),
            fit: BoxFit.contain,
            errorBuilder: (_, __, ___) => Text(m.group(0)!, style: style),
          ),
        ),
      ));
      last = m.end;
    }
    if (last < text.length) {
      spans.add(TextSpan(text: text.substring(last)));
    }
    return spans;
  }
}

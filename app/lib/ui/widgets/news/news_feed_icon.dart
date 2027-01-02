/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../theme/ui_tokens.dart';
import '../network_picture.dart';

/// Pairs of colours for the feeds without a picture: the brand ones first.
const List<List<int>> _gradients = [
  [UiTokens.brandViolet, UiTokens.brandCyan],
  [UiTokens.brandPink, UiTokens.brandViolet],
  [0xFFF59E0B, 0xFFF43F5E],
  [0xFF1E3A8A, UiTokens.brandCyan],
  [0xFF10B981, 0xFF84CC16],
  [0xFF64748B, 0xFFA5B4CB],
  [0xFF0891B2, UiTokens.brandVioletDeep],
  [0xFFDB2777, 0xFFF59E0B],
];

/// Always the same colours for the same feed, on every device.
List<Color> newsFeedColors(String seed) {
  var hash = 0;
  for (final unit in seed.codeUnits) {
    hash = (hash * 31 + unit) & 0x7fffffff;
  }
  final pair = _gradients[hash % _gradients.length];
  return [Color(pair[0]), Color(pair[1])];
}

String _initial(String title) {
  final text = title.trim();
  return text.isEmpty
      ? '?'
      : String.fromCharCode(text.runes.first).toUpperCase();
}

/// The picture of a feed, or its initial on its own colours.
class NewsFeedIcon extends StatelessWidget {
  const NewsFeedIcon({
    super.key,
    required this.seed,
    required this.title,
    this.iconUrl = '',
    this.size = 22,
    this.circle = false,
  });

  /// What tells the feed apart: its address.
  final String seed;
  final String title;
  final String iconUrl;
  final double size;
  final bool circle;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(circle ? size : size * 0.28);
    final letter = DecoratedBox(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: newsFeedColors(seed),
        ),
      ),
      child: Center(
        child: Text(
          _initial(title),
          textScaler: TextScaler.noScaling,
          style: TextStyle(
            color: Colors.white,
            fontWeight: FontWeight.w700,
            fontSize: size * 0.5,
            height: 1,
          ),
        ),
      ),
    );
    final dpr = MediaQuery.devicePixelRatioOf(context);
    return ExcludeSemantics(
      child: ClipRRect(
        borderRadius: radius,
        child: SizedBox(
          width: size,
          height: size,
          child: iconUrl.isEmpty
              ? letter
              : networkPicture(
                  iconUrl,
                  fit: BoxFit.cover,
                  cacheWidth: (size * dpr).round(),
                  // Some sites give a picture on a transparent ground.
                  frameBuilder: (context, child, frame, _) => frame == null
                      ? letter
                      : ColoredBox(color: Colors.white, child: child),
                  errorBuilder: (_, __, ___) => letter,
                ),
        ),
      ),
    );
  }
}

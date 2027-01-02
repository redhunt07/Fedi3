/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

/// Drawn around the picture of an account.
enum AvatarFrame { none, ring, rainbow, aurora, neon, orbit, stars, petals }

/// Typeface of the name.
enum NameFont {
  plain(null),
  serif('Fedi3Serif'),
  script('Fedi3Script'),
  display('Fedi3Display'),
  mono('Fedi3Mono'),
  pixel('Fedi3Pixel');

  const NameFont(this.family);

  final String? family;
}

/// Color of the name.
enum NameEffect { plain, accent, gradient, sunset, aurora, rainbow }

/// What an account chose for its page, beside its pictures. Everything here
/// comes from other servers too: what is not known counts as not chosen.
@immutable
class ProfileStyle {
  const ProfileStyle({
    this.accent,
    this.frame = AvatarFrame.none,
    this.font = NameFont.plain,
    this.effect = NameEffect.plain,
  });

  factory ProfileStyle.parse(Object? raw) {
    final values = entries(raw);
    T pick<T extends Enum>(List<T> all, String key) =>
        all.firstWhere((value) => value.name == values[key],
            orElse: () => all.first);
    final color = RegExp(r'^#([0-9a-fA-F]{6})$')
        .firstMatch(values[accentKey] ?? '')
        ?.group(1);
    return ProfileStyle(
      accent: color == null ? null : 0xFF000000 | int.parse(color, radix: 16),
      frame: pick(AvatarFrame.values, frameKey),
      font: pick(NameFont.values, fontKey),
      effect: pick(NameEffect.values, effectKey),
    );
  }

  static const accentKey = 'accent';
  static const frameKey = 'frame';
  static const fontKey = 'nameFont';
  static const effectKey = 'nameEffect';

  /// ARGB, or null for the color of who is looking.
  final int? accent;
  final AvatarFrame frame;
  final NameFont font;
  final NameEffect effect;

  /// The short texts of [raw], also the ones that this version does not know.
  static Map<String, String> entries(Object? raw) => {
        if (raw is Map)
          for (final entry in raw.entries)
            if (entry.key is String && entry.value is String)
              entry.key as String: entry.value as String,
      };

  static String hex(int color) =>
      '#${(color & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';
}

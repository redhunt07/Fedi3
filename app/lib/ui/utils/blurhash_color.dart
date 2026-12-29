/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:ui' show Color;

const _base83 =
    '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#\$%*+,-.:;=?@[]^_{|}~';

/// Average colour of a blurhash (its DC component, characters 2..5).
///
/// Decoding the full hash would cost a pixel buffer per tile; the average
/// colour alone gives the "coloured box before the photo" feel for free.
Color? blurhashAverageColor(String? hash) {
  final h = hash?.trim() ?? '';
  if (h.length < 6) return null;
  var value = 0;
  for (var i = 2; i < 6; i++) {
    final digit = _base83.indexOf(h[i]);
    if (digit < 0) return null;
    value = value * 83 + digit;
  }
  if (value > 0xFFFFFF) return null;
  return Color(0xFF000000 | value);
}

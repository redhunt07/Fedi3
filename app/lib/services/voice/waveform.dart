/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math';

/// The shape of a voice message: how loud it is along its length.
///
/// It travels inside of the encrypted message as one hexadecimal digit for
/// each bar, so that the receiver sees it before it downloads the sound.
class Waveform {
  Waveform._();

  static const bars = 48;
  static const _levels = 15;

  /// Loudness from 0 to 1 of a level in dBFS. Below -45 dB is room noise.
  static double loudness(double decibels) =>
      decibels.isFinite ? ((decibels + 45) / 45).clamp(0.0, 1.0) : 0;

  /// Sums up any number of [samples], from 0 to 1, in [bars] digits. The
  /// loudest one fills the height, so that a quiet voice has a shape too.
  static String encode(List<double> samples) {
    if (samples.isEmpty) return '';
    final peaks = [
      for (var bar = 0; bar < bars; bar++)
        samples
            .sublist(
              bar * samples.length ~/ bars,
              max((bar + 1) * samples.length ~/ bars,
                  bar * samples.length ~/ bars + 1),
            )
            .reduce(max),
    ];
    final loudest = max(peaks.reduce(max), 0.1);
    return [
      for (final peak in peaks)
        (peak / loudest * _levels).round().clamp(0, _levels).toRadixString(16),
    ].join();
  }

  /// Bars from 0 to 1, or an empty list when [text] is not a waveform: it
  /// comes from another person.
  static List<double> decode(String? text) {
    if (text == null || text.isEmpty || text.length > 256) return const [];
    final values = <double>[];
    for (final digit in text.split('')) {
      final value = int.tryParse(digit, radix: 16);
      if (value == null) return const [];
      values.add(value / _levels);
    }
    return values;
  }
}

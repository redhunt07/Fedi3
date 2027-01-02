/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../model/ui_prefs.dart';

/// Converts HEIC and AVIF photos to JPEG with the decoders of the phone
/// (`PhotoConverter.kt`): many browsers and platforms cannot show them.
class PhotoConverter {
  PhotoConverter._();

  static const MethodChannel channel = MethodChannel('org.fedi3.client/photo');

  static const int maxBytes = 64 * 1024 * 1024;

  /// Whether [bytes] are a still HEIC or AVIF picture, whatever its name says.
  static bool handles(Uint8List bytes) {
    if (bytes.length < 12) return false;
    final brand = String.fromCharCodes(bytes, 4, 12);
    return const {
      'ftypheic',
      'ftypheix',
      'ftypheim',
      'ftypheis',
      'ftypmif1',
      'ftypavif',
    }.contains(brand);
  }

  /// Returns the JPEG, or null when the device cannot convert the photo.
  static Future<Uint8List?> toJpeg(Uint8List bytes,
      {required MediaQuality quality}) async {
    if (defaultTargetPlatform != TargetPlatform.android) return null;
    // The bytes have to fit in the small memory Android gives to an app.
    if (bytes.length > maxBytes) return null;
    try {
      return await channel.invokeMethod<Uint8List>('toJpeg', {
        'bytes': bytes,
        'maxEdge': quality == MediaQuality.high ? 4096 : 2048,
      });
    } on PlatformException {
      return null;
    } on MissingPluginException {
      return null;
    }
  }
}

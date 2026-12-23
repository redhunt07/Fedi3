/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// Whether the connection in use costs money or has a data limit.
///
/// Android knows it for every network, tethered Wi-Fi included. Where the
/// system does not say, the answer is that it does: nothing starts on its own.
class NetworkCost {
  NetworkCost._();

  static const _channel = MethodChannel('org.fedi3.client/network');
  static const _validFor = Duration(seconds: 20);

  static bool _metered = true;
  static DateTime? _askedAt;

  @visibleForTesting
  static bool? override;

  static Future<bool> isMetered() async {
    final fixed = override;
    if (fixed != null) return fixed;
    final asked = _askedAt;
    if (asked != null && DateTime.now().difference(asked) < _validFor) {
      return _metered;
    }
    try {
      _metered = await _channel.invokeMethod<bool>('isMetered') ?? true;
    } on MissingPluginException {
      _metered = true;
    } on PlatformException {
      _metered = true;
    }
    _askedAt = DateTime.now();
    return _metered;
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math';

import 'identity_sync.dart';

/// The two codes that link a device to an account.
///
/// An offer (`fedi3://pair`) is shown by the device that is signed in and says
/// where its package is. A request (`fedi3://link`) is shown by a new device
/// without a camera: the signed-in phone scans it and seals its package with
/// that secret.
class PairingLinks {
  PairingLinks._();

  static String newCode() {
    final random = Random.secure();
    return List.generate(
            16, (_) => random.nextInt(256).toRadixString(16).padLeft(2, '0'))
        .join();
  }

  static Uri offer({required String relayBase, required String code}) => Uri(
        scheme: 'fedi3',
        host: 'pair',
        queryParameters: {'relay': relayBase, 'code': code},
      );

  static Uri request(String code) =>
      Uri(scheme: 'fedi3', host: 'link', queryParameters: {'code': code});

  static bool isOffer(String raw) => _parse(raw, 'pair') != null;

  /// Null when [raw] is not an offer or misses the relay or the code.
  static ({String relayBase, String code})? parseOffer(String raw) {
    final query = _parse(raw, 'pair')?.queryParameters;
    final relayBase =
        IdentitySync.relayHttpBaseFromWs(query?['relay']?.trim() ?? '');
    final code = query?['code']?.trim() ?? '';
    if (relayBase.isEmpty || code.isEmpty) return null;
    return (relayBase: relayBase, code: code);
  }

  /// The secret of a request, or null. Anything but a full random secret is
  /// refused, because it protects the keys of the account.
  static String? parseRequest(String raw) {
    final code = _parse(raw, 'link')?.queryParameters['code']?.trim() ?? '';
    return RegExp(r'^[0-9a-f]{32}$').hasMatch(code) ? code : null;
  }

  static Uri? _parse(String raw, String host) {
    final uri = Uri.tryParse(raw.trim());
    if (uri == null ||
        uri.scheme.toLowerCase() != 'fedi3' ||
        uri.host.toLowerCase() != host) {
      return null;
    }
    return uri;
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io' show Platform;

import 'package:flutter/foundation.dart';
import 'package:local_auth/local_auth.dart';
import 'package:local_auth_android/local_auth_android.dart';

/// Fingerprint, face or Windows Hello, as an alternative to the PIN of the app.
class BiometricUnlock {
  const BiometricUnlock();

  static BiometricUnlock instance = const BiometricUnlock();

  Future<bool> get available async {
    if (Platform.isLinux) return false;
    try {
      final auth = LocalAuthentication();
      // Windows Hello does not say which methods are set up.
      if (Platform.isWindows) return await auth.isDeviceSupported();
      return (await auth.getAvailableBiometrics()).isNotEmpty;
    } catch (_) {
      return false;
    }
  }

  /// Takes the question away without an answer.
  Future<void> stop() async {
    try {
      await LocalAuthentication().stopAuthentication();
    } catch (_) {
      // Nothing was asked.
    }
  }

  /// False when it was cancelled or failed, or the app was left: the PIN
  /// always remains.
  Future<bool> authenticate({
    required String reason,
    required String cancel,
  }) async {
    try {
      return await LocalAuthentication().authenticate(
        localizedReason: reason,
        authMessages: [
          AndroidAuthMessages(
            signInTitle: 'Fedi3',
            signInHint: '',
            cancelButton: cancel,
          ),
        ],
        biometricOnly: !Platform.isWindows,
      );
    } on LocalAuthException catch (e) {
      debugPrint('[app lock] biometrics: ${e.code.name}');
      return false;
    } catch (e) {
      debugPrint('[app lock] biometrics unavailable: $e');
      return false;
    }
  }
}

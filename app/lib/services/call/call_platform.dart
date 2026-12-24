/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../../l10n/l10n_ext.dart';

/// Keeps a call alive on Android while the app is not on the screen.
///
/// Android silences the microphone of an app in the background unless a
/// foreground service of the microphone type runs, so without it the others
/// stopped hearing the user as soon as the screen went off. The service also
/// turns the screen off near the ear and shows a notification with a button to
/// hang up.
class CallPlatform {
  CallPlatform._();

  static const _channel = MethodChannel('org.fedi3.client/call');

  static bool get _supported => defaultTargetPlatform == TargetPlatform.android;

  /// Starts the service, or tells it that the call changed. [nearEar] means
  /// that the sound comes from the earpiece.
  static Future<void> start({
    required String title,
    required bool video,
    required bool nearEar,
    required Future<void> Function() onHangUp,
  }) async {
    if (!_supported) return;
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'hangUp') await onHangUp();
    });
    final l10n = systemLocalizations();
    await _invoke('start', {
      'title': title,
      'text': video ? l10n.callVideo : l10n.callAudio,
      'hangUp': l10n.callEnd,
      'video': video,
      'nearEar': nearEar,
    });
  }

  static Future<void> stop() async {
    if (!_supported) return;
    _channel.setMethodCallHandler(null);
    await _invoke('stop');
  }

  /// A call arrives on a phone that may be locked: the app can come above the
  /// lock screen, behind a cover until [showOnLock].
  static Future<void> expectOnLock() => _onLock('expectOnLock');

  /// The page of the call fills the screen. Without a call that arrived on a
  /// locked phone this and the next two do nothing.
  static Future<void> showOnLock() => _onLock('showOnLock');

  /// The page of the call gives way to the next one.
  static Future<void> hideOnLock() => _onLock('hideOnLock');

  /// The page of the call is gone: the phone locks the app out again.
  static Future<void> leaveLock() => _onLock('leaveLock');

  /// True right after the notification of a call opened the app, while the
  /// page of that call is not there yet.
  static Future<bool> comesNow() async {
    if (!_supported) return false;
    try {
      return await _channel.invokeMethod<bool>('comesNow') ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<void> _onLock(String method) async {
    if (_supported) await _invoke(method);
  }

  static Future<void> _invoke(String method, [Object? arguments]) async {
    try {
      await _channel.invokeMethod<void>(method, arguments);
    } catch (error) {
      // The call works without it while the app is visible.
      debugPrint('Call service $method: $error');
    }
  }
}

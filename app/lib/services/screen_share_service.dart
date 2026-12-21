/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

/// Starts and stops the Android foreground service required before a
/// MediaProjection (screen sharing) can be created. Android throws a
/// SecurityException and kills the app when the projection starts without a
/// running `mediaProjection` foreground service.
class ScreenShareService {
  ScreenShareService._();

  static const MethodChannel _channel =
      MethodChannel('org.fedi3.client/keepalive');

  /// Uses the Flutter target platform, not `dart:io`'s host platform, so widget
  /// tests on a Linux host still exercise the Android path.
  static bool get supported => defaultTargetPlatform == TargetPlatform.android;

  static Future<void> start() async {
    if (!supported) return;
    try {
      await _channel.invokeMethod<bool>('startScreenShare');
    } catch (_) {
      // Best effort: on older devices the service is not required.
    }
  }

  /// Gets the user's consent, then arms the foreground service and waits
  /// until it runs with the mediaProjection type. Call it right before
  /// `getDisplayMedia`, which then reuses the consent without asking again.
  ///
  /// Android 14+ only accepts the mediaProjection service type once the user
  /// has consented, and the projection may only be created after that. Letting
  /// getDisplayMedia ask for consent itself created the projection before the
  /// service could switch type, and the SecurityException killed the app.
  ///
  /// Returns false when the user declines or the service never becomes ready.
  static Future<bool> prepare() async {
    if (!supported) return true;
    bool granted;
    try {
      granted = await Helper.requestCapturePermission();
    } catch (_) {
      // No consent API (tests, unsupported plugin): keep the plain start.
      await start();
      return true;
    }
    if (!granted) return false;
    await start();
    final deadline = DateTime.now().add(const Duration(seconds: 5));
    while (DateTime.now().isBefore(deadline)) {
      if (await _ready()) return true;
      await Future<void>.delayed(const Duration(milliseconds: 100));
    }
    await stop();
    return false;
  }

  static Future<bool> _ready() async {
    try {
      return await _channel.invokeMethod<bool>('isScreenShareReady') ?? false;
    } on MissingPluginException {
      return true;
    } catch (_) {
      return false;
    }
  }

  static Future<void> stop() async {
    if (!supported) return;
    try {
      await _channel.invokeMethod<bool>('stopScreenShare');
    } catch (_) {
      // Ignore: stopping an already stopped service is harmless.
    }
  }
}

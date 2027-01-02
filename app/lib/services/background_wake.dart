/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/services.dart';

/// What the Android keep-alive service does for the Dart code it hosts.
class BackgroundWake {
  BackgroundWake._();

  static const channel = MethodChannel('org.fedi3.client/background');

  /// Keeps the processor on for [time] at most, also with the screen off.
  static Future<void> hold(Duration time) =>
      _call('hold', {'ms': time.inMilliseconds});

  static Future<void> release() => _call('release');

  /// Nothing is left to do. True when the service stops, because push starts it
  /// again; false when it has to stay and wait for news. With [silent] it always
  /// stops, because it may not show what it would find.
  static Future<bool> finish({bool silent = false}) async {
    try {
      return await channel.invokeMethod<bool>('finish', {'silent': silent}) ??
          false;
    } catch (_) {
      return false;
    }
  }

  static Future<void> _call(String method, [Object? arguments]) async {
    try {
      await channel.invokeMethod<void>(method, arguments);
    } catch (_) {
      // Without it the work goes on, but the phone may sleep in between.
    }
  }

  /// Calls [ask] when an open request may be dead: the phone moved to another
  /// network, or a push says that there is news.
  static void onAskAgain(void Function() ask) =>
      channel.setMethodCallHandler((call) async {
        if (call.method == 'networkChanged' || call.method == 'wake') ask();
      });
}

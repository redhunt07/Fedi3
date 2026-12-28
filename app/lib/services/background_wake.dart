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

  static Future<void> _call(String method, [Object? arguments]) async {
    try {
      await channel.invokeMethod<void>(method, arguments);
    } catch (_) {
      // Without it the work goes on, but the phone may sleep in between.
    }
  }

  /// Calls [changed] each time the phone moves to another network.
  static void onNetworkChanged(void Function() changed) =>
      channel.setMethodCallHandler((call) async {
        if (call.method == 'networkChanged') changed();
      });
}

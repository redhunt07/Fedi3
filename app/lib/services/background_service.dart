/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter/services.dart';

import '../l10n/l10n_ext.dart';
import 'notification_service.dart';

/// Android foreground service that keeps the app process alive while the UI is
/// in the background. It waits for news from the relay and starts the
/// local core only when there is something to deliver, so notifications keep
/// arriving without a push provider and without an idle core or P2P swarm.
class BackgroundService {
  BackgroundService._();

  static const MethodChannel _channel =
      MethodChannel('org.fedi3.client/keepalive');

  static bool get supported => Platform.isAndroid;

  static Future<bool> isEnabled() async {
    if (!supported) return false;
    try {
      return await _channel.invokeMethod<bool>('isEnabled') ?? false;
    } catch (_) {
      return false;
    }
  }

  static Future<bool> setEnabled(bool enabled, {String? statusText}) async {
    if (!supported) return false;
    try {
      return await _channel.invokeMethod<bool>('setEnabled', {
            'enabled': enabled,
            'text': statusText,
          }) ??
          enabled;
    } catch (_) {
      return enabled;
    }
  }

  /// Stops the running service without turning it off. Its engine read the
  /// account when it started, so after an account switch it must not go on:
  /// Android starts a new one, for the open account, when the app is hidden.
  static Future<void> stopForAccountSwitch() async {
    if (!supported) return;
    try {
      await _channel.invokeMethod<void>('stopNow');
    } catch (_) {
      // An app older than its interface has no such method; the service then
      // stops by itself a moment after the app came to the foreground.
    }
  }

  /// Every limit, in the order in which it is worth lifting them.
  static const allLimits = [
    'notifications',
    'service',
    'battery',
    'fullScreen'
  ];

  /// What keeps calls and messages from the user while the app is closed:
  /// without `notifications` and `service` none arrives, `battery` delays them
  /// and `fullScreen` keeps an incoming call from turning the screen on.
  static Future<Set<String>> limits() async {
    if (!supported) return const {};
    try {
      return {
        ...?await _channel.invokeListMethod<String>('limits'),
        if (!await isEnabled()) 'service',
      };
    } catch (_) {
      return const {};
    }
  }

  /// Lifts [limit]. False when it opened the page of the system where the user
  /// does it, true when there is nothing left to wait for.
  static Future<bool> liftLimit(String limit) async {
    if (limit == 'service') {
      await setEnabled(true,
          statusText: systemLocalizations().backgroundServiceNotificationBody);
      return true;
    }
    if (limit == 'notifications') {
      // Android asks twice at most, and then refuses without a question.
      final asked = Stopwatch()..start();
      final granted = await NotificationService.requestPermission();
      if (granted || asked.elapsedMilliseconds > 600) return true;
    }
    try {
      await _channel.invokeMethod<void>('liftLimit', limit);
    } catch (_) {
      // The row stays: the user can try again or go there by hand.
      return true;
    }
    return false;
  }

  static Future<bool> isRunning() async {
    if (!supported) return false;
    try {
      return await _channel.invokeMethod<bool>('isRunning') ?? false;
    } catch (_) {
      return false;
    }
  }
}

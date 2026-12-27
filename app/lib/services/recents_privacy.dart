/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';

import 'app_lock.dart';

/// Asks Android not to keep a picture of the app in the list of recent apps
/// while a PIN protects it. Android 13 and later; before that the app covers
/// itself when it leaves the screen, see `AppLockGate`.
class RecentsPrivacy {
  RecentsPrivacy(this._lock, {bool? android})
      : _android = android ?? Platform.isAndroid;

  static const channel = MethodChannel('org.fedi3.client/privacy');

  final AppLock _lock;
  final bool _android;
  bool? _hidden;

  /// Follows the PIN for as long as the app runs.
  void start() {
    if (!_android) return;
    _lock.addListener(_update);
    _update();
  }

  void _update() {
    final hidden = _lock.enabled;
    if (hidden == _hidden) return;
    _hidden = hidden;
    unawaited(channel.invokeMethod<void>(
        'hideInRecents', {'hidden': hidden}).catchError((Object _) {}));
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';

import 'app_activity.dart';

/// Tells whether somebody is using the app, for the automatic away status.
///
/// Touches, mouse movements and keys count as use, and so does a video or audio
/// that is playing.
class UserActivity {
  UserActivity._();

  /// Without any action for this long the user is away.
  static const Duration idleAfter = Duration(minutes: 5);

  static final ValueNotifier<bool> _idle = ValueNotifier(false);
  static ValueListenable<bool> get idle => _idle;

  static final Set<Object> _playing = {};
  static final Stopwatch _sinceInput = Stopwatch()..start();
  static Timer? _check;
  static StreamSubscription<bool>? _foreground;

  /// Starts listening to input, until [unwatch].
  static void watch() {
    if (_check != null) return;
    touch();
    GestureBinding.instance.pointerRouter.addGlobalRoute(_onPointer);
    HardwareKeyboard.instance.addHandler(_onKey);
    _foreground = AppActivity.changes.listen((foreground) {
      if (foreground) touch();
    });
    _check = AppActivity.periodic(
        const Duration(seconds: 10), (_) => check(_sinceInput.elapsed));
  }

  static void unwatch() {
    if (_check == null) return;
    GestureBinding.instance.pointerRouter.removeGlobalRoute(_onPointer);
    HardwareKeyboard.instance.removeHandler(_onKey);
    _foreground?.cancel();
    _foreground = null;
    _check?.cancel();
    _check = null;
  }

  static void _onPointer(PointerEvent event) => touch();

  static bool _onKey(KeyEvent event) {
    touch();
    return false;
  }

  /// The user did something.
  static void touch() {
    _sinceInput.reset();
    _idle.value = false;
  }

  /// [player] started or stopped playing.
  static void setPlaying(Object player, bool playing) {
    final changed = playing ? _playing.add(player) : _playing.remove(player);
    // The time spent watching is not idle time.
    if (changed) touch();
  }

  @visibleForTesting
  static void check(Duration sinceInput) {
    if (_playing.isNotEmpty) {
      touch();
    } else if (sinceInput >= idleAfter) {
      _idle.value = true;
    }
  }

  @visibleForTesting
  static void reset() {
    _playing.clear();
    touch();
  }
}

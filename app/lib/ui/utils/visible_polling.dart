/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../../services/app_activity.dart';

/// Polling that pauses while a screen is not on screen.
///
/// The shell keeps every section mounted (and the timeline keeps every tab
/// alive), and each of them used to poll the core on its own timer even while
/// hidden. Hidden subtrees run with tickers disabled ([TickerMode]), so a
/// screen can tell whether it is visible without extra plumbing: polls are
/// skipped while hidden and one catch-up refresh runs when it is shown again.
mixin VisiblePolling<T extends StatefulWidget> on State<T> {
  bool _onScreen = true;
  bool _missedWhileHidden = false;

  /// Whether the screen is currently visible (tickers enabled).
  bool get isOnScreen => _onScreen;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final visible = TickerMode.valuesOf(context).enabled;
    if (visible == _onScreen) return;
    _onScreen = visible;
    if (visible && _missedWhileHidden) {
      _missedWhileHidden = false;
      // Not during build: the refresh usually calls setState.
      scheduleMicrotask(() {
        if (mounted) onVisibleAgain();
      });
    }
  }

  /// Foreground-only periodic timer whose [callback] runs only while the
  /// screen is visible.
  Timer visiblePeriodic(Duration interval, VoidCallback callback) {
    return AppActivity.periodic(interval, (_) {
      if (!mounted) return;
      if (!_onScreen) {
        _missedWhileHidden = true;
        return;
      }
      callback();
    });
  }

  /// Called once when the screen becomes visible after at least one poll was
  /// skipped while it was hidden.
  void onVisibleAgain() {}
}

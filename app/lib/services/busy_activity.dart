/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

/// Counts the full-screen activities that make the user busy: calls, lives,
/// stories, reels and the story/reel composer.
///
/// While any of them is open the app shows no visual banners (chat, update,
/// announcement); sounds still play and the unread counters still grow, and
/// the published presence switches to busy.
class BusyActivity {
  BusyActivity._();

  static final ValueNotifier<int> _depth = ValueNotifier(0);

  /// Number of busy screens currently open.
  static ValueListenable<int> get depth => _depth;

  static bool get busy => _depth.value > 0;

  static void enter() => _depth.value = _depth.value + 1;

  static void leave() {
    if (_depth.value > 0) _depth.value = _depth.value - 1;
  }

  @visibleForTesting
  static void reset() => _depth.value = 0;
}

/// Marks a screen as busy for as long as it is mounted.
mixin BusyScreen<T extends StatefulWidget> on State<T> {
  @override
  void initState() {
    super.initState();
    BusyActivity.enter();
  }

  @override
  void dispose() {
    BusyActivity.leave();
    super.dispose();
  }
}

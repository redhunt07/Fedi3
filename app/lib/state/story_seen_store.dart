/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';

/// Stories and reels already watched. The core keeps the list, so it survives
/// a restart, and shares it with the account's other devices; this copy
/// answers at once while the tray and the players are drawn.
class StorySeenStore {
  StorySeenStore._();

  static final Set<String> _seen = <String>{};

  /// Watched here, not yet stored by the core.
  static final Set<String> _unsaved = <String>{};

  /// Changes with the account: answers for the previous one are dropped.
  static int _account = 0;
  static final ValueNotifier<int> changes = ValueNotifier<int>(0);

  /// The core accepts this many at a time.
  static const _maxBatch = 200;

  static bool contains(String id) => _seen.contains(id);

  /// Marks [id] as watched and stores it through [api]. What can not be stored
  /// now is stored by the next [load].
  static Future<void> add(String id, {CoreApi? api}) async {
    if (id.isEmpty || !_seen.add(id)) return;
    _unsaved.add(id);
    changes.value++;
    if (api == null) return;
    try {
      await _save(api);
    } catch (_) {
      // Kept in _unsaved.
    }
  }

  /// Adds what was watched before this start and on the other devices.
  static Future<void> load(CoreApi api) async {
    final account = _account;
    final known = await api.fetchStoriesSeen();
    if (account != _account) return;
    final before = _seen.length;
    _seen.addAll(known);
    _unsaved.removeAll(known);
    if (_seen.length != before) changes.value++;
    await _save(api);
  }

  static Future<void> _save(CoreApi api) async {
    final account = _account;
    while (account == _account && _unsaved.isNotEmpty) {
      final batch = _unsaved.take(_maxBatch).toList();
      await api.markStoriesSeen(batch);
      if (account == _account) _unsaved.removeAll(batch);
    }
  }

  /// Another account signs in on this device.
  static void clear() {
    _account++;
    _seen.clear();
    _unsaved.clear();
    changes.value++;
  }
}

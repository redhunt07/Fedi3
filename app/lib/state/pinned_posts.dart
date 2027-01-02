/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';

/// The own posts at the top of the profile of the open account.
class PinnedPosts extends ChangeNotifier {
  PinnedPosts._();

  static final PinnedPosts instance = PinnedPosts._();

  List<String> _ids = const [];
  Future<void>? _loading;

  /// Latest answer wins: an older one must not undo a change made meanwhile.
  int _generation = 0;

  List<String> get ids => _ids;
  bool contains(String id) => _ids.contains(id);

  /// Reads them once; [refresh] reads them again, as another device of the
  /// account can change them.
  Future<void> load(CoreApi api, {bool refresh = false}) {
    if (refresh) _loading = null;
    return _loading ??= _read(api);
  }

  Future<void> _read(CoreApi api) async {
    final generation = ++_generation;
    try {
      final ids = await api.fetchPinnedPosts();
      if (generation == _generation) _set(ids);
    } catch (_) {
      // Asked again at the next post.
      if (generation == _generation) _loading = null;
    }
  }

  /// False when the profile has no room for another post.
  Future<bool> setPinned(CoreApi api, String id, bool pinned) async {
    final generation = ++_generation;
    final ids = await api.setPostPinned(id, pinned);
    if (ids != null && generation == _generation) _set(ids);
    return ids != null;
  }

  void _set(List<String> ids) {
    if (listEquals(ids, _ids)) return;
    _ids = ids;
    notifyListeners();
  }

  void clear() {
    _generation++;
    _loading = null;
    _set(const []);
  }
}

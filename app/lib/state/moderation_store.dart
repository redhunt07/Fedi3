/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';

/// Blocked and muted accounts. The core already leaves them out of what it
/// returns; this copy also hides, at once, what is on the screen when the
/// choice is made.
class ModerationStore extends ChangeNotifier {
  ModerationStore._();

  static final ModerationStore instance = ModerationStore._();

  List<String> _blocked = const [];
  List<String> _muted = const [];
  List<String> _domains = const [];

  List<String> get blocked => _blocked;
  List<String> get muted => _muted;
  List<String> get domains => _domains;

  static String normalize(String actor) =>
      actor.trim().replaceFirst(RegExp(r'/+$'), '');

  bool isBlocked(String actor) => _blocked.contains(normalize(actor));
  bool isMuted(String actor) => _muted.contains(normalize(actor));
  bool hides(String actor) => isBlocked(actor) || isMuted(actor);

  Future<void> load(CoreApi api) async {
    final blocks = await api.fetchBlocks();
    final muted = await api.fetchMutes();
    _blocked = [for (final a in blocks.actors) normalize(a)];
    _domains = blocks.domains;
    _muted = [for (final a in muted) normalize(a)];
    notifyListeners();
  }

  Future<void> setBlocked(CoreApi api, String actor, bool blocked) async {
    final id = normalize(actor);
    await api.setBlocked(id, blocked);
    _blocked = _with(_blocked, id, blocked);
    notifyListeners();
  }

  Future<void> setMuted(CoreApi api, String actor, bool muted) async {
    final id = normalize(actor);
    await api.setMuted(id, muted);
    _muted = _with(_muted, id, muted);
    notifyListeners();
  }

  Future<void> setDomainBlocked(
      CoreApi api, String domain, bool blocked) async {
    await api.setDomainBlocked(domain, blocked);
    // The core cleans what was typed (a pasted address, a handle).
    _domains = (await api.fetchBlocks()).domains;
    notifyListeners();
  }

  /// Another account signs in on this device.
  void clear() {
    _blocked = _muted = _domains = const [];
    notifyListeners();
  }

  static List<String> _with(List<String> list, String id, bool present) => [
        if (present) id,
        for (final a in list)
          if (a != id) a,
      ];
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';

/// Who is writing in which chat, as far as the notices of the others tell.
///
/// Nobody says when they stop: a notice counts for [shown], and whoever goes on
/// writing sends the next one after [repeat].
class ChatTyping extends ChangeNotifier {
  static const Duration repeat = Duration(seconds: 4);
  static const Duration shown = Duration(seconds: 7);

  /// A notice sent just before a message can arrive just after it.
  static const Duration afterMessage = Duration(milliseconds: 1500);

  final Map<String, Map<String, Timer>> _writing = {};
  final Map<String, Timer> _justWrote = {};

  /// The actors that write in [threadId], in the order they started.
  List<String> of(String threadId) =>
      _writing[threadId]?.keys.toList(growable: false) ?? const [];

  void mark(String threadId, String actor) {
    if (_justWrote.containsKey(threadId)) return;
    final chat = _writing.putIfAbsent(threadId, () => {});
    final before = chat[actor];
    before?.cancel();
    chat[actor] = Timer(shown, () {
      chat.remove(actor);
      if (chat.isEmpty) _writing.remove(threadId);
      notifyListeners();
    });
    if (before == null) notifyListeners();
  }

  /// A message came: what was being written is there. Who else still writes says
  /// so again soon.
  void messageCame(String threadId) {
    _justWrote[threadId]?.cancel();
    _justWrote[threadId] =
        Timer(afterMessage, () => _justWrote.remove(threadId));
    final chat = _writing.remove(threadId);
    if (chat == null) return;
    for (final timer in chat.values) {
      timer.cancel();
    }
    notifyListeners();
  }

  /// Takes an event of the chat stream; true when it was about writing.
  bool handle(String? threadId, String? type) {
    if (threadId == null || type == null) return false;
    if (type == 'message') messageCame(threadId);
    if (!type.startsWith(_prefix)) return false;
    final actor = type.substring(_prefix.length).trim();
    if (actor.isNotEmpty) mark(threadId, actor);
    return true;
  }

  static const _prefix = 'typing:';

  @override
  void dispose() {
    for (final timer in [
      ..._justWrote.values,
      for (final chat in _writing.values) ...chat.values,
    ]) {
      timer.cancel();
    }
    super.dispose();
  }
}

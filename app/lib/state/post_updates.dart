/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/note_models.dart';

/// What the server of a post said of it after the post was put on screen.
class PostUpdate {
  const PostUpdate({
    this.reactions = const [],
    this.replies = 0,
    this.answered,
    this.quoted,
  });

  /// As in `fedi3ReactionCounts`.
  final List<dynamic> reactions;
  final int replies;

  /// The posts it answers and quotes, when they had never reached this device.
  final Map<String, dynamic>? answered;
  final Map<String, dynamic>? quoted;
}

/// News about posts already on screen: the same post can be on several pages,
/// and all of them show the same numbers.
class PostUpdates {
  PostUpdates._();

  static const _remembered = 2000;
  static const _page = 100;

  static final _updates = <String, PostUpdate>{};
  static final _changes = ValueNotifier<int>(0);
  static Listenable get changes => _changes;

  static PostUpdate? of(String id) => _updates[id];

  /// The post that was just answered from this device.
  static Stream<String> get answeredHere => _answered.stream;
  static final _answered = StreamController<String>.broadcast(sync: true);

  /// The post whose reactions of this account just changed.
  static Stream<String> get reactedHere => _reacted.stream;
  static final _reacted = StreamController<String>.broadcast(sync: true);

  static void reacted(String id) => _reacted.add(id);

  /// Counts a reply sent from here at once. [item] is the post as the page
  /// received it.
  static void answered(TimelineItem item) {
    final now = _of(item);
    _put(
        item.note.id,
        PostUpdate(
          reactions: now.reactions,
          replies: now.replies + 1,
          answered: now.answered,
          quoted: now.quoted,
        ));
    _changes.value++;
    _answered.add(item.note.id);
  }

  /// Shows a reaction given or taken back here before its server counts it.
  static void setReactions(TimelineItem item, List<dynamic> reactions) {
    final now = _of(item);
    _put(
        item.note.id,
        PostUpdate(
          reactions: reactions,
          replies: now.replies,
          answered: now.answered,
          quoted: now.quoted,
        ));
    _changes.value++;
  }

  /// A page just read [items] from the core: their numbers are the newest.
  static void seen(Iterable<TimelineItem> items) {
    var changed = false;
    for (final item in items) {
      final old = _updates[item.note.id];
      if (old == null) continue;
      changed = true;
      _put(
          item.note.id,
          PostUpdate(
            reactions: item.reactionCounts,
            replies: item.note.replyCount,
            answered: old.answered,
            quoted: old.quoted,
          ));
    }
    if (changed) _changes.value++;
  }

  static PostUpdate _of(TimelineItem item) =>
      _updates[item.note.id] ??
      PostUpdate(reactions: item.reactionCounts, replies: item.note.replyCount);

  /// The posts heard of last are the last to be forgotten.
  static void _put(String id, PostUpdate update) {
    _updates.remove(id);
    _updates[id] = update;
    if (_updates.length > _remembered) _updates.remove(_updates.keys.first);
  }

  /// Asks for the posts of a page of a timeline, all together: which of them the
  /// reader looks at stays on this device.
  static Future<void> refresh(
      CoreApi api, Iterable<Map<String, dynamic>> activities) async {
    final ids = {
      for (final activity in activities)
        if (TimelineItem.tryFromActivity(activity)?.note.id case final id?) id,
    }.where((id) => id.isNotEmpty).toList();
    for (var i = 0; i < ids.length; i += _page) {
      final Map<String, dynamic> items;
      try {
        items = await api
            .refreshPosts(ids.sublist(i, math.min(i + _page, ids.length)));
      } on CoreApiException catch (e) {
        // The posts stay as they are: the next page asks again.
        debugPrint('Numbers of the posts not read: $e');
        return;
      }
      if (items.isEmpty) continue;
      for (final MapEntry(:key, :value) in items.entries) {
        if (value is! Map) continue;
        final old = _updates[key];
        Map<String, dynamic>? post(String field) =>
            switch (value[field]) { final Map post => post.cast(), _ => null };
        _put(
            key,
            PostUpdate(
              reactions: switch (value['reactions']) {
                final List list => list,
                _ => const [],
              },
              replies: switch (value['replies']) { final int n => n, _ => 0 },
              answered: post('answered') ?? old?.answered,
              quoted: post('quoted') ?? old?.quoted,
            ));
      }
      _changes.value++;
    }
  }

  /// Another account opens on this device.
  static void clear() => _updates.clear();
}

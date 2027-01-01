/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

import '../core/core_api.dart';
import '../state/post_updates.dart';
import 'note_models.dart';

/// A reply that exists, but whose server does not give it to this device.
class MissingReply {
  const MissingReply({
    required this.id,
    required this.page,
    required this.author,
  });

  final String id;

  /// Its page for a browser.
  final String page;

  /// `@user@host`.
  final String author;
}

/// How the line of a post comes from the one above it.
enum ThreadLink {
  /// It starts here.
  none,

  /// It goes on straight down: one post answers the other, and nobody else does.
  straight,

  /// It turns towards the post: one of several answers.
  branch,
}

/// A place in the drawn conversation: a post, or one that is missing.
class ThreadEntry {
  const ThreadEntry({
    required this.id,
    this.item,
    this.missing,
    this.level = 0,
    this.link = ThreadLink.none,
    this.through = const [],
    this.below = false,
    this.hidden = 0,
    this.replies = 0,
    this.named = false,
  });

  final String id;
  final TimelineItem? item;
  final MissingReply? missing;

  /// Steps from the left.
  final int level;
  final ThreadLink link;

  /// Levels whose line passes beside this post, to answers further down.
  final List<int> through;

  /// A line leaves it downwards, to an answer.
  final bool below;

  /// Answers folded under it.
  final int hidden;

  /// Answers directly under it.
  final int replies;

  /// The lines no longer say what it answers: it has to be written.
  final bool named;
}

/// The posts of a conversation known so far, and who answers whom.
class Conversation {
  static const maxPosts = 500;
  static const _parallel = 6;
  static const _pagesPerPost = 4;

  final posts = <String, TimelineItem>{};
  final missing = <String, MissingReply>{};
  final _parents = <String, String>{};
  final _children = <String, List<String>>{};

  /// Posts whose answers are folded.
  final folded = <String>{};

  String? parentOf(String id) => _parents[id] ?? _answered(id);

  String? _answered(String id) {
    final answered = posts[id]?.note.inReplyTo ?? '';
    return answered.isEmpty ? null : answered;
  }

  /// Direct answers to [id], oldest first.
  List<String> repliesTo(String id) => _children[id] ?? const [];

  /// All the answers under [id].
  int countUnder(String id) {
    var count = 0;
    final seen = {id};
    void walk(String id) {
      for (final reply in repliesTo(id)) {
        if (!seen.add(reply)) continue;
        count++;
        walk(reply);
      }
    }

    walk(id);
    return count;
  }

  /// The address of whom [id] answers, or of the post when that is not here.
  String authorAnswered(String id) {
    final answered = parentOf(id) ?? '';
    return posts[answered]?.note.attributedTo ?? answered;
  }

  void put(TimelineItem item) => posts[item.note.id] = item;

  /// [item] is the post that [id] answers. A post can have more than one
  /// address, and [id] may know it by another than its own.
  void putParent(String id, TimelineItem item) {
    put(item);
    _parents[id] = item.note.id;
    _rebuild();
  }

  /// From the first post of the conversation down to the one before [id].
  List<String> ancestorsOf(String id) {
    final out = <String>[];
    var at = parentOf(id);
    while (at != null && posts.containsKey(at) && !out.contains(at)) {
      out.add(at);
      at = parentOf(at);
    }
    return out.reversed.toList();
  }

  /// Takes what the core says of the replies that it could not read.
  void addMissing(Object? list) {
    for (final entry in list is List ? list : const []) {
      if (entry is! Map) continue;
      final id = entry['id'], parent = entry['parent'];
      if (id is! String || parent is! String || posts.containsKey(id)) continue;
      missing[id] = MissingReply(
        id: id,
        page: entry['page'] is String ? entry['page'] as String : id,
        author: entry['author'] is String ? entry['author'] as String : '',
      );
      _parents[id] = parent;
    }
    _rebuild();
  }

  /// Reads the answers under [root] that this device holds, one level at a time
  /// and a few posts at once. [onLevel] shows each level as it arrives; false
  /// stops.
  Future<void> load(
    CoreApi api,
    String root, {
    required bool Function() onLevel,
    int maxLevels = 100,
  }) async {
    final seen = <String>{root};
    var level = [root];
    for (var depth = 0;
        depth < maxLevels && level.isNotEmpty && posts.length < maxPosts;
        depth++) {
      final next = <String>[];
      for (var i = 0; i < level.length; i += _parallel) {
        final some = level.sublist(i, math.min(i + _parallel, level.length));
        final found =
            await Future.wait(some.map((id) => _readReplies(api, id)));
        PostUpdates.seen(found.expand((replies) => replies));
        for (final (at, replies) in found.indexed) {
          for (final reply in replies) {
            final id = reply.note.id;
            if (posts.length >= maxPosts || !seen.add(id)) continue;
            posts[id] = reply;
            missing.remove(id);
            _parents[id] = some[at];
            if (reply.note.replyCount > 0 || _parents.containsValue(id)) {
              next.add(id);
            }
          }
          // Under a post that is missing there can be others that are not.
          for (final MapEntry(key: id, value: parent) in _parents.entries) {
            if (parent == some[at] && missing.containsKey(id) && seen.add(id)) {
              next.add(id);
            }
          }
        }
        _rebuild();
        if (!onLevel()) return;
      }
      level = next;
    }
  }

  static Future<List<TimelineItem>> _readReplies(CoreApi api, String id) async {
    final out = <TimelineItem>[];
    String? cursor;
    for (var page = 0; page < _pagesPerPost; page++) {
      final Map<String, dynamic> answer;
      try {
        answer = await api.fetchNoteReplies(id, limit: 100, cursor: cursor);
      } on CoreApiException {
        if (page == 0 && out.isEmpty) return const [];
        break;
      }
      for (final raw in answer['items'] as List<dynamic>? ?? const []) {
        if (raw is! Map) continue;
        if (TimelineItem.tryFromActivity(raw.cast()) case final reply?) {
          out.add(reply);
        }
      }
      final next = answer['next']?.toString() ?? '';
      if (next.isEmpty || next == cursor) break;
      cursor = next;
    }
    return out;
  }

  void _rebuild() {
    _children.clear();
    for (final id in [...posts.keys, ...missing.keys]) {
      final parent = parentOf(id);
      if (parent != null && parent != id) (_children[parent] ??= []).add(id);
    }
    String at(String id) => posts[id]?.note.published ?? '';
    for (final replies in _children.values) {
      // A missing post has no time: it goes after the others.
      replies.sort((a, b) {
        final ta = at(a), tb = at(b);
        if (ta.isEmpty || tb.isEmpty) {
          return ta.isEmpty == tb.isEmpty ? 0 : (ta.isEmpty ? 1 : -1);
        }
        return ta.compareTo(tb);
      });
    }
  }

  /// The answers under [id] in the order they are read, each with the lines that
  /// tie it to the post it answers.
  ///
  /// Who answers alone stays in the same column, so a dialogue reads straight
  /// down; several answers to the same post branch one step to the right.
  List<ThreadEntry> entriesUnder(String id,
      {required int maxLevel, bool newestFirst = false}) {
    final out = <ThreadEntry>[];
    final seen = {id};
    void walk(String id, int level, ThreadLink link, List<int> through,
        {bool named = false}) {
      if (!seen.add(id)) return;
      final replies =
          repliesTo(id).where((reply) => !seen.contains(reply)).toList();
      final open = !folded.contains(id);
      final alone = replies.length == 1;
      final branches = !alone && level < maxLevel;
      out.add(ThreadEntry(
        id: id,
        item: posts[id],
        missing: missing[id],
        level: level,
        link: link,
        through: through,
        below: open && replies.isNotEmpty && (alone || branches),
        hidden: open ? 0 : countUnder(id),
        replies: replies.length,
        named: named,
      ));
      if (!open) return;
      for (final (i, reply) in replies.indexed) {
        if (alone) {
          walk(reply, level, ThreadLink.straight, through);
        } else if (branches) {
          walk(reply, level + 1, ThreadLink.branch,
              [...through, if (i < replies.length - 1) level]);
        } else {
          walk(reply, level, ThreadLink.none, through, named: true);
        }
      }
    }

    final first = repliesTo(id);
    for (final reply in newestFirst ? first.reversed : first) {
      walk(reply, 0, ThreadLink.none, const []);
    }
    return out;
  }
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';

/// A list of accounts the user made, read in a tab of its own.
@immutable
class ActorList {
  const ActorList({required this.id, required this.title, this.members = 0});

  final String id;
  final String title;
  final int members;

  static ActorList? tryParse(Object? raw) {
    if (raw is! Map) return null;
    final id = raw['id'];
    final title = raw['title'];
    if (id is! String || id.isEmpty || title is! String) return null;
    final members = raw['members'];
    return ActorList(
        id: id, title: title, members: members is int ? members : 0);
  }
}

/// A tab of the Home: the Home itself, a followed hashtag or a list.
@immutable
sealed class FeedTab {
  const FeedTab();

  /// Tells the tabs apart, also after the name of a list changes.
  String get key;
}

class HomeTab extends FeedTab {
  const HomeTab();

  @override
  String get key => 'home';
}

/// The news reader, a tab of the Home where there is no room for a section.
class NewsTab extends FeedTab {
  const NewsTab();

  @override
  String get key => 'news';
}

class TagTab extends FeedTab {
  const TagTab(this.tag);

  final String tag;

  @override
  String get key => 'tag:$tag';
}

class ListTab extends FeedTab {
  const ListTab(this.list);

  final ActorList list;

  @override
  String get key => 'list:${list.id}';
}

/// The hashtag as the core compares it: no `#`, lowercase. `null` for what no
/// post can carry, such as a number alone.
String? normalizeTag(String input) {
  final tag = input.trim().replaceFirst(RegExp(r'^#+'), '').toLowerCase();
  if (tag.isEmpty || tag.length > 100) return null;
  if (!RegExp(r'^[\p{L}\p{N}_]+$', unicode: true).hasMatch(tag)) return null;
  if (!RegExp(r'\p{L}', unicode: true).hasMatch(tag)) return null;
  return tag;
}

/// Followed hashtags and lists of accounts. The core keeps them; this copy
/// draws the tabs of the Home and the buttons that follow a hashtag.
class FollowedFeeds extends ChangeNotifier {
  FollowedFeeds._();

  static final FollowedFeeds instance = FollowedFeeds._();

  List<String> _tags = const [];
  List<ActorList> _lists = const [];

  /// Latest answer wins: an older one must not undo a change made meanwhile.
  int _generation = 0;

  List<String> get tags => _tags;
  List<ActorList> get lists => _lists;
  bool get isEmpty => _tags.isEmpty && _lists.isEmpty;

  /// Home first, then the lists and the hashtags.
  List<FeedTab> get tabs => [
        const HomeTab(),
        for (final list in _lists) ListTab(list),
        for (final tag in _tags) TagTab(tag),
      ];

  bool follows(String tag) => _tags.contains(normalizeTag(tag));

  Future<void> load(CoreApi api) async {
    final generation = ++_generation;
    final feeds = await api.fetchFeeds();
    if (generation != _generation) return;
    final tags = feeds['tags'];
    final lists = feeds['lists'];
    _tags = tags is List ? tags.whereType<String>().toList() : const [];
    _lists = lists is List
        ? lists.map(ActorList.tryParse).nonNulls.toList()
        : const [];
    notifyListeners();
  }

  Future<void> setTagFollowed(CoreApi api, String tag, bool followed) async {
    await api.setTagFollowed(tag, followed);
    await load(api);
  }

  Future<String> createList(CoreApi api, String title) async {
    final id = await api.createList(title);
    await load(api);
    return id;
  }

  Future<void> renameList(CoreApi api, String id, String title) async {
    await api.renameList(id, title);
    await load(api);
  }

  Future<void> deleteList(CoreApi api, String id) async {
    await api.deleteList(id);
    await load(api);
  }

  Future<void> setListMember(
      CoreApi api, String id, String actor, bool member) async {
    await api.setListMember(id, actor, member);
    await load(api);
  }

  /// Another account signs in on this device.
  void clear() {
    _generation++;
    _tags = const [];
    _lists = const [];
    notifyListeners();
  }
}

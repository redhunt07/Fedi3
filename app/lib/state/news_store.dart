/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/news_models.dart';

/// The feeds of the news reader. The core keeps them and shares them with the
/// other devices of the account; this copy draws the lists and the counters.
class NewsStore extends ChangeNotifier {
  NewsStore._();

  static final NewsStore instance = NewsStore._();

  /// The core does not ask a feed again sooner than this.
  static const Duration refreshEvery = Duration(minutes: 15);

  List<NewsFeed> _feeds = const [];
  int _saved = 0;
  bool _refreshing = false;
  bool _loaded = false;
  DateTime? _askedAt;

  /// New feeds the core was already asked to download: one that stays new
  /// anyway waits for the next round.
  final Set<String> _askedNew = {};

  /// Latest answer wins: an older one must not undo a change made meanwhile.
  int _generation = 0;

  /// Bumped when articles or marks may have changed, so open lists reload.
  int _revision = 0;

  /// What the reader shows; shared by the list and by the panel beside it.
  final ValueNotifier<NewsView> view = ValueNotifier(const NewsView());

  /// The article open beside the list, where the window has room for both.
  final ValueNotifier<NewsArticle?> reading = ValueNotifier(null);

  List<NewsFeed> get feeds => _feeds;
  int get saved => _saved;
  bool get refreshing => _refreshing;
  bool get loaded => _loaded;
  int get revision => _revision;
  bool get isEmpty => _feeds.isEmpty;

  Iterable<String> get _newFeeds => _feeds
      .where((f) => f.neverRead && !_askedNew.contains(f.url))
      .map((f) => f.url);

  /// Whether a feed that arrived from another device has no articles here yet.
  bool get hasNewFeeds => _newFeeds.isNotEmpty;

  int get unread => _feeds.fold(0, (total, feed) => total + feed.unread);

  /// The folders in use, by name.
  List<String> get folders => {
        for (final feed in _feeds)
          if (feed.folder.isNotEmpty) feed.folder,
      }.toList()
        ..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));

  NewsFeed? feed(String url) {
    for (final feed in _feeds) {
      if (feed.url == url) return feed;
    }
    return null;
  }

  int unreadIn({String? feedUrl, String? folder}) => _feeds
      .where((f) =>
          (feedUrl == null || f.url == feedUrl) &&
          (folder == null || f.folder == folder))
      .fold(0, (total, f) => total + f.unread);

  Future<void> load(CoreApi api) async {
    final generation = ++_generation;
    final news = await api.fetchNews();
    if (generation != _generation) return;
    final feeds = news['feeds'];
    _feeds = feeds is List
        ? feeds.map(NewsFeed.tryParse).nonNulls.toList()
        : const [];
    _askedNew.removeWhere((url) => feed(url)?.neverRead != true);
    _saved = news['saved'] is num ? (news['saved'] as num).toInt() : 0;
    _refreshing = news['refreshing'] == true;
    _loaded = true;
    // A feed or a folder that went away, here or on another device.
    final shown = view.value;
    if ((shown.feed != null && feed(shown.feed!) == null) ||
        (shown.folder != null && !folders.contains(shown.folder))) {
      view.value = NewsView(filter: shown.filter);
    }
    notifyListeners();
  }

  /// Something changed in the core: feeds, articles or marks.
  Future<void> changed(CoreApi api) async {
    _revision++;
    await load(api);
  }

  /// Downloads the feeds that are due. Without [force] it asks the core at
  /// most once in [refreshEvery], unless there are feeds never downloaded.
  Future<void> refresh(CoreApi api, {bool force = false}) async {
    if (_feeds.isEmpty && _loaded) return;
    final now = DateTime.now();
    final asked = _askedAt;
    final newFeeds = _newFeeds.toList();
    if (!force &&
        newFeeds.isEmpty &&
        asked != null &&
        now.difference(asked) < refreshEvery) {
      return;
    }
    _askedAt = now;
    _refreshing = true;
    notifyListeners();
    try {
      // A download that was already running tells when it ends; ask the core
      // where it is, in case it ended meanwhile.
      if (await api.refreshNews(force: force)) {
        _askedNew.addAll(newFeeds);
      } else {
        await load(api);
      }
    } catch (_) {
      _refreshing = false;
      _askedAt = asked;
      notifyListeners();
      rethrow;
    }
  }

  Future<String> addFeed(CoreApi api, String url, {String folder = ''}) async {
    final added = await api.addNewsFeed(url, folder: folder);
    await changed(api);
    return added;
  }

  Future<void> updateFeed(CoreApi api, String url,
      {String? title, String? folder}) async {
    await api.updateNewsFeed(url, title: title, folder: folder);
    await changed(api);
  }

  Future<void> removeFeed(CoreApi api, String url) async {
    await api.removeNewsFeed(url);
    await changed(api);
  }

  Future<void> renameFolder(CoreApi api, String from, String to) async {
    await api.renameNewsFolder(from, to);
    await changed(api);
  }

  /// Marks an article. The lists that show it update it themselves: only the
  /// counters are read again.
  Future<void> mark(CoreApi api, String id, {bool? read, bool? saved}) async {
    await api.markNewsItem(id, read: read, saved: saved);
    await load(api);
  }

  Future<void> markAllRead(CoreApi api, {String? feed, String? folder}) async {
    await api.markNewsRead(feed: feed, folder: folder);
    await changed(api);
  }

  /// Follows the feeds of a list; the core then downloads them by itself.
  Future<({int added, int skipped})> importOpml(
      CoreApi api, String opml) async {
    final result = await api.importNewsOpml(opml);
    _askedAt = DateTime.now();
    await changed(api);
    _askedNew.addAll(_newFeeds.toList());
    return result;
  }

  /// Another account signs in on this device.
  void clear() {
    _generation++;
    _revision++;
    _feeds = const [];
    _saved = 0;
    _refreshing = false;
    _loaded = false;
    _askedAt = null;
    _askedNew.clear();
    view.value = const NewsView();
    reading.value = null;
    notifyListeners();
  }
}

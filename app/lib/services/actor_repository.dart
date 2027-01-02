/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:collection';
import 'dart:convert';

import 'package:http/http.dart' as http;

import '../model/note_models.dart';
import '../model/profile_style.dart';
import '../core/core_http.dart';
import '../model/core_config.dart';

class ActorProfile {
  ActorProfile({
    required this.id,
    required this.preferredUsername,
    required this.name,
    required this.summary,
    required this.iconUrl,
    required this.imageUrl,
    required this.inbox,
    required this.outbox,
    required this.followers,
    required this.following,
    required this.url,
    required this.fields,
    required this.fedi3PeerId,
    this.backgroundUrl = '',
    this.style = const ProfileStyle(),
    this.pinned = const [],
    this.featured = '',
    this.emojis = const {},
  });

  final String id;
  final String preferredUsername;
  final String name;
  final String summary;
  final String iconUrl;
  final String imageUrl;
  final String inbox;
  final String outbox;
  final String followers;
  final String following;
  final String url;
  final List<ProfileFieldKV> fields;
  final String fedi3PeerId;

  /// Picture behind the page, also from the servers that have one (Sharkey,
  /// Akkoma).
  final String backgroundUrl;

  /// Only the accounts of Fedi3 have one.
  final ProfileStyle style;

  /// Posts at the top of the page: their addresses, or the collection that has
  /// them on the other servers.
  final List<String> pinned;
  final String featured;

  /// The custom emoji of the name and the bio: `:shortcode:` to image URL.
  final Map<String, String> emojis;

  /// More than any server shows.
  static const maxPinned = 10;

  String get displayName => name.isNotEmpty ? name : preferredUsername;
  bool get isFedi3 => fedi3PeerId.isNotEmpty;

  String get statusKey => id;

  /// `name@server`, as it is written in a post after the `@`.
  String get handle {
    final host = Uri.tryParse(id)?.host ?? '';
    return host.isEmpty ? preferredUsername : '$preferredUsername@$host';
  }

  String get _searchText => '$preferredUsername\n$name\n$handle'.toLowerCase();

  static List<String> _words(String typed) => [
        for (final word in typed.toLowerCase().split(RegExp(r'\s+')))
          if (word.replaceFirst(RegExp(r'^@+'), '') case final w
              when w.isNotEmpty)
            w,
      ];

  /// Whether the name or the address holds every word of [typed]: a name, or a
  /// piece of `@name@server`.
  bool matches(String typed) => _words(typed).every(_searchText.contains);

  /// As [matches], at the beginning of a word.
  bool beginsWith(String typed) {
    final text = _searchText;
    return _words(typed).every((word) =>
        RegExp('(^|[^\\p{L}\\p{N}])${RegExp.escape(word)}', unicode: true)
            .hasMatch(text));
  }

  static ActorProfile? tryParse(Map<String, dynamic> json) {
    if ((json['type'] as String?) == null) return null;
    final id = _text(json['id']);
    if (id.isEmpty) return null;

    final endpoints = json['endpoints'];
    var fedi3PeerId = endpoints is Map ? _text(endpoints['fedi3PeerId']) : '';
    if (fedi3PeerId.isEmpty) fedi3PeerId = _text(json['fedi3PeerId']);

    final fields = <ProfileFieldKV>[];
    for (final v in _list(json['attachment'])) {
      if (v is! Map) continue;
      final name = _text(v['name']);
      final value = _text(v['value']);
      if (name.isEmpty || value.isEmpty) continue;
      fields.add(ProfileFieldKV(name: name, value: value));
    }

    final own = json['fedi3Profile'];
    final pinned = own is Map ? own['pinned'] : null;
    return ActorProfile(
      id: id,
      preferredUsername: _text(json['preferredUsername']),
      name: _text(json['name']),
      summary: _text(json['summary']),
      iconUrl: _address(json['icon']),
      imageUrl: _address(json['image']),
      backgroundUrl: _address(json['backgroundUrl']),
      style: ProfileStyle.parse(own is Map ? own['style'] : null),
      pinned: [
        for (final id in _list(pinned).take(maxPinned))
          if (_text(id) case final address when address.isNotEmpty) address,
      ],
      featured: _address(json['featured']),
      inbox: _address(json['inbox']),
      outbox: _address(json['outbox']),
      followers: _address(json['followers']),
      following: _address(json['following']),
      url: _address(json['url']),
      fields: fields,
      fedi3PeerId: fedi3PeerId,
      emojis: {
        for (final e in NoteEmoji.parseList(json['tag']))
          ':${e.name.replaceAll(':', '')}:': e.iconUrl,
      },
    );
  }
}

// Every server writes a profile its own way: an address can be a string, an
// object or a list of them, and a list of one element the element alone.
String _text(Object? value) => value is String ? value.trim() : '';

List<Object?> _list(Object? value) => switch (value) {
      null => const [],
      List() => value,
      _ => [value],
    };

/// The first address in [value]. An image has it in `url`, a link in `href` and
/// a collection in `id`.
String _address(Object? value) {
  for (final v in _list(value)) {
    final found = v is Map
        ? [v['url'], v['href'], v['id']]
            .map(_address)
            .firstWhere((a) => a.isNotEmpty, orElse: () => '')
        : _text(v);
    if (found.isNotEmpty) return found;
  }
  return '';
}

class OutboxPage {
  const OutboxPage({required this.items, required this.next});

  final List<Map<String, dynamic>> items;
  final String? next;
}

class ActorRepository {
  ActorRepository._();

  static final ActorRepository instance = ActorRepository._();

  http.Client get _client => CoreHttp.client;

  final LinkedHashMap<String, ActorProfile> _cache = LinkedHashMap();
  final LinkedHashMap<String, Future<ActorProfile?>> _inflight =
      LinkedHashMap();

  int maxCacheEntries = 512;

  /// The local core, which can sign a request as this account.
  CoreConfig? Function()? core;

  Map<String, String> get _acceptHeaders => const {
        'Accept':
            'application/activity+json, application/ld+json; profile="https://www.w3.org/ns/activitystreams", application/json',
      };

  Future<ActorProfile?> getActor(String actorUrl) async {
    final url = actorUrl.trim();
    if (url.isEmpty) return null;

    final cached = _cache[url];
    if (cached != null) {
      _cache.remove(url);
      _cache[url] = cached;
      return cached;
    }

    final existing = _inflight[url];
    if (existing != null) return existing;

    final fut = _fetchActor(url);
    _inflight[url] = fut;
    try {
      final profile = await fut;
      if (profile != null) _remember(url, profile);
      return profile;
    } finally {
      _inflight.remove(url);
    }
  }

  Future<ActorProfile?> refreshActor(String actorUrl) async {
    final url = actorUrl.trim();
    if (url.isEmpty) return null;
    final profile = await _fetchActor(url);
    if (profile != null) {
      _remember(url, profile);
    }
    return profile;
  }

  Future<ActorProfile?> _fetchActor(String url) async {
    try {
      final json = await _fetchJson(url);
      return json == null ? null : ActorProfile.tryParse(json);
    } catch (_) {
      // Actor lookups decorate already available content. An offline server or
      // an HTML error page must not raise an unhandled UI exception.
      return null;
    }
  }

  /// Fetches one outbox page and returns the next page URL when present.
  /// Pass [pageUrl] to fetch a subsequent page.
  Future<OutboxPage> fetchOutboxPage(String outboxUrl,
      {int limit = 20, String? pageUrl, CoreConfig? config}) async {
    Map<String, dynamic>? page;
    if (pageUrl != null && pageUrl.trim().isNotEmpty) {
      page = await _fetchJson(_localCollectionUrl(pageUrl.trim(), config));
    } else {
      final first = await _fetchJson(_localCollectionUrl(outboxUrl, config));
      if (first == null) return const OutboxPage(items: [], next: null);
      page = first;
      final firstLink = first['first'];
      if (first['orderedItems'] is List || first['items'] is List) {
        page = first;
      } else if (firstLink is String && firstLink.trim().isNotEmpty) {
        page = await _fetchJson(_localCollectionUrl(firstLink.trim(), config));
      } else if (firstLink is Map &&
          (firstLink['orderedItems'] is List || firstLink['items'] is List)) {
        page = firstLink.cast<String, dynamic>();
      } else if (firstLink is Map) {
        final href = (firstLink['id'] as String?)?.trim() ??
            (firstLink['href'] as String?)?.trim() ??
            '';
        if (href.isNotEmpty) {
          page = await _fetchJson(_localCollectionUrl(href, config));
        }
      }
    }

    final items = _list(page?['orderedItems'] ?? page?['items']);
    final out = <Map<String, dynamic>>[];
    for (final it in items) {
      if (it is Map) {
        var item = it.cast<String, dynamic>();
        final inner = item['object'];
        // Hubzilla: the activity is what was added to a conversation.
        if (item['type'] == 'Add' && inner is Map && inner['object'] != null) {
          item = inner.cast<String, dynamic>();
        }
        // Some servers expose bare objects rather than Create activities.
        if (isPostType(item['type'])) {
          out.add({
            'id': item['id'],
            'type': 'Create',
            'actor': postAuthor(item['attributedTo']),
            'published': item['published'],
            'object': item,
          });
        } else {
          out.add({
            ...item,
            // Friendica puts the whole profile there.
            if (item['actor'] is Map) 'actor': postAuthor(item['actor']),
          });
        }
      }
    }
    // PeerTube and Hackers' Pub give only the address of each post.
    await Future.wait(out
        .where((a) => a['type'] == 'Create' && a['object'] is String)
        .take(limit)
        .map((activity) async {
      try {
        activity['object'] = await _fetchJson(activity['object'] as String) ??
            activity['object'];
      } catch (_) {
        // One post that cannot be read does not hide the others.
      }
    }));

    String? next;
    final nextRaw = page?['next'];
    if (nextRaw is String && nextRaw.trim().isNotEmpty) {
      next = nextRaw.trim();
    } else if (nextRaw is Map) {
      final href = (nextRaw['id'] as String?)?.trim() ??
          (nextRaw['href'] as String?)?.trim();
      if (href != null && href.isNotEmpty) next = href;
    }
    return OutboxPage(items: out, next: next);
  }

  /// The posts that [profile] keeps at the top of its page, as activities.
  /// [known] gives the posts that this device already has.
  Future<List<Map<String, dynamic>>> fetchPinned(ActorProfile profile,
      {List<String>? ids,
      required Future<Map<String, dynamic>?> Function(String id) known}) async {
    List<Object?> items = ids ?? profile.pinned;
    if (items.isEmpty && ids == null && !profile.isFedi3) {
      if (profile.featured.isEmpty) return const [];
      var page = await _fetchJson(profile.featured);
      if (page?['first'] case final first?
          when page?['orderedItems'] == null && page?['items'] == null) {
        page = first is Map
            ? first.cast<String, dynamic>()
            : await _fetchJson(_address(first));
      }
      items = _list(page?['orderedItems'] ?? page?['items']);
    }
    final posts =
        await Future.wait(items.take(ActorProfile.maxPinned).map((item) async {
      if (item is Map) return item.cast<String, dynamic>();
      final id = _text(item);
      if (id.isEmpty) return null;
      try {
        final post = await known(id);
        if (post != null) return post;
      } catch (_) {
        // Its server may have it.
      }
      try {
        return await _fetchJson(id);
      } catch (_) {
        return null; // One that cannot be read does not hide the others.
      }
    }));
    return [
      for (final post in posts)
        // A server can pin only what its account wrote.
        if (post != null &&
            isPostType(post['type']) &&
            postAuthor(post['attributedTo']) == profile.id)
          {
            'id': post['id'],
            'type': 'Create',
            'actor': profile.id,
            'published': post['published'],
            'object': post,
          },
    ];
  }

  /// Best-effort local user search over the in-memory actor cache. The core
  /// search index only contains activity objects, so actors seen by the client
  /// (profiles, follow lists, threads) are matched here instead.
  List<ActorProfile> searchCached(String query, {int limit = 20}) {
    if (query.replaceAll('@', '').trim().isEmpty) return const [];
    final out = <ActorProfile>[];
    // The last ones seen are at the end.
    for (final p in _cache.values.toList().reversed) {
      if (!p.matches(query)) continue;
      out.add(p);
      if (out.length >= limit) break;
    }
    return out;
  }

  /// Reads the actor URLs of a followers/following collection (first page).
  /// Reads the actors of a followers/following collection, page after page.
  ///
  /// Servers split these collections in small pages (the Fedi3 core sends 20
  /// per page, Mastodon about a dozen), so the `next` links are followed until
  /// the collection ends, [limit] actors are read or [maxPages] pages are
  /// fetched. A page that fails keeps what was read so far.
  Future<List<String>> fetchCollectionItems(String collectionUrl,
      {int limit = 500, int maxPages = 50, CoreConfig? config}) async {
    final first = await _fetchJson(_localCollectionUrl(collectionUrl, config));
    if (first == null) return const [];

    Map<String, dynamic>? page;
    final firstLink = first['first'];
    if (first['items'] is List || first['orderedItems'] is List) {
      page = first;
    } else if (firstLink is Map &&
        (firstLink['items'] is List || firstLink['orderedItems'] is List)) {
      page = firstLink.cast<String, dynamic>();
    } else {
      final href = _pageLink(firstLink, collectionUrl);
      if (href != null) {
        page = await _fetchJson(_localCollectionUrl(href, config));
      }
    }

    final out = <String>[];
    final seen = <String>{};
    final visited = <String>{};
    var pages = 0;
    while (page != null) {
      pages++;
      for (final it in _list(page['orderedItems'] ?? page['items'])) {
        String id = '';
        if (it is String) {
          id = it.trim();
        } else if (it is Map) {
          final v = it['id'] ?? it['actor'] ?? it['href'];
          if (v is String) id = v.trim();
        }
        if (id.isEmpty || !seen.add(id)) continue;
        out.add(id);
        if (out.length >= limit) return out;
      }
      if (pages >= maxPages) break;
      final next = _pageLink(page['next'], collectionUrl);
      // A server that links a page back to itself must not loop forever.
      if (next == null || !visited.add(next)) break;
      try {
        page = await _fetchJson(_localCollectionUrl(next, config));
      } catch (_) {
        break;
      }
    }
    return out;
  }

  /// The address of a `first`/`next` page link, which may be a string or an
  /// object, absolute or relative to the collection.
  String? _pageLink(Object? link, String collectionUrl) {
    String href = '';
    if (link is String) {
      href = link.trim();
    } else if (link is Map) {
      final v = link['id'] ?? link['href'];
      if (v is String) href = v.trim();
    }
    if (href.isEmpty) return null;
    final base = Uri.tryParse(collectionUrl);
    if (base == null) return href;
    try {
      return base.resolve(href).toString();
    } catch (_) {
      return null;
    }
  }

  /// Whether [url] is one of this account's own collections, read from the
  /// local core instead of the network.
  bool isOwnCollection(String url, CoreConfig? config) =>
      _localCollectionUrl(url, config) != url;

  Future<int?> fetchCollectionCount(String collectionUrl,
      {CoreConfig? config}) async {
    final data = await _fetchJson(_localCollectionUrl(collectionUrl, config));
    if (data == null) return null;
    final total = data['totalItems'];
    if (total is int) return total;
    if (total is num) return total.toInt();
    return null;
  }

  // Own collections live in the local core database. Avoid a round trip
  // through the public relay tunnel just to read our own state.
  String _localCollectionUrl(String url, CoreConfig? config) {
    if (config == null) return url;
    final public = Uri.tryParse(config.publicBaseUrl);
    final uri = Uri.tryParse(url);
    if (public == null ||
        uri == null ||
        !const ['http', 'https'].contains(public.scheme) ||
        !const ['http', 'https'].contains(uri.scheme) ||
        public.host.isEmpty ||
        uri.host.isEmpty ||
        uri.origin != public.origin) {
      return url;
    }
    final basePath = public.path.replaceFirst(RegExp(r'/$'), '');
    final actor = '$basePath/users/${Uri.encodeComponent(config.username)}';
    if (uri.path != '$actor/followers' &&
        uri.path != '$actor/following' &&
        uri.path != '$actor/outbox') {
      return url;
    }
    return config.localBaseUri
        .replace(path: uri.path.substring(basePath.length), query: uri.query)
        .toString();
  }

  Future<Map<String, dynamic>?> _fetchJson(String url) async {
    final uri = Uri.tryParse(url);
    if (uri == null || uri.host.isEmpty) return null;
    var resp = await _client
        .get(uri, headers: _acceptHeaders)
        .timeout(CoreHttp.totalTimeout);
    if (const [401, 403, 404].contains(resp.statusCode)) {
      resp = await _fetchSigned(uri) ?? resp;
    }
    if (resp.statusCode < 200 || resp.statusCode >= 300) return null;
    // ActivityPub is always UTF-8, also when the header does not say it.
    final json = jsonDecode(utf8.decode(resp.bodyBytes, allowMalformed: true));
    if (json is! Map) return null;
    return json.cast<String, dynamic>();
  }

  /// Asks the core to read [uri]. Many servers (mastodon.social, GoToSocial,
  /// Threads) show profiles and posts only to requests signed by an account.
  Future<http.Response?> _fetchSigned(Uri uri) async {
    final config = core?.call();
    if (config == null ||
        uri.host == config.localBaseUri.host ||
        uri.host == Uri.tryParse(config.publicBaseUrl)?.host) {
      return null;
    }
    try {
      return await _client.get(
        config.localBaseUri.replace(
            path: '/_fedi3/ap/fetch', queryParameters: {'url': '$uri'}),
        headers: {'X-Fedi3-Internal': config.internalToken.trim()},
      ).timeout(CoreHttp.totalTimeout);
    } catch (_) {
      return null; // The core is not running.
    }
  }

  void _remember(String url, ActorProfile profile) {
    _cache[url] = profile;
    while (_cache.length > maxCacheEntries) {
      _cache.remove(_cache.keys.first);
    }
  }
}

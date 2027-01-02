/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:http/http.dart' as http;
import 'package:mime/mime.dart';

import '../model/live_layout.dart';
import '../model/chat_models.dart';
import '../model/contact_key.dart';
import '../model/core_config.dart';
import '../model/follow_request.dart';
import '../model/interaction.dart';
import '../model/poll.dart';
import '../model/scheduled_post.dart';
import '../model/private_post.dart';
import '../model/post_views.dart';
import 'core_http.dart';

/// Classification of every failure the app can get from the core or the relay.
///
/// AN-01..10: the UI must be able to tell a timeout from an auth problem and a
/// server error, and decide whether a retry makes sense.
enum CoreApiErrorKind {
  timeout,
  network,
  unauthorized,
  forbidden,
  notFound,
  badRequest,
  server,
  decode,
  invalidConfig,
}

/// A post asked to its server, or why there is none to show.
class PostLookup {
  const PostLookup(Map<String, dynamic> this.object) : hidden = false;

  /// Deleted, or not for this account: asking again does not help.
  const PostLookup.hidden()
      : object = null,
        hidden = true;

  /// The server does not answer now.
  const PostLookup.silent()
      : object = null,
        hidden = false;

  final Map<String, dynamic>? object;
  final bool hidden;
}

class CoreApiException implements Exception {
  CoreApiException(
    this.kind,
    this.message, {
    this.statusCode,
    this.retryable = false,
    this.cause,
  });

  final CoreApiErrorKind kind;
  final String message;
  final int? statusCode;
  final bool retryable;
  final Object? cause;

  /// The author of a post did not let this account reply to it or quote it.
  bool get isInteractionRefused =>
      kind == CoreApiErrorKind.forbidden &&
      message.contains('interaction_refused');

  bool get isAuth =>
      kind == CoreApiErrorKind.unauthorized ||
      kind == CoreApiErrorKind.forbidden;

  factory CoreApiException.invalidConfig(String message, {Object? cause}) =>
      CoreApiException(CoreApiErrorKind.invalidConfig, message, cause: cause);

  @override
  String toString() {
    final causeText = cause == null ? '' : ' ($cause)';
    return 'CoreApiException(${kind.name}'
        '${statusCode == null ? '' : ', status=$statusCode'}): $message$causeText';
  }
}

class CoreApi {
  CoreApi({
    required this.config,
    http.Client? client,
    Duration? totalTimeout,
  })  : _client = client,
        _totalTimeout = totalTimeout ?? CoreHttp.totalTimeout;

  final CoreConfig config;
  final http.Client? _client;
  final Duration _totalTimeout;

  http.Client get _http => _client ?? CoreHttp.client;

  Map<String, String> get _internalHeaders => {
        if (config.internalToken.trim().isNotEmpty)
          'X-Fedi3-Internal': config.internalToken.trim(),
      };

  Map<String, String> get _jsonHeaders => {
        ..._internalHeaders,
        'Content-Type': 'application/json',
      };

  Map<String, String> get _activityHeaders => {
        ..._internalHeaders,
        'Content-Type': 'application/activity+json',
        'Accept': 'application/activity+json',
      };

  Map<String, String> get _bearerHeaders => {
        if (config.relayToken.trim().isNotEmpty)
          'Authorization': 'Bearer ${config.relayToken.trim()}',
      };

  // ---------------------------------------------------------------------------
  // URL construction (M-33: never let Uri.parse throw an unhandled
  // FormatException on an empty or malformed configuration).
  // ---------------------------------------------------------------------------

  Uri get _localBaseUri {
    final bind = config.bind.trim();
    if (bind.isEmpty) {
      throw CoreApiException.invalidConfig('core bind address is empty');
    }
    try {
      return Uri.parse('http://$bind');
    } on FormatException catch (e) {
      throw CoreApiException.invalidConfig('invalid core bind address: $bind',
          cause: e);
    }
  }

  Uri get _relayBaseUri {
    final raw = config.publicBaseUrl.trim();
    if (raw.isEmpty) {
      throw CoreApiException.invalidConfig('publicBaseUrl is empty');
    }
    Uri parsed;
    try {
      parsed = Uri.parse(raw);
    } on FormatException catch (e) {
      throw CoreApiException.invalidConfig('invalid publicBaseUrl: $raw',
          cause: e);
    }
    if (parsed.host.isEmpty ||
        (parsed.scheme != 'http' && parsed.scheme != 'https')) {
      throw CoreApiException.invalidConfig(
          'publicBaseUrl must be an absolute http(s) URL: $raw');
    }
    return parsed;
  }

  bool get _bindLooksLocal {
    try {
      final host = _localBaseUri.host.toLowerCase();
      return host == '127.0.0.1' ||
          host == 'localhost' ||
          host == '0.0.0.0' ||
          host == '::1';
    } on CoreApiException {
      return true;
    }
  }

  Uri _baseLocalOrRelay() => _bindLooksLocal ? _localBaseUri : _relayBaseUri;

  Uri _internal(String path, [Map<String, String>? query]) {
    return _localBaseUri.replace(path: path, queryParameters: query);
  }

  Uri _localOrRelay(String path, [Map<String, String>? query]) {
    return _baseLocalOrRelay().replace(path: path, queryParameters: query);
  }

  Uri _relay(String path, [Map<String, String>? query]) {
    return _relayBaseUri.replace(path: path, queryParameters: query);
  }

  String get _publicBase =>
      config.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');

  String get _me =>
      '$_publicBase/users/${Uri.encodeComponent(config.username.trim())}';

  // ---------------------------------------------------------------------------
  // Single request helper (D1/H-50/AN-01..10).
  // ---------------------------------------------------------------------------

  Future<http.Response> _request({
    required String method,
    required Uri uri,
    Map<String, String>? headers,
    Object? body,
    Set<int> okStatus = const {200},
    bool anySuccess = false,
    Duration? timeout,
  }) async {
    final limit = timeout ?? _totalTimeout;
    final request = http.Request(method, uri);
    if (headers != null) request.headers.addAll(headers);
    if (body != null) {
      if (body is String) {
        request.body = body;
      } else if (body is List<int>) {
        request.bodyBytes = body;
      } else if (body is Uint8List) {
        request.bodyBytes = body;
      } else {
        request.body = jsonEncode(body);
      }
    }

    http.Response resp;
    try {
      final streamed = await _http.send(request).timeout(limit);
      resp = await http.Response.fromStream(streamed).timeout(limit);
    } on CoreApiException {
      rethrow;
    } on TimeoutException catch (e) {
      throw CoreApiException(
        CoreApiErrorKind.timeout,
        '$method $uri timed out after ${limit.inSeconds}s',
        retryable: true,
        cause: e,
      );
    } on SocketException catch (e) {
      throw CoreApiException(
        CoreApiErrorKind.network,
        '$method $uri failed: $e',
        retryable: true,
        cause: e,
      );
    } on http.ClientException catch (e) {
      throw CoreApiException(
        CoreApiErrorKind.network,
        '$method $uri failed: $e',
        retryable: true,
        cause: e,
      );
    } on IOException catch (e) {
      throw CoreApiException(
        CoreApiErrorKind.network,
        '$method $uri failed: $e',
        retryable: true,
        cause: e,
      );
    } catch (e) {
      throw CoreApiException(
        CoreApiErrorKind.network,
        '$method $uri failed: $e',
        retryable: true,
        cause: e,
      );
    }

    final status = resp.statusCode;
    if (okStatus.contains(status) ||
        (anySuccess && status >= 200 && status < 300)) {
      return resp;
    }
    throw _statusException(method, uri, resp);
  }

  CoreApiException _statusException(
      String method, Uri uri, http.Response resp) {
    final status = resp.statusCode;
    final snippet = _bodySnippet(resp.body);
    final detail =
        '$method $uri returned $status${snippet.isEmpty ? '' : ': $snippet'}';
    if (status == 401) {
      return CoreApiException(CoreApiErrorKind.unauthorized, detail,
          statusCode: status);
    }
    if (status == 403) {
      return CoreApiException(CoreApiErrorKind.forbidden, detail,
          statusCode: status);
    }
    if (status == 404) {
      return CoreApiException(CoreApiErrorKind.notFound, detail,
          statusCode: status);
    }
    if (status == 400 || status == 409 || status == 413 || status == 422) {
      return CoreApiException(CoreApiErrorKind.badRequest, detail,
          statusCode: status);
    }
    if (status >= 500) {
      return CoreApiException(
        CoreApiErrorKind.server,
        detail,
        statusCode: status,
        retryable: true,
      );
    }
    return CoreApiException(CoreApiErrorKind.server, detail,
        statusCode: status);
  }

  String _bodySnippet(String body) {
    final trimmed = body.trim();
    if (trimmed.isEmpty) return '';
    return trimmed.length <= 512 ? trimmed : '${trimmed.substring(0, 512)}…';
  }

  Map<String, dynamic> _decodeMap(http.Response resp, String operation) {
    try {
      final json = jsonDecode(resp.body);
      if (json is Map) return json.cast<String, dynamic>();
      throw const FormatException('expected a JSON object');
    } on FormatException catch (e) {
      throw CoreApiException(
        CoreApiErrorKind.decode,
        '$operation returned invalid JSON',
        cause: e,
      );
    }
  }

  /// Percent-encodes a header value when it contains non-ASCII bytes.
  ///
  /// H-66: `dart:io` rejects header values with non-ASCII bytes, so uploading
  /// `città.jpg` used to fail with an opaque `HttpException`.
  static String encodeHeaderValue(String value) {
    final asciiPrintable = RegExp(r'^[\x20-\x7E]*$');
    if (asciiPrintable.hasMatch(value)) return value;
    return Uri.encodeComponent(value);
  }

  // ---------------------------------------------------------------------------
  // Health (C12/H-51 watchdog).
  // ---------------------------------------------------------------------------

  /// GET /_fedi3/health. Throws [CoreApiException] on failure.
  Future<Map<String, dynamic>> health() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/health'),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'health');
  }

  /// Non-throwing health probe used by the watchdog.
  Future<bool> pingHealth() async {
    try {
      await health();
      return true;
    } on CoreApiException {
      return false;
    }
  }

  // ---------------------------------------------------------------------------
  // Actors / webfinger.
  // ---------------------------------------------------------------------------

  Future<String> _resolveActorInput(String input) async {
    var v = input.trim();
    if (v.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'missing actor');
    }

    var user = '';
    var host = '';

    if (v.startsWith('http://') || v.startsWith('https://')) {
      final uri = Uri.tryParse(v);
      if (uri == null || uri.host.isEmpty) {
        throw CoreApiException(
            CoreApiErrorKind.badRequest, 'invalid actor URL: $v');
      }
      host = uri.host;

      final path = uri.path;
      if (path.startsWith('/@')) {
        user = path.substring(2).split('/').first;
        // The page of an account of another server.
        final parts = user.split('@');
        if (parts.length == 2 && parts.last.isNotEmpty) host = parts.last;
        user = parts.first;
      } else if (path.startsWith('/users/')) {
        return v.replaceAll(RegExp(r'/+$'), '');
      } else {
        return v.replaceAll(RegExp(r'/+$'), '');
      }
    } else if (v.contains('@')) {
      v = v.startsWith('@') ? v.substring(1) : v;
      final parts = v.split('@').where((p) => p.trim().isNotEmpty).toList();
      if (parts.length < 2) {
        throw CoreApiException(
            CoreApiErrorKind.badRequest, 'invalid handle: $v');
      }
      user = parts.first;
      host = parts.last;
    } else {
      throw CoreApiException(
          CoreApiErrorKind.badRequest, 'unsupported actor format: $v');
    }

    if (user.isEmpty || host.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'invalid actor: $v');
    }

    final wf = Uri.parse('https://$host/.well-known/webfinger')
        .replace(queryParameters: {'resource': 'acct:$user@$host'});

    final resp = await _request(
      method: 'GET',
      uri: wf,
      headers: {'Accept': 'application/jrd+json, application/json'},
    );

    Map<String, dynamic> json;
    try {
      final decoded = jsonDecode(resp.body);
      if (decoded is! Map) {
        throw const FormatException('expected a JSON object');
      }
      json = decoded.cast<String, dynamic>();
    } on FormatException catch (e) {
      throw CoreApiException(
          CoreApiErrorKind.decode, 'webfinger returned invalid JSON',
          cause: e);
    }

    final links = (json['links'] as List<dynamic>? ?? const []);
    for (final link in links) {
      if (link is! Map) continue;
      final rel = link['rel']?.toString();
      final href = link['href']?.toString();
      final type = link['type']?.toString() ?? '';
      if (rel == 'self' && href != null && href.isNotEmpty) {
        if (type.contains('activity+json') ||
            type.contains('activitystreams') ||
            type.contains('application/json') ||
            type.isEmpty) {
          return href.replaceAll(RegExp(r'/+$'), '');
        }
      }
    }
    for (final link in links) {
      if (link is! Map || link['rel'] != 'self') continue;
      final href = link['href']?.toString();
      if (href != null && href.isNotEmpty) {
        return href.replaceAll(RegExp(r'/+$'), '');
      }
    }
    throw CoreApiException(
        CoreApiErrorKind.decode, 'webfinger: no actor link for $v');
  }

  Future<String> resolveActorInput(String input) async {
    return _resolveActorInput(input);
  }

  // ---------------------------------------------------------------------------
  // Timelines, objects, search, notifications.
  // ---------------------------------------------------------------------------

  /// [params] says which hashtag or list a `tag` or `list` timeline is about.
  Future<Map<String, dynamic>> fetchTimeline(String kind,
      {String? cursor,
      int limit = 50,
      bool ranked = false,
      Map<String, String> params = const {}}) async {
    final uri = _internal('/_fedi3/timeline/$kind', {
      ...params,
      'limit': limit.toString(),
      if (ranked) 'order': 'ranked',
      if (cursor != null && cursor.trim().isNotEmpty) 'cursor': cursor.trim(),
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'timeline $kind');
  }

  /// Followed hashtags and lists of accounts. With [actor], each list also
  /// says whether it holds that account (`member`).
  Future<Map<String, dynamic>> fetchFeeds({String? actor}) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/feeds', {if (actor != null) 'actor': actor}),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'feeds');
  }

  // News reader: followed feeds, their articles and what was read or saved.

  Future<Map<String, dynamic>> fetchNews() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/news'),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'news');
  }

  Future<http.Response> _postNews(String path, Map<String, Object?> body,
          {Duration? timeout}) =>
      _request(
        method: 'POST',
        uri: _internal('/_fedi3/news/$path'),
        headers: _jsonHeaders,
        body: jsonEncode(body),
        timeout: timeout,
      );

  /// Follows the feed of a site and returns its address. [url] is what the
  /// user typed: finding the feed can take a few requests to the site.
  Future<String> addNewsFeed(String url, {String folder = ''}) async {
    final resp = await _postNews('feeds/add', {'url': url, 'folder': folder},
        timeout: const Duration(seconds: 90));
    return _decodeMap(resp, 'add feed')['url'] as String;
  }

  Future<void> updateNewsFeed(String url, {String? title, String? folder}) =>
      _postNews('feeds', {
        'url': url,
        if (title != null) 'title': title,
        if (folder != null) 'folder': folder,
      });

  Future<void> removeNewsFeed(String url) =>
      _postNews('feeds', {'url': url, 'delete': true});

  /// Renames a folder; an empty [to] takes its feeds out of it.
  Future<void> renameNewsFolder(String from, String to) =>
      _postNews('folders', {'from': from, 'to': to});

  /// Articles, the latest first. [filter] is `all`, `unread` or `saved`.
  Future<Map<String, dynamic>> fetchNewsItems({
    String filter = 'all',
    String? feed,
    String? folder,
    String? cursor,
    int limit = 30,
  }) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/news/items', {
        'filter': filter,
        'limit': '$limit',
        if (feed != null) 'feed': feed,
        if (folder != null) 'folder': folder,
        if (cursor != null) 'cursor': cursor,
      }),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'news items');
  }

  /// One article with its text.
  Future<Map<String, dynamic>> fetchNewsItem(String id) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/news/item', {'id': id}),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'news item');
  }

  Future<void> markNewsItem(String id, {bool? read, bool? saved}) =>
      _postNews('marks', {
        'id': id,
        if (read != null) 'read': read,
        if (saved != null) 'saved': saved,
      });

  /// Marks as read what one feed, the feeds of a folder, or all published.
  Future<void> markNewsRead({String? feed, String? folder}) => _postNews('read',
      {if (feed != null) 'feed': feed, if (folder != null) 'folder': folder});

  /// Asks the core to download the feeds; a `news` event tells when it ends.
  /// Asks the core to download the feeds that are due. False when it was
  /// already doing so.
  Future<bool> refreshNews({bool force = false}) async {
    final resp = await _postNews('refresh', {'force': force});
    return _decodeMap(resp, 'refresh feeds')['started'] != false;
  }

  /// Follows the feeds of an OPML list. Returns how many were added and how
  /// many found no room.
  Future<({int added, int skipped})> importNewsOpml(String opml) async {
    final resp = await _postNews('import', {'opml': opml},
        timeout: const Duration(seconds: 60));
    final body = _decodeMap(resp, 'import feeds');
    int count(String key) => (body[key] as num?)?.toInt() ?? 0;
    return (added: count('added'), skipped: count('skipped'));
  }

  /// The followed feeds as an OPML list, for another reader.
  Future<String> exportNewsOpml() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/news/export'),
      headers: _internalHeaders,
    );
    return utf8.decode(resp.bodyBytes);
  }

  Future<http.Response> _postFeeds(String path, Map<String, Object> body) =>
      _request(
        method: 'POST',
        uri: _internal('/_fedi3/feeds/$path'),
        headers: _jsonHeaders,
        body: jsonEncode(body),
        anySuccess: true,
      );

  Future<void> setTagFollowed(String tag, bool followed) =>
      _postFeeds('tags', {'tag': tag, 'followed': followed});

  /// Creates a list and returns its id.
  Future<String> createList(String title) async {
    final resp = await _postFeeds('lists', {'title': title});
    return _decodeMap(resp, 'create list')['id'] as String;
  }

  Future<void> renameList(String id, String title) =>
      _postFeeds('lists', {'id': id, 'title': title});

  Future<void> deleteList(String id) =>
      _postFeeds('lists', {'id': id, 'delete': true});

  Future<List<String>> fetchListMembers(String id) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/feeds/lists/members', {'id': id}),
      headers: _internalHeaders,
    );
    return _strings(_decodeMap(resp, 'list members')['actors']);
  }

  Future<void> setListMember(String id, String actor, bool member) =>
      _postFeeds('lists/members', {'id': id, 'actor': actor, 'member': member});

  /// "What I missed": posts of quiet accounts (`quiet`) and posts boosted by
  /// several followed accounts (`shared`), for the time the app was closed.
  Future<Map<String, dynamic>> fetchCatchUp() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/timeline/catchup'),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'catch-up');
  }

  /// The catch-up was read, or is not wanted: nothing until the next time away.
  Future<void> closeCatchUp() => _request(
        method: 'POST',
        uri: _internal('/_fedi3/timeline/catchup/seen'),
        headers: _internalHeaders,
      );

  Future<void> triggerLegacySync(
      {int pages = 6, int itemsPerActor = 200}) async {
    final uri = _internal('/_fedi3/sync/legacy', {
      'pages': pages.toString(),
      'items': itemsPerActor.toString(),
    });
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: '{}',
      anySuccess: true,
    );
  }

  Future<Map<String, dynamic>?> fetchCachedObject(String url) async {
    final u = url.trim();
    if (u.isEmpty) return null;
    final uri = _internal('/_fedi3/object', {'url': u});
    try {
      final resp = await _request(
        method: 'GET',
        uri: uri,
        headers: _internalHeaders,
        okStatus: const {200, 404},
      );
      if (resp.statusCode == 404) return null;
      final json = jsonDecode(resp.body);
      if (json is! Map) return null;
      return json.cast<String, dynamic>();
    } on FormatException catch (e) {
      throw CoreApiException(
          CoreApiErrorKind.decode, 'object fetch returned invalid JSON',
          cause: e);
    }
  }

  /// A post this device may not hold: the core then reads it from its server, with
  /// a signed request.
  Future<PostLookup> lookUpPost(String url) async {
    final uri = _internal('/_fedi3/object', {'url': url.trim(), 'net': '1'});
    try {
      final resp = await _request(
        method: 'GET',
        uri: uri,
        headers: _internalHeaders,
        // 410: a story that expired.
        okStatus: const {200, 404, 410},
      );
      if (resp.statusCode != 200) return const PostLookup.hidden();
      final json = jsonDecode(resp.body);
      return json is Map ? PostLookup(json.cast()) : const PostLookup.silent();
    } on CoreApiException {
      return const PostLookup.silent();
    } on FormatException {
      return const PostLookup.silent();
    }
  }

  /// The replies to a post that this device holds, newest first. With
  /// [network] the core first reads from their servers the replies of the
  /// conversation that never reached this device; `fetched` says how many, and
  /// `missing` which ones exist but could not be read.
  Future<Map<String, dynamic>> fetchNoteReplies(String noteId,
      {String? cursor,
      int limit = 20,
      bool network = false,
      bool quotes = false}) async {
    final uri = _internal('/_fedi3/note/replies', {
      'note': noteId,
      // The posts that quote it, in the place of its replies.
      if (quotes) 'quotes': '1',
      'limit': limit.toString(),
      if (network) 'net': '1',
      if (cursor != null && cursor.trim().isNotEmpty) 'cursor': cursor.trim(),
    });
    final resp = await _request(
        method: 'GET',
        uri: uri,
        headers: _internalHeaders,
        // The core gives itself 25 seconds for the servers.
        timeout: network ? const Duration(seconds: 40) : null);
    return _decodeMap(resp, 'note replies');
  }

  /// Reads again, from the servers of these posts, how many people reacted and
  /// replied, and the posts they answer or quote that never arrived. By id.
  Future<Map<String, dynamic>> refreshPosts(List<String> ids) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/posts/refresh'),
      headers: _jsonHeaders,
      body: jsonEncode({'ids': ids}),
      timeout: const Duration(seconds: 30),
    );
    final items = _decodeMap(resp, 'posts refresh')['items'];
    return items is Map ? items.cast<String, dynamic>() : const {};
  }

  Future<Map<String, dynamic>> fetchMyReactions(String objectId) async {
    final uri = _internal('/_fedi3/reactions/me', {'object': objectId});
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'my reactions');
  }

  Future<List<String>> fetchReactionActors({
    required String objectId,
    required String type,
    String? content,
    int limit = 50,
  }) async {
    final uri = _internal('/_fedi3/reactions/actors', {
      'object': objectId,
      'type': type,
      if (content != null && content.trim().isNotEmpty)
        'content': content.trim(),
      'limit': limit.toString(),
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    try {
      final json = jsonDecode(resp.body);
      if (json is! Map) return const [];
      final items = json['items'];
      if (items is! List) return const [];
      return items
          .whereType<String>()
          .map((s) => s.trim())
          .where((s) => s.isNotEmpty)
          .toList();
    } on FormatException catch (e) {
      throw CoreApiException(
          CoreApiErrorKind.decode, 'reaction actors returned invalid JSON',
          cause: e);
    }
  }

  Future<Map<String, dynamic>> searchNotes({
    required String query,
    String? tag,
    String? cursor,
    String? source,
    String? consistency,
    int limit = 30,
  }) async {
    final params = <String, String>{
      'q': query,
      if (tag != null && tag.trim().isNotEmpty) 'tag': tag.trim(),
      'limit': limit.toString(),
      if (source != null && source.trim().isNotEmpty) 'source': source.trim(),
      if (consistency != null && consistency.trim().isNotEmpty)
        'consistency': consistency.trim(),
      if (cursor != null && cursor.trim().isNotEmpty) 'cursor': cursor.trim(),
    };
    final uri = _internal('/_fedi3/search/notes', params);
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'search notes');
  }

  Future<Map<String, dynamic>> searchUsers({
    required String query,
    String? cursor,
    String? source,
    String? consistency,
    int limit = 30,
  }) async {
    final params = <String, String>{
      'q': query,
      'limit': limit.toString(),
      if (source != null && source.trim().isNotEmpty) 'source': source.trim(),
      if (consistency != null && consistency.trim().isNotEmpty)
        'consistency': consistency.trim(),
      if (cursor != null && cursor.trim().isNotEmpty) 'cursor': cursor.trim(),
    };
    final uri = _internal('/_fedi3/search/users', params);
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'search users');
  }

  Future<Map<String, dynamic>> fetchProfileActivities(String actor,
      {String? cursor}) async {
    final uri = _internal('/_fedi3/profile/activities', {
      'actor': actor,
      if (cursor != null) 'cursor': cursor,
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'profile activities');
  }

  /// Posts read from the outbox of a profile, completed with what this device knows
  /// about them (replies, reactions, the post answered or quoted), as in the timelines.
  /// Gives [activities] back as they are if the core cannot answer.
  Future<List<Map<String, dynamic>>> hydrateProfilePosts(
      List<Map<String, dynamic>> activities) async {
    if (activities.isEmpty) return activities;
    try {
      final resp = await _request(
        method: 'POST',
        uri: _internal('/_fedi3/profile/hydrate'),
        headers: _jsonHeaders,
        body: jsonEncode({'items': activities}),
      );
      final items = _decodeMap(resp, 'profile hydrate')['items'];
      if (items is! List || items.length != activities.length) {
        return activities;
      }
      return [
        for (var i = 0; i < items.length; i++)
          items[i] is Map
              ? (items[i] as Map).cast<String, dynamic>()
              : activities[i],
      ];
    } catch (_) {
      return activities;
    }
  }

  Future<Map<String, dynamic>> fetchSuggestedActors({int limit = 6}) async {
    final uri = _internal('/_fedi3/suggested/actors', {
      'limit': limit.toString(),
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'suggested actors');
  }

  Future<Map<String, dynamic>> fetchTrendingHashtags({int limit = 10}) async {
    final uri = _internal('/_fedi3/trending/hashtags', {
      'limit': limit.toString(),
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'trending hashtags');
  }

  Future<Map<String, dynamic>> searchHashtags({
    required String query,
    String? source,
    String? consistency,
    int limit = 30,
  }) async {
    final params = <String, String>{
      'q': query,
      'limit': limit.toString(),
      if (source != null && source.trim().isNotEmpty) 'source': source.trim(),
      if (consistency != null && consistency.trim().isNotEmpty)
        'consistency': consistency.trim(),
    };
    final uri = _internal('/_fedi3/search/hashtags', params);
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'search hashtags');
  }

  Future<Map<String, dynamic>> fetchNotifications(
      {String? cursor, int limit = 50}) async {
    final uri = _internal('/_fedi3/notifications', {
      'limit': limit.toString(),
      if (cursor != null && cursor.trim().isNotEmpty) 'cursor': cursor.trim(),
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'notifications');
  }

  Future<Map<String, dynamic>> fetchNetMetrics() async {
    final uri = _internal('/_fedi3/net/metrics');
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'net metrics');
  }

  /// The own posts at the top of the profile, the last pinned first.
  Future<List<String>> fetchPinnedPosts() async => _pinnedIds(await _request(
      method: 'GET',
      uri: _internal('/_fedi3/profile/pinned'),
      headers: _internalHeaders));

  /// Returns the pinned posts after the change, or null when there are already
  /// as many as a profile can have.
  Future<List<String>?> setPostPinned(String id, bool pinned) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/profile/pinned'),
      headers: _jsonHeaders,
      body: jsonEncode({'id': id, 'pinned': pinned}),
      okStatus: const {200, 409},
    );
    return resp.statusCode == 409 ? null : _pinnedIds(resp);
  }

  List<String> _pinnedIds(http.Response resp) => [
        for (final id in _decodeMap(resp, 'pinned posts')['ids'] as List? ?? [])
          if (id is String) id,
      ];

  Future<void> refreshProfile() async {
    final uri = _internal('/_fedi3/profile/refresh');
    await _request(
        method: 'POST', uri: uri, headers: _internalHeaders, anySuccess: true);
  }

  // ---------------------------------------------------------------------------
  // Posts for friends and private communities: encrypted like the chats and
  // never published (`private_posts.rs`).
  // ---------------------------------------------------------------------------

  Future<FriendsList> fetchFriends() async {
    final resp = await _request(
        method: 'GET',
        uri: _internal('/_fedi3/private/friends'),
        headers: _internalHeaders);
    return FriendsList.fromJson(_decodeMap(resp, 'friends'));
  }

  /// Adds and removes friends. Accounts that cannot read encrypted posts are
  /// left out and named in [FriendsList.unreachable].
  Future<FriendsList> updateFriends({
    List<String> add = const [],
    List<String> remove = const [],
  }) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/private/friends'),
      headers: _jsonHeaders,
      body: jsonEncode({'add': add, 'remove': remove}),
      timeout: const Duration(seconds: 60),
    );
    return FriendsList.fromJson(_decodeMap(resp, 'friends update'));
  }

  /// Stops receiving the posts that [actor] writes for their friends.
  Future<void> leaveFriendsOf(String actor) async {
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/private/friends/leave'),
      headers: _jsonHeaders,
      body: jsonEncode({'actor': actor}),
    );
  }

  Future<List<Community>> fetchCommunities() async {
    final resp = await _request(
        method: 'GET',
        uri: _internal('/_fedi3/private/communities'),
        headers: _internalHeaders);
    return Community.parseList(_decodeMap(resp, 'communities')['items']);
  }

  /// Creates a community and returns its thread id. Members are then managed
  /// like those of a chat group.
  Future<String> createCommunity({
    required String title,
    List<String> members = const [],
  }) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/private/communities'),
      headers: _jsonHeaders,
      body: jsonEncode({'title': title, 'members': members}),
    );
    return _decodeMap(resp, 'community create')['thread_id'].toString();
  }

  /// Publishes a post for [audience], or an answer to [replyTo]. The same
  /// [clientId] never publishes twice.
  Future<void> sendPrivatePost({
    PrivateAudience? audience,
    required String html,
    String? summary,
    String? replyTo,
    String? to,
    List<Map<String, dynamic>> attachments = const [],
    String? clientId,
  }) async {
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/private/post'),
      headers: _jsonHeaders,
      body: jsonEncode({
        if (audience != null) 'audience': audience.key,
        'text': html,
        if (summary != null && summary.trim().isNotEmpty)
          'summary': summary.trim(),
        if (replyTo != null) 'reply_to': replyTo,
        if (to != null) 'to': to,
        if (attachments.isNotEmpty) 'attachments': attachments,
        if (clientId != null) 'client_message_id': clientId,
      }),
    );
  }

  /// A page of private posts and the cursor of the next one: the posts of
  /// [threadId], or of all the communities, or those for friends.
  Future<(List<PrivatePost>, String?)> fetchPrivateFeed({
    String? threadId,
    bool communities = false,
    String? cursor,
    int limit = 30,
  }) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/private/feed', {
        if (threadId != null)
          'thread_id': threadId
        else
          'scope': communities ? 'communities' : 'friends',
        'limit': '$limit',
        if (cursor != null) 'cursor': cursor,
      }),
      headers: _internalHeaders,
    );
    final page = _decodeMap(resp, 'private feed');
    return (PrivatePost.parseList(page['items']), page['next']?.toString());
  }

  /// A private post as it is now, null once deleted, and its answers.
  Future<(PrivatePost?, List<PrivatePost>)> fetchPrivateReplies(
      String postId) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/private/replies', {'post_id': postId}),
      headers: _internalHeaders,
    );
    final body = _decodeMap(resp, 'private replies');
    return (
      PrivatePost.tryParse(body['post']),
      PrivatePost.parseList(body['items'])
    );
  }

  /// Private posts of other people that arrived since they were last read.
  Future<int> fetchPrivateUnread() async {
    final resp = await _request(
        method: 'GET',
        uri: _internal('/_fedi3/private/unread'),
        headers: _internalHeaders);
    final count = _decodeMap(resp, 'private unread')['count'];
    return count is num ? count.toInt() : 0;
  }

  Future<void> markPrivateSeen() async {
    await _request(
        method: 'POST',
        uri: _internal('/_fedi3/private/seen'),
        headers: _internalHeaders);
  }

  // ---------------------------------------------------------------------------
  // Chat. Thread ids are opaque and may contain `/` or `%` (AN-07/H-66).
  // ---------------------------------------------------------------------------

  Future<Map<String, dynamic>> fetchChatThreads(
      {String? cursor, int limit = 50}) async {
    final uri = _internal('/_fedi3/chat/threads', {
      'limit': limit.toString(),
      if (cursor != null && cursor.trim().isNotEmpty) 'cursor': cursor.trim(),
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'chat threads');
  }

  Future<Map<String, dynamic>> fetchChatMembers(
      {required String threadId}) async {
    final uri =
        _internal('/_fedi3/chat/thread/members', {'thread_id': threadId});
    final resp = await _request(
      method: 'GET',
      uri: uri,
      headers: _internalHeaders,
      okStatus: const {200, 404},
    );
    if (resp.statusCode == 404) return {'items': const []};
    return _decodeMap(resp, 'chat members');
  }

  /// Security keys of the members of a thread, or of one contact.
  Future<List<ContactKey>> fetchContactKeys({
    String? threadId,
    String? actor,
  }) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/chat/contact_keys', {
        if (threadId != null) 'thread_id': threadId,
        if (actor != null) 'actor': actor,
      }),
      headers: _internalHeaders,
    );
    final items = _decodeMap(resp, 'contact keys')['items'];
    return [
      if (items is List)
        for (final item in items.whereType<Map>())
          ContactKey.fromJson(item.cast<String, dynamic>()),
    ];
  }

  /// Verifies or accepts exactly the key the user has seen.
  Future<void> decideContactKey(ContactKey key, ContactKeyAction action) =>
      _request(
        method: 'POST',
        uri: _internal('/_fedi3/chat/contact_keys'),
        headers: _jsonHeaders,
        body: jsonEncode({
          'actor': key.actor,
          'fingerprint': key.fingerprint,
          'action': action.name,
        }),
      );

  /// Uploads a chat file; the core encrypts it before it leaves the device.
  /// With [poster] the image is the preview of a video. For [quality] see
  /// [uploadMedia].
  Future<Map<String, dynamic>> uploadChatMedia({
    required Uint8List bytes,
    required String filename,
    bool poster = false,
    String? quality,
  }) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/chat/media', poster ? {'poster': '1'} : null),
      headers: {
        ..._internalHeaders,
        'X-Filename': encodeHeaderValue(filename),
        'Content-Type': lookupMimeType(filename) ?? 'application/octet-stream',
        if (quality != null) 'X-Fedi3-Quality': quality,
      },
      body: bytes,
      timeout: CoreHttp.transferTimeout(bytes.length),
      anySuccess: true,
    );
    return _decodeMap(resp, 'chat media upload');
  }

  Future<List<ChatSearchHit>> searchAllChatMessages({
    required String query,
    int limit = 50,
  }) async {
    final uri = _internal('/_fedi3/chat/search', {
      'q': query,
      'limit': '$limit',
    });
    final resp = await _request(
      method: 'GET',
      uri: uri,
      headers: _internalHeaders,
      okStatus: const {200, 404},
    );
    if (resp.statusCode == 404) return const [];
    final map = _decodeMap(resp, 'chat global search');
    final raw = map['items'];
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((m) => ChatSearchHit.fromJson(m.cast<String, dynamic>()))
        .where((h) => h.threadId.isNotEmpty)
        .toList(growable: false);
  }

  Future<void> sendChatCallSignal({
    required String threadId,
    required String callId,
    required String action,
    String? to,
    Map<String, dynamic>? data,
  }) async {
    final uri = _internal('/_fedi3/chat/call/signal');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'thread_id': threadId,
        'call_id': callId,
        'action': action,
        if (to != null && to.isNotEmpty) 'to': to,
        if (data != null) 'data': data,
      }),
      anySuccess: true,
    );
  }

  Future<List<ChatCallSignal>> fetchGlobalChatCallSignals({
    required int afterId,
    required int afterMs,
    int limit = 100,
  }) async {
    final uri = _internal('/_fedi3/chat/call/signals', {
      'after_id': afterId.toString(),
      'after_ms': '$afterMs',
      'limit': '$limit',
    });
    final resp = await _request(
      method: 'GET',
      uri: uri,
      headers: _internalHeaders,
      okStatus: const {200, 404},
    );
    if (resp.statusCode == 404) return const [];
    final map = _decodeMap(resp, 'chat call signals');
    final raw = map['items'];
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((m) => ChatCallSignal.fromJson(m.cast<String, dynamic>()))
        .toList(growable: false);
  }

  Future<List<ChatCallSignal>> fetchChatCallSignals({
    required String threadId,
    required int afterMs,
    int afterId = 0,
    int limit = 100,
  }) async {
    final uri = _internal('/_fedi3/chat/call/signals', {
      'thread_id': threadId,
      if (afterId > 0) 'after_id': '$afterId',
      'after_ms': '$afterMs',
      'limit': '$limit',
    });
    final resp = await _request(
      method: 'GET',
      uri: uri,
      headers: _internalHeaders,
      okStatus: const {200, 404},
    );
    if (resp.statusCode == 404) return const [];
    final map = _decodeMap(resp, 'chat call signals');
    final raw = map['items'];
    if (raw is! List) return const [];
    return raw
        .whereType<Map>()
        .map((m) => ChatCallSignal.fromJson(m.cast<String, dynamic>()))
        .toList(growable: false);
  }

  Future<Map<String, dynamic>> searchChatMessages({
    required String threadId,
    required String query,
    int limit = 50,
  }) async {
    final uri = _internal('/_fedi3/chat/thread/search', {
      'thread_id': threadId,
      'q': query,
      'limit': '$limit',
    });
    final resp = await _request(
      method: 'GET',
      uri: uri,
      headers: _internalHeaders,
      okStatus: const {200, 404},
    );
    if (resp.statusCode == 404) return {'items': const []};
    return _decodeMap(resp, 'chat search');
  }

  Future<Map<String, dynamic>?> fetchChatPin({required String threadId}) async {
    final uri = _internal('/_fedi3/chat/thread/pin', {'thread_id': threadId});
    final resp = await _request(
      method: 'GET',
      uri: uri,
      headers: _internalHeaders,
      okStatus: const {200, 404},
    );
    if (resp.statusCode == 404) return null;
    final map = _decodeMap(resp, 'chat pin');
    final pin = map['pin'];
    return pin is Map ? pin.cast<String, dynamic>() : null;
  }

  Future<void> setChatPin({
    required String threadId,
    required String messageId,
    required bool pinned,
  }) async {
    final uri = _internal('/_fedi3/chat/thread/pin');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'thread_id': threadId,
        'message_id': messageId,
        'pinned': pinned,
      }),
      anySuccess: true,
    );
  }

  Future<Map<String, dynamic>> joinChatThread({
    required String threadId,
    required String key,
    required List<String> by,
  }) async {
    final uri = _internal('/_fedi3/chat/thread/join');
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'thread_id': threadId,
        'key': key,
        'by': by,
      }),
      anySuccess: true,
    );
    return _decodeMap(resp, 'join chat');
  }

  Future<Map<String, dynamic>> fetchChatMessages({
    required String threadId,
    String? cursor,
    int limit = 50,
  }) async {
    final uri =
        _internal('/_fedi3/chat/threads/${Uri.encodeComponent(threadId)}', {
      'limit': limit.toString(),
      if (cursor != null && cursor.trim().isNotEmpty) 'cursor': cursor.trim(),
    });
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'chat messages');
  }

  Future<Map<String, dynamic>> createChatThread({
    required List<String> recipients,
    String? title,
    String kind = 'dm',
  }) async {
    final uri = _internal('/_fedi3/chat/thread/create');
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'recipients': recipients,
        if (title != null && title.trim().isNotEmpty) 'title': title.trim(),
        'kind': kind,
      }),
    );
    return _decodeMap(resp, 'chat thread create');
  }

  Future<void> setChatMemberRole({
    required String threadId,
    required String actor,
    required String role,
  }) async {
    final uri = _internal('/_fedi3/chat/thread/members');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'thread_id': threadId,
        'roles': {actor: role},
      }),
      anySuccess: true,
    );
  }

  Future<Map<String, dynamic>> sendChatMessage({
    String? threadId,
    String? clientMessageId,
    required List<String> recipients,
    required String text,
    String? replyTo,
    String? title,
    List<Map<String, dynamic>>? attachments,
    List<Map<String, dynamic>>? emojis,
    Map<String, dynamic>? linkPreview,
  }) async {
    final uri = _internal('/_fedi3/chat/send');
    final body = jsonEncode({
      if (threadId != null && threadId.trim().isNotEmpty)
        'thread_id': threadId.trim(),
      if (clientMessageId != null) 'client_message_id': clientMessageId,
      'recipients': recipients,
      'text': text,
      if (replyTo != null && replyTo.trim().isNotEmpty)
        'reply_to': replyTo.trim(),
      if (title != null && title.trim().isNotEmpty) 'title': title.trim(),
      if (attachments != null && attachments.isNotEmpty)
        'attachments': attachments,
      if (emojis != null && emojis.isNotEmpty) 'emojis': emojis,
      if (linkPreview != null) 'link_preview': linkPreview,
      // Stored is enough: the ticks follow the delivery.
      'wait': false,
    });
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: body,
      anySuccess: true,
    );
    return _decodeMap(resp, 'chat send');
  }

  Future<void> updateChatThreadTitle(
      {required String threadId, required String title}) async {
    final uri = _internal('/_fedi3/chat/thread/update');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'thread_id': threadId, 'title': title}),
      anySuccess: true,
    );
  }

  /// Changes what is given. A [photo] that is empty goes away.
  Future<void> updateChatGroup({
    required String threadId,
    String? title,
    String? about,
    Map<String, dynamic>? photo,
    ChatGroupRules? rules,
  }) =>
      _request(
        method: 'POST',
        uri: _internal('/_fedi3/chat/thread/update'),
        headers: _jsonHeaders,
        body: jsonEncode({
          'thread_id': threadId,
          if (title != null) 'title': title,
          if (about != null) 'about': about,
          if (photo != null) 'photo': photo,
          if (rules != null) 'rules': rules.toJson(),
        }),
        anySuccess: true,
      );

  /// The invitation link of a group. With [reset] the one before stops working.
  Future<String> fetchChatInviteLink({
    required String threadId,
    bool reset = false,
  }) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/chat/thread/invite'),
      headers: _jsonHeaders,
      body: jsonEncode({'thread_id': threadId, 'reset': reset}),
      anySuccess: true,
    );
    return _decodeMap(resp, 'chat invite')['link']?.toString() ?? '';
  }

  /// Deletes the messages of a chat for this account alone.
  Future<void> clearChatThread({required String threadId}) => _request(
        method: 'POST',
        uri: _internal('/_fedi3/chat/thread/clear'),
        headers: _jsonHeaders,
        body: jsonEncode({'thread_id': threadId}),
        anySuccess: true,
      );

  Future<void> deleteChatThread({required String threadId}) async {
    final uri = _internal('/_fedi3/chat/thread/delete');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'thread_id': threadId}),
      anySuccess: true,
    );
  }

  Future<void> leaveChatThread({required String threadId}) async {
    final uri = _internal('/_fedi3/chat/thread/leave');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'thread_id': threadId}),
      anySuccess: true,
    );
  }

  Future<void> updateChatThreadMembers({
    required String threadId,
    List<String>? add,
    List<String>? remove,
  }) async {
    final uri = _internal('/_fedi3/chat/thread/members');
    final body = jsonEncode({
      'thread_id': threadId,
      if (add != null && add.isNotEmpty) 'add': add,
      if (remove != null && remove.isNotEmpty) 'remove': remove,
    });
    await _request(
        method: 'POST',
        uri: uri,
        headers: _jsonHeaders,
        body: body,
        anySuccess: true);
  }

  Future<void> sendChatTyping({required String threadId}) async {
    final uri = _internal('/_fedi3/chat/typing');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'thread_id': threadId}),
      anySuccess: true,
    );
  }

  Future<void> editChatMessage(
      {required String messageId,
      required String text,
      List<Map<String, dynamic>>? emojis,
      Map<String, dynamic>? linkPreview}) async {
    final uri = _internal('/_fedi3/chat/edit');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'message_id': messageId,
        'text': text,
        if (emojis != null && emojis.isNotEmpty) 'emojis': emojis,
        if (linkPreview != null) 'link_preview': linkPreview,
      }),
      anySuccess: true,
    );
  }

  Future<void> sendChatReaction({
    required String messageId,
    required String reaction,
    bool remove = false,
  }) async {
    final uri = _internal('/_fedi3/chat/react');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'message_id': messageId,
        'reaction': reaction,
        if (remove) 'remove': true,
      }),
      anySuccess: true,
    );
  }

  Future<Map<String, dynamic>> fetchChatReactions(
      {required List<String> messageIds}) async {
    final uri = _internal('/_fedi3/chat/reactions');
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'message_ids': messageIds}),
    );
    return _decodeMap(resp, 'chat reactions');
  }

  /// For everybody, or with [forMe] only on the devices of this account.
  Future<void> deleteChatMessage(
      {required String messageId, bool forMe = false}) async {
    final uri = _internal('/_fedi3/chat/delete');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'message_id': messageId,
        if (forMe) 'for_me': true,
      }),
      anySuccess: true,
    );
  }

  Future<void> markChatSeen(
      {required String threadId, required String messageId}) async {
    final uri = _internal('/_fedi3/chat/seen');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'thread_id': threadId, 'message_id': messageId}),
      anySuccess: true,
    );
  }

  Future<Map<String, dynamic>> fetchChatStatuses(
      {required List<String> messageIds}) async {
    final uri = _internal('/_fedi3/chat/status');
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'message_ids': messageIds}),
    );
    return _decodeMap(resp, 'chat status');
  }

  Future<Map<String, dynamic>> fetchPresence() async {
    final uri = _internal('/_fedi3/presence');
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'presence');
  }

  /// With [wait] the answer comes after the contacts were told.
  Future<Map<String, dynamic>> setPresence(String status,
      {bool wait = false}) async {
    final uri = _internal('/_fedi3/presence');
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'status': status, if (wait) 'wait': true}),
      anySuccess: true,
    );
    return _decodeMap(resp, 'presence');
  }

  // ---------------------------------------------------------------------------
  // Relays.
  // ---------------------------------------------------------------------------

  Future<Map<String, dynamic>> fetchRelays({int limit = 200}) async {
    final uri = _internal('/_fedi3/relays', {'limit': limit.toString()});
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    return _decodeMap(resp, 'relays');
  }

  Future<void> refreshRelays() async {
    final uri = _internal('/_fedi3/relays/refresh');
    await _request(
        method: 'POST', uri: uri, headers: _internalHeaders, anySuccess: true);
  }

  Future<Map<String, dynamic>> fetchRelayList() async {
    final uri = _relay('/_fedi3/relay/relays');
    final resp =
        await _request(method: 'GET', uri: uri, headers: _bearerHeaders);
    return _decodeMap(resp, 'relay list');
  }

  Future<int> claimNotificationAlerts() async {
    final response = await _request(
        method: 'POST',
        uri: _internal('/_fedi3/notifications/claim'),
        headers: _jsonHeaders,
        body: '{}');
    return (_decodeMap(response, 'notification alerts')['items'] as List? ??
            const [])
        .length;
  }

  /// How much of the account this device has copied. [begin] tells the core that
  /// the device was just linked: what happened so far does not alert.
  Future<Map<String, dynamic>> initialSync({bool begin = false}) async {
    final response = await _request(
        method: begin ? 'POST' : 'GET',
        uri: _internal('/_fedi3/sync/initial'),
        headers: _jsonHeaders,
        body: begin ? '{}' : null);
    return _decodeMap(response, 'initial sync');
  }

  Future<void> refreshAccountState() async {
    await _request(
        method: 'POST',
        uri: _internal('/_fedi3/account/refresh'),
        headers: _jsonHeaders,
        body: '{}',
        anySuccess: true);
  }

  Future<Map<String, dynamic>> fetchAccountProfile() async {
    final response = await _request(
        method: 'GET',
        uri: _internal('/_fedi3/account/profile'),
        headers: _internalHeaders);
    return _decodeMap(response, 'account profile');
  }

  Future<Map<String, dynamic>> fetchRelayStats() async {
    final uri = _relay('/_fedi3/relay/stats');
    final resp =
        await _request(method: 'GET', uri: uri, headers: _bearerHeaders);
    return _decodeMap(resp, 'relay stats');
  }

  Future<Map<String, dynamic>> fetchRelayCoverage() async {
    final uri = _relay(
        '/_fedi3/relay/search/coverage', {'username': config.username.trim()});
    final resp =
        await _request(method: 'GET', uri: uri, headers: _bearerHeaders);
    return _decodeMap(resp, 'relay coverage');
  }

  Future<Map<String, dynamic>> fetchRelayPeers(
      {String? query, int limit = 200}) async {
    final params = <String, String>{'limit': limit.toString()};
    if (query != null && query.trim().isNotEmpty) {
      params['q'] = query.trim();
    }
    final uri = _relay('/_fedi3/relay/peers', params);
    final resp =
        await _request(method: 'GET', uri: uri, headers: _bearerHeaders);
    return _decodeMap(resp, 'relay peers');
  }

  Future<Map<String, dynamic>> fetchRelayMe() async {
    final uri =
        _relay('/_fedi3/relay/me', {'username': config.username.trim()});
    final resp =
        await _request(method: 'GET', uri: uri, headers: _bearerHeaders);
    return _decodeMap(resp, 'relay me');
  }

  /// Account migration status (follower counts, aliases, relay-move hints).
  Future<Map<String, dynamic>> fetchMigrationStatus() async {
    final resp = await _request(
        method: 'GET',
        uri: _internal('/_fedi3/migration/status'),
        headers: _internalHeaders);
    return _decodeMap(resp, 'migration status');
  }

  /// How exposed the account is to the loss of its relay: the current relay,
  /// the backup one and the identity on the person's own domain. With [probe]
  /// and the relay out of reach, both relays are contacted right now.
  Future<Map<String, dynamic>> fetchResilience({bool probe = false}) async {
    final resp = await _request(
        method: 'GET',
        uri: _internal('/_fedi3/resilience', {if (probe) 'probe': '1'}),
        headers: _internalHeaders,
        timeout: const Duration(seconds: 20));
    return _decodeMap(resp, 'resilience');
  }

  // ---------------------------------------------------------------------------
  // Social actions (outbox).
  // ---------------------------------------------------------------------------

  Future<void> _postOutbox(Map<String, dynamic> activity) async {
    final user = Uri.encodeComponent(config.username.trim());
    final uri = _localOrRelay('/users/$user/outbox');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _activityHeaders,
      body: jsonEncode(activity),
      okStatus: const {202},
      anySuccess: true,
    );
  }

  Future<void> undoReaction({
    required String innerType,
    required String objectId,
    required String objectActor,
    String? innerId,
    String? content,
  }) async {
    final toActor = objectActor.trim();
    if (toActor.isEmpty) {
      throw CoreApiException(
          CoreApiErrorKind.badRequest, 'missing object actor');
    }
    final innerTypeNorm = innerType.trim();
    if (innerTypeNorm.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'missing innerType');
    }

    final inner = <String, dynamic>{
      'type': innerTypeNorm,
      'actor': _me,
      'object': objectId,
      if (innerId != null && innerId.trim().isNotEmpty) 'id': innerId.trim(),
      if (content != null && content.trim().isNotEmpty)
        'content': content.trim(),
    };

    await _postOutbox({
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'Undo',
      'actor': _me,
      'object': inner,
      'to': [toActor],
    });
  }

  Future<void> react({
    required String objectId,
    required String objectActor,
    required String emoji,
    String? icon,
  }) async {
    final toActor = objectActor.trim();
    if (toActor.isEmpty) {
      throw CoreApiException(
          CoreApiErrorKind.badRequest, 'missing object actor');
    }
    final e = emoji.trim();
    if (e.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'missing emoji');
    }

    await _postOutbox({
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'EmojiReact',
      'actor': _me,
      'to': [toActor],
      'object': objectId,
      'content': e,
      // Without its picture a custom emoji is only a name for who receives it.
      if (icon != null && icon.isNotEmpty)
        'tag': [
          {
            'type': 'Emoji',
            'id': icon,
            'name': e,
            'icon': {'type': 'Image', 'url': icon},
          }
        ],
    });
  }

  Future<void> follow(String actorUrl) async {
    final actor =
        (await _resolveActorInput(actorUrl)).replaceAll(RegExp(r'/+$'), '');
    final uri = _internal('/_fedi3/social/follow');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'actor': actor}),
      anySuccess: true,
    );
  }

  Future<void> unfollow(String actorUrl) async {
    final actor =
        (await _resolveActorInput(actorUrl)).replaceAll(RegExp(r'/+$'), '');
    final uri = _internal('/_fedi3/social/unfollow');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({'actor': actor}),
      anySuccess: true,
    );
  }

  Future<({List<String> actors, List<String> domains})> fetchBlocks() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/blocks', {'limit': '200'}),
      headers: _internalHeaders,
    );
    final json = _decodeMap(resp, 'blocks');
    return (
      actors: _strings(json['actors']),
      domains: _strings(json['domains']),
    );
  }

  Future<List<String>> fetchMutes() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/mutes'),
      headers: _internalHeaders,
    );
    return _strings(_decodeMap(resp, 'mutes')['actors']);
  }

  /// Muted words and hashtags (`#tag`), newest first.
  Future<List<String>> fetchMutedWords() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/muted_words'),
      headers: _internalHeaders,
    );
    return _strings(_decodeMap(resp, 'muted words')['words']);
  }

  /// Returns the entry as the core stored it: lower case, single spaces.
  Future<String> setWordMuted(String word, bool muted) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/muted_words'),
      headers: _jsonHeaders,
      body: jsonEncode({'word': word, 'muted': muted}),
    );
    return _decodeMap(resp, 'muted word')['word'] as String;
  }

  static List<String> _strings(Object? raw) =>
      raw is List ? raw.whereType<String>().toList() : const [];

  Future<void> _postModeration(String path, Map<String, Object> body) =>
      _request(
        method: 'POST',
        uri: _internal(path),
        headers: _jsonHeaders,
        body: jsonEncode(body),
        anySuccess: true,
      );

  Future<void> setBlocked(String actor, bool blocked) =>
      _postModeration('/_fedi3/blocks', {'actor': actor, 'blocked': blocked});

  Future<void> setDomainBlocked(String domain, bool blocked) =>
      _postModeration('/_fedi3/blocks', {'domain': domain, 'blocked': blocked});

  Future<void> setMuted(String actor, bool muted) =>
      _postModeration('/_fedi3/mutes', {'actor': actor, 'muted': muted});

  /// Reports an account, and possibly some of its posts, to the administrators.
  Future<void> report({
    required String actor,
    List<String> objects = const [],
    String comment = '',
  }) =>
      _postModeration('/_fedi3/report',
          {'actor': actor, 'objects': objects, 'comment': comment});

  Future<String> fetchFollowingStatus(String actorUrl) async =>
      (await fetchRelation(actorUrl)).following;

  /// Whether this account follows [actorUrl] (`none`, `pending`, `accepted`),
  /// and whether [actorUrl] follows this account.
  Future<({String following, bool followsYou})> fetchRelation(
      String actorUrl) async {
    final actor =
        (await _resolveActorInput(actorUrl)).replaceAll(RegExp(r'/+$'), '');
    final uri = _internal('/_fedi3/social/status', {'actor': actor});
    final resp =
        await _request(method: 'GET', uri: uri, headers: _internalHeaders);
    try {
      final json = jsonDecode(resp.body);
      if (json is! Map) return (following: 'none', followsYou: false);
      final s = (json['status'] as String?)?.trim().toLowerCase() ?? '';
      return (
        following: switch (s) {
          'pending' || 'requested' => 'pending',
          'accepted' || 'following' || 'approved' => 'accepted',
          _ => 'none',
        },
        followsYou: json['follows_you'] == true,
      );
    } on FormatException catch (e) {
      throw CoreApiException(
          CoreApiErrorKind.decode, 'follow status returned invalid JSON',
          cause: e);
    }
  }

  // ---------------------------------------------------------------------------
  // H-44: pending follow requests for locked accounts.
  // ---------------------------------------------------------------------------

  /// GET /_fedi3/follow_requests. Returns the pending requests only.
  Future<List<FollowRequest>> fetchFollowRequests() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/follow_requests'),
      headers: _internalHeaders,
    );
    try {
      final json = jsonDecode(resp.body);
      if (json is! List) {
        throw const FormatException('expected a JSON array');
      }
      return json
          .whereType<Map>()
          .map((e) => FollowRequest.fromJson(e.cast<String, dynamic>()))
          .where((r) => r.actor.isNotEmpty)
          .toList(growable: false);
    } on FormatException catch (e) {
      throw CoreApiException(
          CoreApiErrorKind.decode, 'follow requests returned invalid JSON',
          cause: e);
    }
  }

  /// POST `/_fedi3/follow_requests/<actor>/approve`.
  Future<void> approveFollowRequest(String actor) async {
    final trimmed = actor.trim();
    if (trimmed.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'missing actor');
    }
    final encoded = Uri.encodeComponent(trimmed);
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/follow_requests/$encoded/approve'),
      headers: _internalHeaders,
      anySuccess: true,
    );
  }

  /// POST `/_fedi3/follow_requests/<actor>/reject`.
  Future<void> rejectFollowRequest(String actor) async {
    final trimmed = actor.trim();
    if (trimmed.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'missing actor');
    }
    final encoded = Uri.encodeComponent(trimmed);
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/follow_requests/$encoded/reject'),
      headers: _internalHeaders,
      anySuccess: true,
    );
  }

  /// GET /_fedi3/identity/export. Returns the actor RSA key pair and the chat
  /// identity key pair used to build the multi-device identity package.
  Future<Map<String, dynamic>> exportIdentity() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/identity/export'),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'identity export');
  }

  /// Remembers which version of the identity recovery key the user has.
  Future<void> setRecoveryVersion(int version) async {
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/identity/recovery'),
      headers: {..._internalHeaders, 'Content-Type': 'application/json'},
      body: jsonEncode({'version': version}),
      anySuccess: true,
    );
  }

  /// GET /_fedi3/chat/snapshot. Returns the chat history bundle used to seed a
  /// newly linked client during QR pairing.
  Future<Map<String, dynamic>> exportChatSnapshot() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/chat/snapshot'),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'chat snapshot export');
  }

  /// POST /_fedi3/chat/snapshot. Restores a snapshot exported by another
  /// client of the same account.
  Future<void> importChatSnapshot(Map<String, dynamic> snapshot) async {
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/chat/snapshot'),
      headers: _jsonHeaders,
      body: snapshot,
      okStatus: const {200},
    );
  }

  /// With [quality] `standard` the core shrinks photos to 2048 px; otherwise it
  /// keeps them up to 4096 px.
  Future<Map<String, dynamic>> uploadMedia({
    required Uint8List bytes,
    required String filename,
    String? quality,
  }) async {
    final user = Uri.encodeComponent(config.username.trim());
    final uri = _localOrRelay('/users/$user/media');
    final mime = lookupMimeType(filename) ?? 'application/octet-stream';
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: {
        ..._internalHeaders,
        'X-Filename': encodeHeaderValue(filename),
        'Content-Type': mime,
        if (quality != null) 'X-Fedi3-Quality': quality,
      },
      body: bytes,
      timeout: CoreHttp.transferTimeout(bytes.length),
      anySuccess: true,
    );
    return _decodeMap(resp, 'media upload');
  }

  /// Stores a first-frame poster for a video upload.
  ///
  /// The local core keeps a preview next to its media copy and forwards it to
  /// the relay when the account mirrors media there.
  Future<void> uploadMediaPoster({
    required String mediaId,
    required Uint8List bytes,
  }) async {
    final user = Uri.encodeComponent(config.username.trim());
    final id = Uri.encodeComponent(mediaId);
    final uri = _internal('/users/$user/media/$id/poster');
    await _request(
      method: 'POST',
      uri: uri,
      headers: {..._internalHeaders, 'Content-Type': 'image/jpeg'},
      body: bytes,
      okStatus: const {200, 201},
    );
  }

  /// Publishes a note. [mediaCaptions] follows the order of [mediaIds]; an
  /// empty entry leaves that media without a caption.
  Future<void> postNote({
    required String content,
    required bool public,
    required List<String> mediaIds,
    List<String> mediaCaptions = const [],
    String? summary,
    bool sensitive = false,
    String visibility = 'public',
    String? directTo,
    String? inReplyTo,
    String? replyToActor,
    String? visualKind,
    Map<String, dynamic>? extra,
    String? quoteUrl,
    InteractionAudience replyAudience = InteractionAudience.everyone,
    InteractionAudience quoteAudience = InteractionAudience.everyone,
    List<dynamic> keptAttachments = const [],
    PollDraft? poll,
    DateTime? publishAt,
    String? scheduledId,
  }) async {
    // Desktop publishes a story only to keep the recording of its live.
    final liveReplay = extra?.containsKey('fedi3LiveReplay') ?? false;
    if (visualKind != null &&
        (!(Platform.isAndroid || Platform.isIOS || liveReplay) ||
            !['story', 'reel'].contains(visualKind) ||
            mediaIds.length != 1)) {
      throw CoreApiException(CoreApiErrorKind.badRequest,
          'Visual publishing requires a mobile device and one attachment');
    }
    final followers = '$_me/followers';

    final mode = visibility.trim().isEmpty ? 'public' : visibility.trim();
    final to = <String>[];
    final cc = <String>[];
    final replyActor = replyToActor?.trim();
    if (mode == 'direct') {
      final targetInput = directTo?.trim() ?? '';
      if (targetInput.isEmpty) {
        throw CoreApiException(
            CoreApiErrorKind.badRequest, 'direct target missing');
      }
      final resolved = await _resolveActorInput(targetInput);
      to.add(resolved);
      if (replyActor != null &&
          replyActor.isNotEmpty &&
          replyActor != resolved) {
        to.add(replyActor);
      }
    } else if (mode == 'home' || mode == 'followers') {
      if (replyActor != null && replyActor.isNotEmpty) {
        to.add(replyActor);
      }
      if (to.isEmpty) {
        to.add(followers);
      }
    } else {
      to.add('https://www.w3.org/ns/activitystreams#Public');
      if (replyActor != null && replyActor.isNotEmpty) {
        to.add(replyActor);
      }
      cc.add(followers);
    }

    final activity = {
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'Create',
      'actor': _me,
      'to': to,
      if (cc.isNotEmpty) 'cc': cc,
      'object': {
        'type': poll == null ? 'Note' : 'Question',
        ...?poll?.toJson(),
        if (visualKind != null) 'fedi3MediaKind': visualKind,
        'content': content,
        if (summary != null && summary.trim().isNotEmpty)
          'summary': summary.trim(),
        if (sensitive) 'sensitive': true,
        if (inReplyTo != null && inReplyTo.trim().isNotEmpty)
          'inReplyTo': inReplyTo.trim(),
        if (mediaIds.isNotEmpty || keptAttachments.isNotEmpty)
          'attachment': [
            // Of a scheduled post changed: the files it already had.
            ...keptAttachments,
            for (final (i, id) in mediaIds.indexed)
              if (i < mediaCaptions.length &&
                  mediaCaptions[i].trim().isNotEmpty)
                {'fedi3MediaId': id, 'name': mediaCaptions[i].trim()}
              else
                id,
          ],
        // The core writes the quote in the form of each family of servers.
        if (quoteUrl != null && quoteUrl.trim().isNotEmpty)
          'quoteUrl': quoteUrl.trim(),
        // Nothing is said for what everybody can do: the core fills it in.
        if (replyAudience != InteractionAudience.everyone ||
            quoteAudience != InteractionAudience.everyone)
          'interactionPolicy': {
            for (final (key, who) in [
              ('canReply', replyAudience),
              ('canQuote', quoteAudience),
            ])
              if (who != InteractionAudience.everyone)
                key: {
                  'automaticApproval': [
                    who == InteractionAudience.followers ? followers : _me,
                  ],
                },
          },
        // Extension properties (fedi3*) only: the standard ones above win.
        if (extra != null)
          for (final entry in extra.entries)
            if (entry.key.startsWith('fedi3') && entry.key != 'fedi3MediaKind')
              entry.key: entry.value,
      },
    };
    if (scheduledId != null) {
      await updateScheduled(scheduledId,
          activity: activity, publishAt: publishAt);
    } else if (publishAt != null) {
      await _scheduled('', {
        'publish_at': publishAt.toUtc().toIso8601String(),
        'activity': activity,
      });
    } else {
      await _postOutbox(activity);
    }
  }

  // ---------------------------------------------------------------------------
  // Posts to publish later. They stay on this device until their time.
  // ---------------------------------------------------------------------------

  Future<Map<String, dynamic>> _scheduled(
      String action, Map<String, dynamic> body) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/scheduled$action'),
      headers: {..._internalHeaders, 'Content-Type': 'application/json'},
      body: jsonEncode(body),
      okStatus: const {200},
    );
    return _decodeMap(resp, 'scheduled$action');
  }

  Future<List<ScheduledPost>> fetchScheduled() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/scheduled'),
      headers: _internalHeaders,
      okStatus: const {200},
    );
    final items = _decodeMap(resp, 'scheduled')['items'];
    return [
      for (final it in items is List ? items : const [])
        if (it is Map)
          if (ScheduledPost.tryParse(it.cast<String, dynamic>())
              case final post?)
            post,
    ];
  }

  /// Changes the time of a scheduled post, the post, or both.
  Future<void> updateScheduled(String id,
          {Map<String, dynamic>? activity, DateTime? publishAt}) =>
      _scheduled('/update', {
        'id': id,
        if (publishAt != null)
          'publish_at': publishAt.toUtc().toIso8601String(),
        if (activity != null) 'activity': activity,
      });

  Future<void> deleteScheduled(String id) => _scheduled('/delete', {'id': id});

  /// Publishes a scheduled post without waiting for its time.
  Future<void> publishScheduled(String id) =>
      _scheduled('/publish', {'id': id});

  // ---------------------------------------------------------------------------
  // Polls.
  // ---------------------------------------------------------------------------

  Future<Poll?> _poll(String action, Map<String, dynamic> body) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/polls/$action'),
      headers: {..._internalHeaders, 'Content-Type': 'application/json'},
      body: jsonEncode(body),
      okStatus: const {200},
      timeout: const Duration(seconds: 30),
    );
    return Poll.tryParse(_decodeMap(resp, 'polls/$action'));
  }

  /// Votes in the poll of somebody else. A vote cannot be changed.
  Future<Poll?> votePoll(String noteId, List<String> choices) =>
      _poll('vote', {'poll': noteId, 'choices': choices});

  /// Reads the totals of a poll again from its server.
  Future<Poll?> refreshPoll(String noteId) =>
      _poll('refresh', {'poll': noteId});

  /// Publishes a changed post. The [attachments] take the forms that [postNote]
  /// sends, or stay as they were in the post.
  Future<void> editNote({
    required String objectId,
    required String content,
    required List<String> to,
    List<String>? cc,
    required String summary,
    required bool sensitive,
    required List<dynamic> attachments,
    String? inReplyTo,
  }) async {
    final toList = to.where((v) => v.trim().isNotEmpty).toList();
    final ccList = (cc ?? const []).where((v) => v.trim().isNotEmpty).toList();
    if (toList.isEmpty && ccList.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'missing recipients');
    }

    final object = <String, dynamic>{
      'type': 'Note',
      'id': objectId,
      'content': content,
      // The core keeps what an edit leaves out: what was removed is said.
      'summary': summary.trim(),
      'sensitive': sensitive,
      'attachment': attachments,
      if (inReplyTo != null && inReplyTo.trim().isNotEmpty)
        'inReplyTo': inReplyTo.trim(),
    };

    await _postOutbox({
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'Update',
      'actor': _me,
      'to': toList,
      if (ccList.isNotEmpty) 'cc': ccList,
      'object': object,
    });
  }

  Future<void> deleteNote({
    required String objectId,
    required List<String> to,
    List<String>? cc,
    String objectType = 'Note',
  }) async {
    final toList = to.where((v) => v.trim().isNotEmpty).toList();
    final ccList = (cc ?? const []).where((v) => v.trim().isNotEmpty).toList();
    if (toList.isEmpty && ccList.isEmpty) {
      throw CoreApiException(CoreApiErrorKind.badRequest, 'missing recipients');
    }

    final tombstone = {
      'id': objectId,
      'type': 'Tombstone',
      'formerType': objectType,
      'deleted': DateTime.now().toUtc().toIso8601String(),
    };

    await _postOutbox({
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'Delete',
      'actor': _me,
      'to': toList,
      if (ccList.isNotEmpty) 'cc': ccList,
      'object': tombstone,
    });
  }

  Future<void> boost({
    required String objectId,
    bool public = true,
  }) async {
    final followers = '$_me/followers';
    final to =
        public ? ['https://www.w3.org/ns/activitystreams#Public'] : [followers];
    final cc = public ? [followers] : null;

    await _postOutbox({
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'Announce',
      'actor': _me,
      'to': to,
      if (cc != null) 'cc': cc,
      'object': objectId,
    });
  }

  /// Starts a conference as host: the core creates the SFU and returns the
  /// offer the local client must apply.
  Future<ConferenceStart> startConference({
    required String threadId,
    String? roomId,
    String? hostPeerId,
    List<String>? members,
    String? media,
  }) async {
    final uri = _internal('/_fedi3/conference/start');
    final resp = await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'thread_id': threadId,
        if (roomId != null && roomId.isNotEmpty) 'room_id': roomId,
        if (hostPeerId != null && hostPeerId.isNotEmpty)
          'host_peer_id': hostPeerId,
        if (members != null && members.isNotEmpty) 'members': members,
        if (media != null) 'media': media,
      }),
      anySuccess: false,
      okStatus: const {200},
    );
    final map = _decodeMap(resp, 'conference start');
    return ConferenceStart(
      roomId: map['room_id']?.toString() ?? '',
      offer: map['offer']?.toString() ?? '',
    );
  }

  /// Joins a conference hosted by another account.
  Future<void> joinConference({
    required String threadId,
    required String roomId,
    required String hostActor,
    String? hostPeerId,
  }) async {
    final uri = _internal('/_fedi3/conference/join');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'thread_id': threadId,
        'room_id': roomId,
        'host_actor': hostActor,
        if (hostPeerId != null && hostPeerId.isNotEmpty)
          'host_peer_id': hostPeerId,
      }),
      anySuccess: true,
    );
  }

  /// Applies the answer produced by the local client.
  Future<void> answerConference({required String sdp, String? offerId}) async {
    final uri = _internal('/_fedi3/conference/answer');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'sdp': sdp,
        if (offerId != null) 'offer_id': offerId,
      }),
      anySuccess: true,
    );
  }

  /// Forwards a local ICE candidate to the conference host.
  Future<void> addConferenceCandidate({
    required Map<String, dynamic> candidate,
  }) async {
    final uri = _internal('/_fedi3/conference/candidate');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode({
        'candidate': candidate,
      }),
      anySuccess: true,
    );
  }

  /// Polls the conference: pending local candidates and the current state.
  /// [connected] tells the core that media flows, so that late signals do not
  /// look like a lost host.
  Future<ConferencePoll> pollConference({bool connected = false}) async {
    final uri =
        _internal('/_fedi3/conference/poll', {if (connected) 'connected': '1'});
    final resp = await _request(
      method: 'GET',
      uri: uri,
      headers: _internalHeaders,
      okStatus: const {200},
    );
    final map = _decodeMap(resp, 'conference poll');
    final rawState = map['state'];
    final state = rawState is Map
        ? ConferenceState.fromJson(rawState.cast<String, dynamic>())
        : const ConferenceState();
    final rawCandidates = map['candidates'];
    final candidates = rawCandidates is List
        ? rawCandidates
            .whereType<Map>()
            .map((m) => m.cast<String, dynamic>())
            .toList(growable: false)
        : const <Map<String, dynamic>>[];
    return ConferencePoll(state: state, candidates: candidates);
  }

  /// Leaves the conference and announces the end when hosting it.
  Future<void> leaveConference() async {
    final uri = _internal('/_fedi3/conference/leave');
    await _request(
      method: 'POST',
      uri: uri,
      headers: _jsonHeaders,
      body: jsonEncode(<String, dynamic>{}),
      anySuccess: true,
    );
  }

  /// Prepares the core to record a video message of this computer and returns
  /// the offer to answer with camera and microphone.
  Future<String> startVideoNote() async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/chat/video-note/start'),
      headers: _internalHeaders,
    );
    return _decodeMap(resp, 'video note')['offer']?.toString() ?? '';
  }

  /// Applies the answer and returns the ICE candidates of the core.
  Future<List<Map<String, dynamic>>> answerVideoNote(String sdp) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/chat/video-note/answer'),
      headers: _jsonHeaders,
      body: jsonEncode({'sdp': sdp}),
    );
    final raw = _decodeMap(resp, 'video note')['candidates'];
    return raw is List
        ? [
            for (final item in raw.whereType<Map>())
              item.cast<String, dynamic>()
          ]
        : const [];
  }

  /// Camera and microphone are ready: the core begins to write.
  Future<void> recordVideoNote() => _request(
        method: 'POST',
        uri: _internal('/_fedi3/chat/video-note/record'),
        headers: _internalHeaders,
      );

  /// Ends the recording and returns the WebM file, or null when no picture
  /// arrived. The core does not keep it.
  Future<Uint8List?> finishVideoNote() async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/chat/video-note/finish'),
      headers: _internalHeaders,
      okStatus: const {200, 204},
    );
    return resp.statusCode == 204 ? null : resp.bodyBytes;
  }

  Future<void> cancelVideoNote() => _request(
        method: 'POST',
        uri: _internal('/_fedi3/chat/video-note/cancel'),
        headers: _internalHeaders,
      );

  /// Starts a live broadcast: the core runs the SFU and returns the offer
  /// this client answers with its camera and microphone.
  Future<LiveStart> startLive(
      {String title = '', bool public = false, bool screen = false}) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/live/start'),
      headers: _jsonHeaders,
      body: jsonEncode({'title': title, 'public': public, 'screen': screen}),
      anySuccess: false,
      okStatus: const {200},
    );
    final map = _decodeMap(resp, 'live start');
    return LiveStart(
      liveId: map['live_id']?.toString() ?? '',
      hostActor: map['host_actor']?.toString() ?? _me,
      offer: map['offer']?.toString() ?? '',
    );
  }

  Future<void> _livePost(String path, Map<String, dynamic> body) async {
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/live/$path'),
      headers: _jsonHeaders,
      body: jsonEncode(body),
      anySuccess: false,
      okStatus: const {200},
    );
  }

  /// Ends the broadcast; every viewer is told.
  Future<void> stopLive() => _livePost('stop', const {});

  /// The recording of the last live this account hosted, or null.
  Future<Map<String, dynamic>?> fetchLiveReplay() async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/live/replay'),
      headers: _jsonHeaders,
      body: '{}',
      anySuccess: false,
      okStatus: const {200},
    );
    final replay = _decodeMap(resp, 'live replay')['replay'];
    return replay is Map ? replay.cast<String, dynamic>() : null;
  }

  /// The WebM file of part [index] of the last live.
  Future<Uint8List> fetchLiveReplayPart(int index) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/live/replay/part'),
      headers: _jsonHeaders,
      body: jsonEncode({'index': index}),
      anySuccess: false,
      okStatus: const {200},
    );
    return resp.bodyBytes;
  }

  /// Deletes the recording of the last live.
  Future<void> discardLiveReplay() => _livePost('replay/discard', const {});

  /// Moves, reshapes or hides the camera bubble of the local live.
  Future<void> setLiveLayout(LiveLayout layout) =>
      _livePost('layout', {'layout': layout.toJson()});

  /// Asks [hostActor] to let this account watch [liveId].
  Future<void> watchLive({required String hostActor, required String liveId}) =>
      _livePost('watch', {'host_actor': hostActor, 'live_id': liveId});

  /// Stops watching the current live.
  Future<void> leaveLive() => _livePost('leave', const {});

  Future<void> answerLive(String sdp) => _livePost('answer', {'sdp': sdp});

  Future<void> addLiveCandidate(Map<String, dynamic> candidate) =>
      _livePost('candidate', {'candidate': candidate});

  /// Sends a chat line, or a reaction when [reaction] is true, and returns the
  /// id the core gave the event so the caller can recognise its own echo.
  Future<String> sendLive(String text, {bool reaction = false}) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/live/send'),
      headers: _jsonHeaders,
      body: jsonEncode({'text': text, 'reaction': reaction}),
      anySuccess: false,
      okStatus: const {200},
    );
    return _decodeMap(resp, 'live send')['id']?.toString() ?? '';
  }

  /// Advances the live and returns its state with the events after [cursor].
  Future<LivePoll> pollLive({int cursor = 0}) async {
    final resp = await _request(
      method: 'POST',
      uri: _internal('/_fedi3/live/poll'),
      headers: _jsonHeaders,
      body: jsonEncode({'cursor': cursor}),
      okStatus: const {200},
    );
    return LivePoll.fromJson(_decodeMap(resp, 'live poll'));
  }

  /// Announces a live to followers (or to everyone when [public]). The
  /// core removes the announcement when the live ends.
  Future<void> announceLive({
    required String liveId,
    required String title,
    bool public = false,
  }) async {
    final followers = '$_me/followers';
    await _postOutbox({
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'Create',
      'actor': _me,
      'to': public
          ? ['https://www.w3.org/ns/activitystreams#Public']
          : [followers],
      if (public) 'cc': [followers],
      'object': {
        'type': 'Note',
        'fedi3MediaKind': 'live',
        'fedi3LiveId': liveId,
        'content': title,
      },
    });
  }

  /// Tells the account's other devices about a call on this one. Repeated
  /// while the call lasts: the core drops a call that stops reporting.
  Future<void> reportCall(
      {required String id, required String title, required bool active}) async {
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/devices/activity'),
      headers: _jsonHeaders,
      body: jsonEncode(
          {'kind': 'call', 'id': id, 'title': title, 'active': active}),
      anySuccess: false,
      okStatus: const {200},
    );
  }

  /// Stories and reels watched on any device of the account.
  Future<List<String>> fetchStoriesSeen() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/stories/seen'),
      headers: _jsonHeaders,
      okStatus: const {200},
    );
    final items = _decodeMap(resp, 'stories seen')['items'];
    return items is List ? items.whereType<String>().toList() : const [];
  }

  /// Views of a reel, or of a story of this account with who watched it. Null
  /// when they are not known.
  Future<PostViews?> fetchPostViews(String objectId) async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/views', {'object': objectId}),
      headers: _jsonHeaders,
      okStatus: const {200},
    );
    return PostViews.tryParse(_decodeMap(resp, 'views'));
  }

  Future<void> markStoriesSeen(List<String> ids) async {
    await _request(
      method: 'POST',
      uri: _internal('/_fedi3/stories/seen'),
      headers: _jsonHeaders,
      body: jsonEncode({'ids': ids}),
      anySuccess: false,
      okStatus: const {200},
    );
  }

  /// Calls running on the account's other devices, by title.
  Future<List<String>> fetchCallsOnOtherDevices() async {
    final resp = await _request(
      method: 'GET',
      uri: _internal('/_fedi3/devices/activity'),
      headers: _jsonHeaders,
      okStatus: const {200},
    );
    final remote = _decodeMap(resp, 'device activity')['remote'];
    if (remote is! List) return const [];
    return [
      for (final entry in remote.whereType<Map>())
        if (entry['activity']
            case {'kind': 'call', 'title': final Object title})
          title.toString(),
    ];
  }

  Future<void> like({
    required String objectId,
    required String objectActor,
  }) async {
    final toActor = objectActor.trim();
    if (toActor.isEmpty) {
      throw CoreApiException(
          CoreApiErrorKind.badRequest, 'missing object actor');
    }

    await _postOutbox({
      '@context': 'https://www.w3.org/ns/activitystreams',
      'type': 'Like',
      'actor': _me,
      'to': [toActor],
      'object': objectId,
    });
  }
}

/// Result of starting a live broadcast.
class LiveStart {
  const LiveStart(
      {required this.liveId, required this.hostActor, required this.offer});

  final String liveId;
  final String hostActor;
  final String offer;
}

/// One thing that happened during a live: a chat line, a reaction, a join or
/// a leave.
class LiveEvent {
  const LiveEvent({
    required this.id,
    required this.kind,
    required this.actor,
    this.text,
  });

  factory LiveEvent.fromJson(Map<String, dynamic> json) => LiveEvent(
        id: json['id']?.toString() ?? '',
        kind: json['kind']?.toString() ?? '',
        actor: json['actor']?.toString() ?? '',
        text: json['text']?.toString(),
      );

  final String id;
  final String kind;
  final String actor;
  final String? text;
}

/// State of the live this account hosts or watches.
class LivePoll {
  const LivePoll({
    this.active = false,
    this.role = '',
    this.liveId = '',
    this.hostActor = '',
    this.viewers = 0,
    this.viewerList = const [],
    this.ended,
    this.offer,
    this.events = const [],
    this.cursor = 0,
    this.candidates = const [],
    this.connected = false,
    this.layout,
  });

  factory LivePoll.fromJson(Map<String, dynamic> json) {
    List<T> list<T>(Object? raw, T? Function(Object?) map) => raw is List
        ? raw.map(map).whereType<T>().toList(growable: false)
        : const [];
    return LivePoll(
      active: json['active'] == true,
      role: json['role']?.toString() ?? '',
      liveId: json['live_id']?.toString() ?? '',
      hostActor: json['host_actor']?.toString() ?? '',
      viewers: (json['viewers'] as num?)?.toInt() ?? 0,
      viewerList: list(json['viewer_list'], (v) => v?.toString()),
      ended: json['ended']?.toString(),
      offer: json['offer']?.toString(),
      events: list(
          json['events'],
          (e) =>
              e is Map ? LiveEvent.fromJson(e.cast<String, dynamic>()) : null),
      cursor: (json['cursor'] as num?)?.toInt() ?? 0,
      candidates: list(json['candidates'],
          (c) => c is Map ? c.cast<String, dynamic>() : null),
      connected: json['connected'] == true,
      layout: json['layout'] is Map
          ? LiveLayout.fromJson((json['layout'] as Map).cast<String, dynamic>())
          : null,
    );
  }

  final bool active;

  /// `host` or `viewer`.
  final String role;
  final String liveId;
  final String hostActor;
  final int viewers;
  final List<String> viewerList;

  /// Why a watched live is over: `ended`, `full`, `forbidden`, `host_lost`.
  final String? ended;
  final String? offer;
  final List<LiveEvent> events;
  final int cursor;
  final List<Map<String, dynamic>> candidates;
  final bool connected;

  /// Screen layout of the live; null from cores before 0.12.10.
  final LiveLayout? layout;
}

/// Result of starting a conference as host.
class ConferenceStart {
  const ConferenceStart({required this.roomId, required this.offer});

  final String roomId;
  final String offer;
}

/// Conference state exposed by the core.
class ConferenceState {
  const ConferenceState({
    this.active = false,
    this.roomId = '',
    this.threadId = '',
    this.role = '',
    this.hostPeerId = '',
    this.participants = const [],
    this.offer,
    this.offerId,
    this.connection,
    this.endedReason,
    this.e2e = false,
  });

  final bool active;
  final String roomId;
  final String threadId;
  final String role;
  final String hostPeerId;
  final List<String> participants;
  final String? offer;

  /// Name of [offer], repeated with its answer.
  final String? offerId;

  /// Changes when the client has to start from a new peer connection.
  final String? connection;

  /// Why the room is not active any more: `ended` or `unreachable`.
  final String? endedReason;
  final bool e2e;

  factory ConferenceState.fromJson(Map<String, dynamic> json) {
    final raw = json['participants'];
    final participants = raw is List
        ? raw.map((e) => e.toString()).where((e) => e.isNotEmpty).toList()
        : const <String>[];
    final offer = json['offer']?.toString();
    return ConferenceState(
      active: json['active'] == true,
      roomId: json['room_id']?.toString() ?? '',
      threadId: json['thread_id']?.toString() ?? '',
      role: json['role']?.toString() ?? '',
      hostPeerId: json['host_peer_id']?.toString() ?? '',
      participants: participants,
      offer: offer == null || offer.isEmpty ? null : offer,
      offerId: json['offer_id']?.toString(),
      connection: json['connection']?.toString(),
      endedReason: json['ended_reason']?.toString(),
      e2e: json['e2e'] == true,
    );
  }
}

/// Poll result: the state plus the ICE candidates the local client must add.
class ConferencePoll {
  const ConferencePoll({required this.state, required this.candidates});

  final ConferenceState state;
  final List<Map<String, dynamic>> candidates;
}

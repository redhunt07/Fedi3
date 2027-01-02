/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:collection';
import 'dart:convert';
import 'dart:typed_data';

import 'package:html/parser.dart' show parse;
import 'package:http/http.dart' as http;

import '../core/core_http.dart';
import '../utils/html_entities.dart';
import '../utils/page_video.dart';
import 'public_web_address.dart';
import 'web_video_service.dart';

class LinkPreview {
  LinkPreview({
    required this.url,
    required this.title,
    required this.description,
    required this.imageUrl,
    required this.siteName,
    this.webVideo,
    this.videoUrl,
  });

  final String url;
  final String title;
  final String description;
  final String imageUrl;
  final String siteName;

  /// Video of a known site: its stream is looked for when somebody plays it.
  final WebVideo? webVideo;

  /// Direct address of the video of the page, or of [url] itself when it is a
  /// video file.
  final String? videoUrl;
}

class LinkPreviewRepository {
  LinkPreviewRepository._();

  static final LinkPreviewRepository instance = LinkPreviewRepository._();

  http.Client get _client => CoreHttp.client;

  final LinkedHashMap<String, LinkPreview> _cache = LinkedHashMap();
  final LinkedHashMap<String, Future<LinkPreview?>> _inflight = LinkedHashMap();

  int maxCacheEntries = 256;

  Future<LinkPreview?> get(String url) async {
    final u = url.trim();
    if (u.isEmpty) return null;

    final cached = _cache[u];
    if (cached != null) {
      _cache.remove(u);
      _cache[u] = cached;
      return cached;
    }

    final existing = _inflight[u];
    if (existing != null) return existing;

    final fut = _fetch(u);
    _inflight[u] = fut;
    try {
      final p = await fut;
      if (p != null) _remember(u, p);
      return p;
    } finally {
      _inflight.remove(u);
    }
  }

  Future<LinkPreview?> _fetch(String url) async {
    final uri = Uri.tryParse(url);
    if (uri == null || !isPublicWebAddress(uri)) return null;

    final known = WebVideo.of(uri);
    if (known?.host == WebVideoHost.youtube) {
      return await _fetchYouTubeOEmbed(url, known!) ??
          _youtubeFallback(url, known);
    }

    // A direct video URL needs no page download; media_kit can open it.
    if (looksLikeVideoFile(uri.path)) {
      final name = uri.pathSegments.isNotEmpty
          ? Uri.decodeComponent(uri.pathSegments.last)
          : url;
      return LinkPreview(
        url: url,
        title: name,
        description: '',
        imageUrl: '',
        siteName: uri.host,
        videoUrl: url,
      );
    }

    final page = await _downloadPage(uri);
    if (page == null) return null;
    final (html, pageUri) = page;

    final meta = _metaTags(html);
    final title = _text(meta['og:title'] ?? _titleTag(html));
    final description = _text(meta['og:description'] ?? meta['description']);
    final imageUrl = _publicUrl(meta['og:image'], pageUri) ?? '';
    final siteName = _text(meta['og:site_name']);
    final webVideo = known ??
        WebVideo.of(pageUri,
            peertube: meta['og:platform']?.toLowerCase() == 'peertube');
    final videoUrl =
        videoInPage(html, resolve: (raw) => _publicUrl(raw, pageUri)) ?? '';

    if (title.isEmpty &&
        description.isEmpty &&
        imageUrl.isEmpty &&
        videoUrl.isEmpty) {
      return null;
    }
    return LinkPreview(
      url: url,
      title: title,
      description: description,
      imageUrl: imageUrl,
      siteName: siteName,
      webVideo: webVideo,
      videoUrl: videoUrl.isEmpty ? null : videoUrl,
    );
  }

  /// The picture of a page, for the card that travels with a chat message.
  Future<Uint8List?> picture(String url) async {
    final uri = Uri.tryParse(url);
    if (uri == null) return null;
    final found = await _download(uri,
        accept: 'image/jpeg,image/png,image/webp,image/gif',
        wanted: (type) => type.startsWith('image/'),
        maxBytes: _maxPictureBytes + 1);
    if (found == null || found.$1.length > _maxPictureBytes) return null;
    return Uint8List.fromList(found.$1);
  }

  static const int _maxPictureBytes = 5 * 1024 * 1024;
  static const int _maxPageBytes = 256 * 1024;
  static const int _maxRedirects = 5;

  /// The start of the page at [uri] and the address it was read from.
  Future<(String, Uri)?> _downloadPage(Uri uri) async {
    final found = await _download(uri,
        accept: 'text/html,application/xhtml+xml',
        wanted: (type) =>
            type.contains('text/html') ||
            type.contains('application/xhtml+xml'),
        maxBytes: _maxPageBytes);
    return found == null ? null : (_decodeBestEffort(found.$1), found.$2);
  }

  /// At most [maxBytes] of what is at [uri]. Each redirect is checked before it
  /// is followed, because the link was written by somebody else.
  Future<(List<int>, Uri)?> _download(
    Uri uri, {
    required String accept,
    required bool Function(String type) wanted,
    required int maxBytes,
  }) async {
    final clock = Stopwatch()..start();
    Duration left() => CoreHttp.totalTimeout - clock.elapsed;
    var current = uri;
    try {
      for (var hop = 0; hop <= _maxRedirects; hop++) {
        if (!isPublicWebAddress(current)) return null;
        final request = http.Request('GET', current)
          ..followRedirects = false
          ..headers.addAll({
            'Accept': accept,
            'User-Agent': 'Fedi3/0.1 (+https://fedi3)',
          });
        final resp = await _client.send(request).timeout(left());
        final location = resp.headers['location'];
        final redirected =
            const {301, 302, 303, 307, 308}.contains(resp.statusCode);
        final type = (resp.headers['content-type'] ?? '').toLowerCase();
        final found =
            resp.statusCode >= 200 && resp.statusCode < 300 && wanted(type);
        if (!found) {
          // Nothing of this answer is needed: let the connection go.
          await resp.stream.listen(null).cancel();
          if (!redirected || location == null) return null;
          current = current.resolve(location);
          continue;
        }
        final bytes = <int>[];
        await for (final chunk in resp.stream.timeout(left())) {
          bytes.addAll(chunk);
          if (bytes.length >= maxBytes) break;
          if (left().isNegative) return null;
        }
        return (
          bytes.length > maxBytes ? bytes.sublist(0, maxBytes) : bytes,
          current
        );
      }
    } catch (_) {
      return null;
    }
    return null;
  }

  Future<LinkPreview?> _fetchYouTubeOEmbed(String url, WebVideo video) async {
    final apiUrl = Uri.parse(
      'https://www.youtube.com/oembed?url=${Uri.encodeComponent(url)}&format=json',
    );
    try {
      final resp = await _client.get(
        apiUrl,
        headers: const {
          'Accept': 'application/json, */*',
          'User-Agent': 'Fedi3/0.1 (+https://fedi3)',
        },
      ).timeout(CoreHttp.totalTimeout);
      if (resp.statusCode < 200 || resp.statusCode >= 300) return null;
      final map = jsonDecode(resp.body);
      if (map is! Map) return null;
      final title = (map['title'] as String?)?.trim() ?? '';
      final author = (map['author_name'] as String?)?.trim() ?? '';
      final thumb = (map['thumbnail_url'] as String?)?.trim() ?? '';
      if (title.isEmpty && thumb.isEmpty) return null;
      return LinkPreview(
        url: url,
        title: title,
        description: author,
        imageUrl: thumb,
        siteName: 'YouTube',
        webVideo: video,
      );
    } catch (_) {
      return null;
    }
  }

  LinkPreview _youtubeFallback(String url, WebVideo video) {
    final img = 'https://i.ytimg.com/vi/${video.id}/hqdefault.jpg';
    return LinkPreview(
      url: url,
      title: '',
      description: '',
      imageUrl: img,
      siteName: 'YouTube',
      webVideo: video,
    );
  }

  static String? _publicUrl(String? raw, Uri base) {
    final value = raw?.trim() ?? '';
    if (value.isEmpty) return null;
    final parsed = Uri.tryParse(value);
    if (parsed == null) return null;
    final resolved = base.resolveUri(parsed);
    return isPublicWebAddress(resolved) ? resolved.toString() : null;
  }

  static String _decodeBestEffort(List<int> bytes) {
    try {
      return utf8.decode(bytes, allowMalformed: true);
    } catch (_) {
      return latin1.decode(bytes, allowInvalid: true);
    }
  }

  static String? _titleTag(String html) {
    final m = RegExp(r'<title[^>]*>([^<]{1,300})</title>', caseSensitive: false)
        .firstMatch(html);
    return m?.group(1);
  }

  /// The `<meta>` tags of the page by property or name. The first one wins.
  static Map<String, String> _metaTags(String html) {
    final end = html.toLowerCase().indexOf('</head>');
    final head = parse(end < 0 ? html : html.substring(0, end));
    final out = <String, String>{};
    for (final tag in head.querySelectorAll('meta')) {
      final value = tag.attributes['content']?.trim() ?? '';
      if (value.isEmpty) continue;
      for (final attribute in const ['property', 'name']) {
        final key = tag.attributes[attribute]?.trim().toLowerCase() ?? '';
        if (key.isNotEmpty) out.putIfAbsent(key, () => value);
      }
    }
    return out;
  }

  static String _text(String? raw) {
    final text = decodeHtmlEntities(raw ?? '').trim();
    return text.length > 600 ? '${text.substring(0, 600)}…' : text;
  }

  void _remember(String url, LinkPreview preview) {
    _cache[url] = preview;
    while (_cache.length > maxCacheEntries) {
      _cache.remove(_cache.keys.first);
    }
  }
}

import '../core/core_http.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:collection';
import 'dart:convert';

import 'package:http/http.dart' as http;

class LinkPreview {
  LinkPreview({
    required this.url,
    required this.title,
    required this.description,
    required this.imageUrl,
    required this.siteName,
    this.playerUrl,
    this.youtubeVideoId,
    this.videoUrl,
  });

  final String url;
  final String title;
  final String description;
  final String imageUrl;
  final String siteName;
  final String? playerUrl;
  final String? youtubeVideoId;

  /// Direct stream URL scraped from the page (or the URL itself when it points
  /// at a video file). YouTube links resolve it lazily in the player card.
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
    if (uri == null || uri.host.isEmpty) return null;

    final ytId = _extractYoutubeId(uri);
    if (ytId != null && ytId.isNotEmpty) {
      final summary = await _fetchYouTubeOEmbed(url, ytId);
      return summary ?? _youtubeFallback(url, ytId);
    }

    // A direct video URL needs no page download; media_kit can open it.
    if (_looksLikeVideoFile(uri.path)) {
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

    http.Response resp;
    try {
      resp = await _client.get(
        uri,
        headers: const {
          'Accept': 'text/html,application/xhtml+xml',
          'User-Agent': 'Fedi3/0.1 (+https://fedi3)',
        },
      ).timeout(CoreHttp.totalTimeout);
    } catch (_) {
      return null;
    }

    if (resp.statusCode < 200 || resp.statusCode >= 300) return null;
    final ct = (resp.headers['content-type'] ?? '').toLowerCase();
    if (!ct.contains('text/html') && !ct.contains('application/xhtml+xml')) {
      return null;
    }

    // Avoid keeping huge documents in memory.
    final bytes = resp.bodyBytes;
    const max = 256 * 1024;
    final clipped = bytes.length > max ? bytes.sublist(0, max) : bytes;
    final html = _decodeBestEffort(clipped);

    final title =
        _firstMeta(html, property: 'og:title') ?? _titleTag(html) ?? '';
    final description = _firstMeta(html, property: 'og:description') ??
        _firstMeta(html, name: 'description') ??
        '';
    final imageUrl = _firstMeta(html, property: 'og:image') ?? '';
    final siteName = _firstMeta(html, property: 'og:site_name') ?? '';
    final videoUrl = _videoUrlFromHtml(html, uri) ?? '';

    if (title.isEmpty &&
        description.isEmpty &&
        imageUrl.isEmpty &&
        videoUrl.isEmpty) {
      return null;
    }
    return LinkPreview(
      url: url,
      title: _decodeHtmlEntities(title).trim(),
      description: _decodeHtmlEntities(description).trim(),
      imageUrl: imageUrl.trim(),
      siteName: _decodeHtmlEntities(siteName).trim(),
      videoUrl: videoUrl.isEmpty ? null : videoUrl,
    );
  }

  Future<LinkPreview?> _fetchYouTubeOEmbed(String url, String videoId) async {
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
        playerUrl: 'https://www.youtube.com/embed/$videoId',
        youtubeVideoId: videoId,
      );
    } catch (_) {
      return null;
    }
  }

  LinkPreview _youtubeFallback(String url, String videoId) {
    final img = 'https://i.ytimg.com/vi/$videoId/hqdefault.jpg';
    return LinkPreview(
      url: url,
      title: '',
      description: '',
      imageUrl: img,
      siteName: 'YouTube',
      playerUrl: 'https://www.youtube.com/embed/$videoId',
      youtubeVideoId: videoId,
    );
  }

  String? _extractYoutubeId(Uri uri) {
    final host = uri.host.toLowerCase();
    if (host == 'youtu.be' || host.endsWith('.youtu.be')) {
      final seg = uri.pathSegments;
      if (seg.isEmpty) return null;
      final id = seg.first.trim();
      return id.isEmpty ? null : id;
    }
    if (host.contains('youtube.com')) {
      final v = uri.queryParameters['v']?.trim();
      if (v != null && v.isNotEmpty) return v;
      // /shorts/<id>
      final seg = uri.pathSegments;
      final i = seg.indexOf('shorts');
      if (i >= 0 && i + 1 < seg.length) {
        final id = seg[i + 1].trim();
        if (id.isNotEmpty) return id;
      }
      // /v/<id>
      final vi = seg.indexOf('v');
      if (vi >= 0 && vi + 1 < seg.length) {
        final id = seg[vi + 1].trim();
        if (id.isNotEmpty) return id;
      }
      // /e/<id>
      final ei = seg.indexOf('e');
      if (ei >= 0 && ei + 1 < seg.length) {
        final id = seg[ei + 1].trim();
        if (id.isNotEmpty) return id;
      }
      // /embed/<id>
      final e = seg.indexOf('embed');
      if (e >= 0 && e + 1 < seg.length) {
        final id = seg[e + 1].trim();
        if (id.isNotEmpty) return id;
      }
    }
    return null;
  }

  static bool _looksLikeVideoFile(String path) {
    final p = path.toLowerCase();
    return p.endsWith('.mp4') ||
        p.endsWith('.webm') ||
        p.endsWith('.mov') ||
        p.endsWith('.m4v') ||
        p.endsWith('.ogv') ||
        p.endsWith('.mkv') ||
        p.endsWith('.m3u8') ||
        p.endsWith('.mpd');
  }

  static String? _videoUrlFromHtml(String html, Uri base) {
    String? resolve(String? raw) {
      final value = raw?.trim() ?? '';
      if (value.isEmpty) return null;
      if (value.startsWith('//')) return '${base.scheme}:$value';
      final parsed = Uri.tryParse(value);
      if (parsed == null) return null;
      final resolved = parsed.hasScheme ? parsed : base.resolveUri(parsed);
      if (resolved.scheme != 'http' && resolved.scheme != 'https') return null;
      return resolved.toString();
    }

    for (final key in const [
      'og:video:secure_url',
      'og:video:url',
      'og:video',
      'twitter:player:stream',
    ]) {
      final patterns = [
        RegExp(
          '<meta[^>]+(?:property|name)=["\']${RegExp.escape(key)}["\'][^>]*content=["\']([^"\']+)["\']',
          caseSensitive: false,
        ),
        RegExp(
          '<meta[^>]+content=["\']([^"\']+)["\'][^>]*(?:property|name)=["\']${RegExp.escape(key)}["\']',
          caseSensitive: false,
        ),
      ];
      for (final re in patterns) {
        final m = re.firstMatch(html);
        if (m != null) {
          final resolved = resolve(m.group(1));
          if (resolved != null) return resolved;
        }
      }
    }

    final videoSrc = RegExp(
      '<video[^>]+src=["\']([^"\']+)["\']',
      caseSensitive: false,
    ).firstMatch(html);
    if (videoSrc != null) {
      final resolved = resolve(videoSrc.group(1));
      if (resolved != null) return resolved;
    }
    final sourceSrc = RegExp(
      '<source[^>]+src=["\']([^"\']+)["\']',
      caseSensitive: false,
    ).firstMatch(html);
    if (sourceSrc != null) {
      final resolved = resolve(sourceSrc.group(1));
      if (resolved != null) return resolved;
    }

    final jsonLd = RegExp(r'"contentUrl"\s*:\s*"([^"]+)"').firstMatch(html);
    if (jsonLd != null) return resolve(jsonLd.group(1));
    return null;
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

  static String? _firstMeta(String html, {String? property, String? name}) {
    final key = (property ?? name ?? '').trim();
    if (key.isEmpty) return null;
    final re = RegExp(
      property != null
          ? '(<meta[^>]+property=["\']${RegExp.escape(key)}["\'][^>]+>)'
          : '(<meta[^>]+name=["\']${RegExp.escape(key)}["\'][^>]+>)',
      caseSensitive: false,
    );
    final tag = re.firstMatch(html)?.group(1);
    if (tag == null) return null;
    final cm = RegExp("content=[\"']([^\"']{1,600})[\"']", caseSensitive: false)
        .firstMatch(tag);
    return cm?.group(1);
  }

  static String _decodeHtmlEntities(String s) {
    // Minimal decoding for common entities found in meta tags.
    return s
        .replaceAll('&amp;', '&')
        .replaceAll('&quot;', '"')
        .replaceAll('&apos;', "'")
        .replaceAll('&#39;', "'")
        .replaceAll('&#039;', "'")
        .replaceAll('&amp;#039;', "'")
        .replaceAll('&lt;', '<')
        .replaceAll('&gt;', '>');
  }

  void _remember(String url, LinkPreview preview) {
    _cache[url] = preview;
    while (_cache.length > maxCacheEntries) {
      _cache.remove(_cache.keys.first);
    }
  }
}

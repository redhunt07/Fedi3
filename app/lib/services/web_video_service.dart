/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';

import 'package:html/parser.dart' as html_parser;
import 'package:youtube_explode_dart/youtube_explode_dart.dart';
import '../core/core_http.dart';

/// A playable web video resolved from a page URL.
class WebVideoSource {
  const WebVideoSource({
    required this.streamUrl,
    required this.posterUrl,
    required this.title,
    required this.provider,
  });

  final String streamUrl;
  final String posterUrl;
  final String title;
  final String provider;
}

/// Reverse-scrapes web video pages so Fedi3 can play them with its own
/// media_kit player instead of opening a browser or a third-party embed.
///
/// Supported inputs: YouTube (InnerTube player API), Vimeo (player config),
/// pages exposing `<video>`/`og:video`, and direct video file URLs.
class WebVideoService {
  WebVideoService._();

  static final WebVideoService instance = WebVideoService._();

  static const String _userAgent =
      'Mozilla/5.0 (Linux; Android 13; Fedi3) AppleWebKit/537.36 '
      '(KHTML, like Gecko) Chrome/124.0 Safari/537.36';

  final Map<String, WebVideoSource?> _cache = {};
  final Map<String, Future<WebVideoSource?>> _inflight = {};
  YoutubeExplode? _youtubeExplodeClient;

  Future<WebVideoSource?> resolve(String url) async {
    final u = url.trim();
    if (u.isEmpty) return null;
    if (_cache.containsKey(u)) return _cache[u];
    final pending = _inflight[u];
    if (pending != null) return pending;
    final future = _resolve(u);
    _inflight[u] = future;
    try {
      final source = await future;
      _cache[u] = source;
      return source;
    } finally {
      _inflight.remove(u);
    }
  }

  Future<WebVideoSource?> _resolve(String url) async {
    final uri = Uri.tryParse(url);
    if (uri == null || uri.host.isEmpty) return null;

    final youtubeId = _youtubeId(uri);
    if (youtubeId != null) return _youtube(youtubeId);

    final vimeoId = _vimeoId(uri);
    if (vimeoId != null) return _vimeo(vimeoId);

    if (_looksLikeVideoFile(uri.path)) {
      return WebVideoSource(
        streamUrl: url,
        posterUrl: '',
        title: uri.pathSegments.isNotEmpty ? uri.pathSegments.last : url,
        provider: uri.host,
      );
    }

    // Some servers expose a direct video body without a file extension.
    try {
      final head = await CoreHttp.client.head(uri, headers: const {
        'User-Agent': _userAgent
      }).timeout(const Duration(seconds: 8));
      final ct = (head.headers['content-type'] ?? '').toLowerCase();
      if (ct.startsWith('video/')) {
        return WebVideoSource(
          streamUrl: url,
          posterUrl: '',
          title: uri.pathSegments.isNotEmpty ? uri.pathSegments.last : url,
          provider: uri.host,
        );
      }
    } catch (_) {
      // HEAD may be unsupported; continue with HTML scraping.
    }

    return _page(url, uri);
  }

  Future<WebVideoSource?> _youtube(String id) async {
    final extracted = await _youtubeWithLibrary(id);
    if (extracted != null) return extracted;
    return _youtubeWithInnerTube(id);
  }

  /// Primary extractor: handles signature ciphers and JS challenges.
  Future<WebVideoSource?> _youtubeWithLibrary(String id) async {
    try {
      final client = _youtubeExplodeClient ??= YoutubeExplode();
      final manifest = await client.videos.streamsClient.getManifest(id);
      String? stream;
      if (manifest.muxed.isNotEmpty) {
        var best = manifest.muxed.first;
        for (final candidate in manifest.muxed) {
          if (candidate.videoQuality.index > best.videoQuality.index) {
            best = candidate;
          }
        }
        stream = best.url.toString();
      } else if (manifest.hls.isNotEmpty) {
        stream = manifest.hls.first.url.toString();
      } else if (manifest.videoOnly.isNotEmpty) {
        var best = manifest.videoOnly.first;
        for (final candidate in manifest.videoOnly) {
          if (candidate.videoQuality.index > best.videoQuality.index) {
            best = candidate;
          }
        }
        stream = best.url.toString();
      }
      if (stream == null || stream.isEmpty) return null;
      return WebVideoSource(
        streamUrl: stream,
        posterUrl: 'https://i.ytimg.com/vi/$id/hqdefault.jpg',
        title: '',
        provider: 'YouTube',
      );
    } catch (_) {
      return null;
    }
  }

  Future<WebVideoSource?> _youtubeWithInnerTube(String id) async {
    const endpoint = 'https://www.youtube.com/youtubei/v1/player';
    final payload = {
      'context': {
        'client': {
          'clientName': 'ANDROID_VR',
          'clientVersion': '1.60.19',
          'androidSdkVersion': 30,
          'hl': 'en',
          'gl': 'US',
        },
      },
      'videoId': id,
      'contentCheckOk': true,
      'racyCheckOk': true,
    };
    try {
      final resp = await CoreHttp.client
          .post(
            Uri.parse(endpoint),
            headers: const {
              'Content-Type': 'application/json',
              'User-Agent': _userAgent,
            },
            body: jsonEncode(payload),
          )
          .timeout(CoreHttp.totalTimeout);
      if (resp.statusCode < 200 || resp.statusCode >= 300) return null;
      final map = jsonDecode(resp.body);
      if (map is! Map) return null;
      final details = map['videoDetails'];
      final streaming = map['streamingData'];
      if (streaming is! Map) return null;
      final title =
          details is Map ? (details['title'] as String?)?.trim() ?? '' : '';

      Map? best;
      int bestScore = -1;
      void consider(dynamic raw, {required bool requireAudio}) {
        if (raw is! Map) return;
        final mime = (raw['mimeType'] as String?)?.toLowerCase() ?? '';
        if (!mime.contains('video')) return;
        final hasAudio = mime.contains('audio');
        if (requireAudio && !hasAudio) return;
        final bitrate = (raw['bitrate'] as num?)?.toInt() ?? 0;
        final height = _qualityHeight(raw);
        final score = (hasAudio ? 100000000 : 0) + height * 1000 + bitrate;
        if (score > bestScore) {
          bestScore = score;
          best = raw;
        }
      }

      final formats = streaming['formats'];
      if (formats is List) {
        for (final f in formats) {
          consider(f, requireAudio: true);
        }
      }
      if (best == null) {
        final adaptive = streaming['adaptiveFormats'];
        if (adaptive is List) {
          for (final f in adaptive) {
            consider(f, requireAudio: false);
          }
        }
      }
      final streamUrl = best?['url'] as String?;
      if (streamUrl == null || streamUrl.isEmpty) return null;
      return WebVideoSource(
        streamUrl: streamUrl,
        posterUrl: 'https://i.ytimg.com/vi/$id/hqdefault.jpg',
        title: title,
        provider: 'YouTube',
      );
    } catch (_) {
      return null;
    }
  }

  int _qualityHeight(Map format) {
    final label = (format['qualityLabel'] as String?) ?? '';
    final m = RegExp(r'(\d+)p').firstMatch(label);
    if (m != null) return int.tryParse(m.group(1)!) ?? 0;
    final height = (format['height'] as num?)?.toInt() ?? 0;
    return height;
  }

  Future<WebVideoSource?> _vimeo(String id) async {
    try {
      final resp = await CoreHttp.client.get(
        Uri.parse('https://player.vimeo.com/video/$id/config'),
        headers: const {'User-Agent': _userAgent},
      ).timeout(CoreHttp.totalTimeout);
      if (resp.statusCode < 200 || resp.statusCode >= 300) return null;
      final map = jsonDecode(resp.body);
      if (map is! Map) return null;
      final request = map['request'];
      final files = request is Map ? request['files'] : null;
      final progressive = files is Map ? files['progressive'] : null;
      if (progressive is! List) return null;
      Map? best;
      int bestHeight = -1;
      for (final raw in progressive) {
        if (raw is! Map) continue;
        final height = (raw['height'] as num?)?.toInt() ?? 0;
        if (height > bestHeight) {
          bestHeight = height;
          best = raw;
        }
      }
      final stream = best?['url'] as String?;
      if (stream == null || stream.isEmpty) return null;
      final video = map['video'];
      final title =
          video is Map ? (video['title'] as String?)?.trim() ?? '' : '';
      final thumbs = video is Map ? video['thumbs'] : null;
      String poster = '';
      if (thumbs is Map && thumbs.isNotEmpty) {
        final last = thumbs.values.last;
        if (last is String) {
          poster = last;
        }
      }
      return WebVideoSource(
        streamUrl: stream,
        posterUrl: poster,
        title: title,
        provider: 'Vimeo',
      );
    } catch (_) {
      return null;
    }
  }

  Future<WebVideoSource?> _page(String url, Uri uri) async {
    try {
      final resp = await CoreHttp.client.get(
        uri,
        headers: const {
          'Accept': 'text/html,application/xhtml+xml',
          'User-Agent': _userAgent,
        },
      ).timeout(CoreHttp.totalTimeout);
      if (resp.statusCode < 200 || resp.statusCode >= 300) return null;
      final ct = (resp.headers['content-type'] ?? '').toLowerCase();
      if (!ct.contains('text/html') && !ct.contains('application/xhtml+xml')) {
        return null;
      }
      final bytes = resp.bodyBytes;
      const max = 512 * 1024;
      final clipped = bytes.length > max ? bytes.sublist(0, max) : bytes;
      final html = utf8.decode(clipped, allowMalformed: true);
      final doc = html_parser.parse(html);
      final title = _meta(doc, 'og:title') ??
          _meta(doc, 'twitter:title') ??
          doc.querySelector('title')?.text.trim() ??
          '';
      final poster = _resolveUrl(
            _meta(doc, 'og:image') ?? _meta(doc, 'twitter:image') ?? '',
            uri,
          ) ??
          '';

      String? video;
      for (final property in [
        'og:video:secure_url',
        'og:video:url',
        'og:video',
        'twitter:player:stream',
      ]) {
        final candidate = _meta(doc, property);
        if (candidate != null && candidate.trim().isNotEmpty) {
          video = _resolveUrl(candidate, uri);
          if (video != null && _looksLikeVideoFile(Uri.parse(video).path)) {
            break;
          }
        }
      }
      video ??= _videoElement(doc, uri);
      video ??= _jsonLdContentUrl(html, uri);
      if (video == null) return null;
      return WebVideoSource(
        streamUrl: video,
        posterUrl: poster,
        title: title,
        provider: uri.host,
      );
    } catch (_) {
      return null;
    }
  }

  String? _meta(dynamic doc, String key) {
    final element = doc.querySelector(
      'meta[property="$key"], meta[name="$key"]',
    );
    final content = element?.attributes['content']?.trim();
    return (content == null || content.isEmpty) ? null : content;
  }

  String? _videoElement(dynamic doc, Uri base) {
    final video = doc.querySelector('video');
    if (video != null) {
      final src = video.attributes['src']?.trim();
      if (src != null && src.isNotEmpty) return _resolveUrl(src, base);
      for (final source in video.querySelectorAll('source')) {
        final candidate = source.attributes['src']?.trim();
        if (candidate == null || candidate.isEmpty) continue;
        final resolved = _resolveUrl(candidate, base);
        if (resolved != null) return resolved;
      }
    }
    return null;
  }

  String? _jsonLdContentUrl(String html, Uri base) {
    final m = RegExp(r'"contentUrl"\s*:\s*"([^"]+)"').firstMatch(html);
    if (m == null) return null;
    return _resolveUrl(m.group(1)!, base);
  }

  String? _resolveUrl(String raw, Uri base) {
    final value = raw.trim();
    if (value.isEmpty) return null;
    if (value.startsWith('//')) return '${base.scheme}:$value';
    final parsed = Uri.tryParse(value);
    if (parsed == null) return null;
    final resolved = parsed.hasScheme ? parsed : base.resolveUri(parsed);
    if (resolved.scheme != 'http' && resolved.scheme != 'https') return null;
    return resolved.toString();
  }

  bool _looksLikeVideoFile(String path) {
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

  String? _youtubeId(Uri uri) {
    final host = uri.host.toLowerCase();
    if (host == 'youtu.be') {
      return uri.pathSegments.isNotEmpty ? uri.pathSegments.first : null;
    }
    if (!host.contains('youtube.com')) return null;
    final v = uri.queryParameters['v']?.trim();
    if (v != null && v.isNotEmpty) return v;
    final seg = uri.pathSegments;
    for (final key in ['shorts', 'embed', 'v', 'e']) {
      final i = seg.indexOf(key);
      if (i >= 0 && i + 1 < seg.length) return seg[i + 1];
    }
    return null;
  }

  String? _vimeoId(Uri uri) {
    final host = uri.host.toLowerCase();
    if (!host.contains('vimeo.com')) return null;
    for (final segment in uri.pathSegments.reversed) {
      if (RegExp(r'^\d+$').hasMatch(segment)) return segment;
    }
    return null;
  }
}

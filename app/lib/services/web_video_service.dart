/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:http/http.dart' as http;

import '../core/core_http.dart';
import 'public_web_address.dart';

enum WebVideoHost { youtube, vimeo, dailymotion, peertube }

/// A video on a site that shows it in a web player of its own.
class WebVideo {
  const WebVideo(this.host, this.id, this.page);

  final WebVideoHost host;
  final String id;
  final Uri page;

  /// The video shown by [page], if its site is one of [WebVideoHost]. A
  /// PeerTube server can have any name: the page itself says it is one.
  static WebVideo? of(Uri page, {bool peertube = false}) {
    final host = page.host.toLowerCase();
    final path = page.pathSegments.where((s) => s.isNotEmpty).toList();
    bool on(String site) => host == site || host.endsWith('.$site');
    String? after(Set<String> names) {
      final i = path.indexWhere(names.contains);
      return i >= 0 && i + 1 < path.length ? path[i + 1] : null;
    }

    WebVideo? video(WebVideoHost host, String? id, String form) =>
        id != null && RegExp('^$form\$').hasMatch(id)
            ? WebVideo(host, id, page)
            : null;

    if (on('youtu.be')) {
      return video(WebVideoHost.youtube, path.firstOrNull, r'[\w-]{6,20}');
    }
    if (on('youtube.com') || on('youtube-nocookie.com')) {
      final id = page.queryParameters['v'] ??
          after(const {'shorts', 'live', 'embed', 'v', 'e'});
      return video(WebVideoHost.youtube, id, r'[\w-]{6,20}');
    }
    if (on('vimeo.com')) {
      final id = path.where(RegExp(r'^\d+$').hasMatch).lastOrNull;
      return video(WebVideoHost.vimeo, id, r'\d+');
    }
    if (on('dai.ly')) {
      return video(WebVideoHost.dailymotion, path.firstOrNull, r'[a-zA-Z0-9]+');
    }
    if (on('dailymotion.com')) {
      return video(
          WebVideoHost.dailymotion, after(const {'video'}), r'[a-zA-Z0-9]+');
    }
    if (peertube) {
      final id = after(const {'w', 'watch', 'embed'});
      return video(WebVideoHost.peertube, id, r'[a-zA-Z0-9-]{8,}');
    }
    return null;
  }
}

/// Finds the stream behind a [WebVideo], for the player of the app.
///
/// Many videos have none that a player can use: they are encrypted, or their
/// site wants a sign-in or its own player. Those are for the browser, and no
/// check of a site is worked around.
class WebVideoService {
  WebVideoService._();

  static final WebVideoService instance = WebVideoService._();

  static const _maxAnswerBytes = 4 * 1024 * 1024;

  /// Taller pictures are heavy for phones and for computers without a GPU.
  static const _maxHeight = 1080;

  /// The address to play, or null when the video has to be seen in the browser.
  ///
  /// Not kept: these addresses expire.
  Future<String?> resolve(WebVideo video) async {
    try {
      return switch (video.host) {
        WebVideoHost.youtube => await _youtube(video.id),
        WebVideoHost.vimeo => await _vimeo(video),
        WebVideoHost.dailymotion => await _dailymotion(video.id),
        WebVideoHost.peertube => await _peertube(video),
      };
    } catch (_) {
      return null;
    }
  }

  Future<String?> _youtube(String id) async {
    final answer = await _ask(
      Uri.https('www.youtube.com', '/youtubei/v1/player'),
      body: {
        'context': {
          'client': {
            'clientName': 'ANDROID',
            'clientVersion': '20.10.38',
            'androidSdkVersion': 30,
            'hl': 'en',
            'gl': 'US',
          },
        },
        'videoId': id,
      },
    );
    if (_at(answer, ['playabilityStatus', 'status']) != 'OK') return null;
    final data = _at(answer, ['streamingData']);

    final whole = _best(_maps(_at(data, ['formats']))
        .where((f) => _text(f['mimeType']).contains('mp4a')));
    if (whole != null) {
      final url = _text(whole['url']);
      return await _opens(url) ? url : null;
    }
    final live = _public(_at(data, ['hlsManifestUrl']));
    if (live != null) return live;

    final tracks = _maps(_at(data, ['adaptiveFormats'])).toList();
    final picture =
        _best(tracks.where((f) => _text(f['mimeType']).contains('avc1')));
    final sound = _best(tracks.where((f) =>
        _text(f['mimeType']).startsWith('audio/mp4') &&
        _at(f, ['audioTrack', 'audioIsDefault']) != false));
    if (picture == null || sound == null) return null;
    final urls = [_text(picture['url']), _text(sound['url'])];
    final open = await Future.wait(urls.map(_opens));
    return open.every((ok) => ok) ? joinTracks(urls[0], urls[1]) : null;
  }

  Future<String?> _vimeo(WebVideo video) async {
    // The key of a video that is not listed comes after its number.
    final path = video.page.pathSegments;
    final next = path.indexOf(video.id) + 1;
    final key = video.page.queryParameters['h'] ??
        (next < path.length && RegExp(r'^[0-9a-f]+$').hasMatch(path[next])
            ? path[next]
            : null);
    final answer = await _ask(Uri.https('player.vimeo.com',
        '/video/${video.id}/config', key == null ? null : {'h': key}));
    final request = _at(answer, ['request']);
    if (_at(request, ['drm']) != null) return null;
    final file = _best(_maps(_at(request, ['files', 'progressive'])));
    if (file != null) return _public(file['url']);
    final hls = _at(request, ['files', 'hls']);
    final cdn = _at(hls, [
      'cdns',
      _text(_at(hls, ['default_cdn']))
    ]);
    return _public(_at(cdn, ['avc_url']) ?? _at(cdn, ['url']));
  }

  Future<String?> _dailymotion(String id) async {
    final answer = await _ask(
        Uri.https('www.dailymotion.com', '/player/metadata/video/$id'));
    return _public(
        _maps(_at(answer, ['qualities', 'auto'])).firstOrNull?['url']);
  }

  Future<String?> _peertube(WebVideo video) async {
    final answer = await _ask(video.page.resolve('/api/v1/videos/${video.id}'));
    final list = _maps(_at(answer, ['streamingPlaylists'])).firstOrNull;
    // Some servers offer the sound alone as one more file.
    final files = [
      ..._maps(_at(answer, ['files'])),
      if (_at(answer, ['isLive']) != true) ..._maps(list?['files']),
    ].where((f) => f['hasVideo'] != false && _tall(f) > 0);
    // A whole file before the playlist: the FFmpeg of the desktop packages
    // stops early on some of them.
    return _public(
            _best(files.where((f) => f['hasAudio'] != false))?['fileUrl']) ??
        _public(list?['playlistUrl']) ??
        _public(_best(files)?['fileUrl']);
  }

  /// One address for a picture and a sound that come in two files, in the edit
  /// list format of mpv. The numbers are the lengths of the addresses.
  static String joinTracks(String picture, String sound) {
    String track(String url) =>
        '!no_clip;!no_chapters;%${utf8.encode(url).length}%$url';
    return 'edl://${track(picture)};!new_stream;${track(sound)}';
  }

  /// The tallest within [_maxHeight], or the smallest of the taller ones.
  static Map? _best(Iterable<Map> formats) {
    int rank(Map f) => _tall(f) > _maxHeight ? -_tall(f) : _tall(f);
    Map? best;
    for (final f in formats) {
      if (_public(f['url'] ?? f['fileUrl']) == null) continue;
      final more = best == null ? 1 : rank(f) - rank(best);
      if (more > 0 ||
          (more == 0 && _number(f['bitrate']) > _number(best!['bitrate']))) {
        best = f;
      }
    }
    return best;
  }

  static int _tall(Map format) =>
      _number(format['height'] ?? _at(format, ['resolution', 'id']));

  static int _number(Object? value) => value is num ? value.toInt() : 0;

  static String _text(Object? value) => value is String ? value : '';

  static Iterable<Map> _maps(Object? value) =>
      value is List ? value.whereType<Map>() : const [];

  static Object? _at(Object? value, List<String> path) {
    for (final key in path) {
      if (value is! Map) return null;
      value = value[key];
    }
    return value;
  }

  static String? _public(Object? url) {
    final uri = Uri.tryParse(_text(url));
    return uri != null && isPublicWebAddress(uri) ? uri.toString() : null;
  }

  Future<Object?> _ask(Uri uri, {Object? body}) async {
    if (!isPublicWebAddress(uri)) return null;
    final request = http.Request(body == null ? 'GET' : 'POST', uri)
      ..followRedirects = false
      ..headers['Accept'] = 'application/json'
      ..headers['User-Agent'] = 'Fedi3/0.1 (+https://fedi3)';
    if (body != null) {
      request
        ..headers['Content-Type'] = 'application/json'
        ..body = jsonEncode(body);
    }
    Future<Object?> read() async {
      final answer = await CoreHttp.client.send(request);
      if (answer.statusCode != 200) {
        await answer.stream.listen(null).cancel();
        return null;
      }
      final bytes = <int>[];
      await for (final chunk in answer.stream) {
        bytes.addAll(chunk);
        if (bytes.length > _maxAnswerBytes) return null;
      }
      return jsonDecode(utf8.decode(bytes, allowMalformed: true));
    }

    return read().timeout(CoreHttp.totalTimeout);
  }

  /// Whether the server gives the file to a player, which asks for all of it.
  Future<bool> _opens(String url) async {
    final request = http.Request('GET', Uri.parse(url))
      ..headers['Range'] = 'bytes=0-';
    final answer =
        await CoreHttp.client.send(request).timeout(CoreHttp.totalTimeout);
    await answer.stream.listen(null).cancel();
    return answer.statusCode == 200 || answer.statusCode == 206;
  }
}

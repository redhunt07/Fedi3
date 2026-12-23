/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:http/http.dart' as http;

/// What the playlists of a segmented video say, to play it from any moment
/// without seeking in it.
///
/// FFmpeg before 8.0 loses its place when it seeks in an HLS video made of MP4
/// fragments, such as those of PeerTube: the picture stops there for good. The
/// same playlists without the segments before that moment open normally.
class HlsSeek {
  HlsSeek._(this._fetchPage, this._variants, this._sounds);

  final Future<String> Function(Uri url) _fetchPage;

  /// Best first. Their tag is empty when the video has one playlist only.
  final List<_Variant> _variants;
  final List<({String tag, Uri url})> _sounds;
  final Map<Uri, _Playlist?> _playlists = {};
  Duration _duration = Duration.zero;

  Duration get duration => _duration;

  /// False for a video that players can already seek in: [write] cannot cut it.
  bool get needed => _duration > Duration.zero;

  /// Size of the picture that plays: the one that [write] takes for [height], or
  /// else the one that players choose by themselves. Null when it is not said.
  ({int width, int height})? size({int? height}) {
    final variant = needed
        ? _variant(height)
        : _variants.reduce((a, b) => b.bandwidth > a.bandwidth ? b : a);
    return variant.width > 0 && variant.height > 0
        ? (width: variant.width, height: variant.height)
        : null;
  }

  _Variant _variant(int? height) => _variants.firstWhere(
        (v) => height == null || v.height <= height,
        orElse: () => _variants.last,
      );

  /// Lines of the pictures to choose from, best first.
  Set<int> get heights => {
        for (final variant in _variants)
          if (variant.height > 0) variant.height,
      };

  static Future<HlsSeek> load(
    Uri url, {
    Future<String> Function(Uri url) fetch = _fetch,
  }) async {
    final text = await fetch(url);
    final variants = <_Variant>[];
    final sounds = <({String tag, Uri url})>[];
    var tag = '';
    for (final line in _lines(text)) {
      if (line.startsWith('#EXT-X-STREAM-INF')) {
        tag = line;
      } else if (line.startsWith('#EXT-X-MEDIA:') &&
          line.contains('TYPE=AUDIO')) {
        final address = _uriAttribute.firstMatch(line)?[1];
        if (address != null) sounds.add((tag: line, url: url.resolve(address)));
      } else if (!line.startsWith('#') && tag.isNotEmpty) {
        final size = RegExp(r'RESOLUTION=(\d+)x(\d+)').firstMatch(tag);
        final bandwidth = RegExp(r'[:,]BANDWIDTH=(\d+)').firstMatch(tag);
        variants.add((
          // Subtitles would need the same cut, and the player does not use them.
          tag: tag.replaceAll(
              RegExp(r',(SUBTITLES|CLOSED-CAPTIONS)="[^"]*"'), ''),
          bandwidth: int.tryParse(bandwidth?[1] ?? '') ?? 0,
          width: int.tryParse(size?[1] ?? '') ?? 0,
          height: int.tryParse(size?[2] ?? '') ?? 0,
          url: url.resolve(line),
        ));
        tag = '';
      }
    }
    variants.sort((a, b) => b.height.compareTo(a.height));
    if (variants.isEmpty) {
      variants.add((tag: '', bandwidth: 0, width: 0, height: 0, url: url));
    }
    final hls = HlsSeek._(fetch, variants, sounds);
    if (variants.first.url == url) {
      hls._playlists[url] = _Playlist.parse(text, url);
    }
    final playlist = await hls._playlist(variants.first.url);
    hls._duration = playlist?.duration ?? Duration.zero;
    return hls;
  }

  Future<_Playlist?> _playlist(Uri url) async =>
      _playlists[url] ??= _Playlist.parse(await _fetchPage(url), url);

  /// Writes in [folder] the video from the segment that holds [moment] on, and
  /// returns the file to open with the moment it starts from.
  ///
  /// It has one picture, the best up to [height] lines: players read the start
  /// of all those of a playlist, which takes seconds.
  Future<({String path, Duration start})> write(
    Directory folder,
    Duration moment, {
    int? height,
  }) async {
    final variant = _variant(height);
    final group = RegExp('AUDIO="([^"]*)"').firstMatch(variant.tag)?[1];
    final sounds = [
      if (group != null)
        for (final sound in _sounds)
          if (sound.tag.contains('GROUP-ID="$group"')) sound,
    ];
    final playlists = await Future.wait([
      for (final url in [variant.url, for (final sound in sounds) sound.url])
        _playlist(url),
    ]);
    var start = duration;
    for (final (index, playlist) in playlists.indexed) {
      if (playlist == null) throw const FormatException('Not an MP4 playlist');
      final cut = playlist.from(moment);
      if (cut.start < start) start = cut.start;
      await File('${folder.path}/${_fileName(index)}').writeAsString(cut.text);
    }
    if (variant.tag.isEmpty) {
      return (path: '${folder.path}/${_fileName(0)}', start: start);
    }
    final file = File('${folder.path}/video.m3u8');
    await file.writeAsString([
      '#EXTM3U',
      for (final (index, sound) in sounds.indexed)
        sound.tag.replaceFirst(_uriAttribute, 'URI="${_fileName(index + 1)}"'),
      variant.tag,
      '${_fileName(0)}\n',
    ].join('\n'));
    return (path: file.path, start: start);
  }

  static String _fileName(int index) => 'part$index.m3u8';

  static Future<String> _fetch(Uri url) async {
    final response = await http.get(url).timeout(const Duration(seconds: 10));
    if (response.statusCode != 200) {
      throw HttpException('HTTP ${response.statusCode}', uri: url);
    }
    return response.body;
  }
}

typedef _Variant = ({
  String tag,
  int bandwidth,
  int width,
  int height,
  Uri url,
});

final _uriAttribute = RegExp('URI="([^"]*)"');

Iterable<String> _lines(String text) => text
    .split('\n')
    .map((line) => line.trim())
    .where((line) => line.isNotEmpty);

/// A finished playlist whose segments are fragments of MP4.
class _Playlist {
  _Playlist(this._head, this._segments, this.duration);

  final List<String> _head;
  final List<({Duration start, String text})> _segments;
  final Duration duration;

  static _Playlist? parse(String text, Uri url) {
    final head = <String>[];
    final segments = <({Duration start, String text})>[];
    var tags = <String>[];
    var seconds = 0.0;
    var length = 0.0;
    var maps = 0;
    var finished = false;
    // A range without a position follows the one before it.
    var rangeEnd = 0;
    for (final line in _lines(text)) {
      if (line.startsWith('#EXT-X-KEY') ||
          line.startsWith('#EXT-X-DISCONTINUITY')) {
        return null;
      } else if (line.startsWith('#EXT-X-MAP')) {
        maps++;
        head.add(line.replaceFirstMapped(
            _uriAttribute, (match) => 'URI="${url.resolve(match[1]!)}"'));
      } else if (line.startsWith('#EXTINF:')) {
        length = double.tryParse(line.substring(8).split(',').first) ?? 0;
        tags.add(line);
      } else if (line.startsWith('#EXT-X-BYTERANGE:')) {
        final range = line.substring(17).split('@');
        final size = int.tryParse(range.first) ?? 0;
        final from = range.length > 1 ? int.tryParse(range[1]) ?? 0 : rangeEnd;
        rangeEnd = from + size;
        tags.add('#EXT-X-BYTERANGE:$size@$from');
      } else if (line.startsWith('#EXT-X-ENDLIST')) {
        finished = true;
      } else if (!line.startsWith('#')) {
        segments.add((
          start: _duration(seconds),
          text: [...tags, '${url.resolve(line)}'].join('\n'),
        ));
        tags = [];
        seconds += length;
      } else if (segments.isEmpty && tags.isEmpty) {
        head.add(line);
      }
    }
    if (!finished || maps != 1 || segments.isEmpty) return null;
    return _Playlist(head, segments, _duration(seconds));
  }

  ({Duration start, String text}) from(Duration moment) {
    final found = _segments.lastIndexWhere((s) => s.start <= moment);
    final first = found < 0 ? 0 : found;
    return (
      start: _segments[first].start,
      text: [
        ..._head,
        for (final segment in _segments.skip(first)) segment.text,
        '#EXT-X-ENDLIST\n',
      ].join('\n'),
    );
  }

  static Duration _duration(double seconds) =>
      Duration(microseconds: (seconds * 1e6).round());
}

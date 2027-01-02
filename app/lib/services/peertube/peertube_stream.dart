/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';

import '../../core/core_http.dart';
import '../network_cost.dart';
import '../public_web_address.dart';
import 'peertube_video.dart';
import 'segment_fetcher.dart';
import 'segment_peer.dart';
import 'swarm_tracker.dart';
import 'webrtc_dialer.dart';

/// A PeerTube video downloaded in part from who is watching it.
///
/// The player opens [address], a playlist served by this device alone. Each
/// segment it asks for comes from another viewer when one has it and there is
/// time, or else from the servers of the video, and is then offered to the
/// other viewers. This is what hls.js and p2p-media-loader do in the page of
/// PeerTube.
class PeerTubeStream {
  PeerTubeStream._(this.video, this._tracks, this._newDialer, this._connect,
      this._fetcher, this._upload);

  final PeerTubeVideo video;
  final List<_Track> _tracks;
  final PeerDialer Function() _newDialer;
  final Future<WebSocket> Function(Uri url) _connect;
  final SegmentFetcher _fetcher;

  /// Whether the other viewers can take segments from this device.
  final bool _upload;

  late final HttpServer _server;
  final String _secret = randomName(32);
  final String _peerId = '-PM0400-${randomName(12)}';
  final _swarms = <_Track, _Swarm>{};
  late final _mirrors = [...video.mirrors];
  Future<Map<String, Object?>>? _hashes;
  Timer? _tick;
  Duration _position = Duration.zero;
  int _served = 0;
  bool _watched = false;
  bool _planning = false;
  bool _closed = false;

  int httpBytes = 0;
  int peerBytes = 0;

  /// What is asked within this time cannot wait for a peer.
  static const _urgent = Duration(seconds: 6);

  /// What is asked later than this waits for a peer who has it but is busy.
  static const _patient = Duration(seconds: 15);

  /// How far ahead the servers are asked: what comes later is left to peers.
  static const _serverWindow = Duration(seconds: 30);
  static const _peerWindow = Duration(minutes: 3);
  static const _serverDownloads = 2;
  static const _peerDownloads = 3;
  static const _maxPeers = 10;

  /// The first segments come from the main server: a broken copy of the video
  /// must not delay the start.
  static const _fromMainServer = 3;
  static const _attempts = 4;
  static const _maxPlaylistBytes = 4 * 1024 * 1024;

  /// Streams in use, by the address of their video.
  static final _shared = <String, _Shared>{};
  static const _keep = Duration(seconds: 30);

  /// Turned off in the settings.
  static bool enabled = true;

  /// The stream of the video at [page], whose file or playlist is [url]. Null
  /// when it has to be played as it is. Full screen and the post use the same one.
  /// Each call is paired with a [release].
  static Future<PeerTubeStream?> acquire(String url, String? page) async {
    final address = Uri.tryParse(url), watch = Uri.tryParse(page ?? '');
    if (!enabled || !WebRtcDialer.available()) return null;
    if (address == null || watch == null) return null;
    if (PeerTubeVideo.videoId(watch) == null) return null;
    final shared = _shared[url] ??= _Shared(() async {
      final video = await PeerTubeVideo.ask(watch,
          playing: address.path.endsWith('.m3u8') ? address : null);
      return video == null ? null : open(video);
    }()
        .catchError((Object error) {
      debugPrint('PeerTube stream not opened: $error');
      return null;
    }));
    shared
      ..users += 1
      ..end?.cancel();
    final stream = await shared.stream;
    if (stream == null) {
      if (identical(_shared[url], shared)) _shared.remove(url);
    }
    return stream;
  }

  /// [stream] is no longer used by who acquired it. It stays for a while: a
  /// video is often opened again at once.
  static void release(PeerTubeStream stream) {
    for (final MapEntry(key: name, value: shared) in _shared.entries) {
      if (!identical(shared.opened, stream)) continue;
      if (--shared.users > 0) return;
      shared.end = Timer(_keep, () {
        _shared.remove(name);
        unawaited(stream.close());
      });
      return;
    }
  }

  static Future<PeerTubeStream> open(
    PeerTubeVideo video, {
    PeerDialer Function()? dialer,
    Future<WebSocket> Function(Uri url) connect = SwarmTracker.open,
    SegmentFetcher? fetcher,
    bool? upload,
  }) async {
    final tracks = await _Track.load(video, _text);
    // On a connection that is paid by use, only downloads: as PeerTube does.
    final phone = Platform.isAndroid || Platform.isIOS;
    final stream = PeerTubeStream._(
      video,
      tracks,
      dialer ?? () => WebRtcDialer(video.stunServers),
      connect,
      fetcher ?? await IsolateFetcher.start(),
      upload ?? !(phone && await NetworkCost.isMetered()),
    );
    stream._server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    stream._server.listen((request) => unawaited(stream._answer(request)),
        onError: (Object _) {});
    return stream;
  }

  String get address => 'http://127.0.0.1:${_server.port}/$_secret/master.m3u8';

  /// Height of the best picture with up to [lines] on its short side.
  int? heightFor(int lines) {
    _Track? best;
    for (final track in _tracks) {
      if (track.lines == 0 || track.lines > lines) continue;
      if (track.lines > (best?.lines ?? 0)) best = track;
    }
    return best?.height;
  }

  /// Viewers connected to this device.
  int get peers =>
      _swarms.values.fold(0, (sum, swarm) => sum + swarm.peers.length);

  int get uploadedBytes =>
      _swarms.values.fold(0, (sum, swarm) => sum + swarm.uploadedBytes);

  /// Where the picture is, which says how long a segment can be waited for. The
  /// other viewers are met from here on: a post that only shows its first
  /// picture is not being watched.
  void watch(Duration position) {
    final moved = (position - _position).abs() >= const Duration(seconds: 1);
    if (!moved) return;
    _position = position;
    if (!_watched) {
      _watched = true;
      _tracks.where((track) => track.current >= 0).toList().forEach(_follow);
    }
    _plan();
  }

  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    _tick?.cancel();
    for (final swarm in _swarms.values) {
      swarm.close();
    }
    _swarms.clear();
    _fetcher.close();
    for (final track in _tracks) {
      for (final piece in track.pieces) {
        piece.load?.fail();
      }
    }
    await _server.close(force: true);
  }

  // What the player asks.

  Future<void> _answer(HttpRequest request) async {
    final response = request.response;
    try {
      final path = request.uri.pathSegments;
      if (request.method != 'GET' || path.length < 2 || path[0] != _secret) {
        response.statusCode = HttpStatus.notFound;
      } else if (path[1] == 'master.m3u8') {
        _sendPlaylist(response, _master());
      } else {
        final name =
            RegExp(r'^(\d+)(?:-(\d+|start)\.mp4|\.m3u8)$').firstMatch(path[1]);
        final track =
            name == null ? null : _tracks.elementAtOrNull(int.parse(name[1]!));
        final index = int.tryParse(name?[2] ?? '');
        if (track == null || (index ?? 0) >= track.pieces.length) {
          response.statusCode = HttpStatus.notFound;
        } else if (name?[2] == null) {
          _sendPlaylist(response, track.playlist(_tracks.indexOf(track)));
          // Asked next.
          _startOf(track).ignore();
        } else if (index == null) {
          response.add(await _startOf(track));
        } else {
          await _sendSegment(request, track, index);
        }
      }
    } catch (_) {
      // The player went away, or no server has the segment.
      try {
        response.statusCode = HttpStatus.badGateway;
      } catch (_) {}
    }
    try {
      await response.close();
    } catch (_) {}
  }

  void _sendPlaylist(HttpResponse response, String text) {
    response.headers.contentType =
        ContentType('application', 'vnd.apple.mpegurl', charset: 'utf-8');
    response.write(text);
  }

  String _master() => [
        '#EXTM3U',
        '#EXT-X-VERSION:7',
        for (final (i, track) in _tracks.indexed)
          if (track.sound)
            track.tag.replaceFirst(_uriAttribute, 'URI="$i.m3u8"'),
        for (final (i, track) in _tracks.indexed)
          if (!track.sound) '${track.tag}\n$i.m3u8',
        '',
      ].join('\n');

  Future<void> _sendSegment(HttpRequest request, _Track track, int i) async {
    final response = request.response;
    final piece = track.pieces[i];
    // After a jump the position is known only when the picture is there.
    if (i != track.current && i != track.current + 1) _position = piece.start;
    track.current = i;
    _follow(track);
    var at = int.tryParse(RegExp(r'^bytes=(\d+)-')
                .firstMatch(request.headers.value('range') ?? '')?[1] ??
            '') ??
        0;
    if (piece.size case final size?) {
      if (at > 0 && at < size) {
        response
          ..statusCode = HttpStatus.partialContent
          ..headers.set('content-range', 'bytes $at-${size - 1}/$size');
      } else {
        at = 0;
      }
      response.contentLength = size - at;
    } else {
      at = 0;
    }
    response.headers.contentType = ContentType('video', 'mp4');
    var gone = false;
    unawaited(response.done
        .then((_) => gone = true, onError: (Object _) => gone = true));
    if (piece.waiting++ == 0) piece.asked = Stopwatch()..start();
    try {
      var failures = 0;
      while (!gone && !_closed) {
        final data = piece.data;
        if (data != null) {
          response.add(Uint8List.sublistView(data, min(at, data.length)));
          return;
        }
        _plan();
        final load = piece.load;
        if (load == null) {
          // Left for later: it is far ahead and no viewer has it yet.
          await Future<void>.delayed(const Duration(milliseconds: 250));
          continue;
        }
        // The bytes of the main server can be passed on as they come.
        while (load.open && !gone && !_closed) {
          if (load.trusted) {
            final bytes = load.bytes.from(at);
            if (bytes.isNotEmpty) {
              response.add(bytes);
              at += bytes.length;
            }
          }
          await load.news;
        }
        if (piece.data == null && load.trusted && ++failures >= 2) {
          throw const HttpException('Segment not found');
        }
      }
    } finally {
      piece.waiting--;
    }
  }

  // What to download, and from whom.

  /// Joins the viewers of [track] and leaves those of the other sizes.
  void _follow(_Track track) {
    if (_swarms.containsKey(track)) return;
    _swarms.removeWhere((other, swarm) {
      if (other.sound != track.sound) return false;
      swarm.close();
      return true;
    });
    for (final other in _tracks) {
      if (other == track || other.sound != track.sound) continue;
      for (final piece in other.pieces) {
        if (piece.waiting == 0) piece.load?.fail();
      }
    }
    if (!_watched || !track.shareable || video.trackers.isEmpty) return;
    _swarms[track] = _Swarm(this, track)..start();
  }

  /// Stopping a download tells it to whoever plans: once at a time.
  void _plan() {
    if (_closed || _planning) return;
    _planning = true;
    try {
      _planDownloads();
    } finally {
      _planning = false;
    }
  }

  void _planDownloads() {
    var waiting = false;
    for (final track in _tracks) {
      if (track.current < 0) continue;
      final swarm = _swarms[track];
      if (swarm == null && !track.pieces.any((p) => p.waiting > 0)) continue;
      var (server, fromPeers) = (0, 0);
      for (final piece in track.pieces) {
        final load = piece.load;
        if (load == null) continue;
        load.peer == null ? server++ : fromPeers++;
      }
      for (final (i, piece) in track.pieces.indexed) {
        if (i < track.current && !piece.held) {
          // Asked before a jump, by a player that is gone or only paused.
          waiting = waiting || (piece.waiting > 0 && piece.data == null);
          continue;
        }
        final ahead = piece.start - _position;
        if (ahead > _peerWindow) break;
        if (piece.data != null) continue;
        waiting = waiting || piece.waiting > 0;
        final load = piece.load;
        if (load != null) {
          final late = load.peer != null &&
              piece.waiting > 0 &&
              ahead < _urgent ~/ 2 &&
              load.age.elapsed > const Duration(milliseconds: 1500);
          if (!late) continue;
          // The peer is too slow for what has to be seen now.
          load.fail();
          fromPeers--;
        }
        final peer = ahead > _urgent ? swarm?.choose(i) : null;
        if (peer != null && fromPeers < _peerDownloads) {
          fromPeers++;
          _takeFromPeer(track, i, peer);
        } else if (ahead > _patient &&
            !piece.held &&
            (swarm?.has(i) ?? false)) {
          // Somebody has it and will soon be free.
          continue;
        } else if (piece.waiting > 0
            ? ahead <= _urgent ||
                (server < _serverDownloads &&
                    (ahead <= _serverWindow || piece.held))
            : ahead <= _serverWindow &&
                server < _serverDownloads &&
                !piece.broken) {
          server++;
          _takeFromServer(track, i);
        }
      }
      track.forget(Platform.isAndroid || Platform.isIOS
          ? 96 * 1024 * 1024
          : 256 * 1024 * 1024);
    }
    // Time passes without news from anybody.
    _tick?.cancel();
    if (waiting) _tick = Timer(const Duration(milliseconds: 500), _plan);
  }

  void _takeFromPeer(_Track track, int i, SegmentPeer peer) {
    final piece = track.pieces[i];
    final load = piece.load = _Load(piece, peer: peer);
    unawaited(() async {
      try {
        final bytes = await peer.download(i, piece.size!);
        if (!load.open) return;
        if (!await _matches(piece, bytes)) {
          peer.reject();
          load.fail();
          return;
        }
        peerBytes += bytes.length;
        _store(track, load, bytes);
      } catch (_) {
        load.fail();
      } finally {
        _plan();
      }
    }());
  }

  void _takeFromServer(_Track track, int i) {
    final piece = track.pieces[i];
    final mirror = _served < _fromMainServer || piece.waiting > 0
        ? null
        : [..._mirrors, null][_random.nextInt(_mirrors.length + 1)];
    final load = piece.load = _Load(piece, trusted: mirror == null);
    _swarms[track]?.announce();
    unawaited(() async {
      try {
        final bytes = await _download(piece, load, mirror);
        if (!load.open) return;
        if (mirror != null && !await _matches(piece, bytes)) {
          throw const FormatException('Wrong copy of a segment');
        }
        _served++;
        httpBytes += bytes.length;
        _store(track, load, bytes);
      } catch (_) {
        if (mirror != null) {
          _mirrors.remove(mirror);
        } else if (load.open) {
          piece.broken = true;
        }
        load.fail();
      } finally {
        _plan();
      }
    }());
  }

  void _store(_Track track, _Load load, Uint8List bytes) {
    if (!load.open) return;
    load.piece.data = bytes;
    load.end();
    _swarms[track]?.announce();
  }

  /// Downloads [piece], going on from where it stopped if the server drops it.
  Future<Uint8List> _download(_Piece piece, _Load? load, Uri? mirror) async {
    final url = mirror == null
        ? piece.url
        : mirror.resolve(piece.url.pathSegments.last);
    final out = load?.bytes ?? _Bytes();
    for (var attempt = 1;; attempt++) {
      try {
        final from = piece.from;
        // Without a range it starts again.
        if (from == null) out.clear();
        final parts = _fetcher.get(url,
            range: from == null
                ? null
                : (from + out.length, from + piece.size! - 1));
        await for (final part in parts) {
          if (load != null && !load.open) throw StateError('Not wanted');
          final size = piece.size;
          if (size != null && out.length + part.length > size) {
            throw const FormatException('Segment too long');
          }
          out.add(part);
          load?.tell();
        }
        final size = piece.size;
        if (size != null && out.length < size) {
          throw const HttpException('Segment cut short');
        }
        return out.from(0);
      } catch (_) {
        if (attempt >= _attempts ||
            mirror != null ||
            _closed ||
            (load != null && !load.open)) {
          rethrow;
        }
        await Future<void>.delayed(Duration(milliseconds: 300 * attempt));
      }
    }
  }

  Future<Uint8List> _startOf(_Track track) =>
      track.start ??= _download(track.startPiece, null, null)
        ..then<void>((_) {}, onError: (Object _) => track.start = null);

  Future<bool> _matches(_Piece piece, Uint8List bytes) async {
    final hashes = await (_hashes ??= _loadHashes());
    final file = hashes[piece.url.pathSegments.last];
    final expected = file is Map
        ? file['${piece.from}-${(piece.from ?? 0) + bytes.length - 1}']
        : file;
    return expected is String &&
        expected == await compute(_sha256, bytes, debugLabel: 'segment hash');
  }

  Future<Map<String, Object?>> _loadHashes() async {
    try {
      return (jsonDecode(await _text(video.hashes)) as Map)
          .cast<String, Object?>();
    } catch (_) {
      // Tried again for the next one: this one is taken as wrong.
      _hashes = null;
      return const {};
    }
  }

  static String _sha256(Uint8List bytes) => '${sha256.convert(bytes)}';

  static Future<String> _text(Uri url) async {
    final answer =
        await CoreHttp.client.get(url).timeout(CoreHttp.totalTimeout);
    if (answer.statusCode != 200 ||
        answer.bodyBytes.length > _maxPlaylistBytes) {
      throw HttpException('HTTP ${answer.statusCode}', uri: url);
    }
    return utf8.decode(answer.bodyBytes);
  }
}

final _random = Random();
final _uriAttribute = RegExp('URI="([^"]*)"');

class _Shared {
  _Shared(this.stream) {
    unawaited(stream.then((value) => opened = value));
  }

  final Future<PeerTubeStream?> stream;
  PeerTubeStream? opened;
  int users = 0;
  Timer? end;
}

/// The viewers of one size of the video who are connected to this device.
class _Swarm {
  _Swarm(this._stream, this._track);

  final PeerTubeStream _stream;
  final _Track _track;
  final peers = <String, SegmentPeer>{};
  late final PeerDialer _dialer = _stream._newDialer();
  late final List<SwarmTracker> _trackers;
  bool _announcing = false;
  bool _closed = false;
  int _uploadedBefore = 0;

  int get uploadedBytes => peers.values
      .fold(_uploadedBefore, (sum, peer) => sum + peer.uploadedBytes);

  void start() {
    _trackers = [
      for (final url in _stream.video.trackers)
        SwarmTracker(
          url,
          infoHash: _track.infoHash,
          peerId: _stream._peerId,
          dialer: _dialer,
          wanted: (id) =>
              peers.length < PeerTubeStream._maxPeers && !peers.containsKey(id),
          onPeer: _add,
          connect: _stream._connect,
        ),
    ];
    for (final tracker in _trackers) {
      unawaited(tracker.start());
    }
  }

  void _add(String id, PeerLink link) {
    late final SegmentPeer peer;
    peer = peers[id] = SegmentPeer(
      id,
      link,
      read: (segment) async =>
          _stream._upload ? _track.pieces.elementAtOrNull(segment)?.data : null,
      onNews: () {
        if (peer.isClosed && identical(peers[id], peer)) {
          _uploadedBefore += peer.uploadedBytes;
          peers.remove(id);
        }
        _stream._plan();
      },
    );
    _tell(peer);
  }

  bool has(int segment) => peers.values.any((peer) => peer.has(segment));

  /// A free peer that has [segment].
  SegmentPeer? choose(int segment) {
    final able = [
      for (final peer in peers.values)
        if (peer.isFree && peer.has(segment)) peer,
    ];
    return able.isEmpty || !_track.pieces[segment].hasSize
        ? null
        : able[_random.nextInt(able.length)];
  }

  void announce() {
    if (_announcing || _closed) return;
    _announcing = true;
    scheduleMicrotask(() {
      _announcing = false;
      if (!_closed) peers.values.toList().forEach(_tell);
    });
  }

  void _tell(SegmentPeer peer) {
    if (!_stream._upload) return;
    final pieces = _track.pieces.indexed;
    peer.announce(
      [
        for (final (i, piece) in pieces)
          if (piece.data != null) i,
      ],
      [
        for (final (i, piece) in pieces)
          if (piece.load case final load? when load.peer == null) i,
      ],
    );
  }

  void close() {
    _closed = true;
    for (final tracker in _trackers) {
      tracker.close();
    }
    for (final peer in peers.values.toList()) {
      peer.close();
    }
    _dialer.close();
  }
}

/// One size of the picture, or one sound.
class _Track {
  _Track._({
    required this.sound,
    required this.tag,
    required this.lines,
    required this.height,
    required this.infoHash,
    required this.head,
    required this.startPiece,
    required this.pieces,
  });

  final bool sound;

  /// The line of the master playlist that describes it.
  final String tag;

  /// Short side of the picture, 0 without one: how PeerTube calls its sizes.
  final int lines;
  final int height;
  final String infoHash;
  final List<String> head;

  /// What a player needs before any segment.
  final _Piece startPiece;
  final List<_Piece> pieces;
  Future<Uint8List>? start;

  /// Last segment asked by the player.
  int current = -1;

  bool get shareable => pieces.every((piece) => piece.hasSize);

  /// Reads the playlists of [video]. Throws when one of them is not a finished
  /// list of pieces of MP4.
  static Future<List<_Track>> load(
    PeerTubeVideo video,
    Future<String> Function(Uri url) text,
  ) async {
    final found = <({bool sound, int index, String tag, Uri url})>[];
    String? variant;
    var (pictures, sounds) = (0, 0);
    for (final raw in (await text(video.playlist)).split('\n')) {
      final line = raw.trim();
      if (line.startsWith('#EXT-X-STREAM-INF')) {
        variant = line.replaceAll(RegExp(',SUBTITLES="[^"]*"'), '');
      } else if (line.startsWith('#EXT-X-MEDIA:') &&
          line.contains('TYPE=AUDIO')) {
        final url = _uriAttribute.firstMatch(line)?[1];
        if (url == null) continue;
        found.add((
          sound: true,
          index: sounds++,
          tag: line,
          url: video.playlist.resolve(url)
        ));
      } else if (line.isNotEmpty && !line.startsWith('#') && variant != null) {
        found.add((
          sound: false,
          index: pictures++,
          tag: variant,
          url: video.playlist.resolve(line)
        ));
        variant = null;
      }
    }
    if (pictures == 0) throw const FormatException('No video in the playlist');
    return Future.wait(found.map((track) async {
      if (!isPublicWebAddress(track.url)) {
        throw const FormatException('Playlist out of the internet');
      }
      final size = RegExp(r'RESOLUTION=(\d+)x(\d+)').firstMatch(track.tag);
      final height = track.sound ? 0 : int.parse(size?[2] ?? '0');
      final lines = min(height, int.parse(size?[1] ?? '0'));
      final (:head, :start, :pieces) = _parse(await text(track.url), track.url);
      return _Track._(
        sound: track.sound,
        tag: track.tag,
        lines: lines,
        height: height,
        infoHash: video.naming.infoHash(
          video,
          sound: track.sound,
          index: track.index,
          lines: lines,
        ),
        head: head,
        startPiece: start,
        pieces: pieces,
      );
    }));
  }

  static ({List<String> head, _Piece start, List<_Piece> pieces}) _parse(
      String text, Uri url) {
    final head = <String>[];
    final pieces = <_Piece>[];
    _Piece? start;
    var seconds = 0.0;
    var length = 0.0;
    var finished = false;
    (int, int)? range;
    var rangeEnd = 0;
    _Piece piece(String address, (int, int)? range) {
      final full = url.resolve(address);
      if (!isPublicWebAddress(full)) {
        throw const FormatException('Segment out of the internet');
      }
      return _Piece(full, Duration(microseconds: (seconds * 1e6).round()),
          length, range?.$1, range?.$2);
    }

    (int, int) read(String value, int next) {
      final parts = value.split('@');
      final from = parts.length > 1 ? int.parse(parts[1]) : next;
      return (from, int.parse(parts[0]));
    }

    for (final raw in text.split('\n')) {
      final line = raw.trim();
      if (line.startsWith('#EXT-X-KEY') ||
          line.startsWith('#EXT-X-DISCONTINUITY')) {
        throw const FormatException('Playlist not supported');
      } else if (line.startsWith('#EXT-X-MAP')) {
        final address = _uriAttribute.firstMatch(line)?[1];
        final bytes = RegExp('BYTERANGE="([^"]*)"').firstMatch(line)?[1];
        if (address == null || start != null) {
          throw const FormatException('Playlist not supported');
        }
        start = piece(address, bytes == null ? null : read(bytes, 0));
      } else if (line.startsWith('#EXTINF:')) {
        length = double.parse(line.substring(8).split(',').first);
      } else if (line.startsWith('#EXT-X-BYTERANGE:')) {
        final found = range = read(line.substring(17), rangeEnd);
        rangeEnd = found.$1 + found.$2;
      } else if (line.startsWith('#EXT-X-ENDLIST')) {
        finished = true;
      } else if (line.startsWith('#')) {
        if (pieces.isEmpty) head.add(line);
      } else if (line.isNotEmpty) {
        pieces.add(piece(line, range));
        range = null;
        seconds += length;
      }
    }
    if (!finished || start == null || pieces.isEmpty) {
      throw const FormatException('Playlist not supported');
    }
    return (head: head, start: start, pieces: pieces);
  }

  String playlist(int number) => [
        ...head,
        '#EXT-X-MAP:URI="$number-start.mp4"',
        for (final (i, piece) in pieces.indexed)
          '#EXTINF:${piece.seconds.toStringAsFixed(6)},\n$number-$i.mp4',
        '#EXT-X-ENDLIST\n',
      ].join('\n');

  /// Drops the segments seen longest ago, until they take [limit] bytes.
  void forget(int limit) {
    var total = pieces.fold(0, (sum, piece) => sum + (piece.data?.length ?? 0));
    for (final (i, piece) in pieces.indexed) {
      if (total <= limit) return;
      if (i >= current - 1 && i <= current + 1) continue;
      final data = piece.data;
      if (data == null) continue;
      total -= data.length;
      piece.data = null;
    }
  }
}

class _Piece {
  _Piece(this.url, this.start, this.seconds, this.from, this.size);

  final Uri url;
  final Duration start;
  final double seconds;

  /// The part of the file at [url], all of it when null.
  final int? from;
  final int? size;
  Uint8List? data;
  _Load? load;

  /// Requests of the player that wait for it.
  int waiting = 0;
  Stopwatch? asked;

  /// Its servers did not give it: it is tried again only for the player.
  bool broken = false;

  /// Waiting for so long that the player, maybe paused, could give up.
  bool get held => waiting > 0 && asked!.elapsed > const Duration(seconds: 15);

  bool get hasSize => size != null;
}

/// A download in progress.
class _Load {
  _Load(this.piece, {this.peer, this.trusted = false});

  final _Piece piece;
  final SegmentPeer? peer;

  /// The bytes come from the server of the video itself.
  final bool trusted;
  final bytes = _Bytes();
  final age = Stopwatch()..start();
  var _news = Completer<void>();

  bool get open => identical(piece.load, this);

  /// Completes when there are more bytes, or the download ends.
  Future<void> get news => _news.future;

  void tell() {
    final before = _news;
    _news = Completer<void>();
    before.complete();
  }

  void end() {
    if (!open) return;
    piece.load = null;
    tell();
  }

  void fail() {
    if (!open) return;
    end();
    peer?.stop();
  }
}

/// Bytes that arrive a few at a time and are read meanwhile.
class _Bytes {
  final _parts = <Uint8List>[];
  int length = 0;

  void clear() {
    _parts.clear();
    length = 0;
  }

  void add(Uint8List part) {
    _parts.add(part);
    length += part.length;
  }

  Uint8List from(int start) {
    if (start >= length) return Uint8List(0);
    final out = Uint8List(length - start);
    var end = length;
    for (final part in _parts.reversed) {
      final at = end - part.length;
      if (at >= start) {
        out.setAll(at - start, part);
      } else {
        out.setAll(0, Uint8List.sublistView(part, start - at));
      }
      if (at <= start) break;
      end = at;
    }
    return out;
  }
}

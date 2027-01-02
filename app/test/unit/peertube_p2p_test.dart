/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/peertube/peer_commands.dart';
import 'package:fedi3/services/peertube/peertube_stream.dart';
import 'package:fedi3/services/peertube/peertube_video.dart';
import 'package:fedi3/services/peertube/segment_fetcher.dart';
import 'package:fedi3/services/peertube/segment_peer.dart';
import 'package:fedi3/services/peertube/swarm_tracker.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

String _hex(Uint8List bytes) =>
    bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

/// Two ends of a channel.
class _Link implements PeerLink {
  final _messages = StreamController<Uint8List>();
  final _closed = Completer<void>();
  late _Link other;

  static (_Link, _Link) pair() {
    final a = _Link(), b = _Link();
    a.other = b;
    b.other = a;
    return (a, b);
  }

  @override
  Stream<Uint8List> get messages => _messages.stream;
  @override
  Future<void> get closed => _closed.future;
  @override
  Future<void> send(Uint8List message) async {
    if (!other._messages.isClosed) {
      other._messages.add(Uint8List.fromList(message));
    }
  }

  @override
  Future<int> waiting() async => 0;
  @override
  void close() {
    if (_closed.isCompleted) return;
    _closed.complete();
    unawaited(_messages.close());
    other.close();
  }
}

/// Joins two devices that exchanged their descriptions, without a network.
class _Dialer implements PeerDialer {
  static final _waiting = <String, Completer<_Link>>{};

  @override
  Future<PeerOffer> offer() async {
    final name = randomName(8);
    _waiting[name] = Completer<_Link>();
    return _Offer(name);
  }

  @override
  Future<({String sdp, Future<PeerLink> link})> answer(String offer) async {
    final (mine, theirs) = _Link.pair();
    _waiting[offer]!.complete(theirs);
    return (sdp: 'answer', link: Future<PeerLink>.value(mine));
  }

  @override
  void close() {}
}

class _Offer implements PeerOffer {
  _Offer(this.sdp);
  @override
  final String sdp;
  @override
  Future<PeerLink> accept(String answer) => _Dialer._waiting[sdp]!.future;
  @override
  void cancel() {}
}

/// A tracker that gives every offer to the other viewers of the same video.
class _Tracker {
  _Tracker(this._server) {
    _server.transform(WebSocketTransformer()).listen((socket) {
      socket.listen((raw) => _answer(socket, jsonDecode(raw as String) as Map));
    });
  }

  final HttpServer _server;
  final _viewers = <String, Map<String, WebSocket>>{};
  final names = <String>{};

  static Future<_Tracker> start() async =>
      _Tracker(await HttpServer.bind(InternetAddress.loopbackIPv4, 0));

  Future<WebSocket> connect(Uri _) =>
      WebSocket.connect('ws://127.0.0.1:${_server.port}');

  Future<void> stop() => _server.close(force: true);

  void _answer(WebSocket socket, Map message) {
    final hash = message['info_hash'] as String;
    final id = message['peer_id'] as String;
    names.add(hash);
    final swarm = _viewers[hash] ??= {};
    void say(WebSocket? to, Map<String, Object?> what) =>
        to?.add(jsonEncode({'action': 'announce', 'info_hash': hash, ...what}));
    if (message['event'] == 'stopped') {
      swarm.remove(id);
      return;
    }
    if (message['answer'] != null) {
      say(swarm[message['to_peer_id']], {
        'peer_id': id,
        'offer_id': message['offer_id'],
        'answer': message['answer'],
      });
      return;
    }
    swarm[id] = socket;
    say(socket, {'interval': 60, 'complete': 0, 'incomplete': swarm.length});
    final others = swarm.entries.where((e) => e.key != id).iterator;
    for (final offer in message['offers'] as List) {
      if (!others.moveNext()) return;
      say(others.current.value, {
        'peer_id': id,
        'offer_id': (offer as Map)['offer_id'],
        'offer': offer['offer'],
      });
    }
  }
}

/// Asks the site of the test, in the same isolate.
class _Fetcher implements SegmentFetcher {
  @override
  Stream<Uint8List> get(Uri url, {(int, int)? range}) async* {
    final answer = await CoreHttp.client.get(url, headers: {
      if (range != null) 'range': 'bytes=${range.$1}-${range.$2}',
    });
    if (answer.statusCode >= 300) throw const HttpException('no');
    final bytes = answer.bodyBytes;
    for (var at = 0; at < bytes.length; at += 40000) {
      yield bytes.sublist(
          at, at + 40000 < bytes.length ? at + 40000 : bytes.length);
    }
  }

  @override
  void close() {}
}

const _uuid = '9c9de5e8-0a1e-484a-b099-e80766180a6d';
const _folder = 'https://tube.example/static/hls/$_uuid';

/// A video of [count] segments of 4 seconds, in one file.
class _Site {
  _Site({this.version = '9.0.1'});

  final String version;
  static const count = 30;
  static const size = 150000;
  static const head = 800;
  final asked = <String>[];
  bool down = false;

  late final file = Uint8List.fromList(
      List.generate(head + count * size, (i) => (i * 31 + i ~/ 977) & 0xff));

  Uint8List segment(int i) =>
      Uint8List.sublistView(file, head + i * size, head + (i + 1) * size);

  Object get video => {
        'uuid': _uuid,
        'isLive': false,
        'trackerUrls': [
          'wss://tube.example/tracker/socket',
          'https://tube.example/tracker/announce'
        ],
        'streamingPlaylists': [
          {
            'playlistUrl': '$_folder/master.m3u8',
            'segmentsSha256Url': '$_folder/hashes.json',
            'redundancies': <Object>[],
          }
        ],
      };

  Object get config => {
        'serverVersion': version,
        'tracker': {'enabled': true},
        'webrtc': {
          'stunServers': ['stun:stun.example:3478', 'turn:no.example']
        },
      };

  late final http.Client client = MockClient((request) async {
    final path = request.url.pathSegments.last;
    if (path == 'master.m3u8') {
      return http.Response(
          '#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=1280x720,'
          'CODECS="avc1.64001f,mp4a.40.2",SUBTITLES="s"\n720.m3u8\n',
          200);
    }
    if (path == '720.m3u8') {
      return http.Response(
          [
            '#EXTM3U',
            '#EXT-X-VERSION:7',
            '#EXT-X-TARGETDURATION:4',
            '#EXT-X-PLAYLIST-TYPE:VOD',
            '#EXT-X-MAP:URI="v.mp4",BYTERANGE="$head@0"',
            for (var i = 0; i < count; i++)
              '#EXTINF:4.0,\n#EXT-X-BYTERANGE:$size@${head + i * size}\nv.mp4',
            '#EXT-X-ENDLIST',
          ].join('\n'),
          200);
    }
    if (path == 'hashes.json') {
      return http.Response(
          jsonEncode({
            'v.mp4': {
              for (var i = 0; i < count; i++)
                '${head + i * size}-${head + (i + 1) * size - 1}':
                    '${sha256.convert(segment(i))}',
            }
          }),
          200);
    }
    final range = request.headers['range']!;
    asked.add(range);
    if (down) return http.Response('', 503);
    final [from, to] =
        range.replaceFirst('bytes=', '').split('-').map(int.parse).toList();
    return http.Response.bytes(file.sublist(from, to + 1), 206);
  });

  PeerTubeVideo get read => PeerTubeVideo.read(video, config)!;
}

Future<Uint8List> _get(Uri uri, {String? range}) async {
  final client = HttpClient();
  try {
    final request = await client.getUrl(uri);
    if (range != null) request.headers.set('range', range);
    final answer = await request.close();
    final bytes = BytesBuilder();
    await answer.forEach(bytes.add);
    if (answer.statusCode >= 400) throw HttpException('${answer.statusCode}');
    return bytes.takeBytes();
  } finally {
    client.close(force: true);
  }
}

Future<void> _until(bool Function() done) async {
  final limit = Stopwatch()..start();
  while (!done()) {
    if (limit.elapsed > const Duration(seconds: 10)) fail('Too late');
    await Future<void>.delayed(const Duration(milliseconds: 20));
  }
}

void main() {
  // The bytes were written by p2p-media-loader-core 5.1.0 itself.
  group('commands are those of p2p-media-loader', () {
    final samples = {
      '63737472006c100201030001020201012c70100101010763656e64':
          const PeerCommand(PeerCommandType.announcement,
              loaded: [0, 1, 2, 300], loading: [7]),
      '6373747201690200807203010000620200ff63656e64': const PeerCommand(
          PeerCommandType.request,
          segment: 128,
          request: 65536,
          from: 255),
      '6373747202690103730312d68772010063656e64':
          const PeerCommand(PeerCommandType.data, segment: 3, size: 1234567),
    };
    for (final MapEntry(key: bytes, value: command) in samples.entries) {
      test(command.type.name, () {
        final written = command.encode().single;
        expect(_hex(written), bytes);
        expect(PeerCommand.isCommand(written), isTrue);
        final read = PeerCommand.decode(
            Uint8List.sublistView(written, 4, written.length - 4));
        expect(read.type, command.type);
        expect(read.segment, command.segment);
        expect(read.request, command.request);
        expect(read.size, command.size);
        expect(read.from, command.from);
        expect(read.loaded, command.loaded);
        expect(read.loading, command.loading);
      });
    }

    test('a full group of 256 segments', () {
      final all = List.generate(256, (i) => i);
      final written =
          PeerCommand(PeerCommandType.announcement, loaded: all).encode();
      expect(_hex(written.single), startsWith('63737472006c1001010000010203'));
      expect(
          PeerCommand.decode(Uint8List.sublistView(
                  written.single, 4, written.single.length - 4))
              .loaded,
          all);
    });

    test('broken ones are refused', () {
      for (final bytes in [
        <int>[],
        [9],
        [1, 0x69],
        [1, 0x69, 3, 1],
        [1, 0x72, 1, 1],
        [0, 0x6c, 0x10, 2, 1, 1],
      ]) {
        expect(() => PeerCommand.decode(Uint8List.fromList(bytes)),
            throwsFormatException);
      }
    });
  });

  group('the swarm has the name that the page of PeerTube gives it', () {
    String name(String version, {bool sound = false, int lines = 720}) {
      final site = _Site(version: version);
      final video = site.read;
      return video.naming.infoHash(video, sound: sound, index: 0, lines: lines);
    }

    String sha(String text) =>
        base64.encode(sha1.convert(utf8.encode(text)).bytes.sublist(0, 15));

    test('by version', () {
      expect(
          name('8.2.4'),
          base64.encode(md5
              .convert(utf8.encode('v2-$_folder/master.m3u8-main-0'))
              .bytes
              .sublist(1)));
      expect(name('8.3.1'), sha('pt-v2-$_uuid-main-default-720'));
      expect(name('9.0.1'), sha('pt-v2-$_uuid-main-default-720'));
      expect(name('9.1.0'), sha('v3-pt-$_uuid-main-default-720'));
      expect(name('9.0.1', sound: true, lines: 0),
          sha('pt-v2-$_uuid-secondary-default-default'));
      expect(name('9.0.1'), hasLength(20));
    });

    test('older servers, lives and closed trackers play without peers', () {
      final site = _Site();
      expect(PeerTubeVideo.read(site.video, {'serverVersion': '7.0.0'}), null);
      expect(
          PeerTubeVideo.read(
              {...site.video as Map, 'isLive': true}, site.config),
          null);
      expect(
          PeerTubeVideo.read(site.video, {
            'serverVersion': '9.0.1',
            'tracker': {'enabled': false}
          }),
          null);
      expect(
          PeerTubeVideo.read(site.video, site.config,
              playing: Uri.parse('https://tube.example/other.m3u8')),
          null);
      expect(site.read.trackers, hasLength(1));
      expect(site.read.stunServers, ['stun:stun.example:3478']);
    });
  });

  group('a peer', () {
    final bytes = Uint8List.fromList(List.generate(200000, (i) => i & 0xff));
    (SegmentPeer, SegmentPeer) peers({Uint8List? given}) {
      final (a, b) = _Link.pair();
      SegmentPeer peer(String id, PeerLink link, Uint8List? data) =>
          SegmentPeer(id, link,
              onNews: () {}, read: (i) async => i == 5 ? data : null);
      return (peer('a', a, null), peer('b', b, given ?? bytes));
    }

    test('gives a segment in pieces', () async {
      final (a, b) = peers();
      b.announce([5], []);
      await _until(() => a.has(5));
      expect(await a.download(5, bytes.length), bytes);
      expect(b.uploadedBytes, bytes.length);
      expect(a.isFree, isTrue);
    });

    test('that no longer has it stays', () async {
      final (a, _) = peers();
      await expectLater(a.download(6, 10), throwsStateError);
      expect(a.isClosed, isFalse);
    });

    test('that says another size is left', () async {
      final (a, b) = peers();
      await expectLater(a.download(5, 10), throwsStateError);
      expect(a.isClosed, isTrue);
      await _until(() => b.isClosed);
    });

    test('that says nothing is given up', () async {
      final (a, _) = _Link.pair();
      final peer = SegmentPeer('a', a, onNews: () {}, read: (_) async => null);
      await expectLater(peer.download(5, 10), throwsStateError);
      expect(peer.isFree, isTrue);
    });
  });

  group('the isolate that downloads', () {
    late HttpServer server;
    late IsolateFetcher fetcher;
    final file = Uint8List.fromList(List.generate(900000, (i) => i * 7 & 0xff));

    setUp(() async {
      server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
      server.listen((request) async {
        final range = RegExp(r'bytes=(\d+)-(\d+)')
            .firstMatch(request.headers.value('range') ?? '');
        final answer = request.response..bufferOutput = false;
        if (request.uri.path == '/missing') answer.statusCode = 404;
        if (range != null) answer.statusCode = 206;
        final part = range == null
            ? file
            : file.sublist(int.parse(range[1]!), int.parse(range[2]!) + 1);
        for (var at = 0; at < part.length; at += 9000) {
          answer.add(part.sublist(at, (at + 9000).clamp(0, part.length)));
          await answer.flush();
          if (request.uri.path == '/slow') {
            await Future<void>.delayed(const Duration(milliseconds: 50));
          }
        }
        await answer.close();
      });
      fetcher = await IsolateFetcher.start();
    });
    tearDown(() async {
      fetcher.close();
      await server.close(force: true);
    });

    Uri at(String path) => Uri.parse('http://127.0.0.1:${server.port}$path');

    test('joins the small pieces', () async {
      final parts = await fetcher.get(at('/v.mp4')).toList();
      expect(parts.expand((p) => p), file);
      expect(parts.length, lessThan(30));
      final some =
          await fetcher.get(at('/v.mp4'), range: (100, 50099)).toList();
      expect(some.expand((p) => p), file.sublist(100, 50100));
    });

    test('tells a refusal', () {
      expect(
          fetcher.get(at('/missing')).toList(), throwsA(isA<HttpException>()));
    });

    test('stops when nobody listens', () async {
      final first = await fetcher.get(at('/slow')).first;
      expect(first, isNotEmpty);
      expect(await fetcher.get(at('/v.mp4'), range: (0, 9)).first,
          file.sublist(0, 10));
    });

    test('ends what is left when it closes', () async {
      final all = fetcher.get(at('/slow')).toList();
      final end = expectLater(all, throwsStateError);
      await Future<void>.delayed(const Duration(milliseconds: 100));
      fetcher.close();
      await end;
    });
  });

  group('a stream', () {
    late _Site site;
    late _Tracker tracker;
    final open = <PeerTubeStream>[];

    setUp(() async {
      site = _Site();
      tracker = await _Tracker.start();
      CoreHttp.client = site.client;
    });
    tearDown(() async {
      for (final stream in open) {
        await stream.close();
      }
      open.clear();
      await tracker.stop();
    });

    Future<PeerTubeStream> start({bool upload = true}) async {
      final stream = await PeerTubeStream.open(site.read,
          dialer: _Dialer.new,
          connect: tracker.connect,
          fetcher: _Fetcher(),
          upload: upload);
      open.add(stream);
      return stream;
    }

    Uri at(PeerTubeStream stream, String name) =>
        Uri.parse(stream.address).resolve(name);

    test('is a playlist of this device with the same bytes', () async {
      final stream = await start();
      final master = utf8.decode(await _get(Uri.parse(stream.address)));
      expect(master, contains('RESOLUTION=1280x720'));
      expect(master, isNot(contains('SUBTITLES')));
      final list = utf8.decode(await _get(at(stream, '0.m3u8')));
      expect(list, contains('#EXT-X-MAP:URI="0-start.mp4"'));
      expect('0-'.allMatches(list), hasLength(_Site.count + 1));
      expect(list, isNot(contains('BYTERANGE')));
      expect(await _get(at(stream, '0-start.mp4')),
          site.file.sublist(0, _Site.head));
      expect(await _get(at(stream, '0-0.mp4')), site.segment(0));
      expect(await _get(at(stream, '0-1.mp4'), range: 'bytes=1000-'),
          site.segment(1).sublist(1000));
      expect(stream.heightFor(1080), 720);
      expect(stream.heightFor(480), null);
      // Nobody is watching yet.
      expect(tracker.names, isEmpty);
    });

    test('is closed to who does not know its address', () async {
      final stream = await start();
      final root = Uri.parse(stream.address);
      expect(_get(root.replace(path: '/master.m3u8')),
          throwsA(isA<HttpException>()));
      expect(_get(at(stream, '7.m3u8')), throwsA(isA<HttpException>()));
      expect(_get(at(stream, '0-99.mp4')), throwsA(isA<HttpException>()));
    });

    test('takes the segments from who already has them', () async {
      final first = await start();
      await _get(at(first, '0-0.mp4'));
      first.watch(const Duration(seconds: 90));
      for (var i = 1; i < _Site.count; i++) {
        expect(await _get(at(first, '0-$i.mp4')), site.segment(i));
      }
      expect(first.peerBytes, 0);
      site.asked.clear();

      final second = await start();
      await _get(at(second, '0-0.mp4'));
      second.watch(const Duration(seconds: 1));
      await _until(() => second.peers == 1 && first.peers == 1);
      for (var i = 1; i < _Site.count; i++) {
        expect(await _get(at(second, '0-$i.mp4')), site.segment(i));
      }
      expect(second.peerBytes, greaterThan(second.httpBytes));
      expect(first.uploadedBytes, greaterThanOrEqualTo(second.peerBytes));
      expect(tracker.names, hasLength(1));
    });

    test('that must not upload offers nothing', () async {
      final first = await start(upload: false);
      await _get(at(first, '0-0.mp4'));
      first.watch(const Duration(seconds: 2));
      await _get(at(first, '0-1.mp4'));
      final second = await start();
      await _get(at(second, '0-0.mp4'));
      second.watch(const Duration(seconds: 2));
      await _until(() => second.peers == 1);
      await _get(at(second, '0-1.mp4'));
      await _get(at(second, '0-2.mp4'));
      expect(second.peerBytes, 0);
      expect(first.uploadedBytes, 0);
    });

    test('does not show what a peer made up', () async {
      final first = await start();
      await _get(at(first, '0-0.mp4'));
      first.watch(const Duration(seconds: 90));
      for (var i = 1; i < _Site.count; i++) {
        await _get(at(first, '0-$i.mp4'));
      }
      // The same stream, with other bytes in the hands of the first viewer.
      final honest = site;
      site = _Site();
      site.file.fillRange(0, site.file.length, 7);
      final liar = first;
      final wrong = <String, Object?>{};
      CoreHttp.client = MockClient((request) async {
        final answer =
            await honest.client.get(request.url, headers: request.headers);
        if (!request.url.path.endsWith('.json')) return answer;
        final all = jsonDecode(answer.body) as Map;
        final hashes = all['v.mp4'] as Map;
        wrong.addAll({
          'v.mp4': {for (final key in hashes.keys) key: '0' * 64}
        });
        return http.Response(jsonEncode(wrong), 200);
      });
      final second = await start();
      await _get(at(second, '0-0.mp4'));
      second.watch(const Duration(seconds: 1));
      await _until(() => second.peers == 1);
      for (var i = 1; i < 8; i++) {
        expect(await _get(at(second, '0-$i.mp4')), honest.segment(i));
      }
      expect(wrong, isNotEmpty);
      expect(liar.uploadedBytes, greaterThan(0));
      expect(second.peerBytes, 0);
    });

    test('goes back to what was asked before a jump', () async {
      final stream = await start();
      await _get(at(stream, '0-0.mp4'));
      // Too far to be downloaded at once, then left behind.
      final early = _get(at(stream, '0-12.mp4'));
      await Future<void>.delayed(const Duration(milliseconds: 100));
      await _get(at(stream, '0-25.mp4'));
      expect(await early, site.segment(12));
    }, timeout: const Timeout(Duration(seconds: 40)));

    test('says when the servers have nothing', () async {
      final stream = await start();
      site.down = true;
      await expectLater(_get(at(stream, '0-0.mp4')), throwsA(isA<Exception>()));
    });
  });
}

/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:fedi3/services/picture_cache.dart';
import 'package:flutter/painting.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late Directory folder;
  late HttpServer server;
  late String url;
  late DateTime now;
  late List<HttpHeaders> asked;
  late void Function(HttpRequest request) answer;

  PictureCache open({int maxBytes = 1000000}) =>
      PictureCache(folder, maxBytes: maxBytes, now: () => now);

  setUp(() async {
    folder = Directory.systemTemp.createTempSync('fedi3_pictures_');
    server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    url = 'http://127.0.0.1:${server.port}/a.png';
    now = DateTime.now();
    asked = [];
    answer = (request) => request.response.add([1, 2, 3]);
    server.listen((request) async {
      asked.add(request.headers);
      answer(request);
      await request.response.close();
    });
  });
  tearDown(() async {
    await server.close(force: true);
    folder.deleteSync(recursive: true);
  });

  test('a picture is downloaded once, also after the app starts again',
      () async {
    expect(await open().load(url), [1, 2, 3]);
    expect(await open().load(url), [1, 2, 3]);
    expect(asked, hasLength(1));
  });

  test('an old copy is checked with the server and not sent again', () async {
    answer = (request) {
      request.response.headers
        ..set('etag', '"x"')
        ..set('cache-control', 'max-age=60');
      request.response.add([1, 2, 3]);
    };
    await open().load(url);
    now = now.add(const Duration(hours: 23));
    await open().load(url);
    expect(asked, hasLength(1), reason: 'kept for a day at least');

    now = now.add(const Duration(hours: 2));
    answer = (request) => request.response.statusCode = 304;
    expect(await open().load(url), [1, 2, 3]);
    expect(asked.last.value('if-none-match'), '"x"');
    await open().load(url);
    expect(asked, hasLength(2), reason: 'fresh again after the answer');
  });

  test('an old copy is shown when its server does not answer', () async {
    await open().load(url);
    now = now.add(const Duration(days: 40));
    answer = (request) => request.response.statusCode = 503;
    expect(await open().load(url), [1, 2, 3]);
    await server.close(force: true);
    expect(await open().load(url), [1, 2, 3]);
  });

  test('a replaced picture takes the place of the old one', () async {
    await open().load(url);
    now = now.add(const Duration(days: 40));
    answer = (request) => request.response.add([9]);
    expect(await open().load(url), [9]);
    expect(await open().load(url), [9]);
    expect(asked, hasLength(2));
  });

  test('errors and no-store answers are not kept', () async {
    answer = (request) => request.response.statusCode = 404;
    await expectLater(
        open().load(url), throwsA(isA<NetworkImageLoadException>()));
    answer = (request) {
      request.response.headers.set('cache-control', 'no-store');
      request.response.add([1]);
    };
    await open().load(url);
    expect(folder.listSync(), isEmpty);
  });

  test('a damaged file is downloaded again', () async {
    await open().load(url);
    (folder.listSync().single as File).writeAsBytesSync([0, 1]);
    expect(await open().load(url), [1, 2, 3]);
  });

  test('an answer that is not a picture is asked again', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    HttpOverrides.global = null;
    PictureCache.instance = PictureCache(folder,
        client: () => HttpClient()
          ..connectionFactory =
              (_, __, ___) => Socket.startConnect(server.address, server.port));
    addTearDown(() => PictureCache.instance = null);
    Future<Object?> show() {
      final done = Completer<Object?>();
      networkImage('http://pictures.example/a.png')
          .resolve(ImageConfiguration.empty)
          .addListener(ImageStreamListener((_, __) => done.complete(),
              onError: (error, _) => done.complete(error)));
      return done.future;
    }

    expect(await show(), isNotNull);
    expect(folder.listSync(), isEmpty);
    answer = (request) => request.response.add(base64Decode(
        'R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'));
    expect(await show(), isNull);
    expect(asked, hasLength(2));
    expect(folder.listSync(), hasLength(1));
  });

  test('the pictures not seen for the longest time make room', () async {
    answer = (request) => request.response.add(List.filled(400, 7));
    final cache = open(maxBytes: 1200);
    for (var i = 0; i < 4; i++) {
      await cache.load('$url?$i');
      for (final file in folder.listSync().whereType<File>()) {
        file.setLastModifiedSync(
            file.lastModifiedSync().subtract(const Duration(hours: 1)));
      }
    }
    await cache.trim();
    final requests = asked.length;
    await cache.load('$url?3');
    expect(asked, hasLength(requests));
    await cache.load('$url?0');
    expect(asked, hasLength(requests + 1));
  });

  test('clearing forgets everything, also what is arriving', () async {
    final cache = open();
    await cache.load(url);
    final arriving = cache.load('$url?2');
    await cache.clear();
    await arriving;
    expect(folder.listSync(), isEmpty);
  });

  test('only the addresses of other servers are kept', () async {
    expect(PictureCache.accepts('https://other.test/a.png'), isTrue);
    for (final own in [
      'http://127.0.0.1:8788/_fedi3/chat/media/x',
      'http://localhost:8788/users/a/media/x',
      'http://[::1]/x',
      'file:///x',
      '',
    ]) {
      expect(PictureCache.accepts(own), isFalse, reason: own);
    }
    expect(networkImage('https://other.test/a.png'), isA<NetworkImage>());
    PictureCache.instance = open();
    addTearDown(() => PictureCache.instance = null);
    expect(networkImage('https://other.test/a.png'),
        networkImage('https://other.test/a.png'));
    expect(
        networkImage('https://other.test/a.png'), isNot(isA<NetworkImage>()));
    expect(networkImage('http://127.0.0.1/x'), isA<NetworkImage>());
  });
}

import 'dart:async';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

import 'package:fedi3/model/core_config.dart';
import 'package:fedi3/services/relay_spool_poller.dart';

CoreConfig _config({String relayWs = 'wss://relay.example.org/ws'}) =>
    CoreConfig.fromJson({
      'username': 'alice',
      'domain': 'relay.example.org',
      'publicBaseUrl': 'https://relay.example.org',
      'relayWs': relayWs,
      'relayToken': '0123456789abcdef',
      'bind': '127.0.0.1:8788',
      'internalToken': 'internal-token',
      'p2pEnable': false,
      'displayName': '',
      'summary': '',
      'iconUrl': '',
      'iconMediaType': '',
      'imageUrl': '',
      'imageMediaType': '',
      'manuallyApprovesFollowers': false,
      'blockedDomains': [],
      'blockedActors': [],
      'apRelays': [],
    });

Future<void> _waitForCursor(File file) async {
  final elapsed = Stopwatch()..start();
  while (!await file.exists()) {
    if (elapsed.elapsed > const Duration(seconds: 5)) {
      fail('The retried poll never committed its cursor');
    }
    await Future<void>.delayed(const Duration(milliseconds: 20));
  }
}

void main() {
  late Directory dir;

  setUp(() async {
    dir = await Directory.systemTemp.createTemp('fedi3-spool-test');
  });

  tearDown(() async {
    await dir.delete(recursive: true);
  });

  test('notification-only changes wake core and retry failed synchronization',
      () async {
    var wakes = 0;
    var notifications = 0;
    final client = MockClient((_) async => http.Response(
        jsonEncode({'items': [], 'latest_id': 0, 'notifications_cursor': 42}),
        200));
    final poller = RelaySpoolPoller(
        config: _config(),
        directory: dir,
        client: client,
        interval: const Duration(milliseconds: 20),
        onNewItems: () async {
          wakes++;
        },
        onNewNotifications: (cursor) async {
          expect(cursor, 42);
          notifications++;
          if (notifications == 1) throw StateError('sync not complete');
        });
    try {
      await poller.start();
      expect(
          await File('${dir.path}/${poller.cursorFileName}').exists(), isFalse);
      await _waitForCursor(File('${dir.path}/${poller.cursorFileName}'));
      expect(wakes, 2);
      expect(notifications, 2);
      final saved = jsonDecode(
          await File('${dir.path}/${poller.cursorFileName}').readAsString());
      expect(saved['notifications_cursor'], 42);
    } finally {
      await poller.stop();
    }
    var restoredWakes = 0;
    final restored = RelaySpoolPoller(
        config: _config(),
        directory: dir,
        client: MockClient((_) async => http.Response(
            jsonEncode(
                {'items': [], 'latest_id': 0, 'notifications_cursor': 42}),
            200)),
        onNewItems: () async {
          restoredWakes++;
        });
    try {
      await restored.start();
      expect(restoredWakes, 0);
    } finally {
      await restored.stop();
    }
  });

  test('wake cursor is isolated by account and relay', () {
    RelaySpoolPoller make(CoreConfig cfg) =>
        RelaySpoolPoller(config: cfg, directory: dir, onNewItems: () async {});
    final first = make(_config());
    expect(make(_config().copyWith(username: 'bob')).cursorFileName,
        isNot(first.cursorFileName));
    expect(make(_config(relayWs: 'wss://other.example')).cursorFileName,
        isNot(first.cursorFileName));
  });

  test('failed core wake retries without committing its cursor', () async {
    var attempts = 0;
    final client = MockClient((request) async => http.Response(
        jsonEncode({
          'latest_id': 1,
          'items': request.url.queryParameters['after'] == '0'
              ? [
                  {'id': 1}
                ]
              : [],
        }),
        200));
    final poller = RelaySpoolPoller(
        config: _config(),
        directory: dir,
        client: client,
        interval: const Duration(milliseconds: 20),
        onNewItems: () async {
          attempts++;
          if (attempts == 1) throw StateError('synthetic start failure');
        });
    try {
      await poller.start();
      expect(
          await File('${dir.path}/${poller.cursorFileName}').exists(), isFalse);
      await _waitForCursor(File('${dir.path}/${poller.cursorFileName}'));
      expect(attempts, 2);
      expect(
          jsonDecode(await File('${dir.path}/${poller.cursorFileName}')
              .readAsString())['last_id'],
          1);
    } finally {
      await poller.stop();
    }
  });

  test('polls the relay spool and wakes on new items', () async {
    var wakes = 0;
    var seenAfter = '';
    final client = MockClient((request) async {
      seenAfter = request.url.queryParameters['after'] ?? '';
      expect(request.url.path, '/_fedi3/chat/spool');
      expect(request.headers['Authorization'], 'Bearer 0123456789abcdef');
      return http.Response(
        jsonEncode({
          'items': [
            {
              'id': 7,
              'envelope': {'kind': 'chat'}
            },
          ],
          'latest_id': 7,
        }),
        200,
      );
    });
    final poller = RelaySpoolPoller(
      config: _config(),
      directory: dir,
      onNewItems: () async => wakes++,
      interval: const Duration(hours: 1),
      client: client,
    );
    await poller.start();
    expect(wakes, 1);
    expect(seenAfter, '0');
    final cursor = jsonDecode(
      await File('${dir.path}${Platform.pathSeparator}${poller.cursorFileName}')
          .readAsString(),
    );
    expect(cursor['last_id'], 7);
    await poller.stop();
  });

  test('empty spool does not wake the core', () async {
    var wakes = 0;
    final client = MockClient((request) async {
      return http.Response(
        jsonEncode({'items': <dynamic>[], 'latest_id': 3}),
        200,
      );
    });
    final poller = RelaySpoolPoller(
      config: _config(),
      directory: dir,
      onNewItems: () async => wakes++,
      interval: const Duration(hours: 1),
      client: client,
    );
    await poller.start();
    expect(wakes, 0);
    await poller.stop();
  });

  test('stays disabled without a relay', () async {
    var wakes = 0;
    final poller = RelaySpoolPoller(
      config: _config(relayWs: ''),
      directory: dir,
      onNewItems: () async => wakes++,
    );
    expect(poller.enabled, isFalse);
    await poller.start();
    expect(wakes, 0);
    await poller.stop();
  });

  test('the poll tells the relay whether the app is open in the background',
      () async {
    for (final status in ['away', null]) {
      final polled = Completer<Uri>();
      final poller = RelaySpoolPoller(
        config: _config(),
        directory: dir,
        onNewItems: () async {},
        presence: () async => status,
        client: MockClient((request) async {
          if (!polled.isCompleted) polled.complete(request.url);
          return http.Response('{"latest_id":0,"items":[]}', 200);
        }),
      );
      await poller.start();
      await poller.stop();
      expect((await polled.future).queryParameters['presence'], status);
    }
  });

  test('the relay holds the request, and news is followed by the next one',
      () async {
    final asked = <Uri>[];
    final held = <Completer<http.Response>>[];
    var wakes = 0;
    http.Response answer(int id, {bool news = false}) => http.Response(
        jsonEncode({
          'latest_id': id,
          'items': [
            if (news) {'id': id}
          ],
        }),
        200);
    final poller = RelaySpoolPoller(
      config: _config(),
      directory: dir,
      interval: const Duration(hours: 1),
      onNewItems: () async => wakes++,
      client: MockClient((request) {
        asked.add(request.url);
        if (asked.length == 1) return Future.value(answer(0));
        held.add(Completer());
        return held.last.future;
      }),
    );
    Future<void> waitForRequests(int count) async {
      for (var i = 0; i < 250 && asked.length < count; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
      expect(asked.length, count);
    }

    // The first answer must not wait.
    await poller.start();
    expect(asked.single.queryParameters, isNot(contains('wait')));
    await waitForRequests(2);
    expect(asked.last.queryParameters['wait'], '90');
    held.last.complete(answer(5, news: true));
    // No pause after news.
    await waitForRequests(3);
    expect(wakes, 1);
    expect(asked.last.queryParameters['after'], '5');
    // An answer that did not wait: this relay does not hold requests.
    held.last.complete(answer(5));
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect(asked.length, 3);
    poller.askAgain();
    await waitForRequests(4);
    await poller.stop();
    held.last.complete(answer(5));
  });

  test('a copy of what the user wrote elsewhere does not wake the core',
      () async {
    var wakes = 0;
    Future<void> poll(List<String> senders) async {
      var answered = false;
      final poller = RelaySpoolPoller(
        config: _config(),
        directory: dir,
        onNewItems: () async => wakes++,
        client: MockClient((_) {
          if (answered) return Completer<http.Response>().future;
          answered = true;
          return Future.value(http.Response(
              jsonEncode({
                'latest_id': 9,
                'items': [
                  for (final sender in senders)
                    {
                      'id': 9,
                      'envelope': {'sender_actor': sender}
                    }
                ],
              }),
              200));
        }),
      );
      await poller.start();
      await poller.stop();
      final saved = jsonDecode(
          await File('${dir.path}/${poller.cursorFileName}').readAsString());
      expect(saved['last_id'], 9);
    }

    const own = 'https://relay.example.org/users/alice';
    await poll([own]);
    expect(wakes, 0);
    await poll([own, 'https://relay.example.org/users/bob']);
    expect(wakes, 1);
  });

  test('a notification that cannot be read does not wake the core forever',
      () async {
    var wakes = 0;
    final poller = RelaySpoolPoller(
      config: _config(),
      directory: dir,
      interval: const Duration(milliseconds: 20),
      onNewItems: () async => wakes++,
      onNewNotifications: (_) async => throw StateError('foreign keys'),
      client: MockClient((_) async => http.Response(
          '{"items":[],"latest_id":0,"notifications_cursor":42}', 200)),
    );
    await poller.start();
    await _waitForCursor(File('${dir.path}/${poller.cursorFileName}'));
    await Future<void>.delayed(const Duration(milliseconds: 200));
    await poller.stop();
    expect(wakes, 3);
  });

  test('failures in a row are further and further apart', () async {
    var asked = 0;
    final poller = RelaySpoolPoller(
      config: _config(),
      directory: dir,
      interval: const Duration(milliseconds: 50),
      onNewItems: () async {},
      client: MockClient((_) async {
        asked++;
        return http.Response('', 503);
      }),
    );
    await poller.start();
    // At 0, 50, 150, 350, 750 and 1550 ms: a fixed pause would ask 20 times.
    await Future<void>.delayed(const Duration(milliseconds: 1000));
    expect(asked, inInclusiveRange(3, 5));
    // Another network starts again with the short pause.
    final before = asked;
    poller.askAgain();
    await Future<void>.delayed(const Duration(milliseconds: 200));
    await poller.stop();
    expect(asked - before, inInclusiveRange(2, 3));
  });
}

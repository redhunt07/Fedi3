import 'dart:convert';
import 'dart:io';
import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/incoming_call_notifications.dart';
import 'package:fedi3/services/settled_calls.dart';
import 'package:flutter_test/flutter_test.dart';
import '../support/fake_http.dart';
import '../support/test_config.dart';

void main() {
  test(
      'background polling recovers invites, deduplicates and cancels ended calls',
      () async {
    final client = FakeHttpClient();
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final now = DateTime.now().millisecondsSinceEpoch;
    var action = 'invite';
    var id = 1;
    client.handler = (request) {
      final after =
          int.tryParse(request.url.queryParameters['after_id'] ?? '0') ?? 0;
      return FakeHttpResponse(
          body: jsonEncode({
        'items': after >= id
            ? []
            : [
                {
                  'id': id,
                  'thread_id': 'thread',
                  'call_id': 'background-call',
                  'from_actor': 'https://remote.test/users/bob',
                  'action': action,
                  'data': {'media': 'audio'},
                  'created_at_ms': now,
                }
              ]
      }));
    };
    final shown = <String>[];
    var cancelled = 0;
    final calls = IncomingCallNotifications(
        api: CoreApi(config: buildTestConfig()),
        selfActor: 'https://example.test/users/alice',
        onInvite: (s) async => shown.add(s.callId),
        onEnded: () async {
          cancelled++;
        },
        onMissed: (_) async {});
    await calls.poll();
    await calls.poll();
    expect(shown, ['background-call']);
    action = 'leave';
    id = 2;
    await calls.poll();
    expect(cancelled, 1);
    expect(client.lastRequest.url.queryParameters['after_id'], '1');
  });

  test('the notification goes away when another device answers', () async {
    final client = FakeHttpClient();
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    final now = DateTime.now().millisecondsSinceEpoch;
    Map<String, Object> signal(int id, String from, String action) => {
          'id': id,
          'thread_id': 'thread',
          'call_id': 'elsewhere',
          'from_actor': from,
          'action': action,
          'data': {'media': 'audio'},
          'created_at_ms': now,
        };
    var items = [signal(1, 'https://remote.test/users/bob', 'invite')];
    client.handler =
        (request) => FakeHttpResponse(body: jsonEncode({'items': items}));
    var shown = 0;
    var cancelled = 0;
    IncomingCallNotifications watcher() => IncomingCallNotifications(
        api: CoreApi(config: buildTestConfig()),
        selfActor: 'https://example.test/users/alice',
        onInvite: (_) async => shown++,
        onEnded: () async => cancelled++,
        onMissed: (_) async {});
    final calls = watcher();
    await calls.poll();
    items = [signal(2, 'https://example.test/users/alice', 'accept')];
    await calls.poll();
    expect((shown, cancelled), (1, 1));
    // Answered before this device even heard of it: it never rings.
    items = [signal(1, 'https://remote.test/users/bob', 'invite'), ...items];
    await watcher().poll();
    expect(shown, 1);
  });

  /// Feeds batches of `(sender, action, call, data)` to a watcher and records
  /// what it rings for.
  Future<List<String>> ringsFor(
      List<List<(String, String, String, Map<String, Object>)>> batches,
      {Duration age = Duration.zero,
      Duration answerTime = Duration.zero}) async {
    final client = FakeHttpClient();
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    var id = 0;
    var batch = <(String, String, String, Map<String, Object>)>[];
    client.handler = (_) => FakeHttpResponse(
            body: jsonEncode({
          'items': [
            for (final (from, action, call, data) in batch)
              {
                'id': ++id,
                'thread_id': 'thread',
                'thread_kind': 'group',
                'call_id': call,
                'from_actor': 'https://remote.test/users/$from',
                'action': action,
                'data': data,
                'created_at_ms':
                    DateTime.now().subtract(age).millisecondsSinceEpoch,
              }
          ]
        }));
    final events = <String>[];
    final calls = IncomingCallNotifications(
        api: CoreApi(config: buildTestConfig()),
        selfActor: 'https://remote.test/users/me',
        answerTime: answerTime,
        onInvite: (call) async => events.add(
            'ring ${call.callId}${call.isConference ? ' conference' : ''}'),
        onEnded: () async => events.add('stop'),
        onMissed: (call) async =>
            events.add('missed ${call.callId}${call.isVideo ? ' video' : ''}'));
    for (batch in batches) {
      await calls.poll();
    }
    return events;
  }

  test('a repeated invitation rings once, even after it was refused', () async {
    expect(
        await ringsFor([
          [('bob', 'invite', 'a', {})],
          [('bob', 'invite', 'a', {})],
          [('me', 'decline', 'a', {})],
          [('bob', 'invite', 'a', {})],
        ]),
        ['ring a', 'stop']);
  });

  test('a member that leaves does not stop the ringing of the others',
      () async {
    expect(
        await ringsFor([
          [('bob', 'invite', 'a', {})],
          [('carol', 'decline', 'a', {}), ('dave', 'leave', 'a', {})],
        ]),
        ['ring a']);
  });

  test('a conference rings until it is joined elsewhere or really over',
      () async {
    const start = ('bob', 'conference_start', 'room', {'media': 'video'});
    expect(
        await ringsFor([
          [start],
          [
            (
              'bob',
              'conference_end',
              'room',
              {'successor': 'https://remote.test/users/carol'}
            )
          ],
          [('me', 'conference_join', 'room', {})],
        ]),
        ['ring room conference', 'stop']);
    expect(
        await ringsFor([
          [start, ('bob', 'conference_end', 'room', {})],
        ]),
        ['missed room video']);
  });

  test('of several calls the newest one that is still open rings', () async {
    expect(
        await ringsFor([
          [
            ('bob', 'invite', 'a', {}),
            ('carol', 'invite', 'b', {}),
            ('dave', 'invite', 'c', {}),
            ('dave', 'leave', 'c', {}),
          ],
        ]),
        ['missed c', 'ring b']);
  });

  group('a missed call', () {
    late Directory dir;
    setUp(() async {
      dir = await Directory.systemTemp.createTemp('fedi3_settled_calls_');
      SettledCalls.useDirectory(dir);
    });
    tearDown(() async {
      SettledCalls.useDirectory(null);
      await dir.delete(recursive: true);
    });
    const invite = ('bob', 'invite', 'a', {'media': 'video'});

    test('is told once, also when the app and the service both see it',
        () async {
      const calls = [
        [invite],
        [('bob', 'leave', 'a', <String, Object>{})],
      ];
      expect(await ringsFor(calls), ['ring a', 'stop', 'missed a video']);
      expect(await ringsFor(calls), isEmpty);
    });

    test('is one that nobody answered in time', () async {
      const age = Duration(seconds: 70);
      expect(
          await ringsFor([
            [invite]
          ], age: age),
          ['missed a video']);
      expect(
          await ringsFor([
            [
              ('bob', 'invite', 'b', {}),
              ('me', 'accept', 'b', {}),
            ]
          ], age: age),
          isEmpty);
    });

    test('is not one that this account answered or refused', () async {
      for (final (call, action) in [('a', 'accept'), ('b', 'decline')]) {
        expect(
            await ringsFor([
              [('bob', 'invite', call, {})],
              [('me', action, call, {})],
              [('bob', 'leave', call, {})],
            ]),
            ['ring $call', 'stop']);
      }
      // On this device: there is no signal of its own to read.
      expect(await SettledCalls.settle('c'), isTrue);
      expect(await SettledCalls.settle('c'), isFalse);
      expect(
          await ringsFor([
            [('bob', 'invite', 'c', {})],
            [('bob', 'leave', 'c', {})],
          ]),
          isEmpty);
    });

    test('came while the phone was off, unless another device answered',
        () async {
      const missed = ('bob', 'missed', 'a', {'media': 'audio', 'at': 1000});
      expect(
          await ringsFor([
            [missed],
            [('me', 'accept', 'a', {})],
          ], answerTime: const Duration(minutes: 1)),
          isEmpty);
      expect(
          await ringsFor([
            [('me', 'decline', 'b', {}), ('bob', 'missed', 'b', {})],
            [('bob', 'missed', 'c', {})],
          ]),
          ['missed c']);
    });
  });
}

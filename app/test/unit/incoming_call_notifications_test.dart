import 'dart:convert';
import 'package:fedi3/core/core_api.dart';
import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/incoming_call_notifications.dart';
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
        });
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
        onEnded: () async => cancelled++);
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
      List<List<(String, String, String, Map<String, Object>)>> batches) async {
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
                'created_at_ms': DateTime.now().millisecondsSinceEpoch,
              }
          ]
        }));
    final events = <String>[];
    final calls = IncomingCallNotifications(
        api: CoreApi(config: buildTestConfig()),
        selfActor: 'https://remote.test/users/me',
        onInvite: (call) async => events.add(
            'ring ${call.callId}${call.isConference ? ' conference' : ''}'),
        onEnded: () async => events.add('stop'));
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
        isEmpty);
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
        ['ring b']);
  });
}

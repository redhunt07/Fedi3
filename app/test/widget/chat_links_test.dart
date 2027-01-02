/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/chat_models.dart';
import 'package:fedi3/services/actor_repository.dart';
import 'package:fedi3/services/chat_outbox.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/screens/profile_screen.dart';
import 'package:fedi3/ui/widgets/link_preview_card.dart';
import 'package:fedi3/ui/widgets/mention_pill.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Map<String, dynamic> _message(String text, {Map<String, dynamic>? card}) => {
      'message_id': 'm1',
      'thread_id': 't1',
      'sender_actor': 'https://fedi3.test/users/bob',
      'sender_device': 'dev',
      'created_at_ms': 1000,
      'edited_at_ms': null,
      'deleted': false,
      'body_json':
          jsonEncode({'op': 'message', 'text': text, 'link_preview': card}),
    };

FakeHttpClient _client(Map<String, dynamic> message) =>
    FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'))
      ..json('GET', '/_fedi3/chat/threads/t1', {
        'items': [message],
        'next': null,
      })
      ..json('GET', '/.well-known/webfinger', {
        'links': [
          {
            'rel': 'self',
            'type': 'application/activity+json',
            'href': 'https://social.example/users/eve',
          }
        ],
      })
      ..json('GET', '/users/eve', {
        'type': 'Person',
        'id': 'https://social.example/users/eve',
        'preferredUsername': 'eve',
        'name': 'Eve Rossi',
        'summary': '<p>Hello there</p>',
      })
      ..route(
          'GET',
          '/_fedi3/stream',
          FakeHttpResponse(
              headers: const {'content-type': 'text/event-stream'}, body: ''));

Future<AppState> _open(WidgetTester tester, FakeHttpClient client) async {
  await setUpPumpEnv(tester);
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  final before = ActorRepository.instance.core;
  ActorRepository.instance.core = () => app.config;
  addTearDown(() => ActorRepository.instance.core = before);
  await pumpScreen(
      tester, ChatThreadScreen(appState: app, threadId: 't1', title: 'Bob'));
  for (var i = 0; i < 8; i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
  return app;
}

Iterable<http.BaseRequest> _to(FakeHttpClient client, String host) =>
    client.requests.where((r) => r.url.host == host);

void main() {
  testWidgets(
      'a link shows the card of the sender and asks nothing to the site',
      (tester) async {
    final client = _client(_message('look https://news.example/a.', card: {
      'url': 'https://news.example/a',
      'title': 'A title',
      'description': 'Some words',
    }));
    await _open(tester, client);
    expect(find.text('A title'), findsOneWidget);
    expect(find.text('news.example'), findsOneWidget);
    expect(_to(client, 'news.example'), isEmpty);
  });

  testWidgets('a card that leads somewhere else is not shown', (tester) async {
    final client = _client(_message('https://bank.example/', card: {
      'url': 'https://evil.example/',
      'title': 'Bank',
    }));
    await _open(tester, client);
    expect(find.byType(LinkPreviewCard), findsNothing);
    expect(find.text('Bank'), findsNothing);
  });

  testWidgets(
      'a mention has the short name and its preview leads to the profile',
      (tester) async {
    final client = _client(_message('ask @eve@social.example please'));
    await _open(tester, client);
    final pill = find.byType(MentionPill);
    expect(
        find.descendant(of: pill, matching: find.text('eve')), findsOneWidget);
    expect(find.textContaining('@eve@social.example', findRichText: true),
        findsNothing);

    await tester.tap(pill);
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Eve Rossi'), findsOneWidget);
    await tester.tap(find.text('View profile'));
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(find.byType(ProfileScreen), findsOneWidget);
  });

  testWidgets('with the mouse the preview of a mention shows on hover',
      (tester) async {
    final client = _client(_message('ask @eve@social.example please'));
    await _open(tester, client);
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    addTearDown(mouse.removePointer);
    await mouse.moveTo(tester.getCenter(find.text('eve')));
    for (var i = 0; i < 8; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    expect(find.text('Eve Rossi'), findsOneWidget);
    await tester.tap(find.byType(MentionPill));
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    expect(find.byType(ProfileScreen), findsOneWidget);
  });

  testWidgets('an address that is nobody stays as it was written',
      (tester) async {
    final client = _client(_message('ask @nobody@nowhere.example'))
      ..json('GET', '/.well-known/webfinger', {}, statusCode: 404);
    await _open(tester, client);
    expect(find.byType(MentionPill), findsNothing);
    expect(find.textContaining('@nobody@nowhere.example', findRichText: true),
        findsOneWidget);
  });

  test('the card is made while the message leaves', () async {
    final client = _client(_message(''))
      ..json('POST', '/_fedi3/chat/send', {'message_id': 'm9'})
      ..json('POST', '/_fedi3/chat/media',
          {'id': 'x', 'url': 'https://r.test/x#fedi3-e2e=1.k'})
      ..route(
          'GET',
          '/page',
          FakeHttpResponse(
              headers: const {'content-type': 'text/html'},
              body: '<head><meta property="og:title" content="Page">'
                  '<meta property="og:image" content="/p.jpg"></head>'))
      ..route(
          'GET',
          '/p.jpg',
          FakeHttpResponse(
              headers: const {'content-type': 'image/jpeg'}, body: 'jpeg'));
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
    addTearDown(ChatOutbox.instance.reset);

    Future<ChatPayload> send(String text) async {
      final message = OutgoingMessage(
          clientId: text.hashCode.toString(),
          account: 'me',
          threadId: 't1',
          text: text);
      await ChatOutbox.instance.send(buildTestConfig(), message);
      expect(message.error, isNull);
      return ChatPayload.fromJson(
          jsonDecode(client.lastBody) as Map<String, dynamic>);
    }

    final card = (await send('see https://site.example/page')).linkPreview!;
    expect(card.title, 'Page');
    expect(card.image!.url, contains('#fedi3-e2e='));
    // A page that cannot be read does not stop the message.
    expect((await send('https://site.example/gone')).linkPreview, isNull);
    // Neither does one of the home network, which is not even asked.
    expect((await send('http://192.168.1.1/')).linkPreview, isNull);
    expect(_to(client, '192.168.1.1'), isEmpty);
  });
}

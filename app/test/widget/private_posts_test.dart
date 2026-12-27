/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/private_post.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/compose_screen.dart';
import 'package:fedi3/ui/screens/private_post_screen.dart';
import 'package:fedi3/ui/screens/private_screen.dart';
import 'package:fedi3/ui/widgets/private_post_card.dart';
import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../support/fake_core.dart';
import '../support/fake_file_picker.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _anna = 'https://relay.example/users/anna';
const _me = 'https://relay.example/users/alice';

Map<String, dynamic> _post({
  String id = 'urn:fedi3:post:1',
  String author = _anna,
  bool mine = false,
  String audience = 'friends',
  String text = '<p>only for you</p>',
  String? replyTo,
  String? to,
  int replies = 0,
}) =>
    {
      'id': id,
      'thread_id': audience == 'friends'
          ? 'urn:fedi3:friends:abc'
          : 'urn:fedi3:community:orto',
      'audience': audience,
      'thread_title': audience == 'friends' ? null : 'Shared garden',
      'author': author,
      'mine': mine,
      'created_at_ms': DateTime.now().millisecondsSinceEpoch - 60000,
      'text': text,
      'reply_to': replyTo,
      'to': to,
      'replies': replies,
      'reactions': const [],
    };

/// A core that answers the private endpoints and nothing else.
FakeHttpClient _core({
  List<Map<String, dynamic>> feed = const [],
  List<Map<String, dynamic>> answers = const [],
  List<String> friends = const [_anna],
}) {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse(body: '{}'));
  client.handler = (http.BaseRequest request) {
    Object? body;
    switch (request.url.path) {
      case '/_fedi3/stream':
        return FakeHttpResponse(
            headers: const {'content-type': 'text/event-stream'}, body: '');
      case '/_fedi3/private/feed':
        body = {'items': feed, 'next': null};
      case '/_fedi3/private/replies':
        body = {'post': feed.firstOrNull, 'items': answers};
      case '/_fedi3/private/friends':
        body = {'friends': friends, 'friend_of': const []};
      case '/_fedi3/private/communities':
        body = {
          'items': [
            {
              'thread_id': 'urn:fedi3:community:orto',
              'title': 'Shared garden',
              'members': 3,
              'role': 'owner'
            }
          ]
        };
      case '/_fedi3/private/unread':
        body = {'count': 0};
      case '/_fedi3/chat/media':
        body = {
          'id': 'm1',
          'url': 'https://relay.example/media/m1#fedi3-e2e=key',
          'mediaType': 'image/png'
        };
    }
    return FakeHttpResponse(body: jsonEncode(body ?? const {}));
  };
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  return client;
}

Future<AppState> _runningApp() async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  return app;
}

/// The body of the request that carried [marker]; other requests may have
/// followed it.
Map<String, dynamic> _bodyWith(FakeHttpClient client, String marker) =>
    jsonDecode(client.requestBodies.firstWhere((b) => b.contains(marker)))
        as Map<String, dynamic>;

Future<void> _frames(WidgetTester tester) async {
  for (var i = 0; i < 12; i++) {
    await tester.pump(const Duration(milliseconds: 30));
  }
}

Future<void> _close(WidgetTester tester) async {
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 1));
}

void main() {
  testWidgets('a post for friends is sent encrypted and never published',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(900, 1400);
    addTearDown(tester.view.reset);
    final originalPicker = FileSelectorPlatform.instance;
    FileSelectorPlatform.instance = FakeFilePicker([
      XFile.fromData(Uint8List.fromList([1]), path: '/one.png'),
    ]);
    addTearDown(() => FileSelectorPlatform.instance = originalPicker);
    final client = _core();
    final app = await _runningApp();
    await pumpScreen(tester, ComposeScreen(appState: app));
    await tester.pumpAndSettle();

    // The audience is chosen in the same sheet as the public ones.
    await tester.tap(find.text('Public'));
    await tester.pumpAndSettle();
    expect(find.text('Shared garden'), findsOneWidget);
    await tester.tap(find.text('Friends'));
    await tester.pumpAndSettle();
    expect(find.widgetWithText(ActionChip, 'Friends'), findsOneWidget);

    await tester.enterText(find.byType(TextField).first, 'a secret & more');
    await tester.tap(find.byTooltip('Attach media'));
    await _frames(tester);
    await tester.tap(find.widgetWithText(FilledButton, 'Post'));
    await _frames(tester);

    final sent = client.requestsFor('POST', '/_fedi3/private/post');
    expect(sent, hasLength(1));
    final body = _bodyWith(client, 'a secret');
    expect(body['audience'], 'friends');
    expect(body['text'], contains('a secret &amp; more'));
    expect(
        (body['attachments'] as List).single['url'], contains('#fedi3-e2e='));
    // The file went through the encrypting upload, and nothing else left.
    expect(client.requestsFor('POST', '/_fedi3/chat/media'), hasLength(1));
    expect(client.requestsFor('POST', '/users/alice/outbox'), isEmpty);
    expect(client.requestsFor('POST', '/users/alice/media'), isEmpty);
    await _close(tester);
  });

  testWidgets('the page of a community writes to that community only',
      (tester) async {
    await setUpPumpEnv(tester);
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = const Size(900, 1400);
    addTearDown(tester.view.reset);
    final client = _core();
    final app = await _runningApp();
    await pumpScreen(
      tester,
      ComposeScreen(
        appState: app,
        audience: const CommunityAudience(
            threadId: 'urn:fedi3:community:orto', title: 'Shared garden'),
      ),
    );
    await tester.pumpAndSettle();

    // The readers are fixed: the chip names them and cannot be changed.
    final chip = find.widgetWithText(ActionChip, 'Shared garden');
    expect(tester.widget<ActionChip>(chip).onPressed, isNull);
    await tester.enterText(find.byType(TextField).first, 'sowing on saturday');
    await tester.pump();
    await tester.tap(find.widgetWithText(FilledButton, 'Post'));
    await _frames(tester);

    final body = _bodyWith(client, 'sowing on saturday');
    expect(client.requestsFor('POST', '/_fedi3/private/post'), hasLength(1));
    expect(body['audience'], 'urn:fedi3:community:orto');
    expect(client.requestsFor('POST', '/users/alice/outbox'), isEmpty);
    await _close(tester);
  });

  testWidgets('the private page shows the posts with who reads them',
      (tester) async {
    await setUpPumpEnv(tester);
    final client = _core(feed: [_post(replies: 2)]);
    final app = await _runningApp();
    await pumpScreen(tester, PrivateScreen(appState: app));
    await _frames(tester);

    expect(find.text('only for you', findRichText: true), findsOneWidget);
    expect(find.text('1 friend'), findsOneWidget);
    // Nothing on the card can publish the post: no boost, quote or link.
    expect(find.byTooltip('Boost'), findsNothing);
    expect(find.byType(PrivatePostCard), findsOneWidget);
    expect(client.requestsFor('POST', '/_fedi3/private/seen'), isNotEmpty);

    await tester.tap(find.byTooltip('Like'));
    await _frames(tester);
    final reaction = _bodyWith(client, 'message_id');
    expect(client.requestsFor('POST', '/_fedi3/chat/react'), hasLength(1));
    expect(reaction['message_id'], 'urn:fedi3:post:1');

    await tester.tap(find.text('Communities'));
    await tester.pumpAndSettle();
    expect(find.text('Shared garden'), findsOneWidget);
    expect(find.text('3 members'), findsOneWidget);
    await _close(tester);
  });

  testWidgets('an answer says who will read it before it is sent',
      (tester) async {
    await setUpPumpEnv(tester);
    final mine = _post(author: _me, mine: true, replies: 1);
    final client = _core(feed: [
      mine
    ], answers: [
      _post(id: 'urn:fedi3:post:2', text: '<p>thanks</p>', replyTo: mine['id'])
    ]);
    final app = await _runningApp();
    await pumpScreen(
      tester,
      PrivatePostScreen(appState: app, post: PrivatePost.tryParse(mine)!),
    );
    await _frames(tester);

    expect(find.text('thanks', findRichText: true), findsOneWidget);
    expect(find.text('All your friends read it'), findsOneWidget);

    // Answering what a friend wrote goes to that friend alone.
    await tester.tap(find.descendant(
      of: find.byKey(const ValueKey('urn:fedi3:post:2')),
      matching: find.byTooltip('Reply'),
    ));
    await _frames(tester);
    expect(find.textContaining('Answer for'), findsOneWidget);
    await tester.enterText(find.byType(TextField), 'you are welcome');
    await tester.pump();
    await tester.tap(find.byIcon(Icons.send_rounded));
    await _frames(tester);

    final sent = client.requestsFor('POST', '/_fedi3/private/post');
    expect(sent, hasLength(1));
    final body = _bodyWith(client, 'you are welcome');
    expect(body['reply_to'], 'urn:fedi3:post:1');
    expect(body['to'], _anna);
    expect(body.containsKey('audience'), isFalse);
    await _close(tester);
  });
}
